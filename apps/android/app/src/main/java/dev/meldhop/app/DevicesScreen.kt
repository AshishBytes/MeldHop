package dev.meldhop.app

import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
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
    val onOpenRemote: () -> Unit,
    val onManualIpDraftChanged: (String) -> Unit,
    val onOpenWebDrop: () -> Unit = {},
    val onLocalSendScan: () -> Unit = {},
    val onLocalSendSendFiles: (List<LocalSendService.PeerDevice>) -> Unit = {},
    val onLocalSendSendApk: (LocalSendService.PeerDevice) -> Unit = {},
    val onLocalSendSendText: (LocalSendService.PeerDevice, String) -> Unit = { _, _ -> },
    val getLocalSendDevices: () -> List<LocalSendService.PeerDevice> = { emptyList() },
    val getLocalSendLogs: () -> List<String> = { emptyList() }
)

class DevicesScreen(
    private val activity: Activity,
    private val engine: RelayEngine,
    private val cb: DevicesCallbacks
) {
    var connectionDetailsExpanded = false
    var clipboardHistoryExpanded = false
    var localSendLogExpanded = false

    fun render(container: LinearLayout, theme: ColorScheme, manualIpDraft: String) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        container.removeAllViews()

        val peerName = cb.peerDisplayName()
        val isReachable = engine.deviceStateLabel().startsWith("Reachable")
        val netInfo = NetworkStatus.inspect(activity)

        // 1. Device overview FIRST
        if (engine.peerJson != null) {
            container.addView(UiKit.surfaceCard(activity, theme) {
                val topRow = LinearLayout(activity).apply {
                    orientation = LinearLayout.HORIZONTAL
                    gravity = Gravity.CENTER_VERTICAL
                }
                topRow.addView(TextView(activity).apply {
                    text = peerName
                    role(Type.HeadlineMd)
                    setTextColor(theme.onSurface)
                }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = d(Dimen.sm) })
                topRow.addView(UiKit.badge(
                    activity,
                    when {
                        isReachable -> "Reachable"
                        engine.listening -> "Listening"
                        else -> "Offline"
                    },
                    when {
                        isReachable -> theme.successContainer
                        else -> theme.onWarning
                    },
                    when {
                        isReachable -> theme.success
                        else -> theme.warning
                    },
                    theme.outlineVariant
                ))
                addView(topRow)
                addView(TextView(activity).apply {
                    text = if (isReachable) {
                        val transport = engine.deviceStateLabel().substringAfter("Reachable · ")
                        transport + engine.reachableRttMs?.let { " · $it ms" }.orEmpty()
                    } else "History is available offline"
                    role(Type.BodySm)
                    setTextColor(theme.onSurfaceVariant)
                })
                val identity = listOfNotNull(engine.reachableIp, engine.peerFingerprint.takeIf { it.isNotBlank() })
                if (identity.isNotEmpty()) {
                    addView(TextView(activity).apply {
                        text = identity.joinToString(" · ")
                        role(Type.MonoSm)
                        setTextColor(theme.onSurfaceVariant)
                        setPadding(0, d(Dimen.xs), 0, d(Dimen.md))
                    })
                }

                val btnRow = LinearLayout(activity).apply { orientation = LinearLayout.HORIZONTAL }
                btnRow.addView(UiKit.primaryButton(
                    activity, theme,
                    if (isReachable) "Check connection" else "Reconnect"
                ) {
                    engine.ensureListenerStarted()
                    engine.probePeer()
                }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = d(Dimen.sm) })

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
                    ).apply { topMargin = d(Dimen.sm) })
                }
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(Dimen.md) })
        } else {
            container.addView(UiKit.surfaceCard(
                activity, theme,
                bg = theme.surfaceContainerLow,
                stroke = theme.outlineVariant,
                radiusDp = Dimen.card
            ) {
                addView(TextView(activity).apply {
                    text = "Pair a computer"
                    role(Type.TitleMd)
                    setTextColor(theme.onSurface)
                })
                addView(TextView(activity).apply {
                    text = "In MeldHop on Windows, open Devices, choose Add device and select Show pairing QR."
                    role(Type.BodyMd)
                    setTextColor(theme.onSurfaceVariant)
                    setPadding(0, d(Dimen.xs), 0, d(Dimen.md))
                })
                addView(UiKit.primaryButton(activity, theme, "Scan pairing QR") {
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
                    ).apply { topMargin = d(Dimen.sm) })
                }
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(Dimen.md) })
        }

        container.addView(
            if (engine.peerJson != null) UiKit.tonalButton(activity, theme, "Remote control") { cb.onOpenRemote() }
            else UiKit.secondaryButton(activity, theme, "Remote control") { cb.onOpenRemote() },
            LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT)
                .apply { bottomMargin = d(Dimen.md) }
        )

        renderLocalSendCard(container, theme)

        // 2. Permissions card (only when paired, organized with M3 Switch rows)
        if (engine.peerJson != null) {
            container.addView(UiKit.surfaceCard(activity, theme) {
                addView(UiKit.sectionHeader(
                    activity, theme,
                    "Permissions for $peerName"
                ))
                val browseEnabled = engine.isPermEnabled("perm_browse", true)
                addView(UiKit.switchRow(
                    activity, theme,
                    "Folder browsing",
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
                    "Folder writes",
                    "Create, rename, move, upload or delete inside writable shared folders.",
                    writeEnabled,
                    enabled = browseEnabled
                ) { next ->
                    engine.setPermEnabled("perm_browse_write", next)
                    cb.requestReRender()
                })

                addView(UiKit.switchRow(
                    activity, theme,
                    "Media & ring controls",
                    null,
                    engine.isPermEnabled("perm_media_controls", true)
                ) { next ->
                    engine.setPermEnabled("perm_media_controls", next)
                    cb.requestReRender()
                })

                addView(UiKit.switchRow(
                    activity, theme,
                    "Interactive remote control",
                    "Foreground window preview, scroll and navigation while approved.",
                    engine.isPermEnabled("perm_remote_control", false)
                ) { next ->
                    engine.setPermEnabled("perm_remote_control", next)
                    cb.requestReRender()
                })
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(Dimen.md) })

            // 3. Phone integration & Notifications
            container.addView(UiKit.surfaceCard(activity, theme) {
                addView(UiKit.sectionHeader(
                    activity, theme,
                    "Phone integration"
                ))
                addView(UiKit.switchRow(
                    activity, theme,
                    "Battery & storage status",
                    null,
                    engine.store.getPref("phone_status") == "true"
                ) { next ->
                    engine.store.setPref("phone_status", next.toString())
                    cb.requestReRender()
                })

                if (BuildConfig.FULL_PHONE_INTEGRATION) {
                    addView(UiKit.switchRow(
                        activity, theme,
                        "Masked notifications & DND",
                        null,
                        engine.isPermEnabled("perm_notifications", false)
                    ) { next ->
                        engine.setPermEnabled("perm_notifications", next)
                        cb.requestReRender()
                    })

                    addView(UiKit.switchRow(
                        activity, theme,
                        "Contacts",
                        null,
                        engine.isPermEnabled("perm_contacts", false)
                    ) { next ->
                        engine.setPermEnabled("perm_contacts", next)
                        if (next) {
                            PhoneIntegration.requestContactsPermission(activity, 202)
                        }
                        cb.requestReRender()
                    })

                    addView(UiKit.switchRow(
                        activity, theme,
                        "Calls & history",
                        null,
                        engine.isPermEnabled("perm_calls", false)
                    ) { next ->
                        engine.setPermEnabled("perm_calls", next)
                        if (next) {
                            PhoneIntegration.requestCallsPermission(activity, 202)
                        }
                        cb.requestReRender()
                    })

                    addView(UiKit.secondaryButton(activity, theme, "Notification filters & OS permission…") {
                        showNotifFiltersDialog(theme)
                    }, LinearLayout.LayoutParams(
                        LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                    ).apply { topMargin = d(Dimen.sm) })
                } else {
                    addView(TextView(activity).apply {
                        text = "Notifications, contacts, call logs, and DND are omitted in this Core build to avoid Play Protect sideload blocks."
                        role(Type.BodySm)
                        setTextColor(theme.onSurfaceVariant)
                        setPadding(0, d(Dimen.xs), 0, 0)
                    })
                }
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(Dimen.md) })
        }

        // 4. Connection details & manual fallback
        container.addView(UiKit.surfaceCard(activity, theme) {
            val row = LinearLayout(activity).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
            }
            val col = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
            col.addView(TextView(activity).apply {
                text = "Connection & endpoints"
                role(Type.TitleMd)
                setTextColor(theme.onSurface)
            })
            val ipSummary = engine.reachableIp?.let { "$it:46272" }
            col.addView(TextView(activity).apply {
                text = ipSummary ?: "Automatic discovery"
                role(if (ipSummary == null) Type.BodySm else Type.MonoSm)
                setTextColor(theme.onSurfaceVariant)
            })
            row.addView(col, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = d(Dimen.sm) })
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
                    background = UiDraw.card(activity, theme.surface, theme.outlineVariant, Dimen.bubble)
                    setPadding(d(Dimen.md), d(Dimen.md), d(Dimen.md), d(Dimen.md))
                }
                if (engine.peerJson != null) {
                    val transportStr = if (engine.reachableIp != null) {
                        NetworkStatus.classifyPeerTransport(activity, engine.reachableIp)
                    } else "Discovering"
                    val rtt = engine.reachableRttMs?.let { " · $it ms" }.orEmpty()
                    detailsBox.addView(TextView(activity).apply {
                        text = "QUIC / mTLS 1.3 · $transportStr$rtt"
                        role(Type.BodySm)
                        setTextColor(theme.onSurface)
                    })
                    if (engine.probeError.isNotBlank()) {
                        detailsBox.addView(TextView(activity).apply {
                            text = engine.probeError
                            role(Type.BodySm)
                            setTextColor(theme.error)
                        })
                    }
                    if (engine.peerFingerprint.isNotBlank()) {
                        detailsBox.addView(UiKit.sectionHeader(activity, theme, "SHA-256"))
                        detailsBox.addView(TextView(activity).apply {
                            text = engine.peerFingerprint
                            role(Type.MonoSm)
                            setTextColor(theme.onSurfaceVariant)
                        })
                    }
                }
                detailsBox.addView(UiKit.sectionHeader(activity, theme, "This phone’s IPv4 addresses"))
                detailsBox.addView(TextView(activity).apply {
                    val addresses = netInfo.ipv4Addresses.map { it.substringBefore(" ") }
                    text = addresses.ifEmpty { listOf("None detected") }.joinToString(", ")
                    role(if (addresses.isEmpty()) Type.BodySm else Type.MonoSm)
                    setTextColor(theme.onSurfaceVariant)
                    setPadding(0, 0, 0, d(Dimen.sm))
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
                    ).apply { topMargin = d(Dimen.sm) })
                }
                detailsBox.addView(TextView(activity).apply {
                    text = "Bluetooth, Wi-Fi Direct, USB and encrypted relay are planned."
                    role(Type.BodySm)
                    setTextColor(theme.onSurfaceVariant)
                    setPadding(0, d(Dimen.md), 0, 0)
                })
                addView(detailsBox, LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { topMargin = d(Dimen.md) })
            }
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(Dimen.md) })

        // 5. Clipboard Sync & History
        container.addView(UiKit.surfaceCard(activity, theme) {
            addView(UiKit.sectionHeader(
                activity, theme,
                "Clipboard sync & history",
                "When enabled, share text and images while MeldHop is open. On Android 8+, returning also shares the latest copy from the last two minutes."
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
                setPadding(0, d(Dimen.sm), 0, 0)
            }
            row.addView(UiKit.tonalButton(activity, theme, "Share clipboard") {
                cb.openClipboardReviewModal()
            }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = d(Dimen.sm) })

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
                    android.widget.Toast.makeText(activity, "Clipboard cleared. Shared messages remain in Workspace.", android.widget.Toast.LENGTH_LONG).show()
                    cb.requestReRender()
                }, LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { topMargin = d(Dimen.sm) })
                for (e in entries.take(15)) {
                    val card = LinearLayout(activity).apply {
                        orientation = LinearLayout.VERTICAL
                        background = UiDraw.card(activity, theme.surface, theme.outlineVariant, Dimen.bubble)
                        setPadding(d(Dimen.md), d(Dimen.sm), d(Dimen.md), d(Dimen.sm))
                    }
                    card.addView(TextView(activity).apply {
                        text = e.text
                        role(Type.BodyMd)
                        setTextColor(theme.onSurface)
                        maxLines = 3
                        ellipsize = TextUtils.TruncateAt.END
                    })
                    val dirText = if (e.direction == "sent") "To $peerName" else "From $peerName"
                    card.addView(TextView(activity).apply {
                        text = "$dirText · ${e.createdAt}"
                        role(Type.BodySm)
                        setTextColor(theme.onSurfaceVariant)
                        setPadding(0, d(Dimen.xs), 0, d(Dimen.sm))
                    })
                    val btns = UiFlowLayout(activity, d(Dimen.sm), d(Dimen.sm))
                    if (e.filePath != null) {
                        btns.addView(UiKit.compactChip(activity, theme, "Open") { cb.openLocalFile(e.filePath, e.text) })
                        btns.addView(UiKit.compactChip(activity, theme, "Copy") {
                            try {
                                val cm = activity.getSystemService(ClipboardManager::class.java)
                                val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", File(e.filePath))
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
                    ).apply { topMargin = d(Dimen.sm) })
                }
            }
        })
    }

    private fun showNotifFiltersDialog(theme: ColorScheme) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        val box = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(d(Dimen.lg), d(Dimen.sm), d(Dimen.lg), d(Dimen.sm))
        }
        var pkgs = engine.getBlockedNotifPackages()
        box.addView(TextView(activity).apply {
            text = "Blocked notification packages (comma-separated). OTPs and sensitive passcodes are always filtered."
            role(Type.BodySm)
            setTextColor(theme.onSurfaceVariant)
            setPadding(0, 0, 0, d(Dimen.sm))
        })
        box.addView(UiKit.inputField(activity, theme, "e.g. com.example.auth", pkgs, bg = theme.surface) {
            pkgs = it
        })
        box.addView(UiKit.secondaryButton(activity, theme, "Open OS Notification Listener Settings") {
            PhoneIntegration.openNotificationListenerSettings(activity)
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { topMargin = d(Dimen.md) })

        UiDraw.themedAlertBuilder(activity, theme)
            .setTitle("Notification privacy")
            .setView(box)
            .setNegativeButton("Cancel", null)
            .setPositiveButton("Save filters") { _, _ -> engine.setBlockedNotifPackages(pkgs) }
            .show()
    }

    private fun renderLocalSendCard(container: LinearLayout, theme: ColorScheme) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        val peers = cb.getLocalSendDevices()
        val enabled = LocalSendPrefs.discoveryEnabled(activity)
        val alias = LocalSendPrefs.alias(activity)

        container.addView(UiKit.surfaceCard(activity, theme) {
            addView(UiKit.sectionHeader(
                activity, theme,
                "Share with nearby devices",
                "LocalSend or browser · ${alias}${if (enabled) "" else " · Discovery paused"}"
            ))
            val actionRow = UiFlowLayout(activity, d(Dimen.sm), d(Dimen.xs))
            actionRow.addView(UiKit.tonalButton(activity, theme, "Find nearby") { cb.onLocalSendScan() })
            if (peers.size > 1) {
                actionRow.addView(UiKit.tonalButton(activity, theme, "Multiple devices…") {
                    val chosen = BooleanArray(peers.size)
                    val labels = peers.map { it.alias + " · " + it.ip + " · " + it.protocol.uppercase() }.toTypedArray()
                    fun selection() = peers.filterIndexed { index, _ -> chosen[index] }
                    UiDraw.themedAlertBuilder(activity, theme)
                        .setTitle("Choose recipients")
                        .setMultiChoiceItems(labels, chosen) { _, index, checked -> chosen[index] = checked }
                        .setNegativeButton("Cancel", null)
                        .setPositiveButton("Files") { _, _ ->
                            selection().takeIf { it.isNotEmpty() }?.let { cb.onLocalSendSendFiles(it) }
                        }
                        .setNeutralButton("Note or link") { _, _ ->
                            selection().takeIf { it.isNotEmpty() }?.let { showLocalSendNoteDialog(theme, it) }
                        }
                        .show()
                })
            }
            actionRow.addView(UiKit.secondaryButton(activity, theme, "Browser link (no app)") { cb.onOpenWebDrop() })
            addView(actionRow, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(Dimen.sm) })

            if (peers.isEmpty()) {
                addView(TextView(activity).apply {
                    text = "Open LocalSend on another device on the same Wi-Fi and tap Find nearby, or tap Browser link (no app)."
                    role(Type.BodySm)
                    setTextColor(theme.onSurfaceVariant)
                })
            } else {
                for (dev in peers) {
                    val fav = LocalSendPrefs.isFavorite(activity, dev.fingerprint)
                    val card = LinearLayout(activity).apply {
                        orientation = LinearLayout.VERTICAL
                        background = UiDraw.card(activity, theme.surface, theme.outlineVariant, Dimen.bubble)
                        setPadding(d(Dimen.md), d(Dimen.sm), d(Dimen.md), d(Dimen.sm))
                    }
                    card.addView(TextView(activity).apply {
                        text = if (fav) "${dev.alias}  ★" else dev.alias
                        role(Type.TitleSm)
                        setTextColor(theme.onSurface)
                    })
                    card.addView(TextView(activity).apply {
                        text = "${dev.model} · ${dev.ip}:${dev.port} · ${dev.protocol.uppercase()}"
                        role(Type.MonoSm)
                        setTextColor(theme.onSurfaceVariant)
                        setPadding(0, d(Dimen.xs), 0, d(Dimen.xs))
                    })
                    val btns = UiFlowLayout(activity, d(Dimen.sm), d(Dimen.xs))
                    btns.addView(UiKit.compactChip(activity, theme, "Send files…") { cb.onLocalSendSendFiles(listOf(dev)) })
                    btns.addView(UiKit.compactChip(activity, theme, "Send APK…") { cb.onLocalSendSendApk(dev) })
                    btns.addView(UiKit.compactChip(activity, theme, "Send note or link…") { showLocalSendNoteDialog(theme, listOf(dev)) })
                    btns.addView(UiKit.compactChip(activity, theme, if (fav) "Unstar" else "Star") {
                        LocalSendPrefs.toggleFavorite(activity, dev.fingerprint)
                        cb.requestReRender()
                    })
                    card.addView(btns)
                    addView(card, LinearLayout.LayoutParams(
                        LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                    ).apply { bottomMargin = d(Dimen.xs) })
                }
            }

            addView(UiKit.secondaryButton(
                activity, theme,
                if (localSendLogExpanded) "Hide discovery log" else "Troubleshoot & discovery log"
            ) {
                localSendLogExpanded = !localSendLogExpanded
                cb.requestReRender()
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { topMargin = d(Dimen.sm) })

            if (localSendLogExpanded) {
                val logs = cb.getLocalSendLogs()
                addView(TextView(activity).apply {
                    text = if (logs.isEmpty()) "No discovery events yet. Ensure both devices share the same Wi-Fi without AP isolation."
                    else logs.takeLast(20).asReversed().joinToString("\n")
                    role(Type.MonoSm)
                    setTextColor(theme.onSurfaceVariant)
                    setPadding(d(Dimen.xs), d(Dimen.xs), d(Dimen.xs), 0)
                })
            }
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(Dimen.md) })
    }

    private fun showLocalSendNoteDialog(theme: ColorScheme, targets: List<LocalSendService.PeerDevice>) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        var text = ""
        val input = UiKit.inputField(activity, theme, "Text message or link…", "") { text = it }
        val box = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(d(Dimen.lg), d(Dimen.sm), d(Dimen.lg), d(Dimen.sm))
            addView(input)
        }
        UiDraw.themedAlertBuilder(activity, theme)
            .setTitle("Send to " + targets.joinToString { it.alias })
            .setView(box)
            .setNegativeButton("Cancel", null)
            .setPositiveButton("Send") { _, _ ->
                val clean = text.trim()
                if (clean.isNotEmpty()) targets.forEach { cb.onLocalSendSendText(it, clean) }
            }
            .show()
    }
}
