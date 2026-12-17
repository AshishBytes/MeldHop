package dev.nexrelay.sender

import android.app.Activity
import android.app.AlertDialog
import android.content.ClipboardManager
import android.graphics.Color
import android.graphics.Typeface
import android.net.Uri
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.ArrayAdapter
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.Spinner
import android.widget.TextView
import android.widget.Toast
import org.json.JSONObject
import java.io.File

enum class FilesSubTab(val label: String) {
    THIS_DEVICE("This device"),
    PAIRED_DEVICE("Paired device"),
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
    val onDlDraftChanged: (String, String) -> Unit
)

class FilesScreen(
    private val activity: Activity,
    private val engine: RelayEngine,
    private val sessionRevokedRoots: MutableList<SafVault.GrantedRoot>,
    private val cb: FilesCallbacks
) {
    private var browseFilter = "All"
    private var browseSort = "Name"
    private var browseFavoritesOnly = false

    fun render(
        container: LinearLayout,
        theme: MeldTheme,
        subTab: FilesSubTab,
        dlUrlDraft: String,
        dlNameDraft: String
    ) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        container.removeAllViews()

        val segScroll = HorizontalScrollView(activity).apply { isHorizontalScrollBarEnabled = false }
        val segRow = LinearLayout(activity).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        for (sub in FilesSubTab.values()) {
            val btn = UiKit.filterPill(activity, theme, sub.label, subTab == sub) {
                cb.onSubTabChanged(sub)
            }
            btn.isSelected = subTab == sub
            btn.minimumHeight = d(48)
            btn.setPadding(d(12), btn.paddingTop, d(12), btn.paddingBottom)
            if (btn.isSelected) btn.post {
                btn.requestRectangleOnScreen(android.graphics.Rect(0, 0, btn.width, btn.height), true)
            }
            segRow.addView(btn, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { rightMargin = d(6) })
        }
        segScroll.addView(segRow)
        container.addView(segScroll, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(12) })

        when (subTab) {
            FilesSubTab.THIS_DEVICE -> renderThisDevice(container, theme)
            FilesSubTab.PAIRED_DEVICE -> renderPairedDevice(container, theme)
            FilesSubTab.FOLDER_SYNC -> renderFolderSync(container, theme)
            FilesSubTab.DOWNLOADS -> renderDownloads(container, theme, dlUrlDraft, dlNameDraft)
        }
    }

    private fun renderPairedDevice(container: LinearLayout, theme: MeldTheme) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        val online = engine.deviceStateLabel().startsWith("Reachable")
        val browseOk = online && (engine.peerFeatures?.optBoolean("browse", false) ?: true)

        container.addView(UiKit.surfaceCard(activity, theme, radiusDp = 16) {
            addView(UiKit.sectionHeader(
                activity, theme,
                "${cb.peerDisplayName()} shared folders",
                if (online) "Browse approved folders on your PC and copy or manage files."
                else "PC is currently offline. Connect on local Wi-Fi or hotspot to browse."
            ))
            addView(UiKit.primaryButton(activity, theme, "Browse PC folders", enabled = browseOk) {
                browsePc(theme = theme)
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { topMargin = d(8) })
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(12) })
    }

    private fun renderThisDevice(container: LinearLayout, theme: MeldTheme) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        container.addView(UiKit.sectionHeader(
            activity, theme, "Shared folders",
            "Grant your paired PC access only to selected folders. Revoke anytime."
        ))
        container.addView(UiKit.surfaceCard(activity, theme, radiusDp = 16) {
            addView(UiKit.tonalButton(activity, theme, "+ Choose local folder") {
                cb.launchTreePicker(null, false)
            })
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(10) })

        val activeRoots = engine.saf.listRoots()
        val activeIds = activeRoots.map { it.id }.toSet()
        sessionRevokedRoots.removeAll { it.id in activeIds }

        for (r in activeRoots) {
            container.addView(UiKit.surfaceCard(activity, theme, radiusDp = 14) {
                val top = LinearLayout(activity).apply {
                    orientation = LinearLayout.HORIZONTAL
                    gravity = Gravity.CENTER_VERTICAL
                }
                top.addView(TextView(activity).apply {
                    text = r.name
                    textSize = 15f
                    typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
                    setTextColor(theme.textPrimary)
                }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = d(8) })
                top.addView(UiKit.badge(activity, "Shared", theme.successBg, theme.success, theme.successBorder))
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
                ).apply { topMargin = d(4) })
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(10) })
        }

        for (r in sessionRevokedRoots) {
            container.addView(UiKit.surfaceCard(activity, theme, radiusDp = 14) {
                val top = LinearLayout(activity).apply {
                    orientation = LinearLayout.HORIZONTAL
                    gravity = Gravity.CENTER_VERTICAL
                }
                top.addView(TextView(activity).apply {
                    text = r.name
                    textSize = 15f
                    typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
                    setTextColor(theme.textPrimary)
                }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = d(8) })
                top.addView(UiKit.badge(activity, "Revoked", theme.warningBg, theme.warning, theme.warningBorder))
                addView(top)
                addView(UiKit.primaryButton(activity, theme, "Grant again") {
                    cb.launchTreePicker(r.uri, false)
                }, LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { topMargin = d(8) })
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(10) })
        }

        val receivedFiles = engine.store.listInbox().filter {
            it.direction == "received" && it.filePath != null && File(it.filePath).exists()
        }
        container.addView(UiKit.sectionHeader(activity, theme, "Received files (${receivedFiles.size})"))
        if (receivedFiles.isEmpty()) {
            container.addView(UiKit.surfaceCard(activity, theme, radiusDp = 14) {
                addView(TextView(activity).apply {
                    text = "No received files stored on this phone yet."
                    textSize = 13.5f
                    setTextColor(theme.textMuted)
                })
            })
        } else {
            container.addView(UiKit.surfaceCard(activity, theme, radiusDp = 14) {
                for (rf in receivedFiles.take(15)) {
                    val filePath = rf.filePath ?: continue
                    val row = LinearLayout(activity).apply {
                        orientation = LinearLayout.VERTICAL
                        background = UiDraw.card(activity, theme.bg, theme.border, 10)
                        setPadding(d(10), d(8), d(10), d(8))
                    }
                    row.addView(TextView(activity).apply {
                        text = rf.title
                        textSize = 13.5f
                        typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
                        setTextColor(theme.textPrimary)
                        maxLines = 1
                        ellipsize = TextUtils.TruncateAt.END
                    })
                    val sizePart = rf.sizeBytes?.let { "${engine.formatBytes(it)} · " } ?: ""
                    row.addView(TextView(activity).apply {
                        text = "$sizePart${rf.arrived}"
                        textSize = 11.5f
                        setTextColor(theme.textMuted)
                        setPadding(0, d(2), 0, d(6))
                    })
                    val btnRow = LinearLayout(activity).apply { orientation = LinearLayout.HORIZONTAL }
                    btnRow.addView(UiKit.secondaryButton(activity, theme, "Open") {
                        cb.openLocalFile(filePath, rf.title)
                    }, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply {
                        rightMargin = d(8)
                    })
                    btnRow.addView(UiKit.tonalButton(activity, theme, "Save to Downloads") {
                        cb.exportToDownloads(filePath, rf.title)
                    })
                    row.addView(btnRow)
                    addView(row, LinearLayout.LayoutParams(
                        LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                    ).apply { bottomMargin = d(8) })
                }
            })
        }
    }

    private fun renderFolderSync(container: LinearLayout, theme: MeldTheme) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        container.addView(UiKit.surfaceCard(
            activity, theme,
            bg = theme.primarySoftBg,
            stroke = theme.primarySoftBorder,
            radiusDp = 14
        ) {
            addView(TextView(activity).apply {
                text = "Folder sync engine runs from Windows"
                textSize = 14.5f
                typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
                setTextColor(theme.accent)
            })
            addView(TextView(activity).apply {
                text = "Grant your phone folder under This device, then select and enable automatic sync on Windows under Files -> Folder sync."
                textSize = 12.5f
                setTextColor(theme.textSecondary)
                setPadding(0, d(4), 0, 0)
            })
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(12) })

        val roots = engine.saf.listRoots()
        container.addView(UiKit.surfaceCard(activity, theme, radiusDp = 14) {
            addView(TextView(activity).apply {
                text = "Phone sync preference"
                textSize = 15f
                typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
                setTextColor(theme.textPrimary)
            })
            if (roots.isEmpty()) {
                addView(TextView(activity).apply {
                    text = "Grant a local folder under This device first."
                    textSize = 13f
                    setTextColor(theme.textMuted)
                    setPadding(0, d(6), 0, d(10))
                })
                addView(UiKit.secondaryButton(activity, theme, "Go to This device") {
                    cb.onSubTabChanged(FilesSubTab.THIS_DEVICE)
                })
            } else {
                fun spinnerAdapter(items: List<String>) =
                    object : ArrayAdapter<String>(activity, android.R.layout.simple_spinner_item, items) {
                        override fun getView(position: Int, convertView: View?, parent: ViewGroup): View {
                            val tv = super.getView(position, convertView, parent) as TextView
                            tv.setTextColor(theme.textPrimary)
                            tv.textSize = 14f
                            tv.setPadding(d(10), d(10), d(10), d(10))
                            return tv
                        }
                        override fun getDropDownView(position: Int, convertView: View?, parent: ViewGroup): View {
                            val tv = super.getDropDownView(position, convertView, parent) as TextView
                            tv.setBackgroundColor(theme.surface)
                            tv.setTextColor(theme.textPrimary)
                            tv.textSize = 14f
                            tv.setPadding(d(14), d(12), d(14), d(12))
                            return tv
                        }
                    }

                val dirs = listOf("Phone -> PC", "PC -> Phone", "Two-way")
                val policies = listOf("Keep both", "Keep newer", "Keep phone", "Keep PC")

                val rootSpin = Spinner(activity).apply {
                    background = UiDraw.card(activity, theme.bg, theme.borderStrong, 10)
                    adapter = spinnerAdapter(roots.map { it.name })
                }
                val dirSpin = Spinner(activity).apply {
                    background = UiDraw.card(activity, theme.bg, theme.borderStrong, 10)
                    adapter = spinnerAdapter(dirs)
                }
                val policySpin = Spinner(activity).apply {
                    background = UiDraw.card(activity, theme.bg, theme.borderStrong, 10)
                    adapter = spinnerAdapter(policies)
                }
                for ((lbl, spin) in listOf("Phone folder" to rootSpin, "Direction" to dirSpin, "Conflict policy" to policySpin)) {
                    addView(TextView(activity).apply {
                        text = lbl
                        textSize = 12f
                        typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
                        setTextColor(theme.textSecondary)
                        setPadding(0, d(10), 0, d(4))
                    })
                    addView(spin)
                }
                addView(UiKit.primaryButton(activity, theme, "Save phone folder preference") {
                    val r = roots.getOrNull(rootSpin.selectedItemPosition) ?: return@primaryButton
                    engine.store.insertSyncPair(
                        r.id, r.name, "Configured on Windows in MeldHop",
                        dirs[dirSpin.selectedItemPosition], policies[policySpin.selectedItemPosition]
                    )
                    cb.requestReRender()
                }, LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { topMargin = d(12) })
            }
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(12) })

        for (p in engine.store.listSyncPairs()) {
            container.addView(UiKit.surfaceCard(activity, theme, radiusDp = 14) {
                addView(TextView(activity).apply {
                    text = "${p.phoneFolderName} (${p.direction})"
                    textSize = 14.5f
                    typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
                    setTextColor(theme.textPrimary)
                })
                addView(TextView(activity).apply {
                    text = "Conflict: ${p.conflictPolicy} · ${if (p.paused) "Paused" else "Ready"}"
                    textSize = 12f
                    setTextColor(theme.textMuted)
                    setPadding(0, d(2), 0, d(8))
                })
                val row = LinearLayout(activity).apply { orientation = LinearLayout.HORIZONTAL }
                row.addView(UiKit.secondaryButton(activity, theme, if (p.paused) "Resume" else "Pause") {
                    engine.store.setSyncPairPaused(p.id, !p.paused)
                    cb.requestReRender()
                }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = d(8) })
                row.addView(UiKit.dangerButton(activity, theme, "Remove") {
                    engine.store.deleteSyncPair(p.id)
                    cb.requestReRender()
                }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
                addView(row)
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(10) })
        }
    }

    private fun renderDownloads(
        container: LinearLayout,
        theme: MeldTheme,
        dlUrlDraft: String,
        dlNameDraft: String
    ) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        var urlVal = dlUrlDraft
        var nameVal = dlNameDraft

        container.addView(UiKit.surfaceCard(activity, theme, radiusDp = 14) {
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
            ).apply { bottomMargin = d(8) })
            addView(nameEdit, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(10) })

            val row = LinearLayout(activity).apply { orientation = LinearLayout.HORIZONTAL }
            row.addView(UiKit.secondaryButton(activity, theme, "Paste") {
                val cm = activity.getSystemService(ClipboardManager::class.java)
                val t = cm?.primaryClip?.getItemAt(0)?.coerceToText(activity)?.toString()
                if (!t.isNullOrEmpty()) {
                    cb.onDlDraftChanged(t, nameVal)
                    cb.requestReRender()
                }
            }, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply {
                rightMargin = d(8)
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
        ).apply { bottomMargin = d(12) })

        val handoffs = engine.store.listDownloadHandoffs()
        container.addView(UiKit.sectionHeader(activity, theme, "Downloads (${handoffs.size})"))
        if (handoffs.isEmpty()) {
            container.addView(UiKit.surfaceCard(activity, theme, radiusDp = 14) {
                addView(TextView(activity).apply {
                    text = "No cross-device downloads or handoffs yet."
                    textSize = 13.5f
                    setTextColor(theme.textMuted)
                })
            })
        } else {
            for (dl in handoffs) {
                container.addView(UiKit.surfaceCard(activity, theme, radiusDp = 14) {
                    addView(TextView(activity).apply {
                        text = dl.filename ?: dl.url
                        textSize = 14.5f
                        typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
                        setTextColor(theme.textPrimary)
                        maxLines = 1
                        ellipsize = TextUtils.TruncateAt.END
                    })
                    val dirLabel = if (dl.direction == "sent") "To ${cb.peerDisplayName()}" else "From ${cb.peerDisplayName()}"
                    addView(TextView(activity).apply {
                        text = "$dirLabel · ${dl.createdAt}\n${dl.url}"
                        textSize = 12f
                        setTextColor(theme.textMuted)
                        setPadding(0, d(3), 0, d(8))
                    })
                    val actions = UiFlowLayout(activity, d(8), d(6))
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
                ).apply { bottomMargin = d(10) })
            }
        }
    }

    fun browsePc(
        root: String? = null,
        folder: String? = null,
        title: String = "${cb.peerDisplayName()} folders",
        rootWritable: Boolean = false,
        theme: MeldTheme
    ) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        val request = JSONObject().put("kind", if (root == null) "ListRoots" else "ListFolder")
        if (root != null) request.put("root_id", root).put("folder_id", folder ?: JSONObject.NULL)
        engine.requestPc(request) { result ->
            if (activity.isFinishing || activity.isDestroyed) return@requestPc
            val obj = result.getOrNull()
            val data = obj?.optJSONArray(if (root == null) "roots" else "entries")
            if (data == null) {
                Toast.makeText(activity, "PC unavailable or access revoked", Toast.LENGTH_SHORT).show()
                return@requestPc
            }
            val rawOptions = (0 until data.length()).map { data.getJSONObject(it) }
            val pcWriteOk = rootWritable && (engine.peerFeatures?.optBoolean("browse_write", false) == true)
            val box = LinearLayout(activity).apply {
                orientation = LinearLayout.VERTICAL
                setPadding(d(12), d(8), d(12), d(8))
            }
            if (root != null) {
                val free = obj.optLong("free_bytes", -1L)
                val total = obj.optLong("total_bytes", -1L)
                if (free >= 0 && total > 0) {
                    box.addView(TextView(activity).apply {
                        text = "${engine.formatBytes(free)} free of ${engine.formatBytes(total)}"
                        textSize = 11.5f
                        setTextColor(theme.textMuted)
                        setPadding(0, 0, 0, d(6))
                    })
                }
            }
            var searchText = ""
            val listHost = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
            lateinit var dlg: AlertDialog

            fun populateList() {
                listHost.removeAllViews()
                val filtered = rawOptions.filter { node ->
                    val name = node.getString("name")
                    val matchesSearch = searchText.isBlank() || name.contains(searchText, ignoreCase = true)
                    val isDir = root == null || node.optBoolean("is_dir")
                    val matchesFilter = when {
                        root == null -> !browseFavoritesOnly || engine.store.getPref("pc_fav_${node.getString("id")}") == "true"
                        browseFilter == "Folders" -> isDir
                        browseFilter == "Files" -> !isDir
                        else -> true
                    }
                    matchesSearch && matchesFilter
                }.sortedWith { a, b ->
                    val ad = if (root == null) true else a.optBoolean("is_dir")
                    val bd = if (root == null) true else b.optBoolean("is_dir")
                    if (ad != bd) if (ad) -1 else 1
                    else when (browseSort) {
                        "Size" -> b.optLong("size").compareTo(a.optLong("size"))
                        "Date" -> b.optLong("modified_ms").compareTo(a.optLong("modified_ms"))
                        else -> a.getString("name").lowercase().compareTo(b.getString("name").lowercase())
                    }
                }
                if (filtered.isEmpty()) {
                    listHost.addView(TextView(activity).apply {
                        text = "No matching items."
                        textSize = 13f
                        setTextColor(theme.textMuted)
                        setPadding(d(8), d(12), d(8), d(12))
                    })
                    return
                }
                for (node in filtered) {
                    val name = node.getString("name")
                    val id = node.getString("id")
                    val isDir = root == null || node.optBoolean("is_dir")
                    val rw = if (root == null) node.optBoolean("writable", false) else rootWritable
                    val row = LinearLayout(activity).apply {
                        orientation = LinearLayout.HORIZONTAL
                        gravity = Gravity.CENTER_VERTICAL
                        minimumHeight = d(48)
                        setPadding(d(6), d(6), d(6), d(6))
                    }
                    row.addView(TextView(activity).apply {
                        text = when {
                            root == null -> {
                                val fav = if (engine.store.getPref("pc_fav_$id") == "true") "★ " else ""
                                "$fav$name${if (rw) " · R/W" else ""} ›"
                            }
                            isDir -> "$name ›"
                            else -> "$name · ${engine.formatBytes(node.optLong("size"))}"
                        }
                        textSize = 13.5f
                        setTextColor(theme.textPrimary)
                        setOnClickListener {
                            dlg.dismiss()
                            if (root == null) browsePc(id, null, name, rw, theme)
                            else if (isDir) browsePc(root, id, "$title / $name", rootWritable, theme)
                            else {
                                UiDraw.themedAlertBuilder(activity, theme).setTitle(name)
                                    .setMessage("Copy to this phone's Workspace (resumable)?")
                                    .setNegativeButton("Cancel", null)
                                    .setNeutralButton("Properties") { _, _ ->
                                        UiDraw.themedAlertBuilder(activity, theme).setTitle(name)
                                            .setMessage("Size: ${engine.formatBytes(node.optLong("size"))}\nToken ID: $id")
                                            .setPositiveButton("OK", null).show()
                                    }
                                    .setPositiveButton("Copy") { _, _ ->
                                        val store = engine.store
                                        val dest = store.prepareDestination(name)
                                        val pull = JSONObject().put("kind", "PullFileRange")
                                            .put("root_id", root).put("file_id", id).put("offset", 0L)
                                        engine.requestPc(pull, dest) { received ->
                                            received.onSuccess {
                                                store.insertInbox(name, engine.peerName, dest, "file", "received", it.getLong("size"), "delivered")
                                                Toast.makeText(activity, "Saved to Workspace", Toast.LENGTH_SHORT).show()
                                                cb.requestReRender()
                                            }.onFailure {
                                                Toast.makeText(activity, "Copy failed or permission revoked", Toast.LENGTH_SHORT).show()
                                            }
                                        }
                                    }.show()
                            }
                        }
                    }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
                    if (root == null) {
                        row.addView(UiKit.compactChip(
                            activity, theme,
                            if (engine.store.getPref("pc_fav_$id") == "true") "★" else "☆"
                        ) {
                            val cur = engine.store.getPref("pc_fav_$id") == "true"
                            engine.store.setPref("pc_fav_$id", (!cur).toString())
                            populateList()
                        })
                    } else if (pcWriteOk) {
                        row.addView(UiKit.compactChip(activity, theme, "Rename") {
                            var nm = name
                            val input = UiKit.inputField(activity, theme, "New name", name) { nm = it }
                            UiDraw.themedAlertBuilder(activity, theme).setTitle("Rename $name").setView(input)
                                .setNegativeButton("Cancel", null)
                                .setPositiveButton("Rename") { _, _ ->
                                    engine.requestPc(JSONObject().put("kind", "RenameEntry").put("root_id", root).put("entry_id", id).put("new_name", nm)) {
                                        dlg.dismiss()
                                        browsePc(root, folder, title, rootWritable, theme)
                                    }
                                }.show()
                        })
                        row.addView(UiKit.compactChip(activity, theme, "Del", bg = theme.errorBg, border = theme.errorBorder, fg = theme.error) {
                            UiDraw.themedAlertBuilder(activity, theme).setTitle("Delete $name?")
                                .setMessage("Permanently remove '$name' from PC?")
                                .setNegativeButton("Cancel", null)
                                .setPositiveButton("Delete") { _, _ ->
                                    engine.requestPc(JSONObject().put("kind", "DeleteEntry").put("root_id", root).put("entry_id", id)) {
                                        dlg.dismiss()
                                        browsePc(root, folder, title, rootWritable, theme)
                                    }
                                }.show()
                        })
                    }
                    listHost.addView(row)
                }
            }

            box.addView(UiKit.inputField(activity, theme, "Search…", "") { searchText = it; populateList() })
            val bar = LinearLayout(activity).apply { orientation = LinearLayout.HORIZONTAL }
            bar.addView(UiKit.compactChip(activity, theme, "Sort: $browseSort") {
                browseSort = when (browseSort) { "Name" -> "Size"; "Size" -> "Date"; else -> "Name" }
                dlg.dismiss(); browsePc(root, folder, title, rootWritable, theme)
            }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = d(4) })
            if (root != null) {
                bar.addView(UiKit.compactChip(activity, theme, "Filter: $browseFilter") {
                    browseFilter = when (browseFilter) { "All" -> "Folders"; "Folders" -> "Files"; else -> "All" }
                    dlg.dismiss(); browsePc(root, folder, title, rootWritable, theme)
                }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = d(4) })
                if (pcWriteOk) {
                    bar.addView(UiKit.compactChip(activity, theme, "+ Folder") {
                        var fn = ""
                        val inp = UiKit.inputField(activity, theme, "Folder name", "") { fn = it }
                        UiDraw.themedAlertBuilder(activity, theme).setTitle("New PC folder").setView(inp)
                            .setNegativeButton("Cancel", null)
                            .setPositiveButton("Create") { _, _ ->
                                engine.requestPc(JSONObject().put("kind", "CreateFolder").put("root_id", root).put("folder_id", folder ?: JSONObject.NULL).put("name", fn)) {
                                    dlg.dismiss()
                                    browsePc(root, folder, title, rootWritable, theme)
                                }
                            }.show()
                    }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
                }
            } else {
                bar.addView(UiKit.compactChip(activity, theme, if (browseFavoritesOnly) "★ Only" else "All roots") {
                    browseFavoritesOnly = !browseFavoritesOnly
                    populateList()
                }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
            }
            box.addView(bar, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply {
                topMargin = d(6); bottomMargin = d(6)
            })
            box.addView(ScrollView(activity).apply { addView(listHost) }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, d(320)
            ))
            populateList()
            dlg = UiDraw.themedAlertBuilder(activity, theme).setTitle(title).setView(box).setNegativeButton("Close", null).create()
            dlg.show()
        }
    }
}
