package dev.nexrelay.sender

import android.app.Notification
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification
import java.util.concurrent.ConcurrentHashMap

/**
 * In-memory opt-in notification capture.
 * Sensitive notifications stay masked by default; OTP/verification codes are dropped
 * completely from temporary preview buffers and never persisted or logged.
 */
class RelayNotificationService : NotificationListenerService() {
    data class EphemeralEntry(
        val id: String,
        val packageName: String,
        val appName: String,
        val title: String,
        val maskedPreview: String,
        val isSensitive: Boolean,
        val allowTempPreview: Boolean,
        val timestampMs: Long
    )

    companion object {
        private val lock = Any()
        @Volatile private var generation = 0L
        private val entries = ArrayDeque<EphemeralEntry>(40)
        private val rawVolatilePreviews = ConcurrentHashMap<String, Pair<String, Long>>()

        @Volatile
        var blockedPackages: Set<String> = emptySet()

        @Volatile
        var captureEnabled: Boolean = false

        fun snapshot(): List<EphemeralEntry> = synchronized(lock) { entries.toList() }

        fun takeEphemeralPreview(id: String): String? {
            val pair = rawVolatilePreviews.remove(id) ?: return null
            return if (System.currentTimeMillis() - pair.second <= 120_000L) pair.first else null
        }

        fun clearAll() {
            synchronized(lock) {
                generation++
                entries.clear()
                rawVolatilePreviews.clear()
            }
        }
    }

    override fun onNotificationPosted(sbn: StatusBarNotification?) {
        val current = generation
        if (!captureEnabled || sbn == null) return
        val pkg = sbn.packageName ?: return
        if (pkg == applicationContext.packageName) return
        val notif = sbn.notification ?: return
        if ((notif.flags and Notification.FLAG_ONGOING_EVENT) != 0) return

        val extras = notif.extras ?: return
        val title = extras.getCharSequence(Notification.EXTRA_TITLE)?.toString()?.trim().orEmpty()
        val body = (extras.getCharSequence(Notification.EXTRA_BIG_TEXT)
            ?: extras.getCharSequence(Notification.EXTRA_TEXT))?.toString()?.trim().orEmpty()
        val sysSensitive = notif.visibility == Notification.VISIBILITY_PRIVATE ||
            notif.visibility == Notification.VISIBILITY_SECRET

        val masked = NotificationMasker.filterAndMask(pkg, title, body, blockedPackages, sysSensitive)
            ?: return

        val id = "${sbn.postTime}-${pkg.hashCode()}"
        val pm = applicationContext.packageManager
        val appLabel = try {
            pm.getApplicationLabel(pm.getApplicationInfo(pkg, 0)).toString()
        } catch (_: Exception) {
            pkg.substringAfterLast('.')
        }

        val safeTitle = if (masked.isSensitive) "$appLabel notification" else title.ifEmpty { appLabel }
        val item = EphemeralEntry(
            id = id,
            packageName = pkg,
            appName = appLabel,
            title = safeTitle,
            maskedPreview = masked.maskedPreview,
            isSensitive = masked.isSensitive,
            allowTempPreview = masked.allowTemporaryPreview,
            timestampMs = sbn.postTime
        )
        synchronized(lock) {
            if (current != generation || !captureEnabled || pkg in blockedPackages) return
            if (masked.allowTemporaryPreview && body.isNotEmpty()) {
                rawVolatilePreviews[id] = Pair(body.take(300), System.currentTimeMillis())
            }
            if (entries.size >= 40) rawVolatilePreviews.remove(entries.removeLast().id)
            entries.addFirst(item)
        }
    }
}
