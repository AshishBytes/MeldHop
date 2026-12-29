package dev.nexrelay.sender

import android.app.Activity
import android.text.Editable
import android.text.TextWatcher
import android.view.Gravity
import android.view.View
import android.widget.EditText
import android.widget.ImageButton
import android.widget.ImageView
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.TextView

class ComposerBar(
    private val activity: Activity,
    private val engine: RelayEngine,
    private val onDraftChanged: (String) -> Unit,
    private val onClearStaged: () -> Unit,
    private val onOpenAttachmentMenu: () -> Unit,
    private val onPickFiles: () -> Unit,
    private val onOpenDownloads: () -> Unit,
    private val onOpenClipboardModal: () -> Unit,
    private val onSendNote: (String) -> Unit
) {
    lateinit var rootView: LinearLayout
        private set
    private lateinit var feedbackView: TextView
    private lateinit var stagedRow: LinearLayout
    private lateinit var stagedLabel: TextView
    private lateinit var attachBtn: ImageButton
    lateinit var editText: EditText
        private set
    private lateinit var sendBtn: ImageButton
    private lateinit var currentTheme: ColorScheme

    fun build(theme: ColorScheme, initialDraft: String): LinearLayout {
        currentTheme = theme
        val d = { v: Int -> UiDraw.dp(activity, v) }
        rootView = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            background = UiDraw.topBorder(activity, theme.surface, theme.outlineVariant)
            setPadding(d(Dimen.page), d(Dimen.sm), d(Dimen.page), d(Dimen.sm))
        }

        feedbackView = TextView(activity).apply {
            role(Type.LabelMd)
            visibility = View.GONE
            setPadding(d(Dimen.xs), 0, d(Dimen.xs), d(Dimen.xs))
        }
        rootView.addView(feedbackView)

        stagedRow = LinearLayout(activity).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            visibility = View.GONE
            setPadding(d(Dimen.xs), 0, d(Dimen.xs), d(Dimen.sm))
        }
        stagedLabel = UiKit.badge(activity, "Shared item ready", theme.surfaceContainerLow, theme.primary, theme.outlineVariant)
        stagedRow.addView(stagedLabel)
        stagedRow.addView(View(activity), LinearLayout.LayoutParams(0, 0, 1f))
        stagedRow.addView(UiKit.compactChip(activity, theme, "Clear") { onClearStaged() })
        rootView.addView(stagedRow)

        val row = LinearLayout(activity).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }

        attachBtn = ImageButton(activity).apply {
            Motion.press(this)
            contentDescription = "Attach files, media, or clipboard"
            scaleType = ImageView.ScaleType.CENTER
            minimumWidth = d(Dimen.target)
            minimumHeight = d(Dimen.target)
            setOnClickListener { onOpenAttachmentMenu() }
        }
        editText = EditText(activity).apply {
            hint = engine.peerName.takeIf { it.isNotBlank() }?.let { "Message $it…" } ?: "Message…"
            setText(initialDraft)
            minLines = 1
            maxLines = 4
            minimumHeight = d(Dimen.target)
            role(Type.BodyMd)
            setPadding(d(Dimen.lg), d(Dimen.sm), d(Dimen.lg), d(Dimen.sm))
            addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, st: Int, c: Int, a: Int) {}
                override fun onTextChanged(s: CharSequence?, st: Int, b: Int, c: Int) {}
                override fun afterTextChanged(s: Editable?) {
                    val txt = s?.toString() ?: ""
                    onDraftChanged(txt)
                    updateSendStyle(txt)
                }
            })
        }
        val shortcuts = LinearLayout(activity).apply { orientation = LinearLayout.HORIZONTAL }
        for ((title, action) in listOf(
            "Files" to onPickFiles, "Clipboard" to onOpenClipboardModal,
            "Photos" to onPickFiles, "Link" to onOpenDownloads
        )) {
            shortcuts.addView(UiKit.compactChip(activity, theme, title, onClick = action),
                LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT)
                    .apply { marginEnd = d(Dimen.sm) })
        }
        rootView.addView(HorizontalScrollView(activity).apply {
            isHorizontalScrollBarEnabled = false
            addView(shortcuts)
            setPadding(0, 0, 0, d(Dimen.sm))
        })
        sendBtn = ImageButton(activity).apply {
            Motion.press(this)
            contentDescription = "Send message"
            scaleType = ImageView.ScaleType.CENTER
            minimumWidth = d(Dimen.target)
            minimumHeight = d(Dimen.target)
            setOnClickListener {
                val text = editText.text?.toString()?.trim().orEmpty()
                if (text.isNotEmpty()) {
                    onSendNote(text)
                }
            }
        }

        row.addView(attachBtn, LinearLayout.LayoutParams(d(Dimen.target), d(Dimen.target)).apply { rightMargin = d(Dimen.xs) })
        row.addView(editText, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = d(Dimen.xs)
        })
        row.addView(sendBtn, LinearLayout.LayoutParams(d(Dimen.target), d(Dimen.target)))
        rootView.addView(row)

        applyTheme(theme, initialDraft)
        return rootView
    }

    fun applyTheme(theme: ColorScheme, currentDraft: String) {
        currentTheme = theme
        val d = { v: Int -> UiDraw.dp(activity, v) }
        rootView.background = UiDraw.topBorder(activity, theme.surface, theme.outlineVariant)
        attachBtn.setImageDrawable(VectorIconDrawable(AppIcon.PLUS, theme.onSurfaceVariant, d(Dimen.icon)))
        attachBtn.background = UiDraw.pill(activity, theme.surfaceContainer, Dimen.full, theme.outlineVariant)
        editText.setTextColor(theme.onSurface)
        editText.setHintTextColor(theme.onSurfaceVariant)
        editText.background = UiDraw.field(activity, theme, theme.surfaceContainerLow, Dimen.full)
        updateSendStyle(currentDraft)
    }

    fun updateSendStyle(draft: String) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        val enabled = draft.trim().isNotEmpty()
        sendBtn.background = UiDraw.pill(
            activity,
            if (enabled) currentTheme.primaryContainer else currentTheme.surfaceContainerHighest,
            Dimen.full
        )
        sendBtn.setImageDrawable(
            VectorIconDrawable(
                AppIcon.SEND,
                if (enabled) currentTheme.onPrimaryContainer else currentTheme.onSurfaceVariant,
                d(Dimen.icon)
            )
        )
    }

    fun updateStatus(
        theme: ColorScheme,
        visible: Boolean,
        hasStagedShare: Boolean,
        awaitingNoteConfirm: Boolean,
        clipboardSubmittedUntilMs: Long
    ) {
        rootView.visibility = if (visible) View.VISIBLE else View.GONE
        stagedRow.visibility = if (hasStagedShare) View.VISIBLE else View.GONE
        when {
            awaitingNoteConfirm -> {
                feedbackView.text = "Waiting for receiver confirmation…"
                feedbackView.setTextColor(theme.primary)
                feedbackView.visibility = View.VISIBLE
            }
            System.currentTimeMillis() < clipboardSubmittedUntilMs -> {
                feedbackView.text = "Clipboard submitted"
                feedbackView.setTextColor(theme.primary)
                feedbackView.visibility = View.VISIBLE
            }
            else -> feedbackView.visibility = View.GONE
        }
    }

    fun setDraftText(text: String) {
        editText.setText(text)
        editText.setSelection(text.length)
        updateSendStyle(text)
    }

    fun showAttachmentSheet(
        theme: ColorScheme,
        onPickFiles: () -> Unit,
        onSendClipboard: () -> Unit,
        onPasteToDraft: (String) -> Unit,
        onOpenDownloads: () -> Unit
    ) {
        val options = arrayOf(
            "Files, photos & videos",
            "Share current clipboard",
            "Paste clipboard into message",
            "Send download link"
        )
        UiDraw.themedAlertBuilder(activity, theme)
            .setTitle("Attach or share")
            .setItems(options) { _, which ->
                when (which) {
                    0 -> onPickFiles()
                    1 -> onSendClipboard()
                    2 -> {
                        val cm = activity.getSystemService(android.content.ClipboardManager::class.java)
                        val clip = cm?.primaryClip
                        val sensitive = clip?.description?.extras?.getBoolean("android.content.extra.IS_SENSITIVE", false) == true
                        val t = if (!sensitive && clip != null && clip.itemCount > 0) {
                            clip.getItemAt(0)?.coerceToText(activity)?.toString()
                        } else {
                            null
                        }
                        if (!t.isNullOrEmpty()) {
                            onPasteToDraft(t)
                        }
                    }
                    3 -> onOpenDownloads()
                }
            }
            .setNegativeButton("Cancel", null)
            .show()
    }
}
