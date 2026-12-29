package dev.nexrelay.sender

import android.app.Activity
import android.content.Context
import android.os.BatteryManager
import android.os.StatFs
import org.json.JSONArray
import org.json.JSONObject

/**
 * Core-flavor phone integration stub: exposes only battery/network/storage telemetry
 * without call log, contacts, phone state, DND, or notification-listener permissions
 * so sideloaded GitHub releases avoid Google Play Protect fraud-protection blocks.
 */
@Suppress("UNUSED_PARAMETER")
internal object PhoneIntegration {
    fun requestContactsPermission(activity: Activity, requestCode: Int) {}
    fun requestCallsPermission(activity: Activity, requestCode: Int) {}
    fun openNotificationListenerSettings(activity: Activity) {}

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
        telemetry.put("can_toggle_dnd", false)
            .put("dnd_enabled", false)

        return JSONObject()
            .put("telemetry", telemetry)
            .put("notifications", JSONArray())
            .put("recent_calls", JSONArray())
            .put("contacts", JSONArray())
            .put("active_call_state", JSONObject.NULL)
            .put("sms_supported", false)
            .put("restrictions", "Core build omits notifications, contacts, call logs, and DND to avoid sideload security blocks")
            .toString()
    }

    fun setDnd(ctx: Context, enabled: Boolean): String =
        JSONObject()
            .put("ok", false)
            .put("message", "DND control is not included in the Core build.")
            .toString()
}
