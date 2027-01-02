package dev.nexrelay.sender

import android.animation.ObjectAnimator
import android.animation.PropertyValuesHolder
import android.animation.StateListAnimator
import android.app.Activity
import android.app.AlertDialog
import android.content.Context
import android.content.res.Configuration
import android.graphics.Typeface
import android.graphics.drawable.Drawable
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.LayerDrawable
import android.os.Build
import android.util.TypedValue
import android.view.View
import android.view.ViewOutlineProvider
import android.view.WindowInsetsController
import android.widget.TextView
import kotlin.math.pow
import kotlin.math.roundToInt

enum class TextSizePreset(val key: String, val label: String, val scale: Float) {
    COMPACT("compact", "Compact", 0.92f),
    DEFAULT("default", "Default", 1.0f),
    LARGE("large", "Large", 1.15f),
    XL("xl", "XL", 1.30f);

    companion object {
        fun fromKey(key: String?): TextSizePreset = entries.find { it.key == key } ?: DEFAULT
    }
}

data class AccessibilityPrefs(
    val textSize: TextSizePreset = TextSizePreset.DEFAULT,
    val highContrast: Boolean = false,
    val reduceMotion: Boolean = false,
    val spaciousControls: Boolean = false,
    val alwaysShowActions: Boolean = false,
    val statusLabelsAndShapes: Boolean = true
) {
    fun encode(): String = listOf(
        textSize.key,
        if (highContrast) "1" else "0",
        if (reduceMotion) "1" else "0",
        if (spaciousControls) "1" else "0",
        if (alwaysShowActions) "1" else "0",
        if (statusLabelsAndShapes) "1" else "0"
    ).joinToString(",")

    fun save(context: Context) {
        context.getSharedPreferences("accessibility", Context.MODE_PRIVATE)
            .edit().putString(KEY, encode()).apply()
    }

    companion object {
        private const val KEY = "prefs"

        fun load(context: Context): AccessibilityPrefs {
            val raw = context.getSharedPreferences("accessibility", Context.MODE_PRIVATE)
                .getString(KEY, null)
            return decode(raw)
        }

        fun decode(raw: String?): AccessibilityPrefs {
            if (raw.isNullOrBlank()) return AccessibilityPrefs()
            val parts = raw.split(',')
            if (parts.size != 6) return AccessibilityPrefs()
            val size = TextSizePreset.entries.find { it.key == parts[0] } ?: return AccessibilityPrefs()
            fun flag(s: String): Boolean? = when (s) {
                "1" -> true
                "0" -> false
                else -> null
            }
            return AccessibilityPrefs(
                textSize = size,
                highContrast = flag(parts[1]) ?: return AccessibilityPrefs(),
                reduceMotion = flag(parts[2]) ?: return AccessibilityPrefs(),
                spaciousControls = flag(parts[3]) ?: return AccessibilityPrefs(),
                alwaysShowActions = flag(parts[4]) ?: return AccessibilityPrefs(),
                statusLabelsAndShapes = flag(parts[5]) ?: return AccessibilityPrefs()
            )
        }
    }
}

object A11yState {
    @Volatile
    var current: AccessibilityPrefs = AccessibilityPrefs()
}

enum class ThemeMode(val key: String, val label: String) {
    SYSTEM("system", "System"), LIGHT("light", "Light"), DARK("dark", "Dark");

    companion object {
        fun fromKey(key: String?) = entries.find { it.key == key } ?: SYSTEM
    }
}

data class SavedTheme(val name: String, val mode: ThemeMode, val accent: String)

