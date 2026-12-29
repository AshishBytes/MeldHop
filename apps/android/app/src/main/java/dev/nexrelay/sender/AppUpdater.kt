package dev.nexrelay.sender

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import androidx.core.content.FileProvider
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.IOException
import java.io.OutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.nio.charset.StandardCharsets
import java.security.MessageDigest
import java.util.concurrent.atomic.AtomicBoolean
import javax.net.ssl.HttpsURLConnection

/**
 * Opt-in Android in-app updater backed by GitHub Releases.
 * Performs network calls only when the user taps Check for updates.
 */
class AppUpdater(appContext: Context) {
    sealed class State {
        data object Idle : State()
        data object Checking : State()
        data object UpToDate : State()
        data class Available(val info: UpdateManifest.UpdateInfo) : State()
        data class Downloading(
            val info: UpdateManifest.UpdateInfo,
            val transferred: Long,
            val total: Long,
            val cancel: AtomicBoolean
        ) : State()
        data class Ready(
            val info: UpdateManifest.UpdateInfo,
            val file: File,
            val sha256Hex: String,
            val bytes: Long,
            val note: String? = null
        ) : State()
        data class Error(val message: String) : State()
    }

    private val ctx = appContext.applicationContext
    private val mainHandler = Handler(Looper.getMainLooper())
    var state: State = State.Idle
        private set
    var onStateChanged: (() -> Unit)? = null

    val currentVersionName: String
        get() = runCatching {
            @Suppress("DEPRECATION")
            ctx.packageManager.getPackageInfo(ctx.packageName, 0).versionName
        }.getOrNull().orEmpty().ifBlank { "0.0.0" }

