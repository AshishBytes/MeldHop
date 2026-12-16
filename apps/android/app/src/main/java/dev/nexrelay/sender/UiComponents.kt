package dev.nexrelay.sender

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorFilter
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.RectF
import android.graphics.Typeface
import android.graphics.drawable.Drawable
import android.text.TextUtils
import android.util.AttributeSet
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.Button
import android.widget.EditText
import android.widget.ImageButton
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.Switch
import android.widget.TextView

enum class AppTab(val label: String) {
    WORKSPACE("Workspace"),
    FILES("Files"),
    REMOTE("Remote"),
    DEVICES("Devices")
}

enum class AppIcon {
    WORKSPACE,
    FILES,
    REMOTE,
    DEVICES,
    SETTINGS,
    SEARCH,
    FILTER,
    PLUS,
    CLIPBOARD,
    SEND,
    FOLDER,
    FILE,
    CHEVRON_RIGHT
}

class BrandMarkDrawable(private val sizePx: Int) : Drawable() {
    private val bgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.parseColor("#2563EB")
        style = Paint.Style.FILL
    }
    private val strokePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.WHITE
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }
    private val accentPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.parseColor("#93C5FD")
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }

    override fun getIntrinsicWidth(): Int = sizePx
    override fun getIntrinsicHeight(): Int = sizePx

    override fun draw(canvas: Canvas) {
        val b = bounds
        val w = b.width().toFloat().takeIf { it > 0f } ?: sizePx.toFloat()
        val h = b.height().toFloat().takeIf { it > 0f } ?: sizePx.toFloat()
        val ox = b.left.toFloat()
        val oy = b.top.toFloat()
        val rect = RectF(ox, oy, ox + w, oy + h)
        canvas.drawRoundRect(rect, w * 0.24f, h * 0.24f, bgPaint)

        strokePaint.strokeWidth = (w * 0.13f).coerceAtLeast(2.2f)
        accentPaint.strokeWidth = (w * 0.13f).coerceAtLeast(2.2f)

        val pLeft = Path().apply {
            moveTo(ox + w * 0.24f, oy + h * 0.72f)
            lineTo(ox + w * 0.24f, oy + h * 0.29f)
            lineTo(ox + w * 0.50f, oy + h * 0.57f)
        }
        val pRight = Path().apply {
            moveTo(ox + w * 0.50f, oy + h * 0.57f)
            lineTo(ox + w * 0.76f, oy + h * 0.29f)
            lineTo(ox + w * 0.76f, oy + h * 0.72f)
        }
        canvas.drawPath(pLeft, strokePaint)
        canvas.drawPath(pRight, accentPaint)
    }

    override fun setAlpha(alpha: Int) { bgPaint.alpha = alpha; strokePaint.alpha = alpha }
    override fun setColorFilter(colorFilter: ColorFilter?) {
        bgPaint.colorFilter = colorFilter; strokePaint.colorFilter = colorFilter
    }
    @Deprecated("Deprecated in Java")
    override fun getOpacity(): Int = PixelFormat.TRANSLUCENT
}

