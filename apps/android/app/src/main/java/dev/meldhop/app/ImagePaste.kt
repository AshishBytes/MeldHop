package dev.meldhop.app

import android.content.ClipboardManager
import android.content.Context
import android.graphics.BitmapFactory
import android.net.Uri
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.widget.EditText
import androidx.core.view.inputmethod.EditorInfoCompat
import androidx.core.view.inputmethod.InputConnectionCompat
import java.io.File

/** Handle keyboard images and the system Paste command without turning a URI into message text. */
class ImagePaste(context: Context, private val review: (Uri, () -> Unit) -> Unit) : EditText(context) {
    init {
        if (android.os.Build.VERSION.SDK_INT >= 31) {
            setOnReceiveContentListener(arrayOf("image/*")) { _, content ->
                val clip = content.clip
                val uri = if (clip.itemCount == 1) clip.getItemAt(0).uri else null
                if (uri?.scheme == "content" && clip.description.hasMimeType("image/*")) {
                    // Keep the platform's temporary read grant until the copy completes.
                    review(uri) { java.lang.ref.Reference.reachabilityFence(content) }
                    null
                } else content
            }
        }
    }

    @Suppress("DEPRECATION")
    override fun onCreateInputConnection(info: EditorInfo): InputConnection? {
        val input = super.onCreateInputConnection(info) ?: return null
        EditorInfoCompat.setContentMimeTypes(info, arrayOf("image/*"))
        return InputConnectionCompat.createWrapper(input, info) { content, flags, _ ->
            if (!content.description.hasMimeType("image/*") || content.contentUri.scheme != "content") {
                return@createWrapper false
            }
            val grant = flags and InputConnectionCompat.INPUT_CONTENT_GRANT_READ_URI_PERMISSION != 0
            if (grant && runCatching { content.requestPermission() }.isFailure) return@createWrapper false
            review(content.contentUri) { if (grant) content.releasePermission() }
            true
        }
    }

    override fun onTextContextMenuItem(id: Int): Boolean {
        if (id == android.R.id.paste || id == android.R.id.pasteAsPlainText) {
            val clip = context.getSystemService(ClipboardManager::class.java)?.primaryClip
            if (clip != null && clip.itemCount > 0 && clip.description.hasMimeType("image/*")) {
                val uri = clip.getItemAt(0).uri ?: return false
                review(uri) {}
                return true
            }
        }
        return super.onTextContextMenuItem(id)
    }

    companion object {
        fun copy(context: Context, uri: Uri): File {
            require(uri.scheme == "content")
            val dir = File(context.cacheDir, "pasted_images")
            check(dir.isDirectory || dir.mkdirs())
            dir.listFiles()?.filter { System.currentTimeMillis() - it.lastModified() > 86400000L }
                ?.forEach { it.delete() }
            val temp = File.createTempFile("paste-", ".part", dir)
            try {
                requireNotNull(context.contentResolver.openInputStream(uri)).use { input ->
                    temp.outputStream().use { out ->
                        val buffer = ByteArray(65536)
                        var total = 0L
                        while (true) {
                            val n = input.read(buffer)
                            if (n < 0) break
                            total += n
                            require(total <= 64L * 1024 * 1024 * 1024)
                            out.write(buffer, 0, n)
                        }
                    }
                }
                val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeFile(temp.path, bounds)
                require(bounds.outWidth > 0 && bounds.outHeight > 0)
                val ext = when (bounds.outMimeType) {
                    "image/jpeg" -> "jpg"
                    "image/png" -> "png"
                    "image/webp" -> "webp"
                    "image/gif" -> "gif"
                    "image/heif", "image/heic" -> "heic"
                    "image/bmp" -> "bmp"
                    else -> error("Unsupported image")
                }
                val result = File(dir, "Image-${java.util.UUID.randomUUID()}.$ext")
                check(temp.renameTo(result))
                return result
            } finally {
                temp.delete()
            }
        }
    }
}
