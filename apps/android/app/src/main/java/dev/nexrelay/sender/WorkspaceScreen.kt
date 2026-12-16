package dev.nexrelay.sender

import android.app.Activity
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.Typeface
import android.text.Editable
import android.text.TextUtils
import android.text.TextWatcher
import android.text.util.Linkify
import android.view.Gravity
import android.view.View
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.HorizontalScrollView
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

data class WorkspaceCallbacks(
    val loadThumb: (String) -> Bitmap?,
    val peerDisplayName: () -> String,
    val isHttpUrl: (String) -> Boolean,
    val openLocalFile: (String, String) -> Unit,
    val exportToDownloads: (String, String) -> Unit,
    val openValidatedLink: (String) -> Unit,
    val copyText: (String) -> Unit,
    val showImagePreview: (InboxStore.InboxItem, String, String?) -> Unit,
    val onMessageActions: (InboxStore.InboxItem) -> Unit,
    val onChooseChat: () -> Unit,
    val onOpenDevices: () -> Unit,
    val onSearchChanged: (String) -> Unit,
    val onCategoryChanged: (String) -> Unit
)

class WorkspaceScreen(
    private val activity: Activity,
    private val engine: RelayEngine,
    private val cb: WorkspaceCallbacks
) {
    private val categories = listOf(
        "All", "Saved", "File", "Screenshot", "Photo", "Video", "Document", "Link", "Note", "Clipboard"
    )

    var searchEdit: EditText? = null
        private set
    private var timelineHost: LinearLayout? = null

    fun render(
        container: LinearLayout,
        theme: MeldTheme,
        searchQuery: String,
        selectedCategory: String,
        searchExpanded: Boolean,
        filtersExpanded: Boolean
    ) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        container.removeAllViews()
        searchEdit = null

        if (engine.peerJson == null) {
            container.addView(UiKit.surfaceCard(activity, theme, radiusDp = 16) {
                addView(TextView(activity).apply {
                    text = "Welcome to MeldHop"
                    textSize = 16f
                    typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
                    setTextColor(theme.textPrimary)
                })
                addView(TextView(activity).apply {
                    text = "Pair your Windows PC once under Devices to share notes, photos, files, clipboard, and remote controls offline."
                    textSize = 13.5f
                    setTextColor(theme.textMuted)
                    setPadding(0, d(6), 0, d(12))
                })
                addView(UiKit.primaryButton(activity, theme, "Add device") { cb.onOpenDevices() })
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(12) })
        }

        if (searchExpanded) {
            val edit = EditText(activity).apply {
                hint = "Search messages, files, links…"
                setText(searchQuery)
                setSelection(text.length)
                minLines = 1
                minimumHeight = d(48)
                textSize = 14f
                setTextColor(theme.textPrimary)
                setHintTextColor(theme.textMuted)
                background = UiDraw.card(activity, theme.surface, theme.borderStrong, 14)
                setPadding(d(14), d(10), d(14), d(10))
                addTextChangedListener(object : TextWatcher {
                    override fun beforeTextChanged(s: CharSequence?, st: Int, c: Int, a: Int) {}
                    override fun onTextChanged(s: CharSequence?, st: Int, b: Int, c: Int) {}
                    override fun afterTextChanged(s: Editable?) {
                        cb.onSearchChanged(s?.toString() ?: "")
                        refreshTimelineOnly(theme, s?.toString() ?: "", selectedCategory)
                    }
                })
            }
            searchEdit = edit
            container.addView(edit, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(8) })
        }

        if (filtersExpanded || engine.chats().size > 1) {
            val chipScroll = HorizontalScrollView(activity).apply {
                isHorizontalScrollBarEnabled = false
            }
            val chipRow = LinearLayout(activity).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
            }
            if (engine.chats().size > 1) {
                chipRow.addView(
                    UiKit.compactChip(
                        activity,
                        theme,
                        "Chats (${engine.chats().size})",
                        bg = theme.primarySoftBg,
                        border = theme.primarySoftBorder,
                        fg = theme.accent
                    ) { cb.onChooseChat() },
                    LinearLayout.LayoutParams(
                        LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT
                    ).apply { rightMargin = d(8) }
                )
            }
            if (filtersExpanded) {
                for (cat in categories) {
                    val chip = UiKit.filterPill(activity, theme, cat, selectedCategory == cat) {
                        cb.onCategoryChanged(cat)
                    }
                    chipRow.addView(chip, LinearLayout.LayoutParams(
                        LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT
                    ).apply { rightMargin = d(6) })
                }
            }
            chipScroll.addView(chipRow)
            container.addView(chipScroll, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(8) })
        }

        val host = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
        timelineHost = host
        container.addView(host)
        refreshTimelineOnly(theme, searchQuery, selectedCategory)
    }

    fun refreshTimelineOnly(theme: MeldTheme, searchQuery: String, selectedCategory: String) {
        val host = timelineHost ?: return
        val d = { v: Int -> UiDraw.dp(activity, v) }
        host.removeAllViews()

        val q = searchQuery.trim().lowercase()
        val allItems = engine.store.listInbox()
        val filtered = allItems.filter { item ->
            if (engine.store.getPref("hidden_${item.id}") == "true") return@filter false
            val peer = item.sender.ifBlank { cb.peerDisplayName() }
            val dirText = if (item.direction == "sent") "to $peer" else "from $peer"
            val matchesQuery = q.isEmpty() ||
                item.title.lowercase().contains(q) ||
                item.sender.lowercase().contains(q) ||
                item.category.lowercase().contains(q) ||
                dirText.lowercase().contains(q)
            val matchesCat = selectedCategory == "All" ||
                item.category == selectedCategory ||
                (selectedCategory == "Saved" && engine.store.getPref("saved_${item.id}") == "true")
            matchesQuery && matchesCat
        }

        if (filtered.isEmpty()) {
            host.addView(UiKit.surfaceCard(activity, theme, radiusDp = 16) {
                addView(TextView(activity).apply {
                    text = if (allItems.isEmpty()) {
                        "No messages yet. Write a note or tap + to share files, photos, or clipboard items."
                    } else {
                        "No messages match this filter."
                    }
                    textSize = 13.5f
                    setTextColor(theme.textMuted)
                })
            })
            return
        }

        val pinned = filtered.filter { engine.store.getPref("pinned_${it.id}") == "true" }
        if (pinned.isNotEmpty()) {
            val latestPin = pinned.first()
            host.addView(UiKit.surfaceCard(
                activity, theme,
                bg = theme.primarySoftBg,
                stroke = theme.primarySoftBorder,
                radiusDp = 12,
                padH = 12,
                padV = 8
            ) {
                addView(TextView(activity).apply {
                    text = "Pinned · ${UiKit.clippedTitle(latestPin.title, 70)}"
                    textSize = 12.5f
                    typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
                    setTextColor(theme.accent)
                    maxLines = 1
                    ellipsize = TextUtils.TruncateAt.END
                })
                setOnClickListener { cb.onMessageActions(latestPin) }
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(10) })
        }

        // Chronological chat flow (oldest top -> newest near composer)
        val chronological = filtered.sortedBy { it.id }
        val todayPrefix = SimpleDateFormat("yyyy-MM-dd", Locale.US).format(Date())
        var lastDateLabel: String? = null
        var lastDir: String? = null

        for (item in chronological) {
            val dateKey = item.arrived.substringBefore(" ")
            val dateLabel = if (dateKey == todayPrefix) "Today" else dateKey.ifBlank { "Earlier" }
            if (dateLabel != lastDateLabel) {
                lastDateLabel = dateLabel
                lastDir = null
                val pillWrap = LinearLayout(activity).apply {
                    orientation = LinearLayout.HORIZONTAL
                    gravity = Gravity.CENTER
                    setPadding(0, d(6), 0, d(8))
                }
                pillWrap.addView(TextView(activity).apply {
                    text = dateLabel
                    textSize = 11f
                    typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
                    setTextColor(theme.textMuted)
                    background = UiDraw.pill(activity, theme.elevated, 99, theme.border)
                    setPadding(d(12), d(4), d(12), d(4))
                })
                host.addView(pillWrap)
            }
            val sameGroup = item.direction == lastDir
            lastDir = item.direction
            host.addView(buildMessageBubble(item, theme, sameGroup))
        }
    }

    private fun buildMessageBubble(
        item: InboxStore.InboxItem,
        theme: MeldTheme,
        groupedWithPrev: Boolean
    ): View {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        val isSent = item.direction == "sent"
        val isSending = item.receipt == "sending"
        val isAwaiting = item.receipt == "awaiting_confirmation"
        val isFailed = item.receipt == "failed"
        val queued = item.receipt == "queued"

        val localPath = item.filePath?.takeIf { File(it).exists() }
        val thumbPath = localPath ?: engine.store.thumbFileFor(item.id).takeIf { it.exists() }?.absolutePath
        val peer = item.sender.ifBlank { cb.peerDisplayName() }

        val (bubbleBg, bubbleBorder) = when {
            isFailed -> theme.warningBg to theme.warningBorder
            isSent -> theme.outBubbleBg to theme.outBubbleBorder
            else -> theme.inBubbleBg to theme.inBubbleBorder
        }

        val bubble = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            background = UiDraw.card(activity, bubbleBg, bubbleBorder, 16)
            setPadding(d(12), d(9), d(12), d(9))
            setOnLongClickListener {
                cb.onMessageActions(item)
                true
            }
        }

        val isLink = item.category == "Link" || cb.isHttpUrl(item.title)

        // Media preview (Photo/Screenshot thumbnail) OR Document/Link/Note body
        if (thumbPath != null && item.category in setOf("Screenshot", "Photo")) {
            val bmp = cb.loadThumb(thumbPath)
            if (bmp != null) {
                val frame = FrameLayout(activity).apply {
                    background = UiDraw.card(activity, theme.thumbBg, theme.border, 12)
                    setPadding(d(4), d(4), d(4), d(4))
                }
                frame.addView(ImageView(activity).apply {
                    contentDescription = item.title
                    setImageBitmap(bmp)
                    scaleType = ImageView.ScaleType.CENTER_CROP
                    clipToOutline = true
                    outlineProvider = UiDraw.roundedOutline(activity, 10)
                    setOnClickListener { cb.showImagePreview(item, thumbPath, localPath) }
                }, FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, d(148)))
                bubble.addView(frame, LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { bottomMargin = d(6) })
            }
            bubble.addView(TextView(activity).apply {
                text = item.title
                textSize = 13.5f
                typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
                setTextColor(theme.textPrimary)
                maxLines = 2
                ellipsize = TextUtils.TruncateAt.END
            })
        } else if (item.kind == "file") {
            val row = LinearLayout(activity).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
            }
            row.addView(TextView(activity).apply {
                text = UiKit.fileTypeBadge(item.title, item.kind)
                textSize = 10f
                typeface = Typeface.SANS_SERIF
                setTypeface(null, Typeface.BOLD)
                setTextColor(theme.accent)
                gravity = Gravity.CENTER
                background = UiDraw.card(activity, theme.primarySoftBg, theme.primarySoftBorder, 8)
            }, LinearLayout.LayoutParams(d(38), d(34)).apply { rightMargin = d(10) })
            val col = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
            col.addView(TextView(activity).apply {
                text = item.title
                textSize = 13.5f
                typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
                setTextColor(theme.textPrimary)
                maxLines = 2
                ellipsize = TextUtils.TruncateAt.END
            })
            item.sizeBytes?.let { sz ->
                col.addView(TextView(activity).apply {
                    text = engine.formatBytes(sz)
                    textSize = 11.5f
                    setTextColor(theme.textMuted)
                })
            }
            row.addView(col, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
            bubble.addView(row)
        } else {
            if (item.kind == "clipboard") {
                bubble.addView(
                    UiKit.badge(activity, "Clipboard", theme.primarySoftBg, theme.accent, theme.primarySoftBorder),
                    LinearLayout.LayoutParams(
                        LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT
                    ).apply { bottomMargin = d(4) }
                )
            }
            bubble.addView(TextView(activity).apply {
                text = item.title
                textSize = 14.5f
                setTextColor(if (isLink) theme.accent else theme.textPrimary)
                if (isLink) {
                    paintFlags = paintFlags or android.graphics.Paint.UNDERLINE_TEXT_FLAG
                    setOnClickListener { cb.openValidatedLink(item.title) }
                } else {
                    autoLinkMask = Linkify.WEB_URLS
                    linksClickable = true
                    setLinkTextColor(theme.accent)
                }
            })
        }

        // Progress indicator or failure note
        if (isSending || isAwaiting) {
            val bar = ProgressBar(activity, null, android.R.attr.progressBarStyleHorizontal).apply {
                max = 100
                isIndeterminate = isAwaiting || engine.activeTotal <= 0L
                progress = if (engine.activeTotal > 0L) {
                    ((engine.activeTransferred * 100L) / engine.activeTotal).toInt().coerceIn(0, 100)
                } else 0
            }
            bubble.addView(bar, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, d(5)
            ).apply { topMargin = d(6) })
            if (isAwaiting) {
                bubble.addView(TextView(activity).apply {
                    text = "Confirming receipt on $peer…"
                    textSize = 11.5f
                    setTextColor(theme.accent)
                    setPadding(0, d(3), 0, 0)
                })
            }
        } else if (isFailed && !item.statusDetail.isNullOrBlank()) {
            bubble.addView(TextView(activity).apply {
                text = item.statusDetail
                textSize = 11.5f
                setTextColor(theme.warning)
                setPadding(0, d(4), 0, 0)
            })
        }

        // Inline action chips only when directly needed
        val actionChips = UiFlowLayout(activity, d(6), d(6)).apply {
            setPadding(0, d(6), 0, 0)
        }
        if (queued) {
            actionChips.addView(UiKit.compactChip(activity, theme, "Cancel") {
                engine.cancelQueued(item.id)
            })
        }
        if (isFailed && engine.canRetryItem(item)) {
            actionChips.addView(UiKit.compactChip(
                activity, theme, "Retry",
                bg = theme.primary, border = theme.primary, fg = Color.WHITE
            ) { engine.retryFailedItem(item) })
        }
        if (localPath != null) {
            actionChips.addView(UiKit.compactChip(
                activity, theme, "Open",
                bg = theme.primarySoftBg, border = theme.primarySoftBorder, fg = theme.accent
            ) { cb.openLocalFile(localPath, item.title) })
            actionChips.addView(UiKit.compactChip(activity, theme, "Save") {
                cb.exportToDownloads(localPath, item.title)
            })
        } else if (thumbPath != null && item.category in setOf("Screenshot", "Photo")) {
            actionChips.addView(UiKit.compactChip(activity, theme, "View") {
                cb.showImagePreview(item, thumbPath, localPath)
            })
        } else if (isLink) {
            actionChips.addView(UiKit.compactChip(
                activity, theme, "Open link",
                bg = theme.primarySoftBg, border = theme.primarySoftBorder, fg = theme.accent
            ) { cb.openValidatedLink(item.title) })
        }
        if (actionChips.childCount > 0) {
            bubble.addView(actionChips)
        }

        // Single clean footer row: timestamp + status + subtle actions trigger
        val metaRow = LinearLayout(activity).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, d(4), 0, 0)
        }
        val statusSuffix = when {
            isSending -> " · Sending…"
            isAwaiting -> " · Confirming…"
            queued -> " · Queued"
            isFailed -> if (item.statusDetail?.contains("cancel", true) == true) " · Cancelled" else " · Failed"
            isSent -> " · ✓✓"
            else -> ""
        }
        val isSaved = engine.store.getPref("saved_${item.id}") == "true"
        val savedPrefix = if (isSaved) "★ " else ""
        val metaColor = when {
            isFailed -> theme.warning
            isSending || isAwaiting -> theme.accent
            isSent && !queued -> theme.success
            else -> theme.textMuted
        }
        metaRow.addView(TextView(activity).apply {
            text = "$savedPrefix${UiKit.formatTimeShort(item.arrived)}$statusSuffix"
            textSize = 10.5f
            setTextColor(metaColor)
        }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        if (!isSending && !isAwaiting) {
            metaRow.addView(TextView(activity).apply {
                text = "···"
                contentDescription = "Message actions"
                textSize = 13f
                typeface = Typeface.DEFAULT_BOLD
                setTextColor(theme.textMuted)
                setPadding(d(8), d(2), d(2), d(2))
                setOnClickListener { cb.onMessageActions(item) }
            })
        }
        bubble.addView(metaRow)

        return LinearLayout(activity).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = if (isSent) Gravity.END else Gravity.START
            val lp = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply {
                if (isSent) leftMargin = d(42) else rightMargin = d(42)
                topMargin = if (groupedWithPrev) d(2) else d(6)
                bottomMargin = d(2)
            }
            addView(bubble, lp)
        }
    }
}
