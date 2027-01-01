package dev.nexrelay.sender

import android.content.ContentValues
import android.content.Context
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import java.io.File
import java.io.FileOutputStream
import java.io.InputStream
import java.util.Locale
import java.util.UUID

/**
 * LocalSend-compatible preferences persisted in Android SharedPreferences.
 */
object LocalSendPrefs {
    enum class QuickSaveMode(val label: String) {
        OFF("Ask first"),
        PAIRED_ONLY("Favorites only"),
        ALWAYS("Auto-accept all")
    }

    private const val PREFS = "meldhop_localsend"
    private const val K_ALIAS = "alias"
    private const val K_QUICK_SAVE = "quick_save"
    private const val K_PIN = "receive_pin"
    private const val K_GALLERY = "save_to_gallery"
    private const val K_AUTO_FINISH = "auto_finish"
    private const val K_HISTORY = "save_to_history"
    private const val K_WEB_UPLOAD = "web_allow_upload"
    private const val K_WEB_AUTO = "web_auto_accept"
    private const val K_PORT = "port"
    private const val K_DISCOVERY = "discovery_enabled"
    private const val K_FAVS = "favorites"
    private const val K_FP = "fingerprint"

    private fun sp(ctx: Context) = ctx.applicationContext.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    fun fingerprint(ctx: Context): String {
        val prefs = sp(ctx)
        val existing = prefs.getString(K_FP, null)
        if (!existing.isNullOrBlank()) return existing
        val created = UUID.randomUUID().toString().replace("-", "").uppercase(Locale.US)
        prefs.edit().putString(K_FP, created).apply()
        return created
    }

    fun alias(ctx: Context): String {
        val v = sp(ctx).getString(K_ALIAS, null)?.trim()
        return if (!v.isNullOrEmpty()) v else (Build.MODEL?.takeIf { it.isNotBlank() } ?: randomAlias())
    }

    fun setAlias(ctx: Context, value: String) {
        val clean = value.trim().filter { it >= ' ' }.take(48).ifEmpty { randomAlias() }
        sp(ctx).edit().putString(K_ALIAS, clean).apply()
    }

    fun quickSave(ctx: Context): QuickSaveMode {
        val raw = sp(ctx).getString(K_QUICK_SAVE, QuickSaveMode.OFF.name)
        return QuickSaveMode.values().firstOrNull { it.name == raw } ?: QuickSaveMode.OFF
    }

    fun setQuickSave(ctx: Context, mode: QuickSaveMode) {
        sp(ctx).edit().putString(K_QUICK_SAVE, mode.name).apply()
    }

    fun receivePin(ctx: Context): String? = sp(ctx).getString(K_PIN, null)?.trim()?.takeIf { it.isNotEmpty() }

    fun setReceivePin(ctx: Context, pin: String?) {
        val clean = pin?.trim()?.takeIf { it.isNotEmpty() }?.take(32)
        sp(ctx).edit().putString(K_PIN, clean).apply()
    }

    fun saveToGallery(ctx: Context): Boolean = sp(ctx).getBoolean(K_GALLERY, false)
    fun setSaveToGallery(ctx: Context, value: Boolean) { sp(ctx).edit().putBoolean(K_GALLERY, value).apply() }

    fun autoFinish(ctx: Context): Boolean = sp(ctx).getBoolean(K_AUTO_FINISH, false)
    fun setAutoFinish(ctx: Context, value: Boolean) { sp(ctx).edit().putBoolean(K_AUTO_FINISH, value).apply() }

    fun saveToHistory(ctx: Context): Boolean = sp(ctx).getBoolean(K_HISTORY, true)
    fun setSaveToHistory(ctx: Context, value: Boolean) { sp(ctx).edit().putBoolean(K_HISTORY, value).apply() }

    fun webAllowUpload(ctx: Context): Boolean = sp(ctx).getBoolean(K_WEB_UPLOAD, true)
    fun setWebAllowUpload(ctx: Context, value: Boolean) { sp(ctx).edit().putBoolean(K_WEB_UPLOAD, value).apply() }

    fun webAutoAccept(ctx: Context): Boolean = sp(ctx).getBoolean(K_WEB_AUTO, false)
    fun setWebAutoAccept(ctx: Context, value: Boolean) { sp(ctx).edit().putBoolean(K_WEB_AUTO, value).apply() }

    fun port(ctx: Context): Int = sp(ctx).getInt(K_PORT, 53317).let { if (it in 1024..65535) it else 53317 }
    fun setPort(ctx: Context, port: Int) {
        val safe = if (port in 1024..65535) port else 53317
        sp(ctx).edit().putInt(K_PORT, safe).apply()
    }

    fun discoveryEnabled(ctx: Context): Boolean = sp(ctx).getBoolean(K_DISCOVERY, true)
    fun setDiscoveryEnabled(ctx: Context, value: Boolean) { sp(ctx).edit().putBoolean(K_DISCOVERY, value).apply() }

    fun isFavorite(ctx: Context, fp: String): Boolean {
        val set = sp(ctx).getStringSet(K_FAVS, emptySet()) ?: emptySet()
        return set.any { it.equals(fp, ignoreCase = true) }
    }