data class Appearance(
    val mode: ThemeMode = ThemeMode.SYSTEM,
    val accent: String = "Cobalt",
    val saved: List<SavedTheme> = emptyList()
) {
    fun named(raw: String, index: Int? = null): Appearance {
        val name = raw.trim()
        require(name.length in 1..32 && name.none { it.isISOControl() }) { "Use 1 to 32 characters." }
        require(!name.equals("Default", true) && saved.indices.none {
            it != index && saved[it].name.equals(name, true)
        }) { "Choose a different name." }
        if (index != null) {
            return copy(saved = saved.toMutableList().apply { set(index, get(index).copy(name = name)) })
        }
        require(saved.size < LIMIT) { "Delete a theme before saving another." }
        return copy(saved = saved + SavedTheme(name, mode, accent))
    }

    // One device-local preference. Names cannot contain the newline separator.
    fun encode(): String = (listOf(SavedTheme("", mode, accent)) + saved).joinToString("\n") {
        "${it.mode.key} ${it.accent} ${it.name}"
    }

    fun save(context: Context) {
        context.getSharedPreferences("appearance", Context.MODE_PRIVATE)
            .edit().putString(KEY, encode()).apply()
    }

    companion object {
        const val LIMIT = 5
        private const val KEY = "themes"

        fun load(context: Context, legacy: String?): Appearance {
            val prefs = context.getSharedPreferences("appearance", Context.MODE_PRIVATE)
            return if (prefs.contains(KEY)) decode(prefs.all[KEY] as? String) else Appearance(ThemeMode.fromKey(legacy))
        }

        fun decode(raw: String?): Appearance {
            val rows = raw?.split('\n', limit = LIMIT + 2) ?: return Appearance()
            fun parse(row: String): SavedTheme? {
                val fields = row.split(' ', limit = 3)
                if (fields.size != 3 || !Accents.valid(fields[1])) return null
                val mode = ThemeMode.entries.find { it.key == fields[0] } ?: return null
                return SavedTheme(fields[2], mode, fields[1])
            }
            val active = parse(rows.first())?.takeIf { it.name.isEmpty() } ?: return Appearance()
            var prefs = Appearance()
            for (row in rows.drop(1)) {
                val t = parse(row) ?: continue
                prefs = runCatching { prefs.copy(mode = t.mode, accent = t.accent).named(t.name) }.getOrDefault(prefs)
            }
            return prefs.copy(mode = active.mode, accent = active.accent)
        }
    }
}

private fun rgb(value: Int) = value or (0xff shl 24)
private fun channel(c: Int, shift: Int) = (c ushr shift) and 255

internal fun luminance(c: Int): Double {
    fun linear(shift: Int): Double {
        val x = channel(c, shift) / 255.0
        return if (x <= 0.04045) x / 12.92 else ((x + 0.055) / 1.055).pow(2.4)
    }
    return 0.2126 * linear(16) + 0.7152 * linear(8) + 0.0722 * linear(0)
}

internal fun ink(c: Int) = rgb(if (luminance(c) > 0.179) 0 else 0xffffff)

private fun tone(seed: Int, min: Double, max: Double): Int {
    val end = if (luminance(seed) < min) 255 else 0
    for (step in 0..255) {
        fun mix(shift: Int) = (channel(seed, shift) * (255 - step) + end * step) / 255
        val color = rgb((mix(16) shl 16) or (mix(8) shl 8) or mix(0))
        if (luminance(color) in min..max) return color
    }
    error("Tone bands are wider than one sRGB step")
}

object Accents {
    // Light and dark primary, dark ink, action, secondary and selected tones.
    private val tones = linkedMapOf(
        "Cobalt" to intArrayOf(0x004AC6, 0xB4C5FF, 0x002A78, 0x2563EB, 0x495C95, 0xACBFFF, 0x33467E),
        "Violet" to intArrayOf(0x6128BD, 0xD3B8FF, 0x37156D, 0x804DDC, 0x584782, 0xCEBEF6, 0x50376B),
        "Teal" to intArrayOf(0x005563, 0x83DBE9, 0x003640, 0x00758A, 0x325B66, 0xA1DEEA, 0x134A58),
        "Rose" to intArrayOf(0x9B1749, 0xFFB0C8, 0x60002A, 0xC5355C, 0x77405A, 0xF7B9CE, 0x692D46),
        "Amber" to intArrayOf(0x804300, 0xFFCA82, 0x472500, 0xA45A00, 0x704C28, 0xF4CA9F, 0x5F401F),
        "Graphite" to intArrayOf(0x414C60, 0xC4CEDF, 0x263145, 0x606A7A, 0x4C5363, 0xC5CBDA, 0x414B5D),
    )
    val presets = tones.keys.toList()
    private val hex = Regex("#?[0-9a-fA-F]{6}")

