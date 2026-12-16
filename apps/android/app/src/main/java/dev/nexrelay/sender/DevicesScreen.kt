package dev.nexrelay.sender

import android.Manifest
import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.graphics.Color
import android.graphics.Typeface
import android.text.TextUtils
import android.view.Gravity
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import androidx.core.content.FileProvider
import java.io.File

data class DevicesCallbacks(
    val peerDisplayName: () -> String,
    val launchQrScanner: () -> Unit,
    val openClipboardReviewModal: () -> Unit,
    val openLocalFile: (String, String) -> Unit,
    val copyText: (String) -> Unit,
    val requestReRender: () -> Unit,
    val recreateActivity: () -> Unit,
    val onManualIpDraftChanged: (String) -> Unit
)

class DevicesScreen(
    private val activity: Activity,
    private val engine: RelayEngine,
    private val cb: DevicesCallbacks
) {
    var connectionDetailsExpanded = false
    var clipboardHistoryExpanded = false

    fun render(container: LinearLayout, theme: MeldTheme, manualIpDraft: String) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        container.removeAllViews()

        val peerName = cb.peerDisplayName()
        val isReachable = engine.deviceStateLabel().startsWith("Reachable")
        val netInfo = NetworkStatus.inspect(activity)

        // 1. Device overview FIRST
        if (engine.peerJson != null) {
            container.addView(UiKit.surfaceCard(
                activity, theme,
                bg = if (isReachable) theme.primarySoftBg else theme.surface,
                stroke = if (isReachable) theme.primarySoftBorder else theme.border,
                radiusDp = 16
            ) {
                val topRow = LinearLayout(activity).apply {
                    orientation = LinearLayout.HORIZONTAL
                    gravity = Gravity.CENTER_VERTICAL
                }
                topRow.addView(TextView(activity).apply {
                    text = peerName
                    textSize = 18f
                    typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
                    setTextColor(theme.textPrimary)
                }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = d(8) })
                topRow.addView(UiKit.badge(
                    activity,
                    when {
                        isReachable -> "Reachable"
                        engine.listening -> "Listening"
                        else -> "Offline"
                    },
                    when {
                        isReachable -> theme.successBg
                        else -> theme.warningBg
                    },
                    when {
                        isReachable -> theme.success
                        else -> theme.warning
                    },
                    when {
                        isReachable -> theme.successBorder
                        else -> theme.warningBorder
                    }
                ))
                addView(topRow)
                addView(TextView(activity).apply {
                    text = if (isReachable) {
                        "Paired device · Auto-reconnects over Wi-Fi or local hotspot"
                    } else {
                        "Paired device · History readable offline · Tap Reconnect when on same network"
                    }
                    textSize = 12.5f
                    setTextColor(theme.textSecondary)
                    setPadding(0, d(4), 0, d(12))
                })

                val btnRow = LinearLayout(activity).apply { orientation = LinearLayout.HORIZONTAL }
                btnRow.addView(UiKit.primaryButton(
                    activity, theme,
                    if (isReachable) "Check connection" else "Reconnect"
                ) {
                    engine.ensureListenerStarted()
                    engine.probePeer()
                }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = d(8) })

                btnRow.addView(UiKit.dangerButton(activity, theme, "Forget") {
                    UiDraw.themedAlertBuilder(activity, theme)
                        .setTitle("Forget $peerName?")
                        .setMessage("Removes trust credentials and revokes shared access for this device.")
                        .setNegativeButton("Cancel", null)
                        .setPositiveButton("Forget") { _, _ -> engine.forgetDevice() }
                        .show()
                })
                addView(btnRow)

                val chats = engine.chats()
                if (chats.size > 1) {
                    addView(UiKit.tonalButton(activity, theme, "Switch active PC (${chats.size} paired)") {
                        UiDraw.themedAlertBuilder(activity, theme)
                            .setTitle("Select paired PC")
                            .setItems(chats.map { (id, name) -> "$name · ${id.take(6)}" }.toTypedArray()) { _, idx ->
                                runCatching { engine.selectDevice(chats[idx].first) }
                                    .onSuccess { cb.recreateActivity() }
                                    .onFailure { Toast.makeText(activity, it.message, Toast.LENGTH_SHORT).show() }
                            }.show()
                    }, LinearLayout.LayoutParams(
                        LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                    ).apply { topMargin = d(8) })
                }
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(12) })
        } else {
            container.addView(UiKit.surfaceCard(
                activity, theme,
                bg = theme.primarySoftBg,
                stroke = theme.primarySoftBorder,
                radiusDp = 16
            ) {
                addView(TextView(activity).apply {
                    text = "Pair a computer"
                    textSize = 17f
                    typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
                    setTextColor(theme.textPrimary)
                })
                addView(TextView(activity).apply {
                    text = "On Windows MeldHop, open Devices -> + Add device -> Show pairing QR, then scan it here."
                    textSize = 13f
                    setTextColor(theme.textSecondary)
                    setPadding(0, d(4), 0, d(12))
                })
                addView(UiKit.primaryButton(activity, theme, "+ Scan pairing QR") {
                    cb.launchQrScanner()
                })
                val chats = engine.chats()
                if (chats.isNotEmpty()) {
                    addView(UiKit.secondaryButton(activity, theme, "Restore saved PC (${chats.size})") {
                        UiDraw.themedAlertBuilder(activity, theme)
                            .setTitle("Choose trusted PC")
                            .setItems(chats.map { (id, name) -> "$name · ${id.take(6)}" }.toTypedArray()) { _, idx ->
                                runCatching { engine.selectDevice(chats[idx].first) }
                                    .onSuccess { cb.recreateActivity() }
                                    .onFailure { Toast.makeText(activity, it.message, Toast.LENGTH_SHORT).show() }
                            }.show()
                    }, LinearLayout.LayoutParams(
                        LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                    ).apply { topMargin = d(8) })
                }
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(12) })
        }

        // 2. Permissions card (only when paired, organized with M3 Switch rows)
        if (engine.peerJson != null) {
            container.addView(UiKit.surfaceCard(activity, theme, radiusDp = 16) {
                addView(UiKit.sectionHeader(
                    activity, theme,
                    "Permissions for $peerName",
                    "Scoped to this device certificate and enforced immediately."
                ))
                val browseEnabled = engine.isPermEnabled("perm_browse", true)
                addView(UiKit.switchRow(
                    activity, theme,
                    "Allow folder browsing",
                    "Let $peerName view shared folders under Files.",
                    browseEnabled
                ) { next ->
                    engine.setPermEnabled("perm_browse", next)
                    if (!next) engine.setPermEnabled("perm_browse_write", false)
                    cb.requestReRender()
                })

                val writeEnabled = browseEnabled && engine.isPermEnabled("perm_browse_write", false)
                addView(UiKit.switchRow(
                    activity, theme,
                    "Allow folder writes",
                    "Create, rename, move, upload or delete inside writable shared folders.",
                    writeEnabled,
                    enabled = browseEnabled
                ) { next ->
                    engine.setPermEnabled("perm_browse_write", next)
                    cb.requestReRender()
                })

                addView(UiKit.switchRow(
                    activity, theme,
                    "Allow media & ring controls",
                    null,
                    engine.isPermEnabled("perm_media_controls", true)
                ) { next ->
                    engine.setPermEnabled("perm_media_controls", next)
                    cb.requestReRender()
                })

                addView(UiKit.switchRow(
                    activity, theme,
                    "Allow interactive remote control",
                    "Foreground window preview, scroll and navigation while approved.",
                    engine.isPermEnabled("perm_remote_control", false)
                ) { next ->
                    engine.setPermEnabled("perm_remote_control", next)
                    cb.requestReRender()
                })
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(12) })

            // 3. Phone integration & Notifications
            container.addView(UiKit.surfaceCard(activity, theme, radiusDp = 16) {
                addView(UiKit.sectionHeader(
                    activity, theme,
                    "Phone integration & notifications",
                    "OTPs and sensitive passcodes are masked and blocked from history and logs."
                ))
                addView(UiKit.switchRow(
                    activity, theme,
                    "Battery, network & storage telemetry",
                    null,
                    engine.store.getPref("phone_status") == "true"
                ) { next ->
                    engine.store.setPref("phone_status", next.toString())
                    cb.requestReRender()
                })

                addView(UiKit.switchRow(
                    activity, theme,
                    "Masked notifications & Do Not Disturb",
                    null,
                    engine.isPermEnabled("perm_notifications", false)
                ) { next ->
                    engine.setPermEnabled("perm_notifications", next)
                    cb.requestReRender()
                })

                addView(UiKit.switchRow(
                    activity, theme,
                    "Share contacts directory",
                    null,
                    engine.isPermEnabled("perm_contacts", false)
                ) { next ->
                    engine.setPermEnabled("perm_contacts", next)
                    if (next) {
                        activity.requestPermissions(arrayOf(Manifest.permission.READ_CONTACTS), 202)
                    }
                    cb.requestReRender()
                })

                addView(UiKit.switchRow(
                    activity, theme,
                    "Share call history & active call state",
                    null,
                    engine.isPermEnabled("perm_calls", false)
                ) { next ->
                    engine.setPermEnabled("perm_calls", next)
                    if (next) {
                        activity.requestPermissions(
                            arrayOf(Manifest.permission.READ_CALL_LOG, Manifest.permission.READ_PHONE_STATE), 202
                        )
                    }
                    cb.requestReRender()
                })

                addView(UiKit.secondaryButton(activity, theme, "Notification filters & OS permission…") {
                    showNotifFiltersDialog(theme)
                }, LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { topMargin = d(6) })
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(12) })
        }

        // 4. Connection details & manual fallback
        container.addView(UiKit.surfaceCard(activity, theme, radiusDp = 16) {
            val row = LinearLayout(activity).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
            }
            val col = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
            col.addView(TextView(activity).apply {
                text = "Connection & endpoints"
                textSize = 15f
                typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
                setTextColor(theme.textPrimary)
            })
            val ipSummary = engine.reachableIp?.let { "$it:46272" } ?: "Automatic discovery"
            col.addView(TextView(activity).apply {
                text = "QUIC + mTLS 1.3 · $ipSummary"
                textSize = 12f
                setTextColor(theme.textMuted)
            })
            row.addView(col, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = d(8) })
            row.addView(UiKit.secondaryButton(
                activity, theme,
                if (connectionDetailsExpanded) "Hide" else "Show"
            ) {
                connectionDetailsExpanded = !connectionDetailsExpanded
                cb.requestReRender()
            })
            addView(row)

            if (connectionDetailsExpanded) {
                val detailsBox = LinearLayout(activity).apply {
                    orientation = LinearLayout.VERTICAL
                    background = UiDraw.card(activity, theme.bg, theme.border, 12)
                    setPadding(d(12), d(10), d(12), d(10))
                }
                if (engine.peerJson != null) {
                    val transportStr = if (engine.reachableIp != null) {
                        NetworkStatus.classifyPeerTransport(activity, engine.reachableIp)
                    } else "Discovering"
                    val ipStr = engine.reachableIp?.let { "$it:46272" } ?: "Not verified yet"
                    val rttStr = engine.reachableRttMs?.let { "$it ms" } ?: "—"
                    val errStr = if (engine.probeError.isNotBlank()) "\nLast check: ${engine.probeError}" else ""
                    detailsBox.addView(TextView(activity).apply {
                        text = "Endpoint · $ipStr\nTransport · $transportStr\nLatency · $rttStr\nFingerprint · ${engine.peerFingerprint}$errStr"
                        textSize = 12f
                        setTextColor(theme.textSecondary)
                        setPadding(0, 0, 0, d(8))
                    })
                }
                detailsBox.addView(TextView(activity).apply {
                    text = "This phone IPv4s: ${netInfo.ipv4Addresses.ifEmpty { listOf("None detected") }.joinToString(", ")}"
                    textSize = 12f
                    setTextColor(theme.textMuted)
                    setPadding(0, 0, 0, d(8))
                })
                if (engine.peerJson != null) {
                    var ipDraft = manualIpDraft
                    detailsBox.addView(UiKit.inputField(
                        activity, theme, "Manual IPv4 fallback (optional)", manualIpDraft, bg = theme.surface
                    ) {
                        ipDraft = it
                        cb.onManualIpDraftChanged(it)
                    })
                    detailsBox.addView(UiKit.tonalButton(activity, theme, "Save IP & probe") {
                        engine.setManualPeerIp(ipDraft)
                        engine.probePeer()
                    }, LinearLayout.LayoutParams(
                        LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                    ).apply { topMargin = d(8) })
                }
                detailsBox.addView(TextView(activity).apply {
                    text = "Planned extension transports (inactive): Bluetooth, Wi-Fi Direct, tethered ADB, opt-in encrypted relay."
                    textSize = 11.5f
                    setTextColor(theme.textMuted)
                    setPadding(0, d(10), 0, 0)
                })
                addView(detailsBox, LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { topMargin = d(10) })
            }
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(12) })

        // 5. Clipboard Sync & History
        container.addView(UiKit.surfaceCard(activity, theme, radiusDp = 16) {
            addView(UiKit.sectionHeader(
                activity, theme,
                "Clipboard sync & history",
                "Auto-sync is off by default; Android 10+ monitors foreground clipboard when focused."
            ))
            addView(UiKit.switchRow(
                activity, theme,
                "Automatically sync non-sensitive clipboard",
                null,
                engine.isSharedClipboardEnabled()
            ) { next ->
                engine.setSharedClipboardEnabled(next)
                cb.requestReRender()
            })
            val row = LinearLayout(activity).apply {
                orientation = LinearLayout.HORIZONTAL
                setPadding(0, d(6), 0, 0)
            }
            row.addView(UiKit.tonalButton(activity, theme, "Share clipboard") {
                cb.openClipboardReviewModal()
            }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = d(8) })

            val entries = engine.store.listClipboard()
            row.addView(UiKit.secondaryButton(
                activity, theme,
                if (clipboardHistoryExpanded) "Hide history" else "History (${entries.size})"
            ) {
                clipboardHistoryExpanded = !clipboardHistoryExpanded
                cb.requestReRender()
            }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
            addView(row)

            if (clipboardHistoryExpanded) {
                addView(UiKit.secondaryButton(activity, theme, "Clear 7-day history") {
                    engine.store.clearClipboard()
                    cb.requestReRender()
                }, LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { topMargin = d(8) })
                for (e in entries.take(15)) {
                    val card = LinearLayout(activity).apply {
                        orientation = LinearLayout.VERTICAL
                        background = UiDraw.card(activity, theme.bg, theme.border, 10)
                        setPadding(d(10), d(8), d(10), d(8))
                    }
                    card.addView(TextView(activity).apply {
                        text = e.text
                        textSize = 13f
                        setTextColor(theme.textPrimary)
                        maxLines = 3
                        ellipsize = TextUtils.TruncateAt.END
                    })
                    val dirText = if (e.direction == "sent") "To $peerName" else "From $peerName"
                    card.addView(TextView(activity).apply {
                        text = "$dirText · ${e.createdAt}"
                        textSize = 11f
                        setTextColor(theme.textMuted)
                        setPadding(0, d(2), 0, d(6))
                    })
                    val btns = UiFlowLayout(activity, d(6), d(6))
                    if (e.filePath != null) {
                        btns.addView(UiKit.compactChip(activity, theme, "Open") { cb.openLocalFile(e.filePath, e.text) })
                        btns.addView(UiKit.compactChip(activity, theme, "Copy") {
                            try {
                                val cm = activity.getSystemService(ClipboardManager::class.java)
                                val uri = FileProvider.getUriForFile(activity, "dev.nexrelay.sender.fileprovider", File(e.filePath))
                                cm?.setPrimaryClip(ClipData.newUri(activity.contentResolver, "MeldHop", uri))
                                Toast.makeText(activity, "Copied image to clipboard", Toast.LENGTH_SHORT).show()
                            } catch (ex: Exception) {
                                Toast.makeText(activity, ex.message, Toast.LENGTH_SHORT).show()
                            }
                        })
                        btns.addView(UiKit.compactChip(activity, theme, "Send again") {
                            engine.sendClipboardImageFile(File(e.filePath))
                        })
                    } else {
                        btns.addView(UiKit.compactChip(activity, theme, "Copy") { cb.copyText(e.text) })
                        btns.addView(UiKit.compactChip(activity, theme, "Send again") {
                            engine.sendTextItem("Clipboard", e.text)
                        })
                    }
                    val pinned = engine.store.clipPinned(e.id)
                    btns.addView(UiKit.compactChip(activity, theme, if (pinned) "Unpin" else "Pin") {
                        engine.store.setPref("clip_pin_${e.id}", (!pinned).toString())
                        cb.requestReRender()
                    })
                    card.addView(btns)
                    addView(card, LinearLayout.LayoutParams(
                        LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                    ).apply { topMargin = d(8) })
                }
            }
        })
    }

    private fun showNotifFiltersDialog(theme: MeldTheme) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        val box = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(d(14), d(8), d(14), d(8))
        }
        var pkgs = engine.getBlockedNotifPackages()
        box.addView(TextView(activity).apply {
            text = "Blocked notification packages (comma-separated). OTPs and sensitive passcodes are always filtered."
            textSize = 12f
            setTextColor(theme.textMuted)
            setPadding(0, 0, 0, d(8))
        })
        box.addView(UiKit.inputField(activity, theme, "e.g. com.example.auth", pkgs, bg = theme.surface) {
            pkgs = it
        })
        box.addView(UiKit.secondaryButton(activity, theme, "Open OS Notification Listener Settings") {
            runCatching { activity.startActivity(Intent("android.settings.ACTION_NOTIFICATION_LISTENER_SETTINGS")) }
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { topMargin = d(10) })

        UiDraw.themedAlertBuilder(activity, theme)
            .setTitle("Notification privacy")
            .setView(box)
            .setNegativeButton("Cancel", null)
            .setPositiveButton("Save filters") { _, _ -> engine.setBlockedNotifPackages(pkgs) }
            .show()
    }
}
