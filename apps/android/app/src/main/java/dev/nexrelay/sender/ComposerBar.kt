package dev.nexrelay.sender

import android.app.Activity
import android.graphics.Color
import android.graphics.Typeface
import android.text.Editable
import android.text.TextWatcher
import android.view.Gravity
import android.view.View
import android.widget.EditText
import android.widget.ImageButton
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView

class ComposerBar(
    private val activity: Activity,
    private val engine: RelayEngine,
    private val onDraftChanged: (String) -> Unit,
    private val onClearStaged: () -> Unit,
    private val onOpenAttachmentMenu: () -> Unit,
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
    private lateinit var clipboardBtn: ImageButton
    private lateinit var sendBtn: ImageButton
    private var currentTheme: MeldTheme = MeldTheme.light()

    fun build(theme: MeldTheme, initialDraft: String): LinearLayout {
        currentTheme = theme
        val d = { v: Int -> UiDraw.dp(activity, v) }
        rootView = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            background = UiDraw.topBorder(activity, theme.surface, theme.border)
            setPadding(d(10), d(6), d(10), d(8))
        }

        feedbackView = TextView(activity).apply {
            textSize = 11.5f
            typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
            visibility = View.GONE
            setPadding(d(4), 0, d(4), d(4))
        }
        rootView.addView(feedbackView)

        stagedRow = LinearLayout(activity).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            visibility = View.GONE
            setPadding(d(2), 0, d(2), d(6))
        }
        stagedLabel = UiKit.badge(activity, "Shared item ready", theme.primarySoftBg, theme.accent, theme.primarySoftBorder)
        stagedRow.addView(stagedLabel)
        stagedRow.addView(View(activity), LinearLayout.LayoutParams(0, 0, 1f))
        stagedRow.addView(UiKit.compactChip(activity, theme, "Clear") { onClearStaged() })
        rootView.addView(stagedRow)

        val row = LinearLayout(activity).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }

        attachBtn = ImageButton(activity).apply {
            contentDescription = "Attach files, media, or clipboard"
            scaleType = ImageView.ScaleType.CENTER
            minimumWidth = d(48)
            minimumHeight = d(48)
            setOnClickListener { onOpenAttachmentMenu() }
        }
        editText = EditText(activity).apply {
            hint = "Message…"
            setText(initialDraft)
            minLines = 1
            maxLines = 4
            minimumHeight = d(44)
            textSize = 14.5f
            setPadding(d(14), d(9), d(14), d(9))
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
        clipboardBtn = ImageButton(activity).apply {
            contentDescription = "Share clipboard"
            scaleType = ImageView.ScaleType.CENTER
            minimumWidth = d(48)
            minimumHeight = d(48)
            setOnClickListener { onOpenClipboardModal() }
        }
        sendBtn = ImageButton(activity).apply {
            contentDescription = "Send message"
            scaleType = ImageView.ScaleType.CENTER
            minimumWidth = d(48)
            minimumHeight = d(48)
            setOnClickListener {
                val text = editText.text?.toString()?.trim().orEmpty()
                if (text.isNotEmpty()) {
                    onSendNote(text)
                }
            }
        }

        row.addView(attachBtn, LinearLayout.LayoutParams(d(48), d(48)).apply { rightMargin = d(4) })
        row.addView(editText, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = d(4)
        })
        row.addView(clipboardBtn, LinearLayout.LayoutParams(d(48), d(48)).apply { rightMargin = d(4) })
        row.addView(sendBtn, LinearLayout.LayoutParams(d(48), d(48)))
        rootView.addView(row)

        applyTheme(theme, initialDraft)
        return rootView
    }

    fun applyTheme(theme: MeldTheme, currentDraft: String) {
        currentTheme = theme
        val d = { v: Int -> UiDraw.dp(activity, v) }
        rootView.background = UiDraw.topBorder(activity, theme.surface, theme.border)
        attachBtn.setImageDrawable(VectorIconDrawable(AppIcon.PLUS, theme.textSecondary, d(21)))
        attachBtn.background = UiDraw.pill(activity, theme.elevated, 24, theme.border)
        clipboardBtn.setImageDrawable(VectorIconDrawable(AppIcon.CLIPBOARD, theme.textSecondary, d(20)))
        clipboardBtn.background = UiDraw.pill(activity, Color.TRANSPARENT, 24)
        editText.setTextColor(theme.textPrimary)
        editText.setHintTextColor(theme.textMuted)
        editText.background = UiDraw.card(activity, theme.bg, theme.borderStrong, 22)
        updateSendStyle(currentDraft)
    }

    fun updateSendStyle(draft: String) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        val enabled = draft.trim().isNotEmpty()
        sendBtn.background = UiDraw.pill(
            activity,
            if (enabled) currentTheme.primary else currentTheme.disabledBg,
            24
        )
        sendBtn.setImageDrawable(
            VectorIconDrawable(
                AppIcon.SEND,
                if (enabled) Color.WHITE else currentTheme.textMuted,
                d(20)
            )
        )
    }

    fun updateStatus(
        theme: MeldTheme,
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
                feedbackView.setTextColor(theme.accent)
                feedbackView.visibility = View.VISIBLE
            }
            System.currentTimeMillis() < clipboardSubmittedUntilMs -> {
                feedbackView.text = "Clipboard submitted"
                feedbackView.setTextColor(theme.success)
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
        theme: MeldTheme,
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
                        val t = cm?.primaryClip?.getItemAt(0)?.coerceToText(activity)?.toString()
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