    fun custom(raw: String): String {
        val input = raw.trim()
        require(hex.matches(input)) { "Enter six hex digits, such as #8054DB." }
        val value = input.removePrefix("#").uppercase()
        val c = value.toInt(16)
        require(channel(c, 8) <= channel(c, 16) || channel(c, 8) < channel(c, 0)) {
            "Green is reserved for reachability and verification."
        }
        return "#$value"
    }

    fun valid(key: String) = key in tones || runCatching { custom(key) == key }.getOrDefault(false)

    fun roles(key: String): List<Int> {
        tones[key]?.let { return it.map(::rgb) }
        val seed = rgb(custom(key).drop(1).toInt(16))
        val day = tone(seed, 0.0, 0.115)
        val night = tone(seed, 0.56, 1.0)
        return listOf(day, night, ink(night), tone(seed, 0.143, 0.174), day,
            tone(seed, 0.62, 0.78), tone(seed, 0.05, 0.09))
    }
}

// Material 3 color scheme for the existing platform Views.
class ColorScheme(val dark: Boolean, private val accent: String) {
    fun matches(other: ColorScheme) = dark == other.dark && accent == other.accent
    private fun pick(light: Int, night: Int) = rgb(if (dark) night else light)
    private val roles = Accents.roles(accent)
    val primary = if (dark) roles[1] else roles[0]
    val onPrimary = if (dark) roles[2] else ink(primary)
    val primaryContainer = roles[3]
    val onPrimaryContainer = if (primaryContainer == rgb(0x2563eb)) rgb(0xeeefff) else ink(primaryContainer)
    val secondary = if (dark) roles[1] else roles[4]
    val onSecondary = ink(secondary)
    val secondaryContainer = if (dark) roles[6] else roles[5]
    val onSecondaryContainer = pick(0x191b23, 0xeeefff)
    val surfaceContainerLowest = pick(0xffffff, 0x08090d)
    val surface = pick(0xfaf8ff, 0x0d0e12)
    val surfaceContainerLow = pick(0xf3f3fe, 0x191a20)
    val surfaceContainer = pick(0xededf9, 0x1d1e24)
    val surfaceContainerHigh = pick(0xe7e7f3, 0x2b2c32)
    val surfaceContainerHighest = pick(0xe1e2ed, 0x34353c)
    val onSurface = pick(0x191b23, 0xf4f4f7)
    val onSurfaceVariant = pick(0x434655, 0xbab9c6)
    val outline = pick(0x737686, 0x8d90a0)
    val outlineVariant = pick(0xc3c6d7, 0x434655)
    val hairline = if (A11yState.current.highContrast) outline else pick(0xd8dbe9, 0x34353c)
    val selected = pick(0xdde1ed, 0x2b3140)
    fun workspaceBackground(): Drawable {
        if (A11yState.current.highContrast) return android.graphics.drawable.ColorDrawable(surface)
        val edge = pick(0xf6f4f8, 0x0c0a0e)
        fun tint(c: Int, weight: Float): Int {
            fun part(shift: Int) = (channel(c, shift) * (1f - weight) + channel(primaryContainer, shift) * weight).roundToInt()
            return android.graphics.Color.rgb(part(16), part(8), part(0))
        }
        return GradientDrawable(GradientDrawable.Orientation.TL_BR, intArrayOf(
            tint(pick(0xe4eaf5, 0x17243b), 0.06f),
            tint(pick(0xf2f1fa, 0x1d2132), 0.075f), edge
        ))
    }
    val success = rgb(0x34d399)
    val successContainer = rgb(0x064e3b)
    val warning = rgb(0xfbbf24)
    val onWarning = rgb(0x451a03)
    val error = pick(0xba1a1a, 0xffb4ab)
    val errorContainer = pick(0xffdad6, 0x93000a)
    val onErrorContainer = pick(0x93000a, 0xffdad6)
    val scrim = 0x880c0e16.toInt()

    companion object {
        val brand = rgb(0x2563eb)
        val brandInk = rgb(0xffffff)
        val brandDetail = rgb(0x93c5fd)
        const val clear = 0

        fun resolve(context: Context, prefs: Appearance): ColorScheme {
            val dark = when (prefs.mode) {
                ThemeMode.DARK -> true
                ThemeMode.LIGHT -> false
                ThemeMode.SYSTEM -> context.resources.configuration.uiMode and
                    Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
            }
            return ColorScheme(dark, prefs.accent)
        }
    }
}