    fun toggleFavorite(ctx: Context, fp: String) {
        val prefs = sp(ctx)
        val cur = (prefs.getStringSet(K_FAVS, emptySet()) ?: emptySet()).toMutableSet()
        val key = fp.trim().uppercase(Locale.US)
        if (cur.any { it.equals(key, ignoreCase = true) }) {
            cur.removeAll { it.equals(key, ignoreCase = true) }
        } else if (key.isNotEmpty()) {
            cur.add(key)
        }
        prefs.edit().putStringSet(K_FAVS, cur).apply()
    }

    fun randomAlias(): String {
        val adj = arrayOf("Amber", "Brisk", "Calm", "Cobalt", "Crisp", "Ember", "Frost", "Harbor", "Lunar", "Maple", "Nova", "Pine", "Quiet", "Silver", "Solar", "Swift")
        val noun = arrayOf("Beacon", "Bridge", "Compass", "Drift", "Falcon", "Lantern", "Lark", "Orbit", "Otter", "Pebble", "Quill", "Ridge", "Sail", "Spark", "Spruce", "Wave")
        val idx = (System.nanoTime() and 0x7fffffff).toInt()
        return "${adj[idx % adj.size]} ${noun[(idx / adj.size) % noun.size]}"
    }

    fun sanitizeName(raw: String): String {
        val base = raw.substringAfterLast('/').substringAfterLast('\\')
            .replace(Regex("[\\u0000-\\u001F<>:\"/\\\\|?*]"), "_")
            .trim()
        return base.ifEmpty { "received-file" }.take(120)
    }

    /**
     * Streams incoming bytes either to Android MediaStore Gallery (for images/videos when enabled)
     * or to `Downloads/MeldHop` (app-accessible fallback on older Android).
     */
    fun saveStream(ctx: Context, rawName: String, input: InputStream, maxBytes: Long): Pair<String, Long> {
        val safe = sanitizeName(rawName)
        val ext = safe.substringAfterLast('.', "").lowercase(Locale.US)
        val isImg = ext in setOf("png", "jpg", "jpeg", "webp", "gif", "heic")
        val isVid = ext in setOf("mp4", "mkv", "mov", "webm")
        val wantGallery = saveToGallery(ctx) && (isImg || isVid) && Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q

        if (wantGallery) {
            val mime = when (ext) {
                "png" -> "image/png"
                "jpg", "jpeg" -> "image/jpeg"
                "webp" -> "image/webp"
                "gif" -> "image/gif"
                "heic" -> "image/heic"
                "mp4" -> "video/mp4"
                "mkv" -> "video/x-matroska"
                "mov" -> "video/quicktime"
                "webm" -> "video/webm"
                else -> "application/octet-stream"
            }
            val collection = if (isImg) MediaStore.Images.Media.EXTERNAL_CONTENT_URI else MediaStore.Video.Media.EXTERNAL_CONTENT_URI
            val values = ContentValues().apply {
                put(MediaStore.MediaColumns.DISPLAY_NAME, safe)
                put(MediaStore.MediaColumns.MIME_TYPE, mime)
                put(MediaStore.MediaColumns.RELATIVE_PATH, if (isImg) "${Environment.DIRECTORY_PICTURES}/MeldHop" else "${Environment.DIRECTORY_MOVIES}/MeldHop")
            }
            val uri = ctx.contentResolver.insert(collection, values)
            if (uri != null) {
                var total = 0L
                ctx.contentResolver.openOutputStream(uri)?.use { out ->
                    val buf = ByteArray(32 * 1024)
                    while (total < maxBytes) {
                        val n = input.read(buf, 0, minOf(buf.size.toLong(), maxBytes - total).toInt())
                        if (n <= 0) break
                        out.write(buf, 0, n)
                        total += n
                    }
                    out.flush()
                }
                return safe to total
            }
        }

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val values = ContentValues().apply {
                put(MediaStore.Downloads.DISPLAY_NAME, safe)
                put(MediaStore.Downloads.RELATIVE_PATH, "${Environment.DIRECTORY_DOWNLOADS}/MeldHop")
            }
            val uri = ctx.contentResolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
            if (uri != null) {
                var total = 0L
                ctx.contentResolver.openOutputStream(uri)?.use { out ->
                    val buf = ByteArray(32 * 1024)
                    while (total < maxBytes) {
                        val n = input.read(buf, 0, minOf(buf.size.toLong(), maxBytes - total).toInt())
                        if (n <= 0) break
                        out.write(buf, 0, n)
                        total += n
                    }
                    out.flush()
                }
                return safe to total
            }
        }

        val dir = File(ctx.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS) ?: ctx.filesDir, "MeldHop")
        dir.mkdirs()
        var target = File(dir, safe)
        var counter = 1
        while (target.exists() && counter < 999) {
            val stem = safe.substringBeforeLast('.', safe)
            val suffix = if (safe.contains('.')) ".${safe.substringAfterLast('.')}" else ""
            target = File(dir, "${stem}_$counter$suffix")
            counter++
        }
        var total = 0L
        FileOutputStream(target).use { out ->
            val buf = ByteArray(32 * 1024)
            while (total < maxBytes) {
                val n = input.read(buf, 0, minOf(buf.size.toLong(), maxBytes - total).toInt())
                if (n <= 0) break
                out.write(buf, 0, n)
                total += n
            }
            out.flush()
        }
        return target.name to total
    }
}
