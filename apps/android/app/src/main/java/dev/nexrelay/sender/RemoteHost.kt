package dev.nexrelay.sender

import android.app.Activity
import android.content.Intent
import android.graphics.Bitmap
import org.json.JSONObject

/** Only the app window is exposed. Input runs on the UI thread after session revalidation. */
internal class RemoteHost(
    private val activity: Activity,
    private val append: (String) -> Unit,
    private val scroll: (Int) -> Boolean,
    private val back: () -> Boolean
) : RelayEngine.RemoteHostUiBridge {
    override fun captureWindowJpegBase64(): Triple<Int, Int, String>? {
        var result: Triple<Int, Int, String>? = null
        val latch = java.util.concurrent.CountDownLatch(1)
        activity.runOnUiThread {
            try {
                val v = activity.window.decorView.rootView
                if (v.width > 0 && v.height > 0) {
                    val bmp = Bitmap.createBitmap(v.width, v.height, Bitmap.Config.ARGB_8888)
                    val c = android.graphics.Canvas(bmp)
                    v.draw(c)
                    val targetW = 360.coerceAtMost(v.width)
                    val targetH = ((v.height.toLong() * targetW) / v.width).toInt().coerceAtLeast(1)
                    val scaled = Bitmap.createScaledBitmap(bmp, targetW, targetH, true)
                    if (scaled !== bmp) bmp.recycle()
                    val baos = java.io.ByteArrayOutputStream()
                    scaled.compress(Bitmap.CompressFormat.JPEG, 55, baos)
                    scaled.recycle()
                    val b64 = android.util.Base64.encodeToString(baos.toByteArray(), android.util.Base64.NO_WRAP)
                    result = Triple(targetW, targetH, b64)
                }
            } catch (_: Exception) {
            } finally {
                latch.countDown()
            }
        }
        latch.await(2, java.util.concurrent.TimeUnit.SECONDS)
        return result
    }


    override fun handleRemoteInput(cmdJson: String): String {
        check(!activity.isDestroyed && activity.hasWindowFocus()) { "Session inactive" }
        val cmd = JSONObject(cmdJson)
        val kind = cmd.getString("cmd")
        val name = cmd.optString("name")
        val dy = cmd.optInt("dy")
        require(RemoteInput.supported(kind, name, cmd.optInt("dx"), dy)) { "Input unsupported in the Android app" }
        return when (kind) {
            "TypeText" -> {
                append(cmd.getString("text"))
                "Text added to composer"
            }
            "Scroll" -> {
                check(scroll(dy)) { "View did not scroll" }
                "Scrolled NexRelay"
            }
            "Gesture" -> {
                if (name == "home") activity.startActivity(Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_HOME))
                else check(back()) { "Could not navigate back" }
                "Navigation dispatched"
            }
            else -> error("Unsupported input")
        }
    }
}