object Dimen {
    const val xs = 4
    const val sm = 8
    const val md = 12
    const val lg = 16
    const val xl = 24
    const val section = 32
    const val page = lg
    const val target = 48
    const val chip = 8
    const val bubble = 12
    const val card = 16
    const val sheet = 20
    const val full = 9999
    const val icon = 20
    const val mark = 40
    const val mediaThumb = 148
    const val attachmentPreview = 120
    const val filePreview = 140
    const val remotePreview = 176
    const val touchpad = 180
    const val modalPreview = 200
    const val browser = 320
    const val previewMax = 360
    const val nav = 64
    const val header = 56
}

object Motion {
    const val change = 100L
    const val enter = 200L
    const val exit = 150L
    val easeOut by lazy { android.view.animation.PathInterpolator(0.2f, 0f, 0f, 1f) }

    fun press(view: View) {
        if (A11yState.current.reduceMotion) {
            view.elevation = 0f
            view.stateListAnimator = null
            return
        }
        fun scale(to: Float) = ObjectAnimator.ofPropertyValuesHolder(
            view, PropertyValuesHolder.ofFloat(View.SCALE_X, to),
            PropertyValuesHolder.ofFloat(View.SCALE_Y, to)
        ).apply {
            duration = change
            interpolator = easeOut
        }
        view.elevation = 0f
        view.stateListAnimator = StateListAnimator().apply {
            addState(intArrayOf(android.R.attr.state_pressed), scale(0.97f))
            addState(intArrayOf(), scale(1f))
        }
    }
}

fun View.showSurface(show: Boolean) {
    val target = if (show) View.VISIBLE else View.GONE
    if (visibility == target) return
    if (A11yState.current.reduceMotion) {
        clearAnimation()
        visibility = target
        return
    }
    val from = if (show) 0f else 1f
    startAnimation(android.view.animation.AlphaAnimation(from, 1f - from).apply {
        duration = if (show) Motion.enter else Motion.exit
        interpolator = Motion.easeOut
    })
    visibility = target
}

private const val GROTESK = "SpaceGrotesk_600SemiBold.ttf"
private const val REGULAR = "Geist_400Regular.ttf"
private const val MEDIUM = "Geist_500Medium.ttf"

enum class Type(val file: String, val size: Int, val line: Int, val tracking: Float = 0f) {
    HeadlineLg(GROTESK, 24, 32, -0.25f),
    HeadlineMd(GROTESK, 20, 28, -0.15f),
    TitleMd(GROTESK, 16, 24),
    TitleSm("Geist_600SemiBold.ttf", 14, 20),
    BodyMd(REGULAR, 14, 22),
    BodySm(REGULAR, 12, 18, 0.1f),
    LabelLg(MEDIUM, 14, 20, 0.1f),
    LabelMd(MEDIUM, 12, 16, 0.2f),
    LabelSm(MEDIUM, 12, 16, 0.3f),
    MonoSm("SpaceMono_400Regular.ttf", 12, 16)
}

private val faces = mutableMapOf<String, Typeface>()

fun TextView.role(type: Type) {
    val scale = A11yState.current.textSize.scale
    typeface = faces.getOrPut(type.file) {
        runCatching { Typeface.createFromAsset(context.assets, type.file) }.getOrDefault(Typeface.DEFAULT)
    }
    val scaledSize = type.size * scale
    val scaledLine = type.line * scale
    setTextSize(TypedValue.COMPLEX_UNIT_SP, scaledSize)
    letterSpacing = type.tracking / scaledSize
    includeFontPadding = false
    val height = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, scaledLine, resources.displayMetrics)
    setLineSpacing((height.roundToInt() - paint.getFontMetricsInt(null)).toFloat(), 1f)
}

object UiDraw {
    fun dp(ctx: Context, v: Int): Int = (v * ctx.resources.displayMetrics.density).roundToInt()

