package dev.nexrelay.sender

import android.Manifest
import android.app.Activity
import android.app.NotificationManager
import android.content.Context
import android.content.Intent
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
    fun requestContactsPermission(activity: Activity, requestCode: Int) {
        activity.requestPermissions(arrayOf(Manifest.permission.READ_CONTACTS), requestCode)
    }

    fun requestCallsPermission(activity: Activity, requestCode: Int) {
        activity.requestPermissions(
            arrayOf(Manifest.permission.READ_CALL_LOG, Manifest.permission.READ_PHONE_STATE),
            requestCode
        )
    }

    fun openNotificationListenerSettings(activity: Activity) {
        runCatching { activity.startActivity(Intent("android.settings.ACTION_NOTIFICATION_LISTENER_SETTINGS")) }
    }

    private fun hasPerm(ctx: Context, perm: String): Boolean =
        ctx.checkSelfPermission(perm) == PackageManager.PERMISSION_GRANTED

    fun buildSummaryJson(ctx: Context, access: PhoneAccess, reachableIp: String?): String {
        val telemetry = JSONObject()
        if (access.status) {
            val battery = ctx.getSystemService(BatteryManager::class.java)
            val stat = StatFs(ctx.filesDir.absolutePath)
            telemetry.put("battery_percent", battery?.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY) ?: -1)
                .put("charging", battery?.isCharging ?: false)
                .put("network_label", NetworkStatus.classifyPeerTransport(ctx, reachableIp))
                .put("storage_free_bytes", stat.availableBytes)
                .put("storage_total_bytes", stat.totalBytes)
        }
        val nm = if (access.notifications) ctx.getSystemService(NotificationManager::class.java) else null
        val canDnd = nm?.isNotificationPolicyAccessGranted == true
        telemetry.put("can_toggle_dnd", canDnd)
            .put("dnd_enabled", nm != null && nm.currentInterruptionFilter != NotificationManager.INTERRUPTION_FILTER_ALL)

        val notifsArr = JSONArray()
        if (access.notifications) {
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
        if (access.calls && hasPerm(ctx, Manifest.permission.READ_CALL_LOG)) {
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
                                .put("name", if (access.contacts && hasPerm(ctx, Manifest.permission.READ_CONTACTS)) c.getString(0) ?: "" else "")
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
            if (access.calls) restrictions.add("Call history disabled (READ_CALL_LOG permission not granted)")
        }

        val contactsArr = JSONArray()
        if (access.contacts && hasPerm(ctx, Manifest.permission.READ_CONTACTS)) {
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
            if (access.contacts) restrictions.add("Contacts disabled (READ_CONTACTS permission not granted)")
        }

        val callState: String? = if (access.calls && hasPerm(ctx, Manifest.permission.READ_PHONE_STATE)) {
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
            if (access.calls) restrictions.add("Call state disabled (READ_PHONE_STATE permission not granted)")
            null
        }

        val smsSupported = false
        if (!smsSupported) {
            restrictions.add("SMS viewing/replies gated by Android runtime SMS permission & Play distribution policy")
        }
        if (access.notifications && !canDnd) {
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
