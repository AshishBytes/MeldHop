package dev.nexrelay.sender

import android.app.Activity
import android.graphics.Bitmap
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
    val onOpenWebDrop: () -> Unit,
    val onReviewClipboard: () -> Unit,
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

    var section = 0
    var searchEdit: EditText? = null
        private set
    private var timelineHost: LinearLayout? = null

    fun render(
        container: LinearLayout,
        theme: ColorScheme,
        searchQuery: String,
        selectedCategory: String,
        searchExpanded: Boolean,
        filtersExpanded: Boolean
    ) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        container.removeAllViews()
        searchEdit = null

        if (engine.peerJson == null && !searchExpanded && !filtersExpanded) {
            container.addView(UiKit.surfaceCard(activity, theme) {
                addView(TextView(activity).apply {
                    text = "Connect another device"
                    role(Type.TitleMd)
                    setTextColor(theme.onSurface)
                })
                addView(TextView(activity).apply {
                    text = "Send via a browser link (no app needed on the other device), or pair your Windows PC once."
                    role(Type.BodyMd)
                    setTextColor(theme.onSurfaceVariant)
                    setPadding(0, d(Dimen.sm), 0, d(Dimen.md))
                })
                addView(UiFlowLayout(activity, d(Dimen.sm), d(Dimen.sm)).apply {
                    addView(UiKit.primaryButton(activity, theme, "Pair Windows PC") { cb.onOpenDevices() })
                    addView(UiKit.tonalButton(activity, theme, "Browser link (no app)") { cb.onOpenWebDrop() })
                })
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(Dimen.md) })
        }

        if (searchExpanded) {
            val edit = EditText(activity).apply {
                hint = "Search messages, files, links…"
                setText(searchQuery)
                setSelection(text.length)
                minLines = 1
                minimumHeight = d(Dimen.target)
                role(Type.BodyMd)
                setTextColor(theme.onSurface)
                setHintTextColor(theme.onSurfaceVariant)
                background = UiDraw.card(activity, theme.surface, theme.outlineVariant, Dimen.card)
                setPadding(d(Dimen.lg), d(Dimen.md), d(Dimen.lg), d(Dimen.md))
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
            ).apply { bottomMargin = d(Dimen.sm) })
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
                        bg = theme.surfaceContainerLow,
                        border = theme.outlineVariant,
                        fg = theme.primary
                    ) { cb.onChooseChat() },
                    LinearLayout.LayoutParams(
                        LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT
                    ).apply { rightMargin = d(Dimen.sm) }
                )
            }
            if (filtersExpanded) {
                for (cat in if (section == 1) listOf("All", "Saved") else categories) {
                    val chip = UiKit.filterPill(activity, theme, cat, selectedCategory == cat) {
                        cb.onCategoryChanged(cat)
                    }
                    chipRow.addView(chip, LinearLayout.LayoutParams(
                        LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT
                    ).apply { rightMargin = d(Dimen.sm) })
                }
            }
            chipScroll.addView(chipRow)
            container.addView(chipScroll, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(Dimen.sm) })
        }

        if (section == 1 && engine.peerJson != null) {
            container.addView(UiKit.tonalButton(activity, theme, "Review clipboard") { cb.onReviewClipboard() })
        }
        val host = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
        timelineHost = host
        container.addView(host)
        refreshTimelineOnly(theme, searchQuery, selectedCategory)
    }

    fun refreshTimelineOnly(theme: ColorScheme, searchQuery: String, selectedCategory: String) {
        val host = timelineHost ?: return
        val d = { v: Int -> UiDraw.dp(activity, v) }
        host.removeAllViews()

        val q = searchQuery.trim().lowercase()
        val allItems = engine.store.listInbox()
        val filtered = allItems.filter { item ->
            if (engine.store.getPref("hidden_${item.id}") == "true") return@filter false
            if (section == 1 && item.category != "Clipboard" && item.kind != "clipboard") return@filter false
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
            host.addView(UiKit.surfaceCard(activity, theme) {
                addView(TextView(activity).apply {
                    text = when {
                        q.isNotEmpty() || selectedCategory != "All" -> "No messages match this filter."
                        section == 1 -> "Clipboard items you share or receive appear here."
                        section == 2 -> "Your most recent transfers will appear here."
                        else -> "Write a message or use the paperclip to choose files."
                    }
                    role(Type.BodyMd)
                    setTextColor(theme.onSurfaceVariant)
                })
            })
            return
        }

        val pinned = filtered.filter { engine.store.getPref("pinned_${it.id}") == "true" }
        if (pinned.isNotEmpty()) {
            val latestPin = pinned.first()
            host.addView(UiKit.surfaceCard(
                activity, theme,
                bg = theme.surfaceContainerLow,
                stroke = theme.outlineVariant,
                radiusDp = Dimen.bubble,
                padH = Dimen.md,
                padV = Dimen.sm
            ) {
                addView(TextView(activity).apply {
                    text = "Pinned · ${UiKit.clippedTitle(latestPin.title, 70)}"
                    role(Type.LabelMd)
                    setTextColor(theme.primary)
                    maxLines = 1
                    ellipsize = TextUtils.TruncateAt.END
                })
                minimumHeight = d(Dimen.target)
                setOnClickListener { cb.onMessageActions(latestPin) }
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(Dimen.md) })
        }

        // Chronological chat flow (oldest top -> newest near composer)
        val chronological = if (section == 2) filtered.sortedByDescending { it.id } else filtered.sortedBy { it.id }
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
                    setPadding(0, d(Dimen.sm), 0, d(Dimen.sm))
                }
                pillWrap.addView(TextView(activity).apply {
                    text = dateLabel
                    role(Type.LabelMd)
                    setTextColor(theme.onSurfaceVariant)
                    background = UiDraw.pill(activity, theme.surfaceContainer, Dimen.full, theme.outlineVariant)
                    setPadding(d(Dimen.md), d(Dimen.xs), d(Dimen.md), d(Dimen.xs))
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
        theme: ColorScheme,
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

        val fileCard = item.kind == "file" || item.category in setOf("Screenshot", "Photo", "Document", "Video")
        val bubbleBg = when {
            isFailed -> theme.errorContainer
            fileCard -> theme.surfaceContainerLow
            isSent -> theme.primaryContainer
            else -> theme.surfaceContainerLow
        }
        val body = when {
            isFailed -> theme.onErrorContainer
            fileCard -> theme.onSurface
            isSent -> theme.onPrimaryContainer
            else -> theme.onSurface
        }
        val detail = if ((isSent && !fileCard) || isFailed) body else theme.onSurfaceVariant
        val link = if (isSent || isFailed) body else theme.primary

        val proportion = if (fileCard) .93f else .86f
        val bubble = object : LinearLayout(activity) {
            override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
                val mode = View.MeasureSpec.getMode(widthMeasureSpec)
                val size = View.MeasureSpec.getSize(widthMeasureSpec)
                val maxBubbleWidth = if (mode == View.MeasureSpec.UNSPECIFIED) d(520)
                    else (size * proportion).toInt().coerceAtMost(d(520))
                val capped = if (mode == View.MeasureSpec.UNSPECIFIED || size > maxBubbleWidth) {
                    View.MeasureSpec.makeMeasureSpec(maxBubbleWidth, View.MeasureSpec.AT_MOST)
                } else {
                    widthMeasureSpec
                }
                super.onMeasure(capped, heightMeasureSpec)
            }
        }.apply {
            orientation = LinearLayout.VERTICAL
            minimumWidth = d(104)
            val stroke = when {
                A11yState.current.highContrast -> theme.outline
                isSent && fileCard -> theme.secondaryContainer
                isSent -> null
                else -> theme.hairline
            }
            background = UiDraw.card(activity, bubbleBg, stroke, 14)
            setPadding(d(Dimen.md), d(Dimen.sm), d(Dimen.md), d(Dimen.sm))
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
                    background = UiDraw.card(activity, theme.surfaceContainer, theme.outlineVariant, Dimen.bubble)
                    setPadding(d(Dimen.xs), d(Dimen.xs), d(Dimen.xs), d(Dimen.xs))
                }
                frame.addView(ImageView(activity).apply {
                    contentDescription = item.title
                    setImageBitmap(bmp)
                    scaleType = ImageView.ScaleType.CENTER_CROP
                    clipToOutline = true
                    outlineProvider = UiDraw.roundedOutline(activity, Dimen.bubble)
                    setOnClickListener { cb.showImagePreview(item, thumbPath, localPath) }
                }, FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, d(Dimen.mediaThumb)))
                bubble.addView(frame, LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { bottomMargin = d(Dimen.sm) })
            }
            bubble.addView(TextView(activity).apply {
                text = item.title
                role(Type.TitleSm)
                setTextColor(body)
                maxLines = 2
                ellipsize = TextUtils.TruncateAt.END
            })
        } else if (item.kind == "file") {
            val row = LinearLayout(activity).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
            }
            row.addView(ImageView(activity).apply {
                setImageDrawable(VectorIconDrawable(AppIcon.FILE, theme.primary, d(22)))
                scaleType = ImageView.ScaleType.CENTER
                background = UiDraw.card(activity, theme.surfaceContainerHigh, null, Dimen.chip)
            }, LinearLayout.LayoutParams(d(Dimen.mark), d(Dimen.mark)).apply { rightMargin = d(Dimen.md) })
            val col = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
            col.addView(TextView(activity).apply {
                text = item.title
                role(Type.TitleSm)
                setTextColor(body)
                maxLines = 2
                ellipsize = TextUtils.TruncateAt.END
            })
            item.sizeBytes?.let { sz ->
                col.addView(TextView(activity).apply {
                    text = engine.formatBytes(sz)
                    role(Type.BodySm)
                    setTextColor(detail)
                })
            }
            row.addView(col, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
            bubble.addView(row)
        } else {
            if (item.kind == "clipboard") {
                bubble.addView(
                    UiKit.badge(activity, "Clipboard", theme.surfaceContainerLow, theme.primary, theme.outlineVariant),
                    LinearLayout.LayoutParams(
                        LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT
                    ).apply { bottomMargin = d(Dimen.xs) }
                )
            }
            bubble.addView(TextView(activity).apply {
                role(Type.BodyMd)
                setTextColor(if (isLink) link else body)
                if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.Q) {
                    breakStrategy = android.graphics.text.LineBreaker.BREAK_STRATEGY_SIMPLE
                }
                if (isLink) {
                    text = item.title
                    maxLines = 4
                    ellipsize = TextUtils.TruncateAt.END
                    paintFlags = paintFlags or android.graphics.Paint.UNDERLINE_TEXT_FLAG
                    setOnClickListener { cb.openValidatedLink(item.title) }
                } else {
                    autoLinkMask = Linkify.WEB_URLS
                    linksClickable = true
                    setLinkTextColor(link)
                    text = item.title
                }
            })
        }

        // Progress indicator or failure note
        if (isSending || isAwaiting) {
            val bar = ProgressBar(activity, null, android.R.attr.progressBarStyleHorizontal).apply {
                max = 100
                visibility = if (isAwaiting || engine.activeTotal <= 0L) View.GONE else View.VISIBLE
                progressTintList = android.content.res.ColorStateList.valueOf(link)
                progress = if (engine.activeTotal > 0L) {
                    ((engine.activeTransferred * 100L) / engine.activeTotal).toInt().coerceIn(0, 100)
                } else 0
            }
            bubble.addView(bar, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, d(Dimen.xs)
            ).apply { topMargin = d(Dimen.sm) })
            if (isAwaiting) {
                bubble.addView(TextView(activity).apply {
                    text = "Confirming receipt on $peer…"
                    role(Type.BodySm)
                    setTextColor(detail)
                    setPadding(0, d(Dimen.xs), 0, 0)
                })
            }
        } else if (isFailed && !item.statusDetail.isNullOrBlank()) {
            bubble.addView(TextView(activity).apply {
                text = item.statusDetail
                role(Type.BodySm)
                setTextColor(body)
                setPadding(0, d(Dimen.xs), 0, 0)
            })
        }

        // Inline action chips only when directly needed
        val actionChips = UiFlowLayout(activity, d(Dimen.sm), d(Dimen.sm)).apply {
            setPadding(0, d(Dimen.sm), 0, 0)
        }
        if (queued) {
            actionChips.addView(UiKit.compactChip(activity, theme, "Cancel") {
                engine.cancelQueued(item.id)
            })
        }
        if (isFailed && engine.canRetryItem(item)) {
            actionChips.addView(UiKit.compactChip(
                activity, theme, "Retry",
                bg = theme.primaryContainer, border = theme.primaryContainer, fg = theme.onPrimaryContainer
            ) { engine.retryFailedItem(item) })
        }
        if (localPath != null) {
            actionChips.addView(UiKit.compactChip(
                activity, theme, "Open",
                bg = theme.surfaceContainerLow, border = theme.outlineVariant, fg = theme.primary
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
                bg = theme.surfaceContainerLow, border = theme.outlineVariant, fg = theme.primary
            ) { cb.openValidatedLink(item.title) })
        }
        if (actionChips.childCount > 0) {
            bubble.addView(actionChips)
        }

        // Single clean footer row: timestamp + status + subtle actions trigger
        val metaRow = LinearLayout(activity).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, d(Dimen.xs), 0, 0)
        }
        val statusSuffix = when {
            isSending -> " · Sending…"
            isAwaiting -> " · Confirming…"
            queued -> " · Queued"
            isFailed -> if (item.statusDetail?.contains("cancel", true) == true) " · Cancelled" else " · Failed"
            isSent && item.receipt in setOf("delivered", "confirmed") -> " · Delivered"
            else -> ""
        }
        val isSaved = engine.store.getPref("saved_${item.id}") == "true"
        val savedPrefix = if (isSaved) "Saved · " else ""
        metaRow.addView(TextView(activity).apply {
            text = "$savedPrefix${UiKit.formatTimeShort(item.arrived)}$statusSuffix"
            role(Type.BodySm)
            setTextColor(detail)
            maxLines = 1
            isSingleLine = true
            ellipsize = TextUtils.TruncateAt.END
        }, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT))
        if (!isSending && !isAwaiting && A11yState.current.alwaysShowActions) {
            metaRow.addView(View(activity), LinearLayout.LayoutParams(d(Dimen.sm), 1))
            metaRow.addView(TextView(activity).apply {
                text = "···"
                contentDescription = "Message actions"
                role(Type.LabelLg)
                setTextColor(detail)
                minimumHeight = d(Dimen.target)
                minimumWidth = d(Dimen.target)
                gravity = Gravity.CENTER
                setOnClickListener { cb.onMessageActions(item) }
            })
        }
        if (!isSending && !isAwaiting && !A11yState.current.alwaysShowActions) {
            bubble.minimumHeight = d(Dimen.target)
            bubble.setOnClickListener { cb.onMessageActions(item) }
        }
        bubble.addView(metaRow)

        return LinearLayout(activity).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = if (isSent) Gravity.END else Gravity.START
            val lp = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply {
                topMargin = if (groupedWithPrev) d(Dimen.xs) else d(Dimen.sm)
                bottomMargin = d(Dimen.xs)
            }
            addView(bubble, lp)
        }
    }
}
