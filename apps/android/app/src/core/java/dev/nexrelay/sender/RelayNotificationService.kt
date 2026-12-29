package dev.nexrelay.sender

/**
 * Core-flavor placeholder: intentionally does not extend NotificationListenerService
 * so the Core APK contains no notification-listener component or binding permission.
 */
object RelayNotificationService {
    @Volatile
    var blockedPackages: Set<String> = emptySet()

    @Volatile
    var captureEnabled: Boolean = false

    @Suppress("UNUSED_PARAMETER")
    fun takeEphemeralPreview(id: String): String? = null
    fun clearAll() {}
}
