package dev.meldhop.app

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.EditText
import android.widget.HorizontalScrollView
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView

class SettingsScreen(
    private val activity: Activity,
    private val onThemeSelected: (Appearance) -> Unit,
    private val updater: AppUpdater? = null,
    private val onA11yChanged: (AccessibilityPrefs) -> Unit = {},
    private val onQuickAction: (QuickAction) -> Unit = {},
    private val onOpenAccessibilityChanged: (Boolean) -> Unit = {},
    private val onLocalSendChanged: () -> Unit = {}
) {
    enum class QuickAction {
        SHARE_WIFI_LINK,
        SEND_CLIPBOARD,
        REQUEST_FOLDER,
        PAIR_QR,
        RECEIVED_FILES,
        CHECK_UPDATES
    }

    var accessibilityOpen: Boolean = false
    private var advancedLocalSendExpanded = false
    private var advancedLocalSendSection: LinearLayout? = null
    private var advancedLocalSendToggle: View? = null
    private var query = ""
    private var searchField: EditText? = null

    fun clearSearch(): Boolean {
        if (query.isEmpty()) return false
        query = ""
        searchField?.setText("")
        return true
    }

    // Index labels and input hints only. Never use a PIN, draft or other
    // editable content as search text.
    private fun labels(view: View): String = when (view) {
        is EditText -> view.hint?.toString().orEmpty()
        is TextView -> view.text.toString()
        is ViewGroup -> (0 until view.childCount).joinToString(" ") { labels(view.getChildAt(it)) }
        else -> view.contentDescription?.toString().orEmpty()
    }

    private fun addSearch(container: LinearLayout, theme: ColorScheme) {
        val cards = (0 until container.childCount).associate { i ->
            val card = container.getChildAt(i)
            card to SettingsIndex.terms(labels(card))
        }
        val empty = TextView(activity).apply {
            role(Type.BodyMd)
            setTextColor(theme.onSurfaceVariant)
            text = "No matching settings. Try theme, PIN or updates."
        }
        fun filter(value: String) {
            query = value
            val searching = value.isNotBlank()
            advancedLocalSendSection?.visibility = if (searching || advancedLocalSendExpanded) View.VISIBLE else View.GONE
            advancedLocalSendToggle?.visibility = if (searching) View.GONE else View.VISIBLE
            var any = false
            for ((card, terms) in cards) {
                val show = SettingsIndex.matches(terms, value)
                card.visibility = if (show) View.VISIBLE else View.GONE
                any = any || show
            }
            empty.visibility = if (any) View.GONE else View.VISIBLE
        }
        val d = { n: Int -> UiDraw.dp(activity, n) }
        val field = UiKit.inputField(activity, theme, "Search settings", query, bg = theme.surfaceContainerLow) {
            filter(it)
        }.apply {
            setSingleLine()
            setSelection(text.length)
            setCompoundDrawablesRelativeWithIntrinsicBounds(
                VectorIconDrawable(AppIcon.SEARCH, theme.onSurfaceVariant, d(Dimen.icon)), null, null, null)
            compoundDrawablePadding = d(Dimen.sm)
            imeOptions = android.view.inputmethod.EditorInfo.IME_ACTION_DONE
        }
        searchField = field
        container.addView(field, 0, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(Dimen.md) })
        container.addView(empty)
        filter(query)
    }

    private fun statusChip(theme: ColorScheme, label: String, glyph: String, bg: Int, fg: Int): TextView {
        val text = if (A11yState.current.statusLabelsAndShapes) "$glyph $label" else "● $label"
        return UiKit.badge(activity, text, bg, fg, if (A11yState.current.highContrast) theme.outline else null)
    }

    private fun quickActionTile(theme: ColorScheme, label: String, action: QuickAction): LinearLayout {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        val stroke = if (A11yState.current.highContrast) theme.outline else theme.outlineVariant
        val minH = if (A11yState.current.spaciousControls) 60 else 52
        return LinearLayout(activity).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = d(minH)
            background = UiDraw.card(activity, theme.surfaceContainerLow, stroke, Dimen.bubble)
            setPadding(d(Dimen.md), d(Dimen.sm), d(Dimen.md), d(Dimen.sm))
            isFocusable = true
            isClickable = true
            Motion.press(this)
            setOnClickListener { onQuickAction(action) }
            addView(TextView(activity).apply {
                text = label
                role(Type.LabelMd)
                setTextColor(theme.onSurface)
                maxLines = 2
            }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        }
    }

    private fun renderAccessibilityView(container: LinearLayout, theme: ColorScheme, prefs: Appearance) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        val a = A11yState.current
        container.removeAllViews()

        // Header bar
        val header = LinearLayout(activity).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, 0, 0, d(Dimen.md))
        }
        header.addView(UiKit.secondaryButton(activity, theme, "← Settings") {
            accessibilityOpen = false
            onOpenAccessibilityChanged(false)
        }, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT)
            .apply { marginEnd = d(Dimen.md) })
        header.addView(TextView(activity).apply {
            text = "Accessibility"
            role(Type.HeadlineMd)
            setTextColor(theme.onSurface)
        }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        val verName = updater?.currentVersionName ?: runCatching {
            @Suppress("DEPRECATION")
            activity.packageManager.getPackageInfo(activity.packageName, 0).versionName
        }.getOrNull()
        if (!verName.isNullOrBlank()) {
            header.addView(TextView(activity).apply {
                text = "v$verName"
                role(Type.LabelSm)
                setTextColor(theme.onSurfaceVariant)
            })
        }
        container.addView(header, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ))

        // Quick actions 2x3 grid
        container.addView(TextView(activity).apply {
            text = "Quick actions"
            role(Type.LabelMd)
            setTextColor(theme.onSurfaceVariant)
            setPadding(d(Dimen.xs), 0, 0, d(Dimen.sm))
        })
        val pairs = listOf(
            ("Share Wi-Fi link" to QuickAction.SHARE_WIFI_LINK) to ("Send clipboard" to QuickAction.SEND_CLIPBOARD),
            ("Request folder" to QuickAction.REQUEST_FOLDER) to ("Pair QR" to QuickAction.PAIR_QR),
            ("Received files" to QuickAction.RECEIVED_FILES) to ("Check for updates" to QuickAction.CHECK_UPDATES)
        )
        for ((leftPair, rightPair) in pairs) {
            val row = LinearLayout(activity).apply { orientation = LinearLayout.HORIZONTAL }
            row.addView(quickActionTile(theme, leftPair.first, leftPair.second),
                LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = d(Dimen.sm) })
            row.addView(quickActionTile(theme, rightPair.first, rightPair.second),
                LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
            container.addView(row, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(Dimen.sm) })
        }

        // Text size card
        container.addView(UiKit.surfaceCard(activity, theme) {
            addView(UiKit.sectionHeader(activity, theme, "Text size"))
            val row = LinearLayout(activity)
            for (preset in TextSizePreset.entries) {
                row.addView(UiKit.filterPill(activity, theme, preset.label, a.textSize == preset) {
                    onA11yChanged(a.copy(textSize = preset))
                }, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT)
                    .apply { marginEnd = d(Dimen.sm) })
            }
            addView(HorizontalScrollView(activity).apply {
                isHorizontalScrollBarEnabled = false
                addView(row)
            })
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { topMargin = d(Dimen.sm); bottomMargin = d(Dimen.md) })

        // Display & interaction toggles
        container.addView(UiKit.surfaceCard(activity, theme) {
            addView(UiKit.sectionHeader(activity, theme, "Display & interaction"))
            addView(UiKit.switchRow(activity, theme, "High contrast borders", "Stronger outlines and text", a.highContrast) {
                onA11yChanged(a.copy(highContrast = it))
            })
            addView(UiKit.switchRow(activity, theme, "Reduce motion", "Skip fades and slides", a.reduceMotion) {
                onA11yChanged(a.copy(reduceMotion = it))
            })
            addView(UiKit.switchRow(activity, theme, "Spacious controls", "Taller rows and buttons", a.spaciousControls) {
                onA11yChanged(a.copy(spaciousControls = it))
            })
            addView(UiKit.switchRow(activity, theme, "Always show ··· actions", "Keep message and file menus visible without hovering", a.alwaysShowActions) {
                onA11yChanged(a.copy(alwaysShowActions = it))
            })
            addView(UiKit.switchRow(activity, theme, "Status labels and shapes", "Always pair color dots with text or icons", a.statusLabelsAndShapes) {
                onA11yChanged(a.copy(statusLabelsAndShapes = it))
            })
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(Dimen.md) })

        // Live preview card
        container.addView(UiKit.surfaceCard(activity, theme) {
            addView(UiKit.sectionHeader(activity, theme, "Live preview"))
            val badges = UiFlowLayout(activity, d(Dimen.sm), d(Dimen.xs)).apply {
                addView(statusChip(theme, "Online", "✓", theme.successContainer, theme.success))
                addView(statusChip(theme, "Offline", "⏸", theme.onWarning, theme.warning))
                addView(statusChip(theme, "Failed", "!", theme.errorContainer, theme.onErrorContainer))
            }
            addView(badges, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(Dimen.md) })

            val bubble = LinearLayout(activity).apply {
                orientation = LinearLayout.VERTICAL
                background = UiDraw.card(
                    activity,
                    theme.surfaceContainer,
                    if (a.highContrast) theme.outline else theme.outlineVariant,
                    Dimen.bubble
                )
                val pad = d(if (a.spaciousControls) Dimen.lg else Dimen.md)
                setPadding(pad, pad, pad, pad)
            }
            bubble.addView(TextView(activity).apply {
                text = "https://github.com/AshishBytes/MeldHop"
                role(Type.BodyMd)
                setTextColor(theme.primary)
                paint.isUnderlineText = true
            })
            val actionRow = LinearLayout(activity).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                setPadding(0, d(Dimen.sm), 0, 0)
            }
            actionRow.addView(UiKit.tonalButton(activity, theme, "Open link") {
                runCatching {
                    activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://github.com/AshishBytes/MeldHop")))
                }
            }, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT)
                .apply { marginEnd = d(Dimen.sm) })
            actionRow.addView(TextView(activity).apply {
                text = "···"
                role(Type.TitleMd)
                setTextColor(theme.onSurfaceVariant)
            })
            bubble.addView(actionRow)
            addView(bubble)
            addView(TextView(activity).apply {
                text = if (a.alwaysShowActions) {
                    "Action menus stay visible on every row and message."
                } else {
                    "Tap a message or hold it to open its actions."
                }
                role(Type.BodySm)
                setTextColor(theme.onSurfaceVariant)
                setPadding(0, d(Dimen.xs), 0, 0)
            })
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(Dimen.md) })

        // More settings jump card
        container.addView(UiKit.surfaceCard(activity, theme) {
            addView(UiKit.sectionHeader(activity, theme, "More settings"))
            for ((title, detail) in listOf(
                "Appearance" to prefs.mode.label,
                "Storage & workspace" to "Downloads",
                "Updates & About" to "Manual check"
            )) {
                addView(UiKit.secondaryButton(activity, theme, "$title  ·  $detail") {
                    query = title.substringBefore(" &")
                    accessibilityOpen = false
                    onOpenAccessibilityChanged(false)
                }.apply {
                    gravity = Gravity.CENTER_VERTICAL or Gravity.START
                    setCompoundDrawablesRelativeWithIntrinsicBounds(
                        null, null,
                        VectorIconDrawable(AppIcon.CHEVRON_RIGHT, theme.onSurfaceVariant, d(Dimen.icon)),
                        null
                    )
                }, LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { bottomMargin = d(Dimen.sm) })
            }
        })
    }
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
        if (accessibilityOpen) {
            searchField = null
            renderAccessibilityView(container, theme, prefs)
            return
        }
        val d = { v: Int -> UiDraw.dp(activity, v) }
        container.removeAllViews()

        // Easy Access & Accessibility entry card
        container.addView(UiKit.surfaceCard(activity, theme) {
            addView(UiKit.sectionHeader(
                activity, theme,
                "Easy Access & Accessibility",
                "Quick actions, text size, contrast, motion & menu visibility."
            ))
            addView(UiKit.tonalButton(activity, theme, "Open Accessibility") {
                accessibilityOpen = true
                onOpenAccessibilityChanged(true)
            }.apply {
                gravity = Gravity.CENTER_VERTICAL or Gravity.START
                setCompoundDrawablesRelativeWithIntrinsicBounds(
                    null, null,
                    VectorIconDrawable(AppIcon.CHEVRON_RIGHT, theme.onSecondaryContainer, d(Dimen.icon)),
                    null
                )
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ))
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(Dimen.md) })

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
            val swatches = UiFlowLayout(activity, d(Dimen.xs), d(Dimen.xs))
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
                    minimumWidth = d(Dimen.target)
                    minimumHeight = d(Dimen.target)
                    val inset = d(Dimen.sm)
                    background = android.graphics.drawable.InsetDrawable(
                        UiDraw.pill(activity, colors[3]), inset
                    )
                    isFocusable = true
                    setOnClickListener { onThemeSelected(prefs.copy(accent = name)) }
                }
                swatches.addView(button, ViewGroup.LayoutParams(d(Dimen.target), d(Dimen.target)))
            }
            swatches.addView(UiKit.filterPill(activity, theme, "Custom", prefs.accent.startsWith("#")) {
                val initial = prefs.accent.takeIf { it.startsWith("#") }.orEmpty()
                edit(theme, "Hex color · adjusted for contrast", initial) { prefs.copy(accent = Accents.custom(it)) }
            })
            addView(swatches, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ))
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
                text = if (LocalSendPrefs.saveToGallery(activity)) {
                    "Saved exports: Downloads/MeldHop (images & videos also save to Gallery)"
                } else {
                    "Saved exports folder: Downloads/MeldHop"
                }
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

        renderLocalSendSettingsCard(container, theme)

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

        // Updates card (manual opt-in only)
        if (updater != null) {
            container.addView(UiKit.surfaceCard(activity, theme) {
                addView(UiKit.sectionHeader(
                    activity, theme,
                    "Updates",
                    "Windows and Android use the same stable release. Check GitHub when you choose."
                ))
                addView(TextView(activity).apply {
                    text = "Installed · v${updater.currentVersionName} · Android APK"
                    role(Type.BodySm)
                    setTextColor(theme.onSurfaceVariant)
                    setPadding(0, 0, 0, d(Dimen.sm))
                })
                addView(UiKit.tonalButton(activity, theme, "Windows, Android & web downloads") {
                    runCatching {
                        activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://ashishbytes.github.io/MeldHop/#downloads")))
                    }.onFailure {
                        android.widget.Toast.makeText(activity, "No browser available", android.widget.Toast.LENGTH_SHORT).show()
                    }
                }, LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { bottomMargin = d(Dimen.sm) })
                if (updater.isDebugBuild) {
                    addView(TextView(activity).apply {
                        text = "Debug build installed: release APKs use the production key and require uninstalling this debug build first."
                        role(Type.BodySm)
                        setTextColor(theme.error)
                        setPadding(0, d(Dimen.xs), 0, d(Dimen.sm))
                    })
                }
                when (val s = updater.state) {
                    is AppUpdater.State.Idle -> {
                        addView(UiKit.primaryButton(activity, theme, "Check for updates") {
                            updater.checkForUpdates()
                        })
                    }
                    is AppUpdater.State.Checking -> {
                        addView(UiKit.primaryButton(activity, theme, "Checking…", enabled = false) {})
                    }
                    is AppUpdater.State.UpToDate -> {
                        addView(TextView(activity).apply {
                            text = "You are up to date (v${updater.currentVersionName})."
                            role(Type.BodyMd)
                            setTextColor(theme.onSurface)
                            setPadding(0, d(Dimen.xs), 0, d(Dimen.sm))
                        })
                        addView(UiKit.secondaryButton(activity, theme, "Check again") {
                            updater.checkForUpdates()
                        })
                    }
                    is AppUpdater.State.Available -> {
                        val sizePart = if (s.info.assetSize > 0L) {
                            " · %.1f MB".format(s.info.assetSize / (1024.0 * 1024.0))
                        } else {
                            ""
                        }
                        addView(TextView(activity).apply {
                            text = "Update available: v${s.info.version}$sizePart"
                            role(Type.TitleSm)
                            setTextColor(theme.primary)
                            setPadding(0, 0, 0, d(Dimen.xs))
                        })
                        addView(TextView(activity).apply {
                            text = "Package: " + s.info.assetName
                            role(Type.BodySm)
                            setTextColor(theme.onSurfaceVariant)
                        })
                        if (s.info.releaseNotes.isNotBlank()) {
                            addView(TextView(activity).apply {
                                text = s.info.releaseNotes.take(400)
                                role(Type.BodySm)
                                setTextColor(theme.onSurfaceVariant)
                                setPadding(0, 0, 0, d(Dimen.sm))
                            })
                        }
                        val row = LinearLayout(activity).apply { orientation = LinearLayout.HORIZONTAL }
                        row.addView(UiKit.primaryButton(activity, theme, "Download update") {
                            updater.downloadUpdate(s.info)
                        }, LinearLayout.LayoutParams(
                            LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT
                        ).apply { marginEnd = d(Dimen.sm) })
                        row.addView(UiKit.secondaryButton(activity, theme, "GitHub") {
                            runCatching {
                                activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(s.info.htmlUrl)))
                            }
                        })
                        addView(row)
                    }
                    is AppUpdater.State.Downloading -> {
                        val pct = if (s.total > 0L) ((s.transferred * 100L) / s.total).toInt().coerceIn(0, 100) else 0
                        addView(TextView(activity).apply {
                            text = "Downloading v${s.info.version}…"
                            role(Type.BodyMd)
                            setTextColor(theme.onSurface)
                            setPadding(0, 0, 0, d(Dimen.xs))
                        })
                        addView(ProgressBar(activity, null, android.R.attr.progressBarStyleHorizontal).apply {
                            max = 100
                            isIndeterminate = s.total <= 0L
                            progress = pct
                        }, LinearLayout.LayoutParams(
                            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                        ).apply { bottomMargin = d(Dimen.xs) })
                        val progressText = if (s.total > 0L) {
                            "%.1f / %.1f MB".format(s.transferred / (1024.0 * 1024.0), s.total / (1024.0 * 1024.0))
                        } else {
                            "%.1f MB".format(s.transferred / (1024.0 * 1024.0))
                        }
                        addView(TextView(activity).apply {
                            text = progressText
                            role(Type.BodySm)
                            setTextColor(theme.onSurfaceVariant)
                            setPadding(0, 0, 0, d(Dimen.sm))
                        })
                        addView(UiKit.dangerButton(activity, theme, "Cancel") {
                            s.cancel.set(true)
                        })
                    }
                    is AppUpdater.State.Ready -> {
                        val prefix = s.sha256Hex.take(16)
                        addView(TextView(activity).apply {
                            text = "v${s.info.version} verified (SHA-256 + release signer)."
                            role(Type.TitleSm)
                            setTextColor(theme.onSurface)
                            setPadding(0, 0, 0, d(Dimen.xs))
                        })
                        addView(TextView(activity).apply {
                            text = "SHA-256: $prefix…"
                            role(Type.MonoSm)
                            setTextColor(theme.onSurfaceVariant)
                            setPadding(0, 0, 0, d(Dimen.xs))
                        })
                        if (!s.note.isNullOrBlank()) {
                            addView(TextView(activity).apply {
                                text = s.note
                                role(Type.BodySm)
                                setTextColor(theme.onSurfaceVariant)
                                setPadding(0, 0, 0, d(Dimen.sm))
                            })
                        }
                        val row = LinearLayout(activity).apply { orientation = LinearLayout.HORIZONTAL }
                        row.addView(UiKit.primaryButton(activity, theme, "Install update") {
                            updater.installUpdate(activity)
                        }, LinearLayout.LayoutParams(
                            LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT
                        ).apply { marginEnd = d(Dimen.sm) })
                        row.addView(UiKit.secondaryButton(activity, theme, "Check again") {
                            updater.checkForUpdates()
                        })
                        addView(row)
                    }
                    is AppUpdater.State.Error -> {
                        addView(TextView(activity).apply {
                            text = s.message
                            role(Type.BodySm)
                            setTextColor(theme.error)
                            setPadding(0, 0, 0, d(Dimen.sm))
                        })
                        addView(UiKit.primaryButton(activity, theme, "Retry check") {
                            updater.checkForUpdates()
                        })
                    }
                }
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(Dimen.md) })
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
        addSearch(container, theme)
    }

    private fun renderLocalSendSettingsCard(container: LinearLayout, theme: ColorScheme) {
        val d = { v: Int -> UiDraw.dp(activity, v) }
        container.addView(UiKit.surfaceCard(activity, theme) {
            addView(UiKit.sectionHeader(
                activity, theme,
                "Nearby & LocalSend",
                "Safe defaults for browser links and nearby LocalSend sharing."
            ))

            var aliasDraft = LocalSendPrefs.alias(activity)
            val aliasInput = UiKit.inputField(activity, theme, "Device name", aliasDraft) { aliasDraft = it }
            addView(aliasInput, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(Dimen.xs) })
            val aliasBtns = UiFlowLayout(activity, d(Dimen.sm), d(Dimen.xs))
            aliasBtns.addView(UiKit.compactChip(activity, theme, "Save name") {
                LocalSendPrefs.setAlias(activity, aliasDraft)
                onLocalSendChanged()
            })
            aliasBtns.addView(UiKit.compactChip(activity, theme, "Random") {
                LocalSendPrefs.setAlias(activity, LocalSendPrefs.randomAlias())
                onLocalSendChanged()
            })
            aliasBtns.addView(UiKit.compactChip(activity, theme, "Phone model") {
                LocalSendPrefs.setAlias(activity, android.os.Build.MODEL ?: "Android")
                onLocalSendChanged()
            })
            addView(aliasBtns, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(Dimen.sm) })

            addView(UiKit.switchRow(
                activity, theme,
                "Allow browser uploads & messages",
                "Let devices without an app send files and notes through Wi-Fi links.",
                LocalSendPrefs.webAllowUpload(activity)
            ) {
                LocalSendPrefs.setWebAllowUpload(activity, it)
                onLocalSendChanged()
            })
            addView(UiKit.switchRow(
                activity, theme,
                "Encrypt incoming LocalSend transfers",
                "Use HTTPS. Turn off only for older HTTP devices on trusted Wi-Fi.",
                LocalSendPrefs.receiveHttps(activity)
            ) {
                LocalSendPrefs.setReceiveHttps(activity, it)
                onLocalSendChanged()
            })

            val advBox = LinearLayout(activity).apply {
                orientation = LinearLayout.VERTICAL
                visibility = if (advancedLocalSendExpanded || query.isNotBlank()) View.VISIBLE else View.GONE
                setPadding(0, d(Dimen.sm), 0, 0)
            }
            lateinit var toggleBtn: android.widget.Button
            toggleBtn = UiKit.secondaryButton(
                activity, theme,
                if (advancedLocalSendExpanded) "Hide more options" else "More options (PIN, Quick Save, Gallery, port)"
            ) {
                advancedLocalSendExpanded = !advancedLocalSendExpanded
                advBox.visibility = if (advancedLocalSendExpanded) View.VISIBLE else View.GONE
                toggleBtn.text = if (advancedLocalSendExpanded) {
                    "Hide more options"
                } else {
                    "More options (PIN, Quick Save, Gallery, port)"
                }
            }.apply {
                visibility = if (query.isNotBlank()) View.GONE else View.VISIBLE
            }
            advancedLocalSendToggle = toggleBtn
            advancedLocalSendSection = advBox
            addView(toggleBtn, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { topMargin = d(Dimen.xs) })

            advBox.addView(TextView(activity).apply {
                text = "Quick Save"
                role(Type.LabelLg)
                setTextColor(theme.onSurface)
                setPadding(0, 0, 0, d(Dimen.xs))
            })
            val currentQs = LocalSendPrefs.quickSave(activity)
            val qsRow = LinearLayout(activity)
            for (mode in LocalSendPrefs.QuickSaveMode.entries) {
                qsRow.addView(UiKit.filterPill(activity, theme, mode.label, currentQs == mode) {
                    LocalSendPrefs.setQuickSave(activity, mode)
                    onLocalSendChanged()
                }, LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { marginEnd = d(Dimen.sm) })
            }
            advBox.addView(HorizontalScrollView(activity).apply {
                isHorizontalScrollBarEnabled = false
                addView(qsRow)
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(Dimen.md) })

            var pinDraft = LocalSendPrefs.receivePin(activity).orEmpty()
            val pinInput = UiKit.inputField(activity, theme, "Receive PIN (optional)", pinDraft) { pinDraft = it }.apply {
                inputType = android.text.InputType.TYPE_CLASS_TEXT or android.text.InputType.TYPE_TEXT_VARIATION_PASSWORD
            }
            advBox.addView(pinInput, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(Dimen.xs) })
            val pinBtns = UiFlowLayout(activity, d(Dimen.sm), d(Dimen.xs))
            pinBtns.addView(UiKit.compactChip(activity, theme, "Apply PIN") {
                LocalSendPrefs.setReceivePin(activity, pinDraft)
                onLocalSendChanged()
            })
            if (LocalSendPrefs.receivePin(activity) != null) {
                pinBtns.addView(UiKit.compactChip(activity, theme, "Clear PIN") {
                    LocalSendPrefs.setReceivePin(activity, null)
                    onLocalSendChanged()
                })
            }
            advBox.addView(pinBtns, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = d(Dimen.sm) })

            advBox.addView(UiKit.switchRow(
                activity, theme,
                "Save images & videos to Gallery",
                "Uses Pictures/MeldHop and Movies/MeldHop on Android 10+.",
                LocalSendPrefs.saveToGallery(activity)
            ) {
                LocalSendPrefs.setSaveToGallery(activity, it)
                onLocalSendChanged()
            })
            advBox.addView(UiKit.switchRow(
                activity, theme,
                "Auto-finish received transfers",
                "Dismiss prompts once files finish saving.",
                LocalSendPrefs.autoFinish(activity)
            ) {
                LocalSendPrefs.setAutoFinish(activity, it)
                onLocalSendChanged()
            })
            advBox.addView(UiKit.switchRow(
                activity, theme,
                "Save LAN & Web drops to history",
                "Record received LocalSend files and Web notes in Workspace.",
                LocalSendPrefs.saveToHistory(activity)
            ) {
                LocalSendPrefs.setSaveToHistory(activity, it)
                onLocalSendChanged()
            })
            advBox.addView(UiKit.switchRow(
                activity, theme,
                "Web share auto-accept",
                "Default Wi-Fi links to Allow everyone instead of Ask me first.",
                LocalSendPrefs.webAutoAccept(activity)
            ) {
                LocalSendPrefs.setWebAutoAccept(activity, it)
                onLocalSendChanged()
            })
            advBox.addView(UiKit.switchRow(
                activity, theme,
                "Enable LocalSend v2 discovery",
                "Listen on UDP/TCP port ${LocalSendPrefs.port(activity)} for nearby LocalSend devices.",
                LocalSendPrefs.discoveryEnabled(activity)
            ) {
                LocalSendPrefs.setDiscoveryEnabled(activity, it)
                onLocalSendChanged()
            })

            var portDraft = LocalSendPrefs.port(activity).toString()
            val portInput = UiKit.inputField(activity, theme, "Port (default 53317)", portDraft) { portDraft = it }.apply {
                inputType = android.text.InputType.TYPE_CLASS_NUMBER
            }
            advBox.addView(portInput, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { topMargin = d(Dimen.xs); bottomMargin = d(Dimen.xs) })
            advBox.addView(UiKit.tonalButton(activity, theme, "Apply port & restart discovery") {
                portDraft.trim().toIntOrNull()?.let { LocalSendPrefs.setPort(activity, it) }
                onLocalSendChanged()
            })
            addView(advBox)
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = d(Dimen.md) })
    }
}
