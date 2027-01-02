package dev.meldhop.app

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Canvas
import android.graphics.ColorFilter
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.RectF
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
    ATTACH,
    CLIPBOARD,
    SEND,
    FOLDER,
    FILE,
    CHEVRON_RIGHT
}

class BrandMarkDrawable(private val sizePx: Int) : Drawable() {
    private val bgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = ColorScheme.brand
        style = Paint.Style.FILL
    }
    private val strokePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = ColorScheme.brandInk
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }
    private val accentPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = ColorScheme.brandDetail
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
                canvas.drawPath(Path().apply {
                    moveTo(sx(.12f), sy(.42f))
                    lineTo(sx(.5f), sy(.12f))
                    lineTo(sx(.88f), sy(.42f))
                    lineTo(sx(.88f), sy(.88f))
                    lineTo(sx(.62f), sy(.88f))
                    lineTo(sx(.62f), sy(.55f))
                    lineTo(sx(.38f), sy(.55f))
                    lineTo(sx(.38f), sy(.88f))
                    lineTo(sx(.12f), sy(.88f))
                    close()
                }, paint)
            }
            AppIcon.ATTACH -> {
                canvas.drawPath(Path().apply {
                    moveTo(sx(.88f), sy(.48f))
                    lineTo(sx(.47f), sy(.89f))
                    cubicTo(sx(.20f),sy(1.10f),sx(-.06f),sy(.76f),sx(.14f),sy(.54f))
                    lineTo(sx(.58f),sy(.10f))
                    cubicTo(sx(.76f),sy(-.06f),sx(1.02f),sy(.18f),sx(.83f),sy(.36f))
                    lineTo(sx(.39f),sy(.80f))
                    cubicTo(sx(.31f),sy(.88f),sx(.19f),sy(.75f),sx(.27f),sy(.66f))
                    lineTo(sx(.67f),sy(.26f))
                },paint)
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
                val gear = Path()
                for (i in 0 until 24) {
                    val a = Math.PI * i / 12.0
                    val r = if (i % 3 == 0) .32f else .44f
                    val x = sx(.5f + r * kotlin.math.cos(a).toFloat())
                    val y = sy(.5f + r * kotlin.math.sin(a).toFloat())
                    if (i == 0) gear.moveTo(x,y) else gear.lineTo(x,y)
                }
                gear.close()
                canvas.drawPath(gear, paint)
                canvas.drawCircle(sx(.5f), sy(.5f), w * .16f, paint)
            }
            AppIcon.SEARCH -> {
                canvas.drawCircle(sx(0.44f), sy(0.44f), w * 0.26f, paint)
                canvas.drawLine(sx(0.63f), sy(0.63f), sx(0.85f), sy(0.85f), paint)
            }
            AppIcon.FILTER -> {
                for ((x, y) in listOf(.64f to .2f, .36f to .5f, .69f to .8f)) {
                    canvas.drawLine(sx(.08f), sy(y), sx(x-.11f), sy(y), paint)
                    canvas.drawCircle(sx(x), sy(y), w*.11f, paint)
                    canvas.drawLine(sx(x+.11f), sy(y), sx(.92f), sy(y), paint)
                }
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
    private fun targetDp(): Int = if (A11yState.current.spaciousControls) 56 else Dimen.target

    fun surfaceCard(
        ctx: Context,
        theme: ColorScheme,
        bg: Int = theme.surfaceContainerLow,
        stroke: Int? = theme.hairline,
        radiusDp: Int = Dimen.card,
        padH: Int = Dimen.page,
        padV: Int = Dimen.md,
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

    // The visible segment sits inside a full-height touch target. Small phones
    // can scroll long labels horizontally at larger accessibility text sizes.
    fun segments(ctx: Context, theme: ColorScheme, labels: List<String>, selected: Int, pick: (Int) -> Unit): View {
        val d = { n: Int -> UiDraw.dp(ctx, n) }
        val row = LinearLayout(ctx).apply {
            gravity = Gravity.CENTER_VERTICAL
            setPadding(d(3), d(3), d(3), d(3))
            background = UiDraw.pill(ctx, theme.surfaceContainerLow, Dimen.full,
                if (A11yState.current.highContrast) theme.outline else null)
        }
        val scroller = android.widget.HorizontalScrollView(ctx).apply {
            isHorizontalScrollBarEnabled = false
            isFillViewport = true
            addView(row)
        }
        labels.forEachIndexed { i, title ->
            val chosen = i == selected
            val item = TextView(ctx).apply {
                role(if (chosen) Type.TitleSm else Type.LabelLg)
                text = title
                gravity = Gravity.CENTER
                setTextColor(if (chosen) theme.onSurface else theme.onSurfaceVariant)
                isSelected = chosen
                isFocusable = true
                minimumHeight = d(targetDp())
                setPadding(d(10), d(4), d(10), d(4))
                if (chosen) background = android.graphics.drawable.InsetDrawable(
                    UiDraw.pill(ctx, theme.selected, Dimen.full), d(1), d(5), d(1), d(5))
                Motion.press(this)
                setOnClickListener { if (!chosen) pick(i) }
            }
            row.addView(item, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
            if (chosen) item.post {
                scroller.scrollTo((item.left - (scroller.width - item.width) / 2).coerceAtLeast(0), 0)
            }
        }
        return scroller
    }

    fun sectionHeader(ctx: Context, theme: ColorScheme, title: String, subtitle: String? = null): View {
        val d = { v: Int -> UiDraw.dp(ctx, v) }
        return LinearLayout(ctx).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(d(Dimen.xs), d(Dimen.xs), d(Dimen.xs), d(Dimen.sm))
            addView(TextView(ctx).apply {
                text = title
                role(Type.TitleMd)
                setTextColor(theme.onSurface)
            })
            if (!subtitle.isNullOrBlank()) {
                addView(TextView(ctx).apply {
                    text = subtitle
                    role(Type.BodySm)
                    setTextColor(theme.onSurfaceVariant)
                    setPadding(0, d(Dimen.xs), 0, 0)
                })
            }
        }
    }

    fun badge(ctx: Context, label: String, bg: Int, fg: Int, border: Int? = null): TextView {
        val d = { v: Int -> UiDraw.dp(ctx, v) }
        return TextView(ctx).apply {
            text = label
            role(Type.LabelMd)
            setTextColor(fg)
            maxLines = 1
            isSingleLine = true
            ellipsize = TextUtils.TruncateAt.END
            background = UiDraw.pill(ctx, bg, Dimen.full, border)
            setPadding(d(Dimen.sm), d(Dimen.xs), d(Dimen.sm), d(Dimen.xs))
        }
    }

    fun primaryButton(
        ctx: Context,
        theme: ColorScheme,
        label: String,
        enabled: Boolean = true,
        onClick: () -> Unit
    ): Button {
        val d = { v: Int -> UiDraw.dp(ctx, v) }
        return Button(ctx).apply {
            text = label
            isAllCaps = false
            isEnabled = enabled
            role(Type.LabelLg)
            setTextColor(if (enabled) theme.onPrimaryContainer else theme.onSurfaceVariant)
            background = UiDraw.pill(ctx, if (enabled) theme.primaryContainer else theme.surfaceContainerHighest, Dimen.full)
            minimumHeight = d(targetDp())
            minHeight = d(targetDp())
            minWidth = 0
            setPadding(d(Dimen.md), d(Dimen.sm), d(Dimen.md), d(Dimen.sm))
            minimumWidth = d(Dimen.target)
            isFocusable = true
            Motion.press(this)
            setOnClickListener { onClick() }
        }
    }

    fun tonalButton(
        ctx: Context,
        theme: ColorScheme,
        label: String,
        enabled: Boolean = true,
        onClick: () -> Unit
    ): Button {
        val d = { v: Int -> UiDraw.dp(ctx, v) }
        return Button(ctx).apply {
            text = label
            isAllCaps = false
            isEnabled = enabled
            role(Type.LabelLg)
            setTextColor(if (enabled) theme.onSecondaryContainer else theme.onSurfaceVariant)
            background = UiDraw.card(
                ctx,
                if (enabled) theme.secondaryContainer else theme.surfaceContainerHighest,
                if (enabled) theme.outlineVariant else null,
                Dimen.chip
            )
            minimumHeight = d(targetDp())
            minHeight = d(targetDp())
            minWidth = 0
            setPadding(d(Dimen.md), d(Dimen.sm), d(Dimen.md), d(Dimen.sm))
            minimumWidth = d(Dimen.target)
            isFocusable = true
            Motion.press(this)
            setOnClickListener { onClick() }
        }
    }

    fun secondaryButton(
        ctx: Context,
        theme: ColorScheme,
        label: String,
        bg: Int = theme.surfaceContainerLow,
        stroke: Int = theme.outlineVariant,
        fg: Int = theme.onSurface,
        enabled: Boolean = true,
        onClick: () -> Unit
    ): Button {
        val d = { v: Int -> UiDraw.dp(ctx, v) }
        return Button(ctx).apply {
            text = label
            isAllCaps = false
            isEnabled = enabled
            role(Type.LabelLg)
            setTextColor(if (enabled) fg else theme.onSurfaceVariant)
            background = UiDraw.card(ctx, if (enabled) bg else theme.surfaceContainerHighest, stroke, Dimen.bubble)
            minimumHeight = d(targetDp())
            minHeight = d(targetDp())
            minWidth = 0
            setPadding(d(Dimen.md), d(Dimen.sm), d(Dimen.md), d(Dimen.sm))
            minimumWidth = d(Dimen.target)
            isFocusable = true
            Motion.press(this)
            setOnClickListener { onClick() }
        }
    }

    fun dangerButton(ctx: Context, theme: ColorScheme, label: String, onClick: () -> Unit): Button {
        return secondaryButton(
            ctx, theme, label,
            bg = theme.errorContainer,
            stroke = theme.outlineVariant,
            fg = theme.onErrorContainer,
            onClick = onClick
        )
    }

    fun styleFilterPill(view: TextView, theme: ColorScheme, selected: Boolean) {
        view.isSelected = selected
        view.setTextColor(if (selected) theme.onPrimaryContainer else theme.onSurfaceVariant)
        view.background = UiDraw.pill(view.context,
            if (selected) theme.primaryContainer else theme.surfaceContainerLow,
            Dimen.chip, theme.outlineVariant)
    }

    fun filterPill(
        ctx: Context,
        theme: ColorScheme,
        label: String,
        selected: Boolean,
        onClick: () -> Unit
    ): TextView {
        val d = { v: Int -> UiDraw.dp(ctx, v) }
        return TextView(ctx).apply {
            text = label
            setSingleLine()
            isSelected = selected
            minimumHeight = d(targetDp())
            gravity = Gravity.CENTER
            role(Type.LabelMd)
            styleFilterPill(this, theme, selected)
            setPadding(d(Dimen.md), d(Dimen.sm), d(Dimen.md), d(Dimen.sm))
            minimumWidth = d(Dimen.target)
            isFocusable = true
            Motion.press(this)
            setOnClickListener { onClick() }
        }
    }

    fun compactChip(
        ctx: Context,
        theme: ColorScheme,
        label: String,
        bg: Int = theme.surfaceContainerLow,
        border: Int = theme.outlineVariant,
        fg: Int = theme.onSurface,
        onClick: () -> Unit
    ): TextView {
        val d = { v: Int -> UiDraw.dp(ctx, v) }
        return TextView(ctx).apply {
            text = label
            role(Type.LabelMd)
            setTextColor(fg)
            maxLines = 1
            isSingleLine = true
            ellipsize = TextUtils.TruncateAt.END
            background = UiDraw.card(ctx, bg, border, Dimen.chip)
            setPadding(d(Dimen.md), d(Dimen.sm), d(Dimen.md), d(Dimen.sm))
            minimumHeight = d(targetDp())
            gravity = Gravity.CENTER
            minimumWidth = d(Dimen.target)
            isFocusable = true
            Motion.press(this)
            setOnClickListener { onClick() }
        }
    }

    fun iconButton(
        ctx: Context,
        theme: ColorScheme,
        icon: AppIcon,
        tooltip: String,
        active: Boolean = false,
        onClick: () -> Unit
    ): ImageButton {
        val d = { v: Int -> UiDraw.dp(ctx, v) }
        val tint = if (active) theme.primary else theme.onSurfaceVariant
        return ImageButton(ctx).apply {
            contentDescription = tooltip
            setImageDrawable(VectorIconDrawable(icon, tint, d(Dimen.icon)))
            scaleType = ImageView.ScaleType.CENTER
            background = UiDraw.pill(
                ctx,
                if (active) theme.surfaceContainerLow else ColorScheme.clear,
                Dimen.chip,
                if (active) theme.outlineVariant else null
            )
            minimumHeight = d(Dimen.target)
            setPadding(d(Dimen.md), d(Dimen.md), d(Dimen.md), d(Dimen.md))
            minimumWidth = d(Dimen.target)
            isFocusable = true
            Motion.press(this)
            setOnClickListener { onClick() }
        }
    }

    fun switchRow(
        ctx: Context,
        theme: ColorScheme,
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
            minimumHeight = d(targetDp())
            isEnabled = enabled
            setPadding(d(Dimen.xs), d(Dimen.sm), d(Dimen.xs), d(Dimen.sm))
        }
        val label = TextView(ctx).apply {
            text = title
            role(Type.BodyMd)
            setSingleLine()
            ellipsize = TextUtils.TruncateAt.END
            setTextColor(if (enabled) theme.onSurface else theme.onSurfaceVariant)
        }
        val sw = Switch(ctx).apply {
            contentDescription = listOfNotNull(title, subtitle).joinToString(". ")
            isChecked = checked
            isEnabled = enabled
            minimumWidth = d(Dimen.target)
            minimumHeight = d(Dimen.target)
            thumbTintList = ColorStateList(
                arrayOf(intArrayOf(android.R.attr.state_checked), intArrayOf()),
                intArrayOf(theme.onPrimaryContainer, theme.onSurfaceVariant)
            )
            trackTintList = ColorStateList(
                arrayOf(intArrayOf(android.R.attr.state_checked), intArrayOf()),
                intArrayOf(theme.primaryContainer, theme.surfaceContainer)
            )
            setOnCheckedChangeListener { _, isChecked -> if (enabled) onToggle(isChecked) }
        }
        Motion.press(sw)
        row.setOnClickListener {
            if (enabled) sw.toggle()
        }
        row.addView(label, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = d(Dimen.md)
        })
        row.addView(sw)
        return row
    }

    fun inputField(
        ctx: Context,
        theme: ColorScheme,
        hintText: String,
        initialText: String,
        minLinesCount: Int = 1,
        bg: Int = theme.surface,
        onChanged: (String) -> Unit
    ): EditText {
        val d = { v: Int -> UiDraw.dp(ctx, v) }
        return EditText(ctx).apply {
            hint = hintText
            setText(initialText)
            minLines = minLinesCount
            maxLines = 4
            minimumHeight = d(Dimen.target)
            role(Type.BodyMd)
            setTextColor(theme.onSurface)
            setHintTextColor(theme.onSurfaceVariant)
            background = UiDraw.field(ctx, theme, bg)
            setPadding(d(Dimen.md), d(Dimen.md), d(Dimen.md), d(Dimen.md))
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
