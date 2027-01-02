package dev.meldhop.app

import android.app.Activity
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
    private val onDraftChanged: (String) -> Unit,
    private val onClearStaged: () -> Unit,
    private val onOpenAttachmentMenu: () -> Unit,
    private val onOpenClipboardModal: () -> Unit,
    private val onPasteImage: (android.net.Uri, () -> Unit) -> Unit,
    private val onSendNote: (String) -> Unit
) {
    lateinit var rootView: LinearLayout
        private set
    private lateinit var feedbackView: TextView
    private lateinit var stagedRow: LinearLayout
    private lateinit var stagedLabel: TextView
    private lateinit var capsule: LinearLayout
    private lateinit var pasteBtn: ImageButton
    private lateinit var attachBtn: ImageButton
    lateinit var editText: EditText
        private set
    private lateinit var sendBtn: ImageButton
    private lateinit var currentTheme: ColorScheme
    private var waitingForReceipt = false

    fun build(theme: ColorScheme, initialDraft: String): LinearLayout {
        currentTheme = theme
        val d = { v: Int -> UiDraw.dp(activity, v) }
        rootView = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(d(Dimen.sm), d(Dimen.xs), d(Dimen.sm), d(Dimen.sm))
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

        capsule = LinearLayout(activity).apply {
            setPadding(d(3), d(3), d(3), d(3))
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
        editText = ImagePaste(activity, onPasteImage).apply {
            hint = "Message or link…"
            background = null
            setText(initialDraft)
            minLines = 1
            maxLines = 4
            minimumHeight = d(Dimen.target)
            role(Type.BodyMd)
            setPadding(d(Dimen.xs), d(Dimen.sm), d(Dimen.xs), d(Dimen.sm))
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
        pasteBtn = UiKit.iconButton(activity, theme, AppIcon.CLIPBOARD, "Review clipboard") {
            onOpenClipboardModal()
        }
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

        val target = d(if (A11yState.current.spaciousControls) 56 else Dimen.target)
        capsule.addView(attachBtn, LinearLayout.LayoutParams(target, target))
        capsule.addView(pasteBtn, LinearLayout.LayoutParams(target, target))
        capsule.addView(editText, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        capsule.addView(sendBtn, LinearLayout.LayoutParams(target, target))
        // On very narrow displays the attachment menu still provides clipboard review.
        capsule.addOnLayoutChangeListener { _, left, _, right, _, _, _, _, _ ->
            val show = right - left >= target * 3 + d(132)
            pasteBtn.visibility = if (show) View.VISIBLE else View.GONE
        }
        rootView.addView(capsule)

        applyTheme(theme, initialDraft)
        return rootView
    }

    fun applyTheme(theme: ColorScheme, currentDraft: String) {
        currentTheme = theme
        val d = { v: Int -> UiDraw.dp(activity, v) }
        capsule.background = UiDraw.card(activity, theme.surfaceContainerHigh, theme.hairline, 28)
        attachBtn.setImageDrawable(VectorIconDrawable(AppIcon.ATTACH, theme.onSurfaceVariant, d(Dimen.icon)))
        attachBtn.background = null
        pasteBtn.setImageDrawable(VectorIconDrawable(AppIcon.CLIPBOARD, theme.onSurfaceVariant, d(Dimen.icon)))
        editText.setTextColor(theme.onSurface)
        editText.setHintTextColor(theme.onSurfaceVariant)
        updateSendStyle(currentDraft)
    }

    fun updateSendStyle(draft: String) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        val enabled = !waitingForReceipt && draft.isNotBlank()
        sendBtn.isEnabled = enabled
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
        if (waitingForReceipt != awaitingNoteConfirm) {
            waitingForReceipt = awaitingNoteConfirm
            updateSendStyle(editText.text.toString())
        }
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
                        if (!sensitive && clip != null && clip.itemCount > 0 &&
                            clip.description.hasMimeType("image/*") && clip.getItemAt(0).uri != null) {
                            onPasteImage(clip.getItemAt(0).uri) {}
                            return@setItems
                        }
                        val t = if (!sensitive && clip != null && clip.itemCount > 0) {
                            clip.getItemAt(0)?.text?.toString()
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
