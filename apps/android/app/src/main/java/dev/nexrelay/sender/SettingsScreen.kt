package dev.nexrelay.sender

import android.app.Activity
import android.view.Gravity
import android.widget.HorizontalScrollView
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView

class SettingsScreen(
    private val activity: Activity,
    private val onThemeSelected: (Appearance) -> Unit
) {
    private fun edit(theme: ColorScheme, title: String, initial: String, apply: (String) -> Appearance) {
        val input = UiKit.inputField(activity, theme, title, initial) {}.apply {
            setSingleLine()
            selectAll()
        }
        val dialog = UiDraw.themedAlertBuilder(activity, theme)
            .setTitle(title)
            .setView(input)
            .setNegativeButton("Cancel", null)
            .setPositiveButton("Apply", null)
            .show()
        dialog.getButton(android.app.AlertDialog.BUTTON_POSITIVE).setOnClickListener {
            val next = try {
                apply(input.text.toString())
            } catch (error: IllegalArgumentException) {
                input.error = error.message
                return@setOnClickListener
            }
            dialog.dismiss()
            onThemeSelected(next)
        }
    }

    private fun savedThemes(theme: ColorScheme, prefs: Appearance) {
        val choices = mutableListOf("Default · System · Cobalt")
        choices.addAll(prefs.saved.map { it.name })
        if (prefs.saved.size < Appearance.LIMIT) choices.add("Save current theme")
        UiDraw.themedAlertBuilder(activity, theme)
            .setTitle("Saved themes")
            .setItems(choices.toTypedArray()) { _, selected ->
                val i = selected - 1
                when {
                    selected == 0 -> onThemeSelected(Appearance(saved = prefs.saved))
                    i == prefs.saved.size -> edit(theme, "Theme name", "") { prefs.named(it) }
                    else -> {
                        val t = prefs.saved[i]
                        UiDraw.themedAlertBuilder(activity, theme)
                            .setTitle(t.name)
                            .setItems(arrayOf("Use theme", "Rename", "Delete")) { _, action ->
                                when (action) {
                                    0 -> onThemeSelected(prefs.copy(mode = t.mode, accent = t.accent))
                                    1 -> edit(theme, "Rename theme", t.name) { prefs.named(it, i) }
                                    2 -> onThemeSelected(prefs.copy(saved = prefs.saved.filterIndexed { j, _ -> i != j }))
                                }
                            }.show()
                    }
                }
            }
            .setNegativeButton("Cancel", null)
            .show()
    }

    fun render(container: LinearLayout, theme: ColorScheme, prefs: Appearance) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        container.removeAllViews()

        // Appearance card
        container.addView(UiKit.surfaceCard(activity, theme) {
            addView(UiKit.sectionHeader(activity, theme, "Appearance"))
            val modes = LinearLayout(activity)
            for (mode in ThemeMode.entries) {
                modes.addView(UiKit.filterPill(activity, theme, mode.label, prefs.mode == mode) {
                    onThemeSelected(prefs.copy(mode = mode))
                }, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT)
                    .apply { marginEnd = d(Dimen.sm) })
            }
            addView(HorizontalScrollView(activity).apply {
                isHorizontalScrollBarEnabled = false
                addView(modes)
            })
            addView(TextView(activity).apply {
                text = "Accent · " + prefs.accent
                role(Type.LabelLg)
                setTextColor(theme.onSurface)
                setPadding(0, d(Dimen.md), 0, d(Dimen.xs))
            })
            val swatches = LinearLayout(activity)
            for (name in Accents.presets) {
                val colors = Accents.roles(name)
                val button = TextView(activity).apply {
                    Motion.press(this)
                contentDescription = name
                    isSelected = prefs.accent == name
                    role(Type.TitleSm)
                    text = if (isSelected) "✓" else ""
                    gravity = Gravity.CENTER
                    setTextColor(ink(colors[3]))
                    val inset = d(Dimen.sm)
                    background = android.graphics.drawable.InsetDrawable(
                        UiDraw.pill(activity, colors[3]), inset
                    )
                    isFocusable = true
                    setOnClickListener { onThemeSelected(prefs.copy(accent = name)) }
                }
                swatches.addView(button, LinearLayout.LayoutParams(d(Dimen.target), d(Dimen.target)))
            }
            swatches.addView(UiKit.filterPill(activity, theme, "Custom", prefs.accent.startsWith("#")) {
                val initial = prefs.accent.takeIf { it.startsWith("#") }.orEmpty()
                edit(theme, "Hex color · adjusted for contrast", initial) { prefs.copy(accent = Accents.custom(it)) }
            })
            addView(HorizontalScrollView(activity).apply {
                isHorizontalScrollBarEnabled = false
                addView(swatches)
                if (prefs.accent.startsWith("#")) post { fullScroll(android.view.View.FOCUS_RIGHT) }
            })
            addView(UiKit.secondaryButton(activity, theme, "Saved themes") {
                savedThemes(theme, prefs)
            }.apply {
                setSingleLine()
                ellipsize = android.text.TextUtils.TruncateAt.END
                gravity = Gravity.CENTER_VERTICAL or Gravity.START
                setCompoundDrawablesRelativeWithIntrinsicBounds(null, null,
                    VectorIconDrawable(AppIcon.CHEVRON_RIGHT, theme.onSurfaceVariant, d(Dimen.icon)), null)
            }, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT)
                .apply { topMargin = d(Dimen.sm) })
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(Dimen.md) })

        // Storage & Downloads card
        container.addView(UiKit.surfaceCard(activity, theme) {
            addView(UiKit.sectionHeader(
                activity, theme,
                "Storage & downloads",
                "Local history is private to this device."
            ))
            addView(TextView(activity).apply {
                text = "Saved exports folder: Downloads/MeldHop"
                role(Type.BodyMd)
                setTextColor(theme.onSurface)
                setPadding(0, d(Dimen.xs), 0, d(Dimen.xs))
            })
            addView(TextView(activity).apply {
                text = "Device · " + android.os.Build.MODEL
                role(Type.BodySm)
                setTextColor(theme.onSurfaceVariant)
            })
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(Dimen.md) })

        val addresses = NetworkStatus.inspect(activity).ipv4Addresses.map { it.substringBefore(" ") }
        if (addresses.isNotEmpty()) {
            container.addView(UiKit.surfaceCard(activity, theme) {
                addView(UiKit.sectionHeader(activity, theme, "Local IPv4"))
                addView(TextView(activity).apply {
                    text = addresses.joinToString(", ")
                    role(Type.MonoSm)
                    setTextColor(theme.onSurfaceVariant)
                })
            }, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT)
                .apply { bottomMargin = d(Dimen.md) })
        }

        // About card
        container.addView(UiKit.surfaceCard(activity, theme) {
            val brandRow = LinearLayout(activity).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
            }
            brandRow.addView(ImageView(activity).apply {
                contentDescription = "MeldHop logo"
                setImageDrawable(BrandMarkDrawable(d(Dimen.mark)))
            }, LinearLayout.LayoutParams(d(Dimen.mark), d(Dimen.mark)).apply { rightMargin = d(Dimen.md) })
            val col = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
            val appVersion = runCatching {
                @Suppress("DEPRECATION")
                activity.packageManager.getPackageInfo(activity.packageName, 0).versionName
            }.getOrNull()
            col.addView(TextView(activity).apply {
                text = appVersion?.let { "MeldHop v$it" } ?: "MeldHop"
                role(Type.TitleMd)
                setTextColor(theme.onSurface)
            })
            col.addView(TextView(activity).apply {
                text = "Your devices. One workspace."
                role(Type.BodySm)
                setTextColor(theme.onSurfaceVariant)
            })
            brandRow.addView(col, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
            addView(brandRow)

            addView(TextView(activity).apply {
                text = "Offline-first private device ecosystem using QUIC + mutual TLS 1.3. Existing pairing credentials and transfer history are preserved across upgrades."
                role(Type.BodySm)
                setTextColor(theme.onSurfaceVariant)
                setPadding(0, d(Dimen.md), 0, 0)
            })
        })
    }
}