class VectorIconDrawable(
    private val icon: AppIcon,
    color: Int,
    private val sizePx: Int
) : Drawable() {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        this.color = color
        style = Paint.Style.STROKE
        strokeWidth = (sizePx / 11.5f).coerceAtLeast(2f)
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }
    private val fillPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        this.color = color
        style = Paint.Style.FILL
    }

    override fun getIntrinsicWidth(): Int = sizePx
    override fun getIntrinsicHeight(): Int = sizePx

    override fun draw(canvas: Canvas) {
        val b = bounds
        val w = b.width().toFloat().takeIf { it > 0f } ?: sizePx.toFloat()
        val h = b.height().toFloat().takeIf { it > 0f } ?: sizePx.toFloat()
        val ox = b.left.toFloat()
        val oy = b.top.toFloat()
        fun sx(v: Float) = ox + v * w
        fun sy(v: Float) = oy + v * h

        when (icon) {
            AppIcon.WORKSPACE -> {
                val r = RectF(sx(0.14f), sy(0.16f), sx(0.86f), sy(0.72f))
                canvas.drawRoundRect(r, w * 0.14f, h * 0.14f, paint)
                canvas.drawLine(sx(0.28f), sy(0.38f), sx(0.72f), sy(0.38f), paint)
                canvas.drawLine(sx(0.28f), sy(0.54f), sx(0.56f), sy(0.54f), paint)
                canvas.drawLine(sx(0.28f), sy(0.72f), sx(0.24f), sy(0.86f), paint)
                canvas.drawLine(sx(0.24f), sy(0.86f), sx(0.44f), sy(0.72f), paint)
            }
            AppIcon.FILES, AppIcon.FOLDER -> {
                val body = RectF(sx(0.12f), sy(0.28f), sx(0.88f), sy(0.82f))
                canvas.drawRoundRect(body, w * 0.12f, h * 0.12f, paint)
                canvas.drawLine(sx(0.14f), sy(0.28f), sx(0.22f), sy(0.18f), paint)
                canvas.drawLine(sx(0.22f), sy(0.18f), sx(0.46f), sy(0.18f), paint)
                canvas.drawLine(sx(0.46f), sy(0.18f), sx(0.54f), sy(0.28f), paint)
            }
            AppIcon.REMOTE -> {
                val pad = RectF(sx(0.12f), sy(0.22f), sx(0.88f), sy(0.78f))
                canvas.drawRoundRect(pad, w * 0.16f, h * 0.16f, paint)
                canvas.drawLine(sx(0.28f), sy(0.50f), sx(0.46f), sy(0.50f), paint)
                canvas.drawLine(sx(0.37f), sy(0.41f), sx(0.37f), sy(0.59f), paint)
                canvas.drawCircle(sx(0.67f), sy(0.44f), w * 0.055f, fillPaint)
                canvas.drawCircle(sx(0.73f), sy(0.56f), w * 0.055f, fillPaint)
            }
            AppIcon.DEVICES -> {
                val screen = RectF(sx(0.12f), sy(0.20f), sx(0.68f), sy(0.66f))
                canvas.drawRoundRect(screen, w * 0.08f, h * 0.08f, paint)
                canvas.drawLine(sx(0.24f), sy(0.78f), sx(0.54f), sy(0.78f), paint)
                canvas.drawLine(sx(0.40f), sy(0.66f), sx(0.40f), sy(0.78f), paint)
                val phone = RectF(sx(0.60f), sy(0.36f), sx(0.88f), sy(0.84f))
                canvas.drawRoundRect(phone, w * 0.08f, h * 0.08f, paint)
            }
            AppIcon.SETTINGS -> {
                val c = w * 0.5f
                canvas.drawCircle(ox + c, oy + c, w * 0.22f, paint)
                val r1 = w * 0.31f
                val r2 = w * 0.42f
                for (i in 0 until 8) {
                    val ang = Math.PI * 2.0 * i / 8.0
                    val cos = kotlin.math.cos(ang).toFloat()
                    val sin = kotlin.math.sin(ang).toFloat()
                    canvas.drawLine(ox + c + r1 * cos, oy + c + r1 * sin, ox + c + r2 * cos, oy + c + r2 * sin, paint)
                }
            }
            AppIcon.SEARCH -> {
                canvas.drawCircle(sx(0.44f), sy(0.44f), w * 0.26f, paint)
                canvas.drawLine(sx(0.63f), sy(0.63f), sx(0.85f), sy(0.85f), paint)
            }
            AppIcon.FILTER -> {
                canvas.drawLine(sx(0.16f), sy(0.30f), sx(0.84f), sy(0.30f), paint)
                canvas.drawLine(sx(0.26f), sy(0.50f), sx(0.74f), sy(0.50f), paint)
                canvas.drawLine(sx(0.38f), sy(0.70f), sx(0.62f), sy(0.70f), paint)
            }
            AppIcon.PLUS -> {
                canvas.drawLine(sx(0.50f), sy(0.22f), sx(0.50f), sy(0.78f), paint)
                canvas.drawLine(sx(0.22f), sy(0.50f), sx(0.78f), sy(0.50f), paint)
            }
            AppIcon.CLIPBOARD -> {
                val board = RectF(sx(0.20f), sy(0.24f), sx(0.80f), sy(0.84f))
                canvas.drawRoundRect(board, w * 0.10f, h * 0.10f, paint)
                val clip = RectF(sx(0.34f), sy(0.15f), sx(0.66f), sy(0.28f))
                canvas.drawRoundRect(clip, w * 0.05f, h * 0.05f, paint)
                canvas.drawLine(sx(0.34f), sy(0.46f), sx(0.66f), sy(0.46f), paint)
                canvas.drawLine(sx(0.34f), sy(0.62f), sx(0.58f), sy(0.62f), paint)
            }
            AppIcon.SEND -> {
                val p = Path().apply {
                    moveTo(sx(0.18f), sy(0.50f))
                    lineTo(sx(0.82f), sy(0.20f))
                    lineTo(sx(0.62f), sy(0.82f))
                    lineTo(sx(0.48f), sy(0.56f))
                    close()
                }
                canvas.drawPath(p, paint)
            }
            AppIcon.FILE -> {
                val doc = RectF(sx(0.22f), sy(0.14f), sx(0.78f), sy(0.86f))
                canvas.drawRoundRect(doc, w * 0.10f, h * 0.10f, paint)
                canvas.drawLine(sx(0.34f), sy(0.40f), sx(0.66f), sy(0.40f), paint)
                canvas.drawLine(sx(0.34f), sy(0.58f), sx(0.58f), sy(0.58f), paint)
            }
            AppIcon.CHEVRON_RIGHT -> {
                canvas.drawLine(sx(0.36f), sy(0.24f), sx(0.64f), sy(0.50f), paint)
                canvas.drawLine(sx(0.64f), sy(0.50f), sx(0.36f), sy(0.76f), paint)
            }
        }
    }

    override fun setAlpha(alpha: Int) { paint.alpha = alpha; fillPaint.alpha = alpha }
    override fun setColorFilter(colorFilter: ColorFilter?) {
        paint.colorFilter = colorFilter; fillPaint.colorFilter = colorFilter
    }
    @Deprecated("Deprecated in Java")
    override fun getOpacity(): Int = PixelFormat.TRANSLUCENT
}

