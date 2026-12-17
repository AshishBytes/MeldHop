package dev.nexrelay.sender

import android.annotation.SuppressLint
import android.app.Activity
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Typeface
import android.os.SystemClock
import android.util.Base64
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import org.json.JSONObject
import kotlin.math.abs
import kotlin.math.hypot

class RemoteScreen(
    private val activity: Activity,
    private val engine: RelayEngine,
    private val peerDisplayName: () -> String,
    private val onRequestReRender: () -> Unit,
    private val onOpenDevices: () -> Unit
) {
    private var statusMessage: String = ""
    private var requestNumber = 0L
    private var pendingPeer: String? = null
    private var displayedSession: String? = null
    private var lastPreviewBmp: Bitmap? = null
    private var draftText: String = ""

    fun render(container: LinearLayout, theme: MeldTheme) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        container.removeAllViews()
        if (pendingPeer != engine.peerJson || !engine.deviceStateLabel().startsWith("Reachable")) pendingPeer = null
        if (displayedSession != engine.outgoingRemoteSessionId || engine.peerJson == null) {
            displayedSession = engine.outgoingRemoteSessionId
            lastPreviewBmp = null
            statusMessage = ""
            draftText = ""
        }

        if (engine.peerJson == null) {
            container.addView(UiKit.surfaceCard(activity, theme, radiusDp = 16) {
                addView(UiKit.sectionHeader(
                    activity, theme,
                    "No device paired",
                    "Pair your Windows PC under Devices to unlock wireless touchpad, media, presentation, keyboard, and screen preview."
                ))
                addView(UiKit.primaryButton(activity, theme, "Add device") { onOpenDevices() }, LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { topMargin = d(8) })
            })
            return
        }

        val peer = peerDisplayName()
        val reachable = engine.deviceStateLabel().startsWith("Reachable")
        val mediaAllowed = reachable && (engine.peerFeatures?.optBoolean("media", true) ?: true)
        val remoteAllowed = reachable && (engine.peerFeatures?.optBoolean("remote_control", false) == true)
        val sid = engine.outgoingRemoteSessionId

        if (!reachable) {
            container.addView(UiKit.surfaceCard(
                activity, theme,
                bg = theme.warningBg,
                stroke = theme.warningBorder,
                radiusDp = 14
            ) {
                addView(TextView(activity).apply {
                    text = "$peer is offline. Remote controls require an active local connection."
                    textSize = 13f
                    setTextColor(theme.warning)
                })
                addView(UiKit.primaryButton(activity, theme, "Reconnect") {
                    engine.ensureListenerStarted()
                    engine.probePeer()
                }, LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { topMargin = d(8) })
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(12) })
        } else if (!remoteAllowed) {
            container.addView(UiKit.surfaceCard(
                activity, theme,
                bg = theme.primarySoftBg,
                stroke = theme.primarySoftBorder,
                radiusDp = 14
            ) {
                addView(TextView(activity).apply {
                    text = "Enable 'Interactive remote control sessions' on $peer (under Devices) to unlock full touchpad, keyboard, presentation, and screen preview."
                    textSize = 12.5f
                    setTextColor(theme.accent)
                })
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(12) })
        }

        // Session & Screen Preview card
        container.addView(UiKit.surfaceCard(activity, theme, radiusDp = 16) {
            val top = LinearLayout(activity).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
            }
            top.addView(TextView(activity).apply {
                text = "PC remote session"
                textSize = 15.5f
                typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
                setTextColor(theme.textPrimary)
            }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
            top.addView(
                UiKit.badge(
                    activity,
                    if (sid != null) "Active" else if (pendingPeer != null) "Pending" else "Idle",
                    if (sid != null) theme.successBg else theme.elevated,
                    if (sid != null) theme.success else theme.textMuted,
                    if (sid != null) theme.successBorder else theme.border
                )
            )
            addView(top)

            val idleHint = if (sid == null && pendingPeer == null) {
                val lower = statusMessage.lowercase()
                if (lower.contains("denied") || lower.contains("expired") || lower.contains("ended") || lower.contains("failed")) {
                    statusMessage
                } else {
                    ""
                }
            } else {
                statusMessage
            }
            if (idleHint.isNotBlank()) {
                addView(TextView(activity).apply {
                    text = idleHint
                    textSize = 12.5f
                    setTextColor(theme.accent)
                    setPadding(0, d(6), 0, 0)
                })
            }

            val btnRow = LinearLayout(activity).apply {
                orientation = LinearLayout.HORIZONTAL
                setPadding(0, d(10), 0, 0)
            }
            btnRow.addView(UiKit.primaryButton(
                activity, theme,
                if (sid == null) "Start session" else "Disconnect",
                enabled = (remoteAllowed && pendingPeer == null) || sid != null
            ) {
                if (sid == null) {
                    val request = ++requestNumber
                    pendingPeer = engine.peerJson
                    statusMessage = ""
                    onRequestReRender()
                    engine.requestPc(JSONObject().put("kind", "StartControlSession")) { res ->
                        if (pendingPeer == null || request != requestNumber || !engine.deviceStateLabel().startsWith("Reachable")) return@requestPc
                        pendingPeer = null
                        val obj = res.getOrNull()
                        if (obj?.optBoolean("approved", false) == true && !obj.isNull("session_id") && obj.optString("session_id").isNotBlank()) {
                            engine.setOutgoingRemoteSession(obj.optString("session_id"))
                            statusMessage = ""
                        } else {
                            statusMessage = obj?.optString("message") ?: (res.exceptionOrNull()?.message ?: "Denied on $peer")
                        }
                        onRequestReRender()
                    }
                } else {
                    engine.stopOutgoingRemoteControl()
                    lastPreviewBmp = null
                    statusMessage = "Session stopped."
                    onRequestReRender()
                }
            }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = d(8) })

            btnRow.addView(UiKit.tonalButton(activity, theme, "Refresh screen", enabled = sid != null) {
                val activeSid = engine.outgoingRemoteSessionId ?: return@tonalButton
                engine.requestPc(JSONObject().put("kind", "ScreenPreviewRequest").put("session_id", activeSid)) { res ->
                    val obj = res.getOrNull()
                    if (activeSid != engine.outgoingRemoteSessionId) return@requestPc
                    val b64 = obj?.optString("jpeg_base64").orEmpty()
                    if (obj?.optBoolean("ok") == true && b64.isNotEmpty()) {
                        val bytes = Base64.decode(b64, Base64.DEFAULT)
                        lastPreviewBmp = BitmapFactory.decodeByteArray(bytes, 0, bytes.size)
                        statusMessage = obj.optString("message", "Preview updated")
                    } else {
                        lastPreviewBmp = null
                        if (obj == null || obj.optString("message").contains("session", true)) engine.setOutgoingRemoteSession(null)
                        statusMessage = "Preview unavailable"
                    }
                    onRequestReRender()
                }
            }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
            addView(btnRow)

            if (sid != null) lastPreviewBmp?.let { bmp ->
                addView(ImageView(activity).apply {
                    contentDescription = "PC screen preview"
                    setImageBitmap(bmp)
                    scaleType = ImageView.ScaleType.FIT_CENTER
                    adjustViewBounds = true
                    clipToOutline = true
                    outlineProvider = UiDraw.roundedOutline(activity, 10)
                }, LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, d(180)
                ).apply { topMargin = d(10) })
            }
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(12) })

        // Wireless Touchpad & Gestures
        container.addView(buildTouchpadCard(theme, sid), LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(12) })

        // Media & Volume Controller
        container.addView(UiKit.surfaceCard(activity, theme, radiusDp = 16) {
            addView(UiKit.sectionHeader(
                activity, theme,
                "Media & volume",
                "Each device action displays the real host response."
            ))
            val flow = UiFlowLayout(activity, d(8), d(8))
            for ((label, action) in listOf(
                "Previous" to "Previous",
                "Play / Pause" to "PlayPause",
                "Next" to "Next",
                "Vol −" to "VolumeDown",
                "Vol +" to "VolumeUp",
                "Mute" to "Mute",
                "Ring PC" to "Ring"
            )) {
                val allowed = if (action == "Ring") reachable else mediaAllowed
                flow.addView(UiKit.tonalButton(activity, theme, label, enabled = allowed) {
                    engine.requestPc(JSONObject().put("kind", "DeviceAction").put("action", action)) { res ->
                        statusMessage = res.getOrNull()?.optString("message")
                            ?: res.exceptionOrNull()?.message
                            ?: "$peer unavailable or denied"
                        onRequestReRender()
                    }
                })
            }
            addView(flow)
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(12) })

        // Presentation, Keyboard, Apps & Power
        container.addView(UiKit.surfaceCard(activity, theme, radiusDp = 16) {
            addView(UiKit.sectionHeader(
                activity, theme,
                "Presentation, keyboard & apps",
                "Requires active approved session above."
            ))
            val presFlow = UiFlowLayout(activity, d(6), d(6))
            for ((lbl, cmd) in listOf(
                "Alt+Tab" to JSONObject().put("cmd", "SwitchWindow").put("forward", true),
                "F5 Start" to JSONObject().put("cmd", "Gesture").put("name", "start_presentation"),
                "Prev slide" to JSONObject().put("cmd", "Gesture").put("name", "prev_slide"),
                "Next slide" to JSONObject().put("cmd", "Gesture").put("name", "next_slide"),
                "Esc" to JSONObject().put("cmd", "Gesture").put("name", "end_presentation")
            )) {
                presFlow.addView(UiKit.secondaryButton(activity, theme, lbl, enabled = sid != null) {
                    sendControlCmd(cmd)
                })
            }
            addView(presFlow, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(10) })

            val keyRow = LinearLayout(activity).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
            }
            val keyField = UiKit.inputField(activity, theme, "Type text for $peer…", draftText) {
                draftText = it
            }
            keyRow.addView(keyField, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
                rightMargin = d(8)
            })
            keyRow.addView(UiKit.primaryButton(activity, theme, "Send", enabled = sid != null) {
                val txt = draftText
                if (txt.isNotEmpty()) {
                    draftText = ""
                    keyField.setText("")
                    sendControlCmd(JSONObject().put("cmd", "TypeText").put("text", txt))
                }
            })
            addView(keyRow, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(10) })

            val appsFlow = UiFlowLayout(activity, d(6), d(6))
            for (app in listOf("browser", "files", "notepad", "calculator", "settings")) {
                val title = app.replaceFirstChar { it.uppercase() }
                appsFlow.addView(UiKit.tonalButton(activity, theme, title, enabled = sid != null) {
                    sendControlCmd(JSONObject().put("cmd", "LaunchApp").put("app_id", app))
                })
            }
            addView(appsFlow, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(10) })

            val pwrFlow = UiFlowLayout(activity, d(6), d(6))
            for ((lbl, cmdName) in listOf(
                "Lock PC" to "lock",
                "Sleep PC" to "sleep",
                "Restart PC" to "restart",
                "Shutdown PC" to "shutdown"
            )) {
                pwrFlow.addView(UiKit.dangerButton(activity, theme, lbl) {
                    if (sid == null) return@dangerButton
                    UiDraw.themedAlertBuilder(activity, theme)
                        .setTitle("Confirm $lbl")
                        .setMessage("Send $lbl command to $peer? The host requires separate confirmation.")
                        .setNegativeButton("Cancel", null)
                        .setPositiveButton("Confirm") { _, _ ->
                            sendControlCmd(JSONObject().put("cmd", "PowerCommand").put("action", cmdName))
                        }.show()
                }.apply { isEnabled = sid != null })
            }
            addView(pwrFlow)
        })
    }

    @SuppressLint("ClickableViewAccessibility")
    private fun buildTouchpadCard(theme: MeldTheme, sid: String?): View {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        return UiKit.surfaceCard(activity, theme, radiusDp = 16) {
            val headRow = LinearLayout(activity).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
            }
            headRow.addView(TextView(activity).apply {
                text = "Wireless touchpad"
                textSize = 15f
                typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
                setTextColor(theme.textPrimary)
            }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
            headRow.addView(UiKit.compactChip(activity, theme, "Fullscreen") {
                openFullscreenTouchpad(theme)
            })
            addView(headRow)

            var lastX = 0f; var lastY = 0f; var downX = 0f; var downY = 0f; var lastSentMs = 0L
            var accDx = 0f; var accDy = 0f
            val pad = TextView(activity).apply {
                text = if (sid != null) "Drag to move cursor · Tap to click" else "Start a session above to enable cursor control"
                gravity = Gravity.CENTER
                textSize = 13f
                setTextColor(if (sid != null) theme.textSecondary else theme.textMuted)
                background = UiDraw.card(
                    activity,
                    theme.elevated,
                    if (sid != null) theme.primarySoftBorder else theme.border,
                    14
                )
                setOnTouchListener { _, ev ->
                    if (engine.outgoingRemoteSessionId == null) return@setOnTouchListener false
                    when (ev.actionMasked) {
                        MotionEvent.ACTION_DOWN -> {
                            parent?.requestDisallowInterceptTouchEvent(true)
                            downX = ev.x; downY = ev.y; lastX = ev.x; lastY = ev.y; accDx = 0f; accDy = 0f
                            true
                        }
                        MotionEvent.ACTION_MOVE -> {
                            accDx += (ev.x - lastX) * 1.4f; accDy += (ev.y - lastY) * 1.4f
                            lastX = ev.x; lastY = ev.y
                            val now = SystemClock.elapsedRealtime()
                            if (now - lastSentMs >= 50L && (abs(accDx) >= 2f || abs(accDy) >= 2f)) {
                                val dx = accDx.toInt().coerceIn(-600, 600)
                                val dy = accDy.toInt().coerceIn(-600, 600)
                                accDx = 0f; accDy = 0f; lastSentMs = now
                                sendControlCmd(JSONObject().put("cmd", "PointerMove").put("dx", dx).put("dy", dy))
                            }
                            true
                        }
                        MotionEvent.ACTION_UP -> {
                            parent?.requestDisallowInterceptTouchEvent(false)
                            if (hypot((ev.x - downX).toDouble(), (ev.y - downY).toDouble()) < 14.0) {
                                sendControlCmd(JSONObject().put("cmd", "PointerTap").put("button", 0))
                            }
                            true
                        }
                        MotionEvent.ACTION_CANCEL -> {
                            parent?.requestDisallowInterceptTouchEvent(false)
                            false
                        }
                        else -> false
                    }
                }
            }
            addView(pad, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, d(176)
            ).apply { topMargin = d(10); bottomMargin = d(10) })

            val clickRow = LinearLayout(activity).apply { orientation = LinearLayout.HORIZONTAL }
            for ((idx, pair) in listOf(
                "L Click" to JSONObject().put("cmd", "PointerTap").put("button", 0),
                "R Click" to JSONObject().put("cmd", "PointerTap").put("button", 1),
                "Scroll ↑" to JSONObject().put("cmd", "Scroll").put("dx", 0).put("dy", 140),
                "Scroll ↓" to JSONObject().put("cmd", "Scroll").put("dx", 0).put("dy", -140)
            ).withIndex()) {
                val (lbl, c) = pair
                clickRow.addView(UiKit.secondaryButton(activity, theme, lbl, enabled = sid != null) {
                    sendControlCmd(c)
                }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
                    if (idx < 3) rightMargin = d(6)
                })
            }
            addView(clickRow)
        }
    }

    @SuppressLint("ClickableViewAccessibility")
    private fun openFullscreenTouchpad(theme: MeldTheme) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        val box = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(d(16), d(12), d(16), d(12))
        }
        var lastX = 0f; var lastY = 0f; var downX = 0f; var downY = 0f; var lastSentMs = 0L
        var accDx = 0f; var accDy = 0f
        val pad = TextView(activity).apply {
            text = "Touchpad · Drag to move · Tap to click"
            gravity = Gravity.CENTER
            textSize = 14f
            setTextColor(theme.textSecondary)
            background = UiDraw.card(activity, theme.elevated, theme.primarySoftBorder, 16)
            setOnTouchListener { _, ev ->
                if (engine.outgoingRemoteSessionId == null) return@setOnTouchListener false
                when (ev.actionMasked) {
                    MotionEvent.ACTION_DOWN -> {
                        downX = ev.x; downY = ev.y; lastX = ev.x; lastY = ev.y; accDx = 0f; accDy = 0f; true
                    }
                    MotionEvent.ACTION_MOVE -> {
                        accDx += (ev.x - lastX) * 1.5f; accDy += (ev.y - lastY) * 1.5f
                        lastX = ev.x; lastY = ev.y
                        val now = SystemClock.elapsedRealtime()
                        if (now - lastSentMs >= 45L && (abs(accDx) >= 2f || abs(accDy) >= 2f)) {
                            val dx = accDx.toInt().coerceIn(-600, 600)
                            val dy = accDy.toInt().coerceIn(-600, 600)
                            accDx = 0f; accDy = 0f; lastSentMs = now
                            sendControlCmd(JSONObject().put("cmd", "PointerMove").put("dx", dx).put("dy", dy))
                        }
                        true
                    }
                    MotionEvent.ACTION_UP -> {
                        if (hypot((ev.x - downX).toDouble(), (ev.y - downY).toDouble()) < 14.0) {
                            sendControlCmd(JSONObject().put("cmd", "PointerTap").put("button", 0))
                        }
                        true
                    }
                    else -> false
                }
            }
        }
        box.addView(pad, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, d(360)))
        val row = LinearLayout(activity).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(0, d(10), 0, 0)
        }
        row.addView(UiKit.secondaryButton(activity, theme, "Left click") {
            sendControlCmd(JSONObject().put("cmd", "PointerTap").put("button", 0))
        }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = d(8) })
        row.addView(UiKit.secondaryButton(activity, theme, "Right click") {
            sendControlCmd(JSONObject().put("cmd", "PointerTap").put("button", 1))
        }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        box.addView(row)
        UiDraw.themedAlertBuilder(activity, theme)
            .setTitle("Touchpad · ${peerDisplayName()}")
            .setView(box)
            .setNegativeButton("Close", null)
            .show()
    }

    private fun sendControlCmd(cmdObj: JSONObject) {
        val sid = engine.outgoingRemoteSessionId ?: run {
            statusMessage = "Start a session first."
            onRequestReRender()
            return
        }
        engine.requestPc(JSONObject().put("kind", "ControlInput").put("session_id", sid).put("command", cmdObj)) { res ->
            val obj = res.getOrNull()
            if (engine.outgoingRemoteSessionId != sid) return@requestPc
            if (obj == null) {
                engine.setOutgoingRemoteSession(null)
            } else {
                val ok = obj.optBoolean("ok", false)
                val msg = obj.optString("message", "")
                if (msg.isNotBlank()) statusMessage = msg
                if (!ok && msg.contains("Session", ignoreCase = true)) {
                    engine.setOutgoingRemoteSession(null)
                }
            }
            onRequestReRender()
        }
    }
}
