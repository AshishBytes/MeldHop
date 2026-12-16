package dev.nexrelay.sender

import android.Manifest
import android.app.NotificationManager
import android.content.Context
import android.content.pm.PackageManager
import android.os.BatteryManager
import android.os.Build
import android.os.StatFs
import android.provider.CallLog
import android.provider.ContactsContract
import android.telephony.TelephonyManager
import org.json.JSONArray
import org.json.JSONObject

internal object PhoneIntegration {
    private fun hasPerm(ctx: Context, perm: String): Boolean =
        ctx.checkSelfPermission(perm) == PackageManager.PERMISSION_GRANTED

    fun buildSummaryJson(ctx: Context, allowNotifs: Boolean, reachableIp: String?): String {
        val battery = ctx.getSystemService(BatteryManager::class.java)
        val pct = battery?.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY) ?: -1
        val charging = battery?.isCharging ?: false
        val networkLabel = NetworkStatus.classifyPeerTransport(ctx, reachableIp)
        val stat = StatFs(ctx.filesDir.absolutePath)
        val nm = ctx.getSystemService(NotificationManager::class.java)
        val dndOn = nm != null && nm.currentInterruptionFilter != NotificationManager.INTERRUPTION_FILTER_ALL
        val canDnd = nm?.isNotificationPolicyAccessGranted == true

        val telemetry = JSONObject()
            .put("battery_percent", pct)
            .put("charging", charging)
            .put("network_label", networkLabel)
            .put("storage_free_bytes", stat.availableBytes)
            .put("storage_total_bytes", stat.totalBytes)
            .put("dnd_enabled", dndOn)
            .put("can_toggle_dnd", canDnd)

        val notifsArr = JSONArray()
        if (allowNotifs) {
            for (n in RelayNotificationService.snapshot()) {
                notifsArr.put(
                    JSONObject()
                        .put("id", n.id)
                        .put("app_name", n.appName)
                        .put("package_name", n.packageName)
                        .put("title", n.title)
                        .put("masked_preview", n.maskedPreview)
                        .put("is_sensitive", n.isSensitive)
                        .put("timestamp_ms", n.timestampMs)
                )
            }
        }

        val restrictions = mutableListOf<String>()
        val callsArr = JSONArray()
        if (hasPerm(ctx, Manifest.permission.READ_CALL_LOG)) {
            runCatching {
                ctx.contentResolver.query(
                    CallLog.Calls.CONTENT_URI,
                    arrayOf(CallLog.Calls.CACHED_NAME, CallLog.Calls.NUMBER, CallLog.Calls.TYPE, CallLog.Calls.DURATION, CallLog.Calls.DATE),
                    null,
                    null,
                    "${CallLog.Calls.DATE} DESC"
                )?.use { c ->
                    var count = 0
                    while (c.moveToNext() && count < 15) {
                        val kind = when (c.getInt(2)) {
                            CallLog.Calls.INCOMING_TYPE -> "Incoming"
                            CallLog.Calls.OUTGOING_TYPE -> "Outgoing"
                            CallLog.Calls.MISSED_TYPE -> "Missed"
                            else -> "Call"
                        }
                        callsArr.put(
                            JSONObject()
                                .put("name", c.getString(0) ?: "")
                                .put("number", c.getString(1) ?: "")
                                .put("kind", kind)
                                .put("duration_s", c.getLong(3))
                                .put("timestamp_ms", c.getLong(4))
                        )
                        count++
                    }
                }
            }
        } else {
            restrictions.add("Call history disabled (READ_CALL_LOG permission not granted)")
        }

        val contactsArr = JSONArray()
        if (hasPerm(ctx, Manifest.permission.READ_CONTACTS)) {
            runCatching {
                ctx.contentResolver.query(
                    ContactsContract.CommonDataKinds.Phone.CONTENT_URI,
                    arrayOf(ContactsContract.CommonDataKinds.Phone.DISPLAY_NAME, ContactsContract.CommonDataKinds.Phone.NUMBER),
                    null,
                    null,
                    "${ContactsContract.CommonDataKinds.Phone.DISPLAY_NAME} ASC"
                )?.use { c ->
                    var count = 0
                    while (c.moveToNext() && count < 25) {
                        contactsArr.put(
                            JSONObject()
                                .put("name", c.getString(0) ?: "")
                                .put("phone", c.getString(1) ?: "")
                        )
                        count++
                    }
                }
            }
        } else {
            restrictions.add("Contacts disabled (READ_CONTACTS permission not granted)")
        }

        val callState: String? = if (hasPerm(ctx, Manifest.permission.READ_PHONE_STATE)) {
            runCatching {
                val tm = ctx.getSystemService(TelephonyManager::class.java)
                @Suppress("DEPRECATION")
                when (tm?.callState) {
                    TelephonyManager.CALL_STATE_RINGING -> "Ringing"
                    TelephonyManager.CALL_STATE_OFFHOOK -> "In call"
                    else -> "Idle"
                }
            }.getOrNull()
        } else {
            restrictions.add("Call state disabled (READ_PHONE_STATE permission not granted)")
            null
        }

        val smsSupported = hasPerm(ctx, Manifest.permission.READ_SMS) && hasPerm(ctx, Manifest.permission.SEND_SMS)
        if (!smsSupported) {
            restrictions.add("SMS viewing/replies gated by Android runtime SMS permission & Play distribution policy")
        }
        if (allowNotifs && !canDnd) {
            restrictions.add("Grant Do Not Disturb access in Android Settings to toggle DND remotely")
        }

        return JSONObject()
            .put("telemetry", telemetry)
            .put("notifications", notifsArr)
            .put("recent_calls", callsArr)
            .put("contacts", contactsArr)
            .put("active_call_state", callState ?: JSONObject.NULL)
            .put("sms_supported", smsSupported)
            .put("restrictions", restrictions.joinToString("; "))
            .toString()
    }

    fun setDnd(ctx: Context, enabled: Boolean): String {
        val nm = ctx.getSystemService(NotificationManager::class.java)
            ?: return JSONObject().put("ok", false).put("message", "NotificationManager unavailable").toString()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M && !nm.isNotificationPolicyAccessGranted) {
            return JSONObject().put("ok", false)
                .put("message", "Grant Notification Policy access on phone to change Do Not Disturb.").toString()
        }
        val filter = if (enabled) NotificationManager.INTERRUPTION_FILTER_PRIORITY else NotificationManager.INTERRUPTION_FILTER_ALL
        nm.setInterruptionFilter(filter)
        return JSONObject().put("ok", true).put("message", if (enabled) "DND enabled" else "DND disabled").toString()
    }
}