    val currentVersionCode: Long
        get() = runCatching {
            @Suppress("DEPRECATION")
            val info = ctx.packageManager.getPackageInfo(ctx.packageName, 0)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                info.longVersionCode
            } else {
                @Suppress("DEPRECATION")
                info.versionCode.toLong()
            }
        }.getOrDefault(0L)

    val isDebugBuild: Boolean
        get() = (ctx.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0

    private fun postState(next: State) {
        mainHandler.post {
            state = next
            onStateChanged?.invoke()
        }
    }

    fun checkForUpdates() {
        if (state is State.Checking || state is State.Downloading) return
        postState(State.Checking)
        val version = currentVersionName
        Thread({
            try {
                val out = ByteArrayOutputStream()
                val cancel = AtomicBoolean(false)
                fetchWithRedirects(
                    initialUrl = UpdateManifest.RELEASES_LATEST_URL,
                    metadataOnly = true,
                    accept = "application/vnd.github+json",
                    maxBytes = UpdateManifest.MAX_RELEASE_JSON_BYTES.toLong(),
                    userAgent = "MeldHop/$version",
                    cancel = cancel,
                    sink = out,
                    onProgress = { _, _ -> }
                )
                val info = parseReleaseJson(out.toByteArray(), version)
                if (info == null) {
                    postState(State.UpToDate)
                } else {
                    postState(State.Available(info))
                }
            } catch (ex: Exception) {
                postState(State.Error(ex.message ?: "Update check failed"))
            }
        }, "meldhop-update-check").apply {
            isDaemon = true
            start()
        }
    }

    fun downloadUpdate(info: UpdateManifest.UpdateInfo) {
        if (state is State.Downloading) return
        val cancel = AtomicBoolean(false)
        val version = currentVersionName
        val installedCode = currentVersionCode
        postState(State.Downloading(info, 0L, info.assetSize, cancel))
        Thread({
            val updatesDir = File(ctx.cacheDir, "updates").apply { mkdirs() }
            val safeName = info.assetName
            val partFile = File(updatesDir, "$safeName.part")
            val finalFile = File(updatesDir, safeName)
            try {
                require(safeName == UpdateManifest.expectedApkName(info.tag)) {
                    "Unexpected APK filename"
                }
                UpdateManifest.validateUpdateUrl(info.assetUrl, false)
                UpdateManifest.validateUpdateUrl(info.checksumsUrl, false)

                val sumsOut = ByteArrayOutputStream()
                fetchWithRedirects(
                    initialUrl = info.checksumsUrl,
                    metadataOnly = false,
                    accept = null,
                    maxBytes = UpdateManifest.MAX_CHECKSUMS_BYTES.toLong(),
                    userAgent = "MeldHop/$version",
                    cancel = cancel,
                    sink = sumsOut,
                    onProgress = { _, _ -> }
                )
                val sumsText = sumsOut.toString(StandardCharsets.UTF_8.name())
                val expectedSha = UpdateManifest.parseSha256Sums(sumsText, safeName)

                if (partFile.exists()) partFile.delete()
                val digest = MessageDigest.getInstance("SHA-256")
                var lastReportMs = 0L
                val written = FileOutputStream(partFile).use { fos ->
                    val hashingOut = object : OutputStream() {
                        override fun write(b: Int) {
                            digest.update(b.toByte())
                            fos.write(b)
                        }

                        override fun write(b: ByteArray, off: Int, len: Int) {
                            digest.update(b, off, len)
                            fos.write(b, off, len)
                        }

                        override fun flush() = fos.flush()
                    }
                    fetchWithRedirects(
                        initialUrl = info.assetUrl,
                        metadataOnly = false,
                        accept = null,
                        maxBytes = UpdateManifest.MAX_PAYLOAD_BYTES,
                        userAgent = "MeldHop/$version",
                        cancel = cancel,
                        sink = hashingOut,
                        onProgress = { done, total ->
                            val now = System.currentTimeMillis()
                            if (done == total || now - lastReportMs >= 150L) {
                                lastReportMs = now
                                postState(
                                    State.Downloading(
                                        info = info,
                                        transferred = done,
                                        total = if (total > 0) total else info.assetSize,
                                        cancel = cancel
                                    )
                                )
                            }
                        }
                    )
                }
                if (written <= 0L) throw IOException("Downloaded APK was empty")
                val actualSha = digest.digest().toHex()
                if (actualSha != expectedSha) {
                    throw IOException("SHA-256 verification failed; downloaded APK deleted")
                }

                verifyArchive(partFile, installedCode)

                if (finalFile.exists() && !finalFile.delete()) {
                    throw IOException("Could not replace previous staged APK")
                }
                if (!partFile.renameTo(finalFile)) {
                    throw IOException("Could not finalize verified APK")
                }
                postState(State.Ready(info, finalFile, expectedSha, written))
            } catch (ex: Exception) {
                partFile.delete()
                postState(State.Error(ex.message ?: "Update download failed"))
            }
        }, "meldhop-update-download").apply {
            isDaemon = true
            start()
        }
    }

    fun installUpdate(activity: Activity) {
        val ready = state as? State.Ready ?: return
        try {
            if (!ready.file.isFile) {
                postState(State.Error("Verified APK is no longer available. Download it again."))
                return
            }
            val actualSha = sha256File(ready.file)
            if (actualSha != ready.sha256Hex) {
                ready.file.delete()
                postState(State.Error("APK changed after verification and was deleted."))
                return
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
                !activity.packageManager.canRequestPackageInstalls()
            ) {
                val permIntent = Intent(
                    Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:${activity.packageName}")
                ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                activity.startActivity(permIntent)
                postState(
                    ready.copy(
                        note = "Allow installs from MeldHop in Android settings, then tap Install update again."
                    )
                )
                return
            }
            val uri = FileProvider.getUriForFile(
                activity,
                "${UpdateManifest.EXPECTED_PACKAGE}.fileprovider",
                ready.file
            )
            val installIntent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, "application/vnd.android.package-archive")
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            activity.startActivity(installIntent)
        } catch (ex: Exception) {
            postState(State.Error(ex.message ?: "Could not open Android package installer"))
        }
    }

    private fun parseReleaseJson(bytes: ByteArray, currentVersion: String): UpdateManifest.UpdateInfo? {
        if (bytes.size > UpdateManifest.MAX_RELEASE_JSON_BYTES) {
            throw IOException("Release metadata exceeded size limit")
        }
        val obj = JSONObject(String(bytes, StandardCharsets.UTF_8))
        val tag = obj.optString("tag_name", "")
        val draft = obj.optBoolean("draft", false)
        val prerelease = obj.optBoolean("prerelease", false)
        val body = obj.optString("body", "")
        val htmlUrl = obj.optString("html_url", "")
        val arr = obj.optJSONArray("assets")
        val assets = mutableListOf<UpdateManifest.AssetEntry>()
        if (arr != null) {
            for (i in 0 until arr.length()) {
                val a = arr.optJSONObject(i) ?: continue
                assets.add(
                    UpdateManifest.AssetEntry(
                        a.optString("name", ""),
                        a.optString("browser_download_url", ""),
                        a.optLong("size", 0L)
                    )
                )
            }
        }
        return UpdateManifest.selectRelease(tag, draft, prerelease, body, htmlUrl, assets, currentVersion)
    }

    private fun verifyArchive(apkFile: File, installedVersionCode: Long) {
        val pm = ctx.packageManager
        val info: PackageInfo = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            pm.getPackageArchiveInfo(apkFile.path, PackageManager.GET_SIGNING_CERTIFICATES)
        } else {
            @Suppress("DEPRECATION")
            pm.getPackageArchiveInfo(apkFile.path, PackageManager.GET_SIGNATURES)
        } ?: throw IOException("Downloaded file is not a valid Android package")

        if (info.packageName != UpdateManifest.EXPECTED_PACKAGE) {
            throw IOException("Package name mismatch: ${info.packageName}")
        }
        val archiveCode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            info.longVersionCode
        } else {
            @Suppress("DEPRECATION")
            info.versionCode.toLong()
        }
        if (archiveCode <= installedVersionCode) {
            throw IOException("Downloaded APK version code ($archiveCode) is not newer than installed ($installedVersionCode)")
        }

        val digests = mutableListOf<String>()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            val signingInfo = info.signingInfo
                ?: throw IOException("Downloaded APK has no signing information")
            if (signingInfo.hasMultipleSigners()) {
                throw IOException("Downloaded APK has multiple unexpected signers")
            }
            val signers = signingInfo.apkContentsSigners
                ?: throw IOException("Downloaded APK has no signers")
            for (sig in signers) {
                digests.add(sha256Bytes(sig.toByteArray()))
            }
        } else {
            @Suppress("DEPRECATION")
            val sigs = info.signatures ?: throw IOException("Downloaded APK has no signatures")
            for (sig in sigs) {
                digests.add(sha256Bytes(sig.toByteArray()))
            }
        }
        if (!UpdateManifest.verifySignerDigests(digests)) {
            throw IOException("APK signing certificate does not match MeldHop release key")
        }
    }

    private fun fetchWithRedirects(
        initialUrl: String,
        metadataOnly: Boolean,
        accept: String?,
        maxBytes: Long,
        userAgent: String,
        cancel: AtomicBoolean,
        sink: OutputStream,
        onProgress: (Long, Long) -> Unit
    ): Long {
        var currentUrl = initialUrl
        for (hop in 0..UpdateManifest.MAX_REDIRECTS) {
            if (cancel.get()) throw IOException("Update canceled")
            val url: URL = UpdateManifest.validateUpdateUrl(currentUrl, metadataOnly)
            val conn = (url.openConnection() as? HttpsURLConnection)
                ?: throw IOException("HTTPS connection required")
            try {
                conn.instanceFollowRedirects = false
                conn.requestMethod = "GET"
                conn.connectTimeout = 10_000
                conn.readTimeout = 30_000
                conn.setRequestProperty("Accept-Encoding", "identity")
                conn.setRequestProperty("User-Agent", userAgent)
                if (accept != null) conn.setRequestProperty("Accept", accept)
                val status = conn.responseCode
                if (UpdateManifest.isRedirectStatus(status)) {
                    if (hop >= UpdateManifest.MAX_REDIRECTS) {
                        throw IOException("Too many update redirects")
                    }
                    val location = conn.getHeaderField("Location")
                        ?: throw IOException("Redirect missing Location header")
                    UpdateManifest.validateUpdateUrl(location, metadataOnly)
                    currentUrl = location
                    continue
                }
                if (status != HttpURLConnection.HTTP_OK) {
                    throw IOException("Update server returned HTTP $status")
                }
                val enc = conn.getHeaderField("Content-Encoding")
                if (enc != null && !enc.equals("identity", ignoreCase = true)) {
                    throw IOException("Unsupported compressed response encoding ($enc)")
                }
                val total = conn.contentLengthLong
                if (total > maxBytes) {
                    throw IOException("Update response exceeded allowed size limit")
                }
                val buf = ByteArray(64 * 1024)
                var written = 0L
                conn.inputStream.use { input ->
                    while (true) {
                        if (cancel.get()) throw IOException("Update canceled")
                        val n = input.read(buf)
                        if (n < 0) break
                        if (n == 0) continue
                        written += n
                        if (written > maxBytes) {
                            throw IOException("Update download exceeded allowed size limit")
                        }
                        sink.write(buf, 0, n)
                        onProgress(written, total)
                    }
                }
                sink.flush()
                return written
            } finally {
                conn.disconnect()
            }
        }
        throw IOException("Too many update redirects")
    }

    private fun sha256Bytes(bytes: ByteArray): String =
        MessageDigest.getInstance("SHA-256").digest(bytes).toHex()

    private fun sha256File(file: File): String {
        val digest = MessageDigest.getInstance("SHA-256")
        val buf = ByteArray(64 * 1024)
        FileInputStream(file).use { input ->
            while (true) {
                val n = input.read(buf)
                if (n < 0) break
                digest.update(buf, 0, n)
            }
        }
        return digest.digest().toHex()
    }

    private fun ByteArray.toHex(): String =
        joinToString("") { "%02x".format(it) }
}