    fun card(ctx: Context, bg: Int, stroke: Int?, radiusDp: Int = Dimen.card): GradientDrawable {
        return GradientDrawable().apply {
            setColor(bg)
            if (stroke != null) setStroke(dp(ctx, if (A11yState.current.highContrast) 2 else 1), stroke)
            cornerRadius = dp(ctx, radiusDp).toFloat()
        }
    }

    fun pill(ctx: Context, bg: Int, radiusDp: Int = Dimen.full, stroke: Int? = null) =
        card(ctx, bg, stroke, radiusDp)

    fun field(ctx: Context, theme: ColorScheme, bg: Int, radius: Int = Dimen.bubble) =
        android.graphics.drawable.StateListDrawable().apply {
            addState(intArrayOf(android.R.attr.state_focused), card(ctx, bg, theme.primary, radius))
            addState(intArrayOf(), card(ctx, bg, theme.outlineVariant, radius))
        }

    fun topBorder(ctx: Context, bg: Int, border: Int): Drawable {
        val line = GradientDrawable().apply { setColor(border) }
        val fill = GradientDrawable().apply { setColor(bg) }
        return LayerDrawable(arrayOf(line, fill)).apply {
            setLayerInset(1, 0, dp(ctx, 1), 0, 0)
        }
    }

    fun bottomBorder(ctx: Context, bg: Int, border: Int): Drawable {
        val line = GradientDrawable().apply { setColor(border) }
        val fill = GradientDrawable().apply { setColor(bg) }
        return LayerDrawable(arrayOf(line, fill)).apply {
            setLayerInset(1, 0, 0, 0, dp(ctx, 1))
        }
    }

    fun topRoundedSheet(ctx: Context, bg: Int, radiusDp: Int = Dimen.sheet): GradientDrawable {
        val r = dp(ctx, radiusDp).toFloat()
        return GradientDrawable().apply {
            setColor(bg)
            cornerRadii = floatArrayOf(r, r, r, r, 0f, 0f, 0f, 0f)
        }
    }

    fun roundedOutline(ctx: Context, radiusDp: Int): ViewOutlineProvider {
        return object : ViewOutlineProvider() {
            override fun getOutline(view: View, outline: android.graphics.Outline) {
                outline.setRoundRect(0, 0, view.width, view.height, dp(ctx, radiusDp).toFloat())
            }
        }
    }

    fun themedAlertBuilder(activity: Activity, theme: ColorScheme): AlertDialog.Builder {
        val resId = if (theme.dark) {
            android.R.style.Theme_DeviceDefault_Dialog_Alert
        } else {
            android.R.style.Theme_DeviceDefault_Light_Dialog_Alert
        }
        return AlertDialog.Builder(activity, resId)
    }

    fun styleDialog(dialog: AlertDialog, theme: ColorScheme) {
        dialog.window?.setBackgroundDrawable(card(dialog.context, theme.surfaceContainerLow, theme.outlineVariant, Dimen.card))
        dialog.getButton(AlertDialog.BUTTON_POSITIVE)?.setTextColor(theme.primary)
        dialog.getButton(AlertDialog.BUTTON_NEGATIVE)?.setTextColor(theme.onSurfaceVariant)
        dialog.getButton(AlertDialog.BUTTON_NEUTRAL)?.setTextColor(theme.primary)
    }

    fun applySystemBars(activity: Activity, theme: ColorScheme) {
        @Suppress("DEPRECATION")
        activity.window.statusBarColor = theme.surface
        @Suppress("DEPRECATION")
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            activity.window.navigationBarColor = theme.surfaceContainerLowest
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val mask = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
                WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
            val appearance = if (theme.dark) 0 else mask
            activity.window.decorView.post {
                activity.window.insetsController?.setSystemBarsAppearance(appearance, mask)
            }
        } else {
            @Suppress("DEPRECATION")
            var flags = activity.window.decorView.systemUiVisibility
            @Suppress("DEPRECATION")
            flags = if (theme.dark) {
                flags and View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR.inv()
            } else {
                flags or View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                @Suppress("DEPRECATION")
                flags = if (theme.dark) {
                    flags and View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR.inv()
                } else {
                    flags or View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR
                }
            }
            @Suppress("DEPRECATION")
            activity.window.decorView.systemUiVisibility = flags
        }
    }
}
