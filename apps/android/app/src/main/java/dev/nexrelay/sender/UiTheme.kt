package dev.nexrelay.sender

import android.app.Activity
import android.app.AlertDialog
import android.content.Context
import android.content.res.Configuration
import android.graphics.Color
import android.graphics.drawable.Drawable
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.LayerDrawable
import android.os.Build
import android.view.View
import android.view.ViewOutlineProvider
import android.view.WindowInsetsController

enum class ThemeMode(val key: String, val label: String) {
    SYSTEM("system", "Follow system"),
    LIGHT("light", "Light"),
    DARK("dark", "Dark");

    companion object {
        fun fromKey(raw: String?): ThemeMode = when (raw?.lowercase()) {
            "light" -> LIGHT
            "dark" -> DARK
            else -> SYSTEM
        }
    }
}

data class MeldTheme(
    val dark: Boolean,
    val primary: Int,
    val accent: Int,
    val primarySoftBg: Int,
    val primarySoftBorder: Int,
    val bg: Int,
    val surface: Int,
    val elevated: Int,
    val textPrimary: Int,
    val textSecondary: Int,
    val textMuted: Int,
    val border: Int,
    val borderStrong: Int,
    val success: Int,
    val successBg: Int,
    val successBorder: Int,
    val warning: Int,
    val warningBg: Int,
    val warningBorder: Int,
    val error: Int,
    val errorBg: Int,
    val errorBorder: Int,
    val inBubbleBg: Int,
    val inBubbleBorder: Int,
    val outBubbleBg: Int,
    val outBubbleBorder: Int,
    val scrim: Int,
    val thumbBg: Int,
    val disabledBg: Int
) {
    companion object {
        fun light(): MeldTheme = MeldTheme(
            dark = false,
            primary = Color.parseColor("#2563EB"),
            accent = Color.parseColor("#2563EB"),
            primarySoftBg = Color.parseColor("#EFF6FF"),
            primarySoftBorder = Color.parseColor("#BFDBFE"),
            bg = Color.parseColor("#F8FAFC"),
            surface = Color.parseColor("#FFFFFF"),
            elevated = Color.parseColor("#F1F5F9"),
            textPrimary = Color.parseColor("#0F172A"),
            textSecondary = Color.parseColor("#475569"),
            textMuted = Color.parseColor("#64748B"),
            border = Color.parseColor("#E2E8F0"),
            borderStrong = Color.parseColor("#CBD5E1"),
            success = Color.parseColor("#15803D"),
            successBg = Color.parseColor("#ECFDF5"),
            successBorder = Color.parseColor("#A7F3D0"),
            warning = Color.parseColor("#B45309"),
            warningBg = Color.parseColor("#FFFBEB"),
            warningBorder = Color.parseColor("#FDE68A"),
            error = Color.parseColor("#DC2626"),
            errorBg = Color.parseColor("#FEF2F2"),
            errorBorder = Color.parseColor("#FECACA"),
            inBubbleBg = Color.parseColor("#FFFFFF"),
            inBubbleBorder = Color.parseColor("#E2E8F0"),
            outBubbleBg = Color.parseColor("#EFF6FF"),
            outBubbleBorder = Color.parseColor("#BFDBFE"),
            scrim = Color.parseColor("#660F172A"),
            thumbBg = Color.parseColor("#E5F0FC"),
            disabledBg = Color.parseColor("#E5EBF2")
        )

        fun dark(): MeldTheme = MeldTheme(
            dark = true,
            primary = Color.parseColor("#2563EB"),
            accent = Color.parseColor("#60A5FA"),
            primarySoftBg = Color.parseColor("#172554"),
            primarySoftBorder = Color.parseColor("#1E40AF"),
            bg = Color.parseColor("#0B1120"),
            surface = Color.parseColor("#111827"),
            elevated = Color.parseColor("#1E293B"),
            textPrimary = Color.parseColor("#F8FAFC"),
            textSecondary = Color.parseColor("#CBD5E1"),
            textMuted = Color.parseColor("#94A3B8"),
            border = Color.parseColor("#1E293B"),
            borderStrong = Color.parseColor("#334155"),
            success = Color.parseColor("#4ADE80"),
            successBg = Color.parseColor("#052E16"),
            successBorder = Color.parseColor("#166534"),
            warning = Color.parseColor("#FBBF24"),
            warningBg = Color.parseColor("#451A03"),
            warningBorder = Color.parseColor("#92400E"),
            error = Color.parseColor("#F87171"),
            errorBg = Color.parseColor("#450A0A"),
            errorBorder = Color.parseColor("#991B1B"),
            inBubbleBg = Color.parseColor("#111827"),
            inBubbleBorder = Color.parseColor("#1E293B"),
            outBubbleBg = Color.parseColor("#172554"),
            outBubbleBorder = Color.parseColor("#1D4ED8"),
            scrim = Color.parseColor("#99020617"),
            thumbBg = Color.parseColor("#1E293B"),
            disabledBg = Color.parseColor("#1E293B")
        )

        fun resolve(context: Context, mode: ThemeMode): MeldTheme {
            val useDark = when (mode) {
                ThemeMode.DARK -> true
                ThemeMode.LIGHT -> false
                ThemeMode.SYSTEM -> {
                    val night = context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK
                    night == Configuration.UI_MODE_NIGHT_YES
                }
            }
            return if (useDark) dark() else light()
        }
    }
}

object UiDraw {
    fun dp(ctx: Context, v: Int): Int = (v * ctx.resources.displayMetrics.density).toInt()

    fun card(ctx: Context, bg: Int, stroke: Int?, radiusDp: Int = 14): GradientDrawable {
        return GradientDrawable().apply {
            setColor(bg)
            if (stroke != null) setStroke(dp(ctx, 1), stroke)
            cornerRadius = dp(ctx, radiusDp).toFloat()
        }
    }

    fun pill(ctx: Context, bg: Int, radiusDp: Int = 20, stroke: Int? = null): GradientDrawable {
        return GradientDrawable().apply {
            setColor(bg)
            if (stroke != null) setStroke(dp(ctx, 1), stroke)
            cornerRadius = dp(ctx, radiusDp).toFloat()
        }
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

    fun topRoundedSheet(ctx: Context, bg: Int, radiusDp: Int = 22): GradientDrawable {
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

    fun themedAlertBuilder(activity: Activity, theme: MeldTheme): AlertDialog.Builder {
        val resId = if (theme.dark) {
            android.R.style.Theme_DeviceDefault_Dialog_Alert
        } else {
            android.R.style.Theme_DeviceDefault_Light_Dialog_Alert
        }
        return AlertDialog.Builder(activity, resId)
    }

    fun applySystemBars(activity: Activity, theme: MeldTheme) {
        @Suppress("DEPRECATION")
        activity.window.statusBarColor = theme.surface
        @Suppress("DEPRECATION")
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            activity.window.navigationBarColor = theme.surface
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
