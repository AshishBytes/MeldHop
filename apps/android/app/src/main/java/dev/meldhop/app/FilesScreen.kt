package dev.meldhop.app

import android.app.Activity
import android.content.ClipboardManager
import android.net.Uri
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import java.io.File

enum class FilesSubTab(val label: String) {
    THIS_DEVICE("This device"),
    PAIRED_DEVICE("Paired PC"),
    FOLDER_SYNC("Folder sync"),
    DOWNLOADS("Downloads")
}

data class FilesCallbacks(
    val peerDisplayName: () -> String,
    val launchTreePicker: (Uri?, Boolean) -> Unit,
    val openLocalFile: (String, String) -> Unit,
    val exportToDownloads: (String, String) -> Unit,
    val openValidatedLink: (String) -> Unit,
    val copyText: (String) -> Unit,
    val requestReRender: () -> Unit,
    val onSubTabChanged: (FilesSubTab) -> Unit,
    val onDlDraftChanged: (String, String) -> Unit,
    val onPickLanShareFiles: () -> Unit = {},
    val onOpenWebDrop: () -> Unit = {},
    val onPickApk: () -> Unit = {},
    val isLanShareActive: () -> Boolean = { false },
    val onShowActiveLanShare: () -> Unit = {}
)

class FilesScreen(
    private val activity: Activity,
    private val engine: RelayEngine,
    private val sessionRevokedRoots: MutableList<SafVault.GrantedRoot>,
    private val cb: FilesCallbacks
) {
    fun render(
        container: LinearLayout,
        theme: ColorScheme,
        subTab: FilesSubTab,
        dlUrlDraft: String,
        dlNameDraft: String
    ) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        container.removeAllViews()

        container.addView(UiKit.segments(activity, theme,
            FilesSubTab.entries.map { it.label }, subTab.ordinal
        ) { cb.onSubTabChanged(FilesSubTab.entries[it]) }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(Dimen.md) })

        when (subTab) {
            FilesSubTab.THIS_DEVICE -> renderThisDevice(container, theme)
            FilesSubTab.PAIRED_DEVICE -> renderPairedDevice(container, theme)
            FilesSubTab.FOLDER_SYNC -> renderFolderSync(container, theme)
            FilesSubTab.DOWNLOADS -> renderDownloads(container, theme, dlUrlDraft, dlNameDraft)
        }
    }

    private fun renderPairedDevice(container: LinearLayout, theme: ColorScheme) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        val online = engine.deviceStateLabel().startsWith("Reachable")
        val browseOk = online && (engine.peerFeatures?.optBoolean("browse", false) ?: true)

        container.addView(UiKit.surfaceCard(activity, theme) {
            addView(UiKit.sectionHeader(
                activity, theme,
                "${cb.peerDisplayName()} shared folders",
                if (online) "Browse approved folders on your PC and copy or manage files."
                else "PC is currently offline. Connect on local Wi-Fi or hotspot to browse."
            ))
            addView(UiKit.primaryButton(activity, theme, "Browse PC folders", enabled = browseOk) {
                PcFolderBrowser(activity, engine, theme, cb).show()
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { topMargin = d(Dimen.sm) })
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(Dimen.md) })
    }

    private fun renderThisDevice(container: LinearLayout, theme: ColorScheme) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        container.addView(UiKit.surfaceCard(activity, theme) {
            addView(UiKit.sectionHeader(
                activity, theme,
                "Share via browser link",
                "No app needed on the other device. Works on the same Wi-Fi or hotspot."
            ))
            val row = UiFlowLayout(activity, d(Dimen.sm), d(Dimen.xs))
            row.addView(UiKit.primaryButton(activity, theme, "Send files") {
                cb.onPickLanShareFiles()
            })
            row.addView(UiKit.tonalButton(activity, theme, "Message or link") {
                cb.onOpenWebDrop()
            })
            row.addView(UiKit.secondaryButton(activity, theme, "Share APK") {
                cb.onPickApk()
            })
            if (cb.isLanShareActive()) {
                row.addView(UiKit.tonalButton(activity, theme, "Active link") {
                    cb.onShowActiveLanShare()
                })
            }
            addView(row, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { topMargin = d(Dimen.xs) })
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(Dimen.md) })

        container.addView(UiKit.sectionHeader(
            activity, theme, "Shared folders",
            "Optional — only needed if your paired PC should browse a phone folder."
        ))
        container.addView(UiKit.surfaceCard(activity, theme) {
            addView(UiKit.tonalButton(activity, theme, "Grant folder access") {
                cb.launchTreePicker(null, false)
            })
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(Dimen.md) })

        val activeRoots = engine.saf.listRoots()
        val activeIds = activeRoots.map { it.id }.toSet()
        sessionRevokedRoots.removeAll { it.id in activeIds }

        for (r in activeRoots) {
            container.addView(UiKit.surfaceCard(activity, theme) {
                val top = LinearLayout(activity).apply {
                    orientation = LinearLayout.HORIZONTAL
                    gravity = Gravity.CENTER_VERTICAL
                }
                top.addView(TextView(activity).apply {
                    text = r.name
                    role(Type.TitleMd)
                    setTextColor(theme.onSurface)
                }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = d(Dimen.sm) })
                top.addView(UiKit.badge(activity, "Shared", theme.surfaceContainerLow, theme.primary, theme.outlineVariant))
                addView(top)

                addView(UiKit.switchRow(
                    activity, theme,
                    "Allow PC write access",
                    if (r.writable) "PC can upload, rename, create or delete in this folder." else "Read-only folder share.",
                    r.writable
                ) { next ->
                    runCatching { engine.saf.setWritable(r.id, next) }
                        .onFailure {
                            Toast.makeText(activity, it.message, Toast.LENGTH_LONG).show()
                            cb.launchTreePicker(r.uri, true)
                        }
                    cb.requestReRender()
                })

                addView(UiKit.dangerButton(activity, theme, "Revoke access") {
                    engine.saf.revokeTree(r.id)
                    if (sessionRevokedRoots.none { it.id == r.id }) sessionRevokedRoots.add(r)
                    cb.requestReRender()
                }, LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { topMargin = d(Dimen.xs) })
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(Dimen.md) })
        }

        for (r in sessionRevokedRoots) {
            container.addView(UiKit.surfaceCard(activity, theme) {
                val top = LinearLayout(activity).apply {
                    orientation = LinearLayout.HORIZONTAL
                    gravity = Gravity.CENTER_VERTICAL
                }
                top.addView(TextView(activity).apply {
                    text = r.name
                    role(Type.TitleMd)
                    setTextColor(theme.onSurface)
                }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = d(Dimen.sm) })
                top.addView(UiKit.badge(activity, "Revoked", theme.onWarning, theme.warning, theme.outlineVariant))
                addView(top)
                addView(UiKit.primaryButton(activity, theme, "Grant again") {
                    cb.launchTreePicker(r.uri, false)
                }, LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { topMargin = d(Dimen.sm) })
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(Dimen.md) })
        }

        val receivedFiles = engine.store.listInbox().filter {
            it.direction == "received" && it.filePath != null && File(it.filePath).exists()
        }
        container.addView(UiKit.sectionHeader(activity, theme, "Received files (${receivedFiles.size})"))
        if (receivedFiles.isEmpty()) {
            container.addView(UiKit.surfaceCard(activity, theme) {
                addView(TextView(activity).apply {
                    text = "No paired transfers yet. Files received from browser links appear in Workspace and Downloads/MeldHop."
                    role(Type.BodyMd)
                    setTextColor(theme.onSurfaceVariant)
                })
            })
        } else {
            container.addView(UiKit.surfaceCard(activity, theme) {
                for (rf in receivedFiles.take(15)) {
                    val filePath = rf.filePath ?: continue
                    val row = LinearLayout(activity).apply {
                        orientation = LinearLayout.VERTICAL
                        background = UiDraw.card(activity, theme.surfaceContainerLow, theme.outlineVariant, Dimen.bubble)
                        setPadding(d(Dimen.md), d(Dimen.sm), d(Dimen.md), d(Dimen.sm))
                    }
                    row.addView(TextView(activity).apply {
                        text = rf.title
                        role(Type.LabelLg)
                        setTextColor(theme.onSurface)
                        maxLines = 1
                        ellipsize = TextUtils.TruncateAt.END
                    })
                    val sizePart = rf.sizeBytes?.let { "${engine.formatBytes(it)} · " } ?: ""
                    row.addView(TextView(activity).apply {
                        text = "$sizePart${rf.arrived}"
                        role(Type.BodySm)
                        setTextColor(theme.onSurfaceVariant)
                        setPadding(0, d(Dimen.xs), 0, d(Dimen.sm))
                    })
                    val btnRow = UiFlowLayout(activity, d(Dimen.sm), d(Dimen.xs))
                    btnRow.addView(UiKit.secondaryButton(activity, theme, "Open") {
                        cb.openLocalFile(filePath, rf.title)
                    }, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply {
                        rightMargin = d(Dimen.sm)
                    })
                    btnRow.addView(UiKit.tonalButton(activity, theme, "Save to Downloads") {
                        cb.exportToDownloads(filePath, rf.title)
                    })
                    row.addView(btnRow)
                    addView(row, LinearLayout.LayoutParams(
                        LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                    ).apply { bottomMargin = d(Dimen.sm) })
                }
            })
        }
    }

    private var syncRoots = emptyList<SafVault.GrantedRoot>()
    private var syncStore: InboxStore? = null
    private var selectedRoot: String? = null
    private var directionIndex = 0
    private var policyIndex = 0

    fun syncNeedsRefresh() = syncStore !== engine.store || syncRoots != engine.saf.listRoots()

    private fun renderFolderSync(container: LinearLayout, theme: ColorScheme) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        container.addView(UiKit.surfaceCard(
            activity, theme,
            bg = theme.surfaceContainerLow,
            stroke = theme.outlineVariant,
            radiusDp = Dimen.card
        ) {
            addView(TextView(activity).apply {
                text = "Folder sync runs on Windows"
                role(Type.LabelLg)
                setTextColor(theme.primary)
            })
            addView(TextView(activity).apply {
                text = "Grant your phone folder under This device, then select and enable automatic sync on Windows under Files -> Folder sync."
                role(Type.BodySm)
                setTextColor(theme.onSurfaceVariant)
                setPadding(0, d(Dimen.xs), 0, 0)
            })
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(Dimen.md) })

        val roots = engine.saf.listRoots()
        if (syncStore !== engine.store) {
            selectedRoot = null
            directionIndex = 0
            policyIndex = 0
        }
        syncStore = engine.store
        syncRoots = roots
        container.addView(UiKit.surfaceCard(activity, theme) {
            addView(TextView(activity).apply {
                text = "Phone sync preference"
                role(Type.TitleMd)
                setTextColor(theme.onSurface)
            })
            if (roots.isEmpty()) {
                addView(TextView(activity).apply {
                    text = "Grant a local folder under This device first."
                    role(Type.BodyMd)
                    setTextColor(theme.onSurfaceVariant)
                    setPadding(0, d(Dimen.sm), 0, d(Dimen.md))
                })
                addView(UiKit.secondaryButton(activity, theme, "Go to This device") {
                    cb.onSubTabChanged(FilesSubTab.THIS_DEVICE)
                })
            } else {
                val dirs = listOf("Phone -> PC", "PC -> Phone", "Two-way")
                val policies = listOf("Keep both", "Keep newer", "Keep phone", "Keep PC")
                val owner = engine.store
                fun choice(label: String, options: List<String>, initial: Int, select: (Int) -> Unit) {
                    var current = initial
                    addView(TextView(activity).apply {
                        text = label
                        role(Type.LabelMd)
                        setTextColor(theme.onSurfaceVariant)
                        setPadding(0, d(Dimen.md), 0, d(Dimen.xs))
                    })
                    val button = UiKit.secondaryButton(activity, theme, options[current]) {}
                    fun update() {
                        button.text = "${options[current]}  ▾"
                        button.contentDescription = "$label, ${options[current]}"
                    }
                    update()
                    button.setOnClickListener {
                        UiDraw.themedAlertBuilder(activity, theme).setTitle(label)
                            .setSingleChoiceItems(options.toTypedArray(), current) { dialog, index ->
                                if (owner === engine.store) {
                                    current = index
                                    select(index)
                                    update()
                                }
                                dialog.dismiss()
                            }.setNegativeButton("Cancel", null).show()
                    }
                    addView(button)
                }
                val index = roots.indexOfFirst { it.id == selectedRoot }.coerceAtLeast(0)
                selectedRoot = roots[index].id
                choice("Phone folder", roots.map { it.name }, index) { selectedRoot = roots[it].id }
                choice("Direction", dirs, directionIndex) { directionIndex = it }
                choice("Conflict policy", policies, policyIndex) { policyIndex = it }
                addView(UiKit.primaryButton(activity, theme, "Save phone folder preference") {
                    if (owner !== engine.store) return@primaryButton
                    val r = engine.saf.listRoots().firstOrNull { it.id == selectedRoot } ?: return@primaryButton
                    owner.insertSyncPair(r.id, r.name, "Configured on Windows in MeldHop",
                        dirs[directionIndex], policies[policyIndex])
                    cb.requestReRender()
                }, LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { topMargin = d(Dimen.md) })
            }
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(Dimen.md) })

        for (p in engine.store.listSyncPairs()) {
            container.addView(UiKit.surfaceCard(activity, theme) {
                addView(TextView(activity).apply {
                    text = "${p.phoneFolderName} (${p.direction})"
                    role(Type.LabelLg)
                    setTextColor(theme.onSurface)
                })
                addView(TextView(activity).apply {
                    text = "Conflict: ${p.conflictPolicy} · ${if (p.paused) "Paused" else "Ready"}"
                    role(Type.BodySm)
                    setTextColor(theme.onSurfaceVariant)
                    setPadding(0, d(Dimen.xs), 0, d(Dimen.sm))
                })
                val row = LinearLayout(activity).apply { orientation = LinearLayout.HORIZONTAL }
                row.addView(UiKit.secondaryButton(activity, theme, if (p.paused) "Resume" else "Pause") {
                    engine.store.setSyncPairPaused(p.id, !p.paused)
                    cb.requestReRender()
                }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = d(Dimen.sm) })
                row.addView(UiKit.dangerButton(activity, theme, "Remove") {
                    engine.store.deleteSyncPair(p.id)
                    cb.requestReRender()
                }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
                addView(row)
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(Dimen.md) })
        }
    }

    private fun renderDownloads(
        container: LinearLayout,
        theme: ColorScheme,
        dlUrlDraft: String,
        dlNameDraft: String
    ) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        var urlVal = dlUrlDraft
        var nameVal = dlNameDraft

        container.addView(UiKit.surfaceCard(activity, theme) {
            addView(UiKit.sectionHeader(
                activity, theme,
                "Download link handoff",
                "Send a URL to download on PC or resume partially downloaded bytes here."
            ))
            val urlEdit = UiKit.inputField(activity, theme, "https://example.com/file.zip", dlUrlDraft) {
                urlVal = it
                cb.onDlDraftChanged(urlVal, nameVal)
            }
            val nameEdit = UiKit.inputField(activity, theme, "Filename (optional)", dlNameDraft) {
                nameVal = it
                cb.onDlDraftChanged(urlVal, nameVal)
            }
            urlEdit.contentDescription = "Download URL"
            urlEdit.inputType = android.text.InputType.TYPE_CLASS_TEXT or android.text.InputType.TYPE_TEXT_VARIATION_URI
            nameEdit.contentDescription = "Download filename"
            addView(urlEdit, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(Dimen.sm) })
            addView(nameEdit, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(Dimen.md) })

            val row = LinearLayout(activity).apply { orientation = LinearLayout.HORIZONTAL }
            row.addView(UiKit.secondaryButton(activity, theme, "Paste") {
                val cm = activity.getSystemService(ClipboardManager::class.java)
                val clip = cm?.primaryClip
                val sensitive = clip?.description?.extras?.getBoolean("android.content.extra.IS_SENSITIVE", false) == true
                val t = if (!sensitive && clip != null && clip.itemCount > 0) {
                    clip.getItemAt(0)?.coerceToText(activity)?.toString()
                } else {
                    null
                }
                if (!t.isNullOrEmpty()) {
                    cb.onDlDraftChanged(t, nameVal)
                    cb.requestReRender()
                }
            }, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply {
                rightMargin = d(Dimen.sm)
            })
            row.addView(UiKit.primaryButton(activity, theme, "Send download link") {
                val url = urlVal.trim()
                val parsed = runCatching { java.net.URI(url) }.getOrNull()
                if (parsed?.host.isNullOrBlank() || parsed?.scheme?.lowercase() !in listOf("http", "https") ||
                    parsed?.rawPath.orEmpty().contains("://") || parsed?.userInfo != null) {
                    urlEdit.error = "Enter one valid HTTP or HTTPS link"
                    urlEdit.requestFocus()
                } else {
                    val fn = nameVal.trim().ifEmpty { null }
                    val target = engine.peerJson
                    UiDraw.themedAlertBuilder(activity, theme)
                        .setTitle("Send download link?")
                        .setMessage(url + "\n\nFilename: " + (fn ?: "From URL"))
                        .setNegativeButton("Edit", null)
                        .setPositiveButton("Send") { _, _ ->
                            if (target != null && target == engine.peerJson) {
                                engine.sendDownloadHandoff(url, fn, 0L, null, false)
                                cb.onDlDraftChanged("", "")
                                cb.requestReRender()
                            }
                        }.show()
                }
            }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
            addView(row)
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(Dimen.md) })

        val handoffs = engine.store.listDownloadHandoffs()
        container.addView(UiKit.sectionHeader(activity, theme, "Downloads (${handoffs.size})"))
        if (handoffs.isEmpty()) {
            container.addView(UiKit.surfaceCard(activity, theme) {
                addView(TextView(activity).apply {
                    text = "No cross-device downloads or handoffs yet."
                    role(Type.BodyMd)
                    setTextColor(theme.onSurfaceVariant)
                })
            })
        } else {
            for (dl in handoffs) {
                container.addView(UiKit.surfaceCard(activity, theme) {
                    addView(TextView(activity).apply {
                        text = dl.filename ?: dl.url
                        role(Type.LabelLg)
                        setTextColor(theme.onSurface)
                        maxLines = 1
                        ellipsize = TextUtils.TruncateAt.END
                    })
                    val dirLabel = if (dl.direction == "sent") "To ${cb.peerDisplayName()}" else "From ${cb.peerDisplayName()}"
                    addView(TextView(activity).apply {
                        text = "$dirLabel · ${dl.createdAt}\n${dl.url}"
                        role(Type.BodySm)
                        setTextColor(theme.onSurfaceVariant)
                        setPadding(0, d(Dimen.xs), 0, d(Dimen.sm))
                    })
                    val actions = UiFlowLayout(activity, d(Dimen.sm), d(Dimen.sm))
                    actions.addView(UiKit.primaryButton(activity, theme, "Open browser") {
                        cb.openValidatedLink(dl.url)
                    })
                    actions.addView(UiKit.secondaryButton(activity, theme, "Copy URL") {
                        cb.copyText(dl.url)
                    })
                    if (dl.url.startsWith("https://", ignoreCase = true)) {
                        val file = engine.downloadPath(dl.id)
                        val label = dl.filename?.substringAfterLast('/')?.substringAfterLast('\\')
                            ?.takeIf { it.isNotBlank() } ?: "download"
                        if (file.isFile) {
                            actions.addView(UiKit.tonalButton(activity, theme, "Save (${engine.formatBytes(file.length())})") {
                                cb.exportToDownloads(file.absolutePath, label)
                            })
                        } else if (engine.downloading(dl.id)) {
                            actions.addView(UiKit.secondaryButton(
                                activity, theme,
                                "Pause (${engine.formatBytes(dl.bytesDone)} / ${engine.formatBytes(dl.totalBytes ?: 0)})"
                            ) { engine.pauseDownload(dl.id) })
                        } else {
                            val partial = File(file.parent, "content.part").length()
                            actions.addView(UiKit.tonalButton(
                                activity, theme,
                                if (partial > 0) "Resume (${engine.formatBytes(partial)})" else "Download on phone"
                            ) {
                                engine.download(dl, false)
                                cb.requestReRender()
                            })
                            if (partial > 0) {
                                actions.addView(UiKit.secondaryButton(activity, theme, "Restart") {
                                    UiDraw.themedAlertBuilder(activity, theme)
                                        .setTitle("Replace partial download?")
                                        .setNegativeButton("Cancel", null)
                                        .setPositiveButton("Restart") { _, _ ->
                                            engine.download(dl, true)
                                            cb.requestReRender()
                                        }.show()
                                })
                                if (engine.peerFeatures?.optBoolean("download_partial") == true) {
                                    actions.addView(UiKit.secondaryButton(activity, theme, "Send partial to PC") {
                                        engine.sendPartial(dl, label)
                                    })
                                }
                            }
                        }
                    }
                    addView(actions)
                }, LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { bottomMargin = d(Dimen.md) })
            }
        }
    }
}
