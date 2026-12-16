package dev.nexrelay.sender

import android.app.Activity
import android.graphics.Typeface
import android.view.Gravity
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView

class SettingsScreen(
    private val activity: Activity,
    private val engine: RelayEngine,
    private val onThemeSelected: (ThemeMode) -> Unit
) {
    fun render(container: LinearLayout, theme: MeldTheme, activeMode: ThemeMode) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        container.removeAllViews()

        // Appearance card
        container.addView(UiKit.surfaceCard(activity, theme, radiusDp = 16) {
            addView(UiKit.sectionHeader(
                activity, theme,
                "Appearance",
                "Choose Light, Dark, or Follow Android system theme."
            ))
            val row = UiFlowLayout(activity, d(8), d(8))
            for (mode in ThemeMode.values()) {
                row.addView(UiKit.filterPill(activity, theme, mode.label, activeMode == mode) {
                    engine.store.setPref("theme_mode", mode.key)
                    onThemeSelected(mode)
                })
            }
            addView(row)
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(12) })

        // Storage & Downloads card
        container.addView(UiKit.surfaceCard(activity, theme, radiusDp = 16) {
            addView(UiKit.sectionHeader(
                activity, theme,
                "Storage & downloads",
                "Local history is private to this device."
            ))
            addView(TextView(activity).apply {
                text = "Saved exports folder: Downloads/MeldHop"
                textSize = 13f
                setTextColor(theme.textPrimary)
                setPadding(0, d(2), 0, d(4))
            })
            addView(TextView(activity).apply {
                text = "Active database: ${activity.getDatabasePath("meldhop.sqlite3").name}"
                textSize = 12f
                setTextColor(theme.textMuted)
            })
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(12) })

        // About card
        container.addView(UiKit.surfaceCard(activity, theme, radiusDp = 16) {
            val brandRow = LinearLayout(activity).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
            }
            brandRow.addView(ImageView(activity).apply {
                contentDescription = "MeldHop logo"
                setImageDrawable(BrandMarkDrawable(d(40)))
            }, LinearLayout.LayoutParams(d(40), d(40)).apply { rightMargin = d(12) })
            val col = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
            val appVersion = runCatching {
                @Suppress("DEPRECATION")
                activity.packageManager.getPackageInfo(activity.packageName, 0).versionName
            }.getOrNull() ?: "0.2.0"
            col.addView(TextView(activity).apply {
                text = "MeldHop v$appVersion"
                textSize = 15.5f
                typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
                setTextColor(theme.textPrimary)
            })
            col.addView(TextView(activity).apply {
                text = "Your devices. One workspace."
                textSize = 12.5f
                setTextColor(theme.textMuted)
            })
            brandRow.addView(col, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
            addView(brandRow)

            addView(TextView(activity).apply {
                text = "Offline-first private device ecosystem using QUIC + mutual TLS 1.3. Existing pairing credentials and transfer history are preserved across upgrades."
                textSize = 12.5f
                setTextColor(theme.textSecondary)
                setPadding(0, d(10), 0, 0)
            })
        })
    }
}