class UiFlowLayout(
    context: Context,
    private val hSpacing: Int,
    private val vSpacing: Int
) : ViewGroup(context) {
    constructor(context: Context, @Suppress("UNUSED_PARAMETER") attrs: AttributeSet?) : this(context, 0, 0)

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val availW = MeasureSpec.getSize(widthMeasureSpec) - paddingLeft - paddingRight
        val maxW = if (MeasureSpec.getMode(widthMeasureSpec) == MeasureSpec.UNSPECIFIED) Int.MAX_VALUE else availW
        val childWSpec = MeasureSpec.makeMeasureSpec(maxW, MeasureSpec.AT_MOST)
        val childHSpec = MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED)
        var x = 0
        var y = 0
        var rowH = 0
        var usedW = 0
        for (i in 0 until childCount) {
            val child = getChildAt(i)
            if (child.visibility == GONE) continue
            child.measure(childWSpec, childHSpec)
            val cw = child.measuredWidth
            val ch = child.measuredHeight
            if (x > 0 && x + cw > maxW) {
                usedW = maxOf(usedW, x - hSpacing)
                x = 0
                y += rowH + vSpacing
                rowH = 0
            }
            x += cw + hSpacing
            rowH = maxOf(rowH, ch)
        }
        if (x > 0) usedW = maxOf(usedW, x - hSpacing)
        val totalW = resolveSize(usedW + paddingLeft + paddingRight, widthMeasureSpec)
        val totalH = resolveSize(y + rowH + paddingTop + paddingBottom, heightMeasureSpec)
        setMeasuredDimension(totalW, totalH)
    }

    override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) {
        val maxW = r - l - paddingLeft - paddingRight
        var x = paddingLeft
        var y = paddingTop
        var rowH = 0
        for (i in 0 until childCount) {
            val child = getChildAt(i)
            if (child.visibility == GONE) continue
            val cw = child.measuredWidth
            val ch = child.measuredHeight
            if (x > paddingLeft && x - paddingLeft + cw > maxW) {
                x = paddingLeft
                y += rowH + vSpacing
                rowH = 0
            }
            child.layout(x, y, x + cw, y + ch)
            x += cw + hSpacing
            rowH = maxOf(rowH, ch)
        }
    }
}

object UiKit {
    fun surfaceCard(
        ctx: Context,
        theme: MeldTheme,
        bg: Int = theme.surface,
        stroke: Int? = theme.border,
        radiusDp: Int = 14,
        padH: Int = 14,
        padV: Int = 12,
        block: LinearLayout.() -> Unit
    ): LinearLayout {
        val d = { v: Int -> UiDraw.dp(ctx, v) }
        return LinearLayout(ctx).apply {
            orientation = LinearLayout.VERTICAL
            background = UiDraw.card(ctx, bg, stroke, radiusDp)
            setPadding(d(padH), d(padV), d(padH), d(padV))
            block()
        }
    }

    fun sectionHeader(ctx: Context, theme: MeldTheme, title: String, subtitle: String? = null): View {
        val d = { v: Int -> UiDraw.dp(ctx, v) }
        return LinearLayout(ctx).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(d(2), d(2), d(2), d(6))
            addView(TextView(ctx).apply {
                text = title
                textSize = 15f
                typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
                setTextColor(theme.textPrimary)
            })
            if (!subtitle.isNullOrBlank()) {
                addView(TextView(ctx).apply {
                    text = subtitle
                    textSize = 12.5f
                    setTextColor(theme.textMuted)
                    setPadding(0, d(2), 0, 0)
                })
            }
        }
    }

    fun badge(ctx: Context, label: String, bg: Int, fg: Int, border: Int? = null): TextView {
        val d = { v: Int -> UiDraw.dp(ctx, v) }
        return TextView(ctx).apply {
            text = label
            textSize = 11f
            setTypeface(Typeface.SANS_SERIF, Typeface.BOLD)
            setTextColor(fg)
            background = UiDraw.pill(ctx, bg, 8, border)
            setPadding(d(8), d(3), d(8), d(3))
        }
    }

    fun primaryButton(
        ctx: Context,
        theme: MeldTheme,
        label: String,
        enabled: Boolean = true,
        onClick: () -> Unit
    ): Button {
        val d = { v: Int -> UiDraw.dp(ctx, v) }
        return Button(ctx).apply {
            text = label
            isAllCaps = false
            isEnabled = enabled
            textSize = 13.5f
            typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
            setTextColor(if (enabled) Color.WHITE else theme.textMuted)
            background = UiDraw.pill(ctx, if (enabled) theme.primary else theme.disabledBg, 10)
            minimumHeight = d(48)
            minHeight = d(48)
            minWidth = 0
            stateListAnimator = null
            setPadding(d(11), d(7), d(11), d(7))
            setOnClickListener { onClick() }
        }
    }

    fun tonalButton(
        ctx: Context,
        theme: MeldTheme,
        label: String,
        enabled: Boolean = true,
        onClick: () -> Unit
    ): Button {
        val d = { v: Int -> UiDraw.dp(ctx, v) }
        return Button(ctx).apply {
            text = label
            isAllCaps = false
            isEnabled = enabled
            textSize = 13f
            typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
            setTextColor(if (enabled) theme.accent else theme.textMuted)
            background = UiDraw.card(
                ctx,
                if (enabled) theme.primarySoftBg else theme.disabledBg,
                if (enabled) theme.primarySoftBorder else null,
                10
            )
            minimumHeight = d(48)
            minHeight = d(48)
            minWidth = 0
            stateListAnimator = null
            setPadding(d(12), d(8), d(12), d(8))
            setOnClickListener { onClick() }
        }
    }

    fun secondaryButton(
        ctx: Context,
        theme: MeldTheme,
        label: String,
        bg: Int = theme.elevated,
        stroke: Int = theme.border,
        fg: Int = theme.textPrimary,
        enabled: Boolean = true,
        onClick: () -> Unit
    ): Button {
        val d = { v: Int -> UiDraw.dp(ctx, v) }
        return Button(ctx).apply {
            text = label
            isAllCaps = false
            isEnabled = enabled
            textSize = 13f
            typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
            setTextColor(if (enabled) fg else theme.textMuted)
            background = UiDraw.card(ctx, if (enabled) bg else theme.disabledBg, stroke, 10)
            minimumHeight = d(48)
            minHeight = d(48)
            minWidth = 0
            stateListAnimator = null
            setPadding(d(12), d(8), d(12), d(8))
            setOnClickListener { onClick() }
        }
    }

    fun dangerButton(ctx: Context, theme: MeldTheme, label: String, onClick: () -> Unit): Button {
        return secondaryButton(
            ctx, theme, label,
            bg = theme.errorBg,
            stroke = theme.errorBorder,
            fg = theme.error,
            onClick = onClick
        )
    }

    fun filterPill(
        ctx: Context,
        theme: MeldTheme,
        label: String,
        selected: Boolean,
        onClick: () -> Unit
    ): TextView {
        val d = { v: Int -> UiDraw.dp(ctx, v) }
        return TextView(ctx).apply {
            text = label
            minimumHeight = d(48)
            gravity = Gravity.CENTER
            textSize = 12.5f
            typeface = if (selected) Typeface.create("sans-serif-medium", Typeface.BOLD) else Typeface.SANS_SERIF
            setTextColor(if (selected) Color.WHITE else theme.textSecondary)
            background = UiDraw.pill(
                ctx,
                bg = if (selected) theme.primary else theme.surface,
                radiusDp = 18,
                stroke = if (selected) theme.primary else theme.border
            )
            setPadding(d(11), d(7), d(11), d(7))
            setOnClickListener { onClick() }
        }
    }

    fun compactChip(
        ctx: Context,
        theme: MeldTheme,
        label: String,
        bg: Int = theme.elevated,
        border: Int = theme.border,
        fg: Int = theme.textPrimary,
        onClick: () -> Unit
    ): TextView {
        val d = { v: Int -> UiDraw.dp(ctx, v) }
        return TextView(ctx).apply {
            text = label
            textSize = 12f
            typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
            setTextColor(fg)
            background = UiDraw.pill(ctx, bg, 16, border)
            setPadding(d(12), d(7), d(12), d(7))
            minimumHeight = d(48)
            gravity = Gravity.CENTER
            setOnClickListener { onClick() }
        }
    }

    fun iconButton(
        ctx: Context,
        theme: MeldTheme,
        icon: AppIcon,
        tooltip: String,
        active: Boolean = false,
        onClick: () -> Unit
    ): ImageButton {
        val d = { v: Int -> UiDraw.dp(ctx, v) }
        val tint = if (active) theme.accent else theme.textSecondary
        return ImageButton(ctx).apply {
            contentDescription = tooltip
            setImageDrawable(VectorIconDrawable(icon, tint, d(20)))
            scaleType = ImageView.ScaleType.CENTER
            background = UiDraw.pill(
                ctx,
                if (active) theme.primarySoftBg else Color.TRANSPARENT,
                12,
                if (active) theme.primarySoftBorder else null
            )
            minimumWidth = d(48)
            minimumHeight = d(48)
            setPadding(d(10), d(10), d(10), d(10))
            setOnClickListener { onClick() }
        }
    }

    fun switchRow(
        ctx: Context,
        theme: MeldTheme,
        title: String,
        subtitle: String? = null,
        checked: Boolean,
        enabled: Boolean = true,
        onToggle: (Boolean) -> Unit
    ): View {
        val d = { v: Int -> UiDraw.dp(ctx, v) }
        val row = LinearLayout(ctx).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = d(48)
            alpha = if (enabled) 1f else 0.52f
            setPadding(d(2), d(6), d(2), d(6))
        }
        val textCol = LinearLayout(ctx).apply { orientation = LinearLayout.VERTICAL }
        textCol.addView(TextView(ctx).apply {
            text = title
            textSize = 14f
            typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
            setTextColor(theme.textPrimary)
        })
        if (!subtitle.isNullOrBlank()) {
            textCol.addView(TextView(ctx).apply {
                text = subtitle
                textSize = 12f
                setTextColor(theme.textMuted)
                setPadding(0, d(2), 0, 0)
            })
        }
        val offThumb = if (theme.dark) Color.parseColor("#CBD5E1") else Color.WHITE
        val offTrack = if (theme.dark) Color.parseColor("#475569") else Color.parseColor("#CBD5E1")
        val sw = Switch(ctx).apply {
            contentDescription = title
            isChecked = checked
            isEnabled = enabled
            minimumWidth = d(48)
            minimumHeight = d(48)
            thumbTintList = ColorStateList(
                arrayOf(intArrayOf(android.R.attr.state_checked), intArrayOf()),
                intArrayOf(theme.primary, offThumb)
            )
            trackTintList = ColorStateList(
                arrayOf(intArrayOf(android.R.attr.state_checked), intArrayOf()),
                intArrayOf(theme.primarySoftBorder, offTrack)
            )
            setOnCheckedChangeListener { _, isChecked -> if (enabled) onToggle(isChecked) }
        }
        row.setOnClickListener {
            if (enabled) sw.toggle()
        }
        row.addView(textCol, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = d(12)
        })
        row.addView(sw)
        return row
    }

    fun inputField(
        ctx: Context,
        theme: MeldTheme,
        hintText: String,
        initialText: String,
        minLinesCount: Int = 1,
        bg: Int = theme.bg,
        onChanged: (String) -> Unit
    ): EditText {
        val d = { v: Int -> UiDraw.dp(ctx, v) }
        return EditText(ctx).apply {
            hint = hintText
            setText(initialText)
            minLines = minLinesCount
            maxLines = 4
            minimumHeight = d(48)
            textSize = 14f
            setTextColor(theme.textPrimary)
            setHintTextColor(theme.textMuted)
            background = UiDraw.card(ctx, bg, theme.borderStrong, 12)
            setPadding(d(12), d(10), d(12), d(10))
            addTextChangedListener(object : android.text.TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, st: Int, c: Int, a: Int) {}
                override fun onTextChanged(s: CharSequence?, st: Int, b: Int, c: Int) {}
                override fun afterTextChanged(s: android.text.Editable?) {
                    onChanged(s?.toString() ?: "")
                }
            })
        }
    }

    fun fileTypeBadge(itemTitle: String, kind: String): String {
        if (kind == "clipboard") return "CLIP"
        if (kind == "download") return "LINK"
        val lower = itemTitle.trim().lowercase()
        if (kind != "file") {
            return if (lower.startsWith("http://") || lower.startsWith("https://")) "LINK" else "NOTE"
        }
        val ext = itemTitle.substringAfterLast('.', "").uppercase().take(4)
        return if (ext.isNotEmpty() && ext != itemTitle.uppercase()) ext else "FILE"
    }

    fun formatTimeShort(arrived: String): String {
        val parts = arrived.trim().split(" ")
        if (parts.size >= 2) {
            val hms = parts[1].split(":")
            if (hms.size >= 2) {
                val h = hms[0].toIntOrNull()
                val m = hms[1]
                if (h != null) {
                    val suffix = if (h >= 12) "PM" else "AM"
                    val h12 = if (h % 12 == 0) 12 else h % 12
                    return "$h12:$m $suffix"
                }
            }
        }
        return arrived
    }

    fun clippedTitle(raw: String, maxChars: Int = 60): String =
        if (raw.length <= maxChars) raw else raw.take(maxChars - 1) + "…"

    fun ellipsizeRowTitle(view: TextView, maxLines: Int = 2) {
        view.maxLines = maxLines
        view.ellipsize = TextUtils.TruncateAt.END
    }
}
