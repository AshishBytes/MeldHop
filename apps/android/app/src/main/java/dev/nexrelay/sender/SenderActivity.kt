package dev.nexrelay.sender

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import android.graphics.Typeface
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.text.Editable
import android.text.TextUtils
import android.text.TextWatcher
import android.util.LruCache
import android.view.Gravity
import android.view.View
import android.view.WindowInsets
import android.webkit.MimeTypeMap
import android.widget.Button
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import androidx.core.content.FileProvider
import com.journeyapps.barcodescanner.ScanOptions
import java.io.File

class SenderActivity : Activity() {
    companion object {
        private const val REQ_SCAN_QR = 101
        private const val REQ_PICK_FILES = 102
        private const val REQ_PICK_TREE = 103
        private const val PAIR_PREFIX_LEGACY = "nexrelay-pair:"
        private const val PAIR_PREFIX_MELDHOP = "meldhop-pair:"
    }

    private data class StatusVisual(
        val label: String,
        val bg: Int,
        val border: Int,
        val dot: Int,
        val text: Int
    )

    private data class NavItemViews(
        val container: LinearLayout,
        val icon: ImageView,
        val label: TextView
    )

    private lateinit var engine: RelayEngine
    private lateinit var remoteHost: RemoteHost

    private var themeMode: ThemeMode = ThemeMode.SYSTEM
    private var theme: MeldTheme = MeldTheme.light()
    private var tab = AppTab.WORKSPACE
    private var filesSub = FilesSubTab.THIS_DEVICE
    private var settingsOpen = false

    // Root & shell views
    private lateinit var rootFrame: FrameLayout
    private lateinit var mainColumn: LinearLayout
    private lateinit var topHeaderBar: LinearLayout
    private lateinit var headerLogoView: ImageView
    private lateinit var headerTitleView: TextView
    private lateinit var headerStatusPill: LinearLayout
    private lateinit var headerStatusDot: View
    private lateinit var headerStatusLabel: TextView
    private lateinit var headerSearchBtn: ImageButton
    private lateinit var headerFilterBtn: ImageButton
    private lateinit var headerAddDeviceBtn: Button
    private lateinit var headerSettingsBtn: ImageButton

    private lateinit var errorBannerCard: LinearLayout
    private lateinit var errorBannerText: TextView
    private lateinit var activeTransferCard: LinearLayout
    private lateinit var activeTransferText: TextView
    private lateinit var activeTransferBar: ProgressBar

    private lateinit var contentHostFrame: FrameLayout
    private lateinit var contentScroll: ScrollView
    private lateinit var contentContainer: LinearLayout
    private lateinit var scrollToLatestBtn: TextView
    private lateinit var bottomNavBar: LinearLayout
    private val navViews = mutableMapOf<AppTab, NavItemViews>()

    // Overlays
    private lateinit var sharePreviewOverlay: FrameLayout
    private lateinit var sharePreviewSheet: LinearLayout
    private lateinit var sharePreviewSourceView: TextView
    private lateinit var sharePreviewTitle: TextView
    private lateinit var sharePreviewItemsHost: LinearLayout
    private lateinit var sharePreviewFilenameInput: EditText
    private lateinit var sharePreviewFilenameBlock: LinearLayout
    private lateinit var sharePreviewDestLabel: TextView
    private lateinit var sharePreviewDestDot: View
    private lateinit var sharePreviewDestState: TextView
    private lateinit var sharePreviewUnpairedNote: LinearLayout
    private lateinit var sharePreviewSendBtn: Button

    private lateinit var clipboardModalOverlay: FrameLayout
    private lateinit var clipboardModalCard: LinearLayout
    private lateinit var clipboardModalTextView: TextView

    private lateinit var imagePreviewOverlay: FrameLayout
    private lateinit var imagePreviewCard: LinearLayout
    private lateinit var imagePreviewTitle: TextView
    private lateinit var imagePreviewMeta: TextView
    private lateinit var imagePreviewImage: ImageView
    private lateinit var imagePreviewActionsRow: LinearLayout
    private lateinit var imagePreviewSentNote: TextView

    // Modular screen controllers
    private lateinit var composerBar: ComposerBar
    private lateinit var workspaceScreen: WorkspaceScreen
    private lateinit var filesScreen: FilesScreen
    private lateinit var remoteScreen: RemoteScreen
    private lateinit var devicesScreen: DevicesScreen
    private lateinit var settingsScreen: SettingsScreen

    // Shared UI state
    private var pendingShareUris: List<Uri> = emptyList()
    private var pendingShareText: String? = null
    private var inboxSearch: String = ""
    private var inboxCategory: String = "All"
    private var searchExpanded: Boolean = false
    private var filtersExpanded: Boolean = false
    private var noteDraft: String = ""
    private var dlUrlDraft: String = ""
    private var dlNameDraft: String = ""
    private var manualIpDraft: String = ""
    private var clipboardDraftText: String? = null
    private var clipboardSubmittedUntilMs: Long = 0L
    private var awaitingNoteConfirmation: Boolean = false
    private var shareSourceTag: String = "From Picker"
    private var shareCustomFilename: String = ""
    private val sessionRevokedRoots = mutableListOf<SafVault.GrantedRoot>()
    private var previewingImageItem: InboxStore.InboxItem? = null
    private var previewingImageLocalPath: String? = null

    private var renderedScreenKey: String? = null
    private var renderedThemeDark: Boolean? = null
    private var forceRebuild: Boolean = true
    private var shouldScrollWorkspaceToBottom: Boolean = true
    private var renderedShareUrisRef: List<Uri>? = null

    private var approvalBar: LinearLayout? = null
    private var remoteActiveBar: LinearLayout? = null

    private val thumbCache = LruCache<String, Bitmap>(40)
    private val observer: () -> Unit = { render() }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        engine = (application as MeldHopApp).engine
        themeMode = ThemeMode.fromKey(engine.store.getPref("theme_mode"))
        theme = MeldTheme.resolve(this, themeMode)
        manualIpDraft = engine.getManualPeerIp()

        initControllers()
        buildShell()

        remoteHost = RemoteHost(
            activity = this,
            append = { text ->
                if (!settingsOpen && tab == AppTab.WORKSPACE) {
                    noteDraft += text
                    composerBar.setDraftText(noteDraft)
                }
            },
            scroll = { dy ->
                contentScroll.smoothScrollBy(0, dy)
                true
            },
            back = {
                @Suppress("DEPRECATION")
                onBackPressed()
                true
            }
        )
        engine.remoteHostUiBridge = remoteHost

        engine.addObserver(observer)
        if (engine.peerJson != null) {
            engine.ensureListenerStarted()
            engine.probePeer()
        }
        handleIncomingIntent(intent)
        applyThemeChrome()
        render()
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        if (themeMode == ThemeMode.SYSTEM) {
            theme = MeldTheme.resolve(this, themeMode)
            forceRebuild = true
            applyThemeChrome()
            render()
        }
    }

    override fun onDestroy() {
        if (engine.remoteHostUiBridge === remoteHost) engine.remoteHostUiBridge = null
        engine.removeObserver(observer)
        super.onDestroy()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleIncomingIntent(intent)
        forceRebuild = true
        render()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        engine.setWindowFocused(hasFocus)
    }

    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        if (imagePreviewOverlay.visibility == View.VISIBLE) {
            dismissImagePreview()
            return
        }
        if (clipboardModalOverlay.visibility == View.VISIBLE) {
            clipboardModalOverlay.visibility = View.GONE
            return
        }
        if (pendingShareUris.isNotEmpty()) {
            dismissSharePreview()
            return
        }
        if (settingsOpen) {
            settingsOpen = false
            forceRebuild = true
            render()
            return
        }
        @Suppress("DEPRECATION")
        super.onBackPressed()
    }

    private fun initControllers() {
        composerBar = ComposerBar(
            activity = this,
            engine = engine,
            onDraftChanged = { noteDraft = it },
            onClearStaged = {
                pendingShareText = null
                noteDraft = ""
                composerBar.setDraftText("")
                forceRebuild = true
                render()
            },
            onOpenAttachmentMenu = {
                composerBar.showAttachmentSheet(
                    theme = theme,
                    onPickFiles = { pickFiles() },
                    onSendClipboard = { openClipboardReviewModal() },
                    onPasteToDraft = { pasted ->
                        noteDraft = pasted
                        composerBar.setDraftText(pasted)
                    },
                    onOpenDownloads = {
                        settingsOpen = false
                        filesSub = FilesSubTab.DOWNLOADS
                        switchTab(AppTab.FILES)
                    }
                )
            },
            onOpenClipboardModal = { openClipboardReviewModal() },
            onSendNote = { text ->
                if (engine.peerJson == null) {
                    engine.sendTextItem("Text", text)
                } else {
                    awaitingNoteConfirmation = true
                    render()
                    engine.sendTextItem("Text", text) { ok, _ ->
                        awaitingNoteConfirmation = false
                        if (ok) {
                            noteDraft = ""
                            pendingShareText = null
                            composerBar.setDraftText("")
                            shouldScrollWorkspaceToBottom = true
                        }
                        forceRebuild = true
                        render()
                    }
                }
            }
        )

        workspaceScreen = WorkspaceScreen(
            activity = this,
            engine = engine,
            cb = WorkspaceCallbacks(
                loadThumb = ::loadCachedThumbnail,
                peerDisplayName = ::peerDisplayName,
                isHttpUrl = ::isHttpUrl,
                openLocalFile = ::openLocalFile,
                exportToDownloads = ::exportToDownloadsWithDialog,
                openValidatedLink = ::openValidatedLink,
                copyText = ::copyText,
                showImagePreview = ::showImagePreview,
                onMessageActions = ::showMessageActions,
                onChooseChat = { chooseChat(null) },
                onOpenDevices = { switchTab(AppTab.DEVICES) },
                onSearchChanged = { inboxSearch = it },
                onCategoryChanged = {
                    inboxCategory = it
                    forceRebuild = true
                    render()
                }
            )
        )

        filesScreen = FilesScreen(
            activity = this,
            engine = engine,
            sessionRevokedRoots = sessionRevokedRoots,
            cb = FilesCallbacks(
                peerDisplayName = ::peerDisplayName,
                launchTreePicker = ::launchTreePicker,
                openLocalFile = ::openLocalFile,
                exportToDownloads = ::exportToDownloadsWithDialog,
                openValidatedLink = ::openValidatedLink,
                copyText = ::copyText,
                requestReRender = {
                    forceRebuild = true
                    render()
                },
                onSubTabChanged = { sub ->
                    filesSub = sub
                    forceRebuild = true
                    render()
                },
                onDlDraftChanged = { u, n ->
                    dlUrlDraft = u
                    dlNameDraft = n
                }
            )
        )

        remoteScreen = RemoteScreen(
            activity = this,
            engine = engine,
            peerDisplayName = ::peerDisplayName,
            onRequestReRender = {
                forceRebuild = true
                render()
            },
            onOpenDevices = { switchTab(AppTab.DEVICES) }
        )

        devicesScreen = DevicesScreen(
            activity = this,
            engine = engine,
            cb = DevicesCallbacks(
                peerDisplayName = ::peerDisplayName,
                launchQrScanner = ::launchQrScanner,
                openClipboardReviewModal = ::openClipboardReviewModal,
                openLocalFile = ::openLocalFile,
                copyText = ::copyText,
                requestReRender = {
                    forceRebuild = true
                    render()
                },
                recreateActivity = { recreate() },
                onManualIpDraftChanged = { manualIpDraft = it }
            )
        )

        settingsScreen = SettingsScreen(
            activity = this,
            engine = engine,
            onThemeSelected = { mode ->
                themeMode = mode
                theme = MeldTheme.resolve(this, themeMode)
                forceRebuild = true
                applyThemeChrome()
                render()
            }
        )
    }

    private fun dp(v: Int): Int = UiDraw.dp(this, v)
    private fun peerDisplayName(): String = engine.peerName.ifBlank { "My PC" }

    private fun buildShell() {
        rootFrame = FrameLayout(this)

        mainColumn = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
        }

        // Top App Bar
        topHeaderBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(d = 14)
        }
        topHeaderBar.setPadding(dp(14), dp(8), dp(10), dp(8))

        headerLogoView = ImageView(this).apply {
            contentDescription = "MeldHop"
            setImageDrawable(BrandMarkDrawable(dp(30)))
        }
        topHeaderBar.addView(headerLogoView, LinearLayout.LayoutParams(dp(30), dp(30)).apply {
            rightMargin = dp(10)
        })

        headerTitleView = TextView(this).apply {
            textSize = 18f
            typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        }
        topHeaderBar.addView(headerTitleView, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = dp(8)
        })

        headerStatusPill = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = dp(32)
            setPadding(dp(10), dp(5), dp(10), dp(5))
            setOnClickListener {
                settingsOpen = false
                switchTab(AppTab.DEVICES)
            }
        }
        headerStatusDot = View(this)
        headerStatusLabel = TextView(this).apply {
            textSize = 11.5f
            typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        }
        headerStatusPill.addView(headerStatusDot, LinearLayout.LayoutParams(dp(7), dp(7)).apply { rightMargin = dp(6) })
        headerStatusPill.addView(headerStatusLabel)
        topHeaderBar.addView(headerStatusPill, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { rightMargin = dp(4) })

        headerSearchBtn = UiKit.iconButton(this, theme, AppIcon.SEARCH, "Search workspace", false) {
            searchExpanded = !searchExpanded
            forceRebuild = true
            render()
        }
        topHeaderBar.addView(headerSearchBtn)

        headerFilterBtn = UiKit.iconButton(this, theme, AppIcon.FILTER, "Filter timeline", false) {
            filtersExpanded = !filtersExpanded
            forceRebuild = true
            render()
        }
        topHeaderBar.addView(headerFilterBtn)

        headerAddDeviceBtn = UiKit.primaryButton(this, theme, "+ Add") {
            if (settingsOpen) {
                settingsOpen = false
                forceRebuild = true
                render()
            } else {
                launchQrScanner()
            }
        }
        headerAddDeviceBtn.visibility = View.GONE
        topHeaderBar.addView(headerAddDeviceBtn)

        headerSettingsBtn = UiKit.iconButton(this, theme, AppIcon.SETTINGS, "Settings", false) {
            settingsOpen = !settingsOpen
            forceRebuild = true
            render()
        }
        topHeaderBar.addView(headerSettingsBtn)
        mainColumn.addView(topHeaderBar)

        // Dismissible Error Banner
        errorBannerCard = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(12), dp(8), dp(10), dp(8))
            visibility = View.GONE
        }
        errorBannerText = TextView(this).apply { textSize = 13f }
        val dismissErrorBtn = UiKit.secondaryButton(this, theme, "Dismiss") { engine.clearError() }
        errorBannerCard.addView(errorBannerText, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = dp(8)
        })
        errorBannerCard.addView(dismissErrorBtn)
        mainColumn.addView(errorBannerCard, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { setMargins(dp(14), dp(8), dp(14), dp(2)) })

        // Active transfer strip
        activeTransferCard = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(12), dp(8), dp(12), dp(8))
            visibility = View.GONE
        }
        val activeRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        activeTransferText = TextView(this).apply {
            textSize = 12.5f
            typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
        }
        activeTransferBar = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply { max = 100 }
        activeRow.addView(activeTransferText, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = dp(8)
        })
        activeRow.addView(UiKit.compactChip(this, theme, "Cancel") { engine.cancelActiveTransfer() })
        activeTransferCard.addView(activeRow)
        activeTransferCard.addView(activeTransferBar, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, dp(5)
        ).apply { topMargin = dp(6) })
        mainColumn.addView(activeTransferCard, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { setMargins(dp(14), dp(6), dp(14), dp(2)) })

        // Scrollable Content Host + floating Latest pill
        contentHostFrame = FrameLayout(this)
        contentScroll = ScrollView(this).apply {
            isFillViewport = true
            setOnScrollChangeListener { _, _, scrollY, _, _ ->
                updateScrollToLatestVisibility(scrollY)
            }
        }
        contentContainer = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(14), dp(10), dp(14), dp(16))
        }
        contentScroll.addView(contentContainer)
        contentHostFrame.addView(contentScroll, FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT
        ))

        scrollToLatestBtn = TextView(this).apply {
            text = "↓ Latest"
            textSize = 12f
            typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
            gravity = Gravity.CENTER
            minimumHeight = dp(36)
            setPadding(dp(14), dp(6), dp(14), dp(6))
            visibility = View.GONE
            setOnClickListener {
                contentScroll.post { contentScroll.fullScroll(View.FOCUS_DOWN) }
                visibility = View.GONE
            }
        }
        contentHostFrame.addView(scrollToLatestBtn, FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.WRAP_CONTENT, FrameLayout.LayoutParams.WRAP_CONTENT,
            Gravity.BOTTOM or Gravity.END
        ).apply {
            rightMargin = dp(16)
            bottomMargin = dp(12)
        })
        mainColumn.addView(contentHostFrame, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f))

        // Single-row Workspace Composer
        mainColumn.addView(composerBar.build(theme, noteDraft))

        // 4 Primary Destinations Bottom Bar
        bottomNavBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = dp(64)
            setPadding(dp(8), dp(4), dp(8), dp(4))
        }
        for (navTab in AppTab.values()) {
            val itemBox = LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                gravity = Gravity.CENTER
                minimumHeight = dp(52)
                setPadding(dp(4), dp(6), dp(4), dp(6))
                isFocusable = true
                contentDescription = navTab.label
                setOnClickListener {
                    settingsOpen = false
                    switchTab(navTab)
                }
            }
            val iconView = ImageView(this)
            val labelView = TextView(this).apply {
                text = navTab.label
                textSize = 11f
                gravity = Gravity.CENTER
                setPadding(0, dp(3), 0, 0)
            }
            itemBox.addView(iconView, LinearLayout.LayoutParams(dp(22), dp(22)))
            itemBox.addView(labelView)
            navViews[navTab] = NavItemViews(itemBox, iconView, labelView)
            bottomNavBar.addView(itemBox, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        }
        mainColumn.addView(bottomNavBar)

        rootFrame.addView(mainColumn, FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT
        ))

        buildSharePreviewOverlay()
        buildClipboardReviewOverlay()
        buildImagePreviewOverlay()

        rootFrame.addView(sharePreviewOverlay)
        rootFrame.addView(clipboardModalOverlay)
        rootFrame.addView(imagePreviewOverlay)
        setContentView(rootFrame)

        rootFrame.setOnApplyWindowInsetsListener { _, insets ->
            val topInset: Int
            val bottomInset: Int
            val leftInset: Int
            val rightInset: Int
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val sys = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.ime())
                topInset = sys.top; bottomInset = sys.bottom; leftInset = sys.left; rightInset = sys.right
            } else {
                @Suppress("DEPRECATION")
                topInset = insets.systemWindowInsetTop
                @Suppress("DEPRECATION")
                bottomInset = insets.systemWindowInsetBottom
                @Suppress("DEPRECATION")
                leftInset = insets.systemWindowInsetLeft
                @Suppress("DEPRECATION")
                rightInset = insets.systemWindowInsetRight
            }
            topHeaderBar.setPadding(dp(14), dp(8) + topInset, dp(10), dp(8))
            mainColumn.setPadding(leftInset, 0, rightInset, bottomInset)
            sharePreviewSheet.setPadding(dp(18), dp(12), dp(18), dp(18) + bottomInset)
            imagePreviewOverlay.setPadding(dp(16) + leftInset, dp(16) + topInset, dp(16) + rightInset, dp(16) + bottomInset)
            clipboardModalOverlay.setPadding(dp(16) + leftInset, dp(16) + topInset, dp(16) + rightInset, dp(16) + bottomInset)
            insets
        }
    }

    private fun LinearLayout.setPadding(d: Int) {
        setPadding(dp(d), dp(d), dp(d), dp(d))
    }

    private fun applyThemeChrome() {
        UiDraw.applySystemBars(this, theme)
        rootFrame.setBackgroundColor(theme.bg)
        topHeaderBar.background = UiDraw.bottomBorder(this, theme.surface, theme.border)
        headerTitleView.setTextColor(theme.textPrimary)
        bottomNavBar.background = UiDraw.topBorder(this, theme.surface, theme.border)
        scrollToLatestBtn.setTextColor(theme.accent)
        scrollToLatestBtn.background = UiDraw.pill(this, theme.surface, 18, theme.borderStrong)
        errorBannerCard.background = UiDraw.card(this, theme.errorBg, theme.errorBorder, 10)
        errorBannerText.setTextColor(theme.error)
        activeTransferCard.background = UiDraw.card(this, theme.primarySoftBg, theme.primarySoftBorder, 10)
        activeTransferText.setTextColor(theme.textPrimary)
        composerBar.applyTheme(theme, noteDraft)
        sharePreviewOverlay.setBackgroundColor(theme.scrim)
        sharePreviewSheet.background = UiDraw.topRoundedSheet(this, theme.surface, 22)
        clipboardModalOverlay.setBackgroundColor(theme.scrim)
        clipboardModalCard.background = UiDraw.card(this, theme.surface, theme.border, 18)
        clipboardModalTextView.setTextColor(theme.textPrimary)
        imagePreviewOverlay.setBackgroundColor(theme.scrim)
        imagePreviewCard.background = UiDraw.card(this, theme.surface, theme.border, 18)
        imagePreviewTitle.setTextColor(theme.textPrimary)
        imagePreviewMeta.setTextColor(theme.textMuted)
        imagePreviewSentNote.setTextColor(theme.textMuted)
    }

    private fun switchTab(target: AppTab) {
        if (tab != target) {
            tab = target
            if (target == AppTab.WORKSPACE) shouldScrollWorkspaceToBottom = true
            engine.clearError()
        }
        forceRebuild = true
        render()
    }

    private fun resolveConnectionVisual(): StatusVisual {
        val state = engine.deviceStateLabel()
        return when {
            engine.peerJson == null -> StatusVisual("Unpaired", theme.elevated, theme.border, theme.textMuted, theme.textSecondary)
            state.startsWith("Reachable") -> StatusVisual("Connected", theme.successBg, theme.successBorder, theme.success, theme.success)
            state.startsWith("Listening") -> StatusVisual("Offline", theme.warningBg, theme.warningBorder, theme.warning, theme.warning)
            else -> StatusVisual("Paused", theme.elevated, theme.border, theme.textMuted, theme.textSecondary)
        }
    }

    private fun updateHeaderChrome() {
        val visual = resolveConnectionVisual()
        headerStatusPill.background = UiDraw.pill(this, visual.bg, 18, visual.border)
        headerStatusDot.background = UiDraw.pill(this, visual.dot, 10)
        headerStatusLabel.text = visual.label
        headerStatusLabel.setTextColor(visual.text)

        val inWorkspace = !settingsOpen && tab == AppTab.WORKSPACE
        headerLogoView.visibility = if (inWorkspace) View.VISIBLE else View.GONE
        headerSearchBtn.visibility = if (inWorkspace) View.VISIBLE else View.GONE
        headerFilterBtn.visibility = if (inWorkspace) View.VISIBLE else View.GONE
        headerSettingsBtn.visibility = if (settingsOpen) View.GONE else View.VISIBLE
        if (settingsOpen) {
            headerAddDeviceBtn.text = "Done"
            headerAddDeviceBtn.background = UiDraw.card(this, theme.elevated, theme.borderStrong, 10)
            headerAddDeviceBtn.setTextColor(theme.textPrimary)
            headerAddDeviceBtn.visibility = View.VISIBLE
        } else if (tab == AppTab.DEVICES) {
            headerAddDeviceBtn.text = "+ Add"
            headerAddDeviceBtn.background = UiDraw.pill(this, theme.primary, 10)
            headerAddDeviceBtn.setTextColor(Color.WHITE)
            headerAddDeviceBtn.visibility = View.VISIBLE
        } else {
            headerAddDeviceBtn.visibility = View.GONE
        }

        headerSearchBtn.setImageDrawable(
            VectorIconDrawable(AppIcon.SEARCH, if (searchExpanded) theme.accent else theme.textSecondary, dp(20))
        )
        headerSearchBtn.background = UiDraw.pill(
            this, if (searchExpanded) theme.primarySoftBg else Color.TRANSPARENT, 12,
            if (searchExpanded) theme.primarySoftBorder else null
        )
        headerFilterBtn.setImageDrawable(
            VectorIconDrawable(AppIcon.FILTER, if (filtersExpanded) theme.accent else theme.textSecondary, dp(20))
        )
        headerFilterBtn.background = UiDraw.pill(
            this, if (filtersExpanded) theme.primarySoftBg else Color.TRANSPARENT, 12,
            if (filtersExpanded) theme.primarySoftBorder else null
        )
        headerSettingsBtn.setImageDrawable(
            VectorIconDrawable(AppIcon.SETTINGS, if (settingsOpen) theme.accent else theme.textSecondary, dp(20))
        )
        headerSettingsBtn.background = UiDraw.pill(
            this, if (settingsOpen) theme.primarySoftBg else Color.TRANSPARENT, 12,
            if (settingsOpen) theme.primarySoftBorder else null
        )

        when {
            settingsOpen -> {
                headerTitleView.text = "Settings"
                headerStatusPill.visibility = View.GONE
            }
            tab == AppTab.WORKSPACE -> {
                headerTitleView.text = peerDisplayName()
                headerStatusPill.visibility = View.VISIBLE
            }
            tab == AppTab.FILES -> {
                headerTitleView.text = "Files"
                headerStatusPill.visibility = View.VISIBLE
            }
            tab == AppTab.REMOTE -> {
                headerTitleView.text = "Remote"
                headerStatusPill.visibility = View.VISIBLE
            }
            tab == AppTab.DEVICES -> {
                headerTitleView.text = "Devices"
                headerStatusPill.visibility = View.GONE
            }
        }
    }

    private fun render() {
        updateHeaderChrome()

        remoteActiveBar?.let { mainColumn.removeView(it) }
        val activeRemote = engine.incomingRemoteSessionId != null || engine.outgoingRemoteSessionId != null
        remoteActiveBar = if (activeRemote) {
            LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                setBackgroundColor(theme.primarySoftBg)
                setPadding(dp(14), dp(6), dp(12), dp(6))
                val label = when {
                    engine.incomingRemoteSessionId != null && engine.outgoingRemoteSessionId != null -> "Remote control active"
                    engine.incomingRemoteSessionId != null -> "${peerDisplayName()} remote session active"
                    else -> "Controlling ${peerDisplayName()}"
                }
                addView(TextView(context).apply {
                    text = label
                    textSize = 12.5f
                    typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
                    setTextColor(theme.accent)
                }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
                addView(UiKit.compactChip(context, theme, "Stop") {
                    engine.stopIncomingRemoteControl()
                    engine.stopOutgoingRemoteControl()
                })
            }.also { mainColumn.addView(it, 1) }
        } else null

        approvalBar?.let { mainColumn.removeView(it) }
        approvalBar = engine.approval?.let { pending ->
            LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                setBackgroundColor(theme.warningBg)
                setPadding(dp(14), dp(10), dp(14), dp(10))
                addView(TextView(context).apply {
                    text = if (pending.isSession) {
                        "Allow ${engine.peerName} to view MeldHop previews and send navigation/keyboard inputs?"
                    } else {
                        "Allow ${engine.peerName} to use ${pending.command} once?"
                    }
                    textSize = 13f
                    setTextColor(theme.textPrimary)
                    setPadding(0, 0, 0, dp(8))
                })
                addView(LinearLayout(context).apply {
                    orientation = LinearLayout.HORIZONTAL
                    addView(UiKit.secondaryButton(context, theme, "Deny") { pending.result.offer(false) },
                        LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(8) })
                    addView(UiKit.primaryButton(context, theme, if (pending.isSession) "Approve" else "Allow once") {
                        pending.result.offer(true)
                    }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
                })
            }.also { mainColumn.addView(it, if (remoteActiveBar != null) 2 else 1) }
        }

        val err = engine.errorMessage
        if (err.isNotBlank()) {
            errorBannerText.text = err
            errorBannerCard.visibility = View.VISIBLE
        } else {
            errorBannerCard.visibility = View.GONE
        }

        if (engine.activeTransferId != 0L) {
            activeTransferCard.visibility = View.VISIBLE
            val pct = if (engine.activeTotal > 0L) {
                ((engine.activeTransferred * 100L) / engine.activeTotal).toInt().coerceIn(0, 100)
            } else 0
            activeTransferText.text = if (engine.activeTotal > 0L) {
                "${engine.activeTransferLabel} (${engine.formatBytes(engine.activeTransferred)} / ${engine.formatBytes(engine.activeTotal)})"
            } else {
                engine.activeTransferLabel
            }
            activeTransferBar.isIndeterminate = engine.activeTotal <= 0L
            activeTransferBar.progress = pct
        } else {
            activeTransferCard.visibility = View.GONE
        }

        val inWorkspace = !settingsOpen && tab == AppTab.WORKSPACE
        composerBar.updateStatus(
            theme = theme,
            visible = inWorkspace,
            hasStagedShare = pendingShareText != null,
            awaitingNoteConfirm = awaitingNoteConfirmation,
            clipboardSubmittedUntilMs = clipboardSubmittedUntilMs
        )

        bottomNavBar.visibility = if (settingsOpen) View.GONE else View.VISIBLE
        for ((t, views) in navViews) {
            val active = (t == tab)
            views.container.isSelected = active
            val tint = if (active) theme.accent else theme.textMuted
            val iconKind = when (t) {
                AppTab.WORKSPACE -> AppIcon.WORKSPACE
                AppTab.FILES -> AppIcon.FILES
                AppTab.REMOTE -> AppIcon.REMOTE
                AppTab.DEVICES -> AppIcon.DEVICES
            }
            views.container.background = UiDraw.pill(this, if (active) theme.primarySoftBg else Color.TRANSPARENT, 12)
            views.icon.setImageDrawable(VectorIconDrawable(iconKind, tint, dp(21)))
            views.label.setTextColor(tint)
            views.label.typeface = if (active) Typeface.create("sans-serif-medium", Typeface.BOLD) else Typeface.SANS_SERIF
        }

        updateSharePreviewModal()

        val key = "${settingsOpen}|${tab}|${filesSub}|${engine.peerJson != null}|${searchExpanded}|${filtersExpanded}|${inboxCategory}|${pendingShareText != null}"
        val sameWorkspaceScreen = !forceRebuild &&
            renderedThemeDark == theme.dark &&
            inWorkspace &&
            renderedScreenKey == key

        if (sameWorkspaceScreen) {
            workspaceScreen.refreshTimelineOnly(theme, inboxSearch, inboxCategory)
            scrollIfRequested()
            return
        }

        forceRebuild = false
        renderedThemeDark = theme.dark
        renderedScreenKey = key

        when {
            settingsOpen -> {
                scrollToLatestBtn.visibility = View.GONE
                settingsScreen.render(contentContainer, theme, themeMode)
                contentScroll.post { contentScroll.scrollTo(0, 0) }
            }
            tab == AppTab.WORKSPACE -> {
                workspaceScreen.render(contentContainer, theme, inboxSearch, inboxCategory, searchExpanded, filtersExpanded)
                scrollIfRequested()
            }
            tab == AppTab.FILES -> {
                scrollToLatestBtn.visibility = View.GONE
                filesScreen.render(contentContainer, theme, filesSub, dlUrlDraft, dlNameDraft)
                contentScroll.post { contentScroll.scrollTo(0, 0) }
            }
            tab == AppTab.REMOTE -> {
                scrollToLatestBtn.visibility = View.GONE
                remoteScreen.render(contentContainer, theme)
                contentScroll.post { contentScroll.scrollTo(0, 0) }
            }
            tab == AppTab.DEVICES -> {
                scrollToLatestBtn.visibility = View.GONE
                devicesScreen.render(contentContainer, theme, manualIpDraft)
                contentScroll.post { contentScroll.scrollTo(0, 0) }
            }
        }
    }

    private fun scrollIfRequested() {
        if (shouldScrollWorkspaceToBottom) {
            shouldScrollWorkspaceToBottom = false
            contentScroll.post {
                contentScroll.fullScroll(View.FOCUS_DOWN)
                scrollToLatestBtn.visibility = View.GONE
            }
        } else {
            contentScroll.post { updateScrollToLatestVisibility(contentScroll.scrollY) }
        }
    }

    private fun updateScrollToLatestVisibility(scrollY: Int) {
        if (settingsOpen || tab != AppTab.WORKSPACE) {
            scrollToLatestBtn.visibility = View.GONE
            return
        }
        val child = contentScroll.getChildAt(0) ?: return
        val maxScroll = (child.height - contentScroll.height).coerceAtLeast(0)
        val distFromBottom = maxScroll - scrollY
        scrollToLatestBtn.visibility = if (maxScroll > dp(180) && distFromBottom > dp(120)) View.VISIBLE else View.GONE
    }

    // Overlays (Share Preview, Clipboard Review, Lightbox Preview)

    private fun buildSharePreviewOverlay() {
        sharePreviewOverlay = FrameLayout(this).apply {
            visibility = View.GONE
            isClickable = true
            setOnClickListener { dismissSharePreview() }
        }
        sharePreviewSheet = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            isClickable = true
        }
        val handle = View(this).apply { background = UiDraw.pill(this@SenderActivity, Color.parseColor("#94A3B8"), 4) }
        sharePreviewSheet.addView(handle, LinearLayout.LayoutParams(dp(40), dp(4)).apply {
            gravity = Gravity.CENTER_HORIZONTAL
            bottomMargin = dp(12)
        })

        val headerRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val titleCol = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        sharePreviewSourceView = TextView(this).apply {
            textSize = 11.5f
            typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
            setTextColor(theme.accent)
        }
        sharePreviewTitle = TextView(this).apply {
            textSize = 18f
            typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
            setTextColor(theme.textPrimary)
        }
        titleCol.addView(sharePreviewSourceView)
        titleCol.addView(sharePreviewTitle)
        headerRow.addView(titleCol, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        headerRow.addView(UiKit.secondaryButton(this, theme, "Cancel") { dismissSharePreview() })
        sharePreviewSheet.addView(headerRow, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = dp(10) })

        val previewScroll = ScrollView(this)
        sharePreviewItemsHost = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        previewScroll.addView(sharePreviewItemsHost)
        sharePreviewSheet.addView(previewScroll, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = dp(10) })

        sharePreviewFilenameBlock = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            visibility = View.GONE
        }
        sharePreviewFilenameBlock.addView(TextView(this).apply {
            text = "Filename"
            textSize = 11.5f
            typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
            setTextColor(theme.textMuted)
            setPadding(dp(2), 0, dp(2), dp(4))
        })
        sharePreviewFilenameInput = EditText(this).apply {
            textSize = 14f
            isSingleLine = true
            minimumHeight = dp(48)
            setPadding(dp(12), dp(9), dp(12), dp(9))
            addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, st: Int, c: Int, a: Int) {}
                override fun onTextChanged(s: CharSequence?, st: Int, b: Int, c: Int) {}
                override fun afterTextChanged(s: Editable?) { shareCustomFilename = s?.toString() ?: "" }
            })
        }
        sharePreviewFilenameBlock.addView(sharePreviewFilenameInput, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = dp(10) })
        sharePreviewSheet.addView(sharePreviewFilenameBlock)

        val destCard = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = dp(48)
            background = UiDraw.card(this@SenderActivity, theme.bg, theme.border, 12)
            setPadding(dp(12), dp(10), dp(12), dp(10))
            setOnClickListener { chooseChat(null) }
        }
        sharePreviewDestLabel = TextView(this).apply {
            textSize = 13.5f
            typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
            setTextColor(theme.textPrimary)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        }
        sharePreviewDestDot = View(this)
        sharePreviewDestState = TextView(this).apply {
            textSize = 12f
            typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
        }
        destCard.addView(sharePreviewDestLabel, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(8) })
        destCard.addView(sharePreviewDestDot, LinearLayout.LayoutParams(dp(8), dp(8)).apply { rightMargin = dp(6) })
        destCard.addView(sharePreviewDestState)
        sharePreviewSheet.addView(destCard, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = dp(10) })

        sharePreviewUnpairedNote = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            background = UiDraw.card(this@SenderActivity, theme.warningBg, theme.warningBorder, 10)
            setPadding(dp(10), dp(8), dp(10), dp(8))
            visibility = View.GONE
        }
        sharePreviewUnpairedNote.addView(TextView(this).apply {
            text = "Pair a Windows PC under Devices first."
            textSize = 12.5f
            setTextColor(theme.warning)
        }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(8) })
        sharePreviewUnpairedNote.addView(UiKit.compactChip(this, theme, "Devices") {
            dismissSharePreview()
            switchTab(AppTab.DEVICES)
        })
        sharePreviewSheet.addView(sharePreviewUnpairedNote, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = dp(10) })

        sharePreviewSendBtn = UiKit.primaryButton(this, theme, "Send") {
            if (engine.peerJson == null) {
                engine.sendFiles(pendingShareUris)
                return@primaryButton
            }
            val toSend = pendingShareUris
            val names = if (toSend.size == 1 && shareCustomFilename.trim().isNotEmpty()) {
                listOf(shareCustomFilename.trim())
            } else null
            pendingShareUris = emptyList()
            renderedShareUrisRef = null
            shouldScrollWorkspaceToBottom = true
            forceRebuild = true
            engine.sendFiles(toSend, overrideNames = names)
        }
        sharePreviewSheet.addView(sharePreviewSendBtn, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ))

        sharePreviewOverlay.addView(sharePreviewSheet, FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM
        ))
    }

    private fun updateSharePreviewModal() {
        if (pendingShareUris.isEmpty()) {
            sharePreviewOverlay.visibility = View.GONE
            renderedShareUrisRef = null
            return
        }
        sharePreviewOverlay.visibility = View.VISIBLE
        sharePreviewTitle.setTextColor(theme.textPrimary)
        sharePreviewSourceView.setTextColor(theme.accent)
        sharePreviewFilenameInput.setTextColor(theme.textPrimary)
        sharePreviewFilenameInput.background = UiDraw.card(this, theme.bg, theme.borderStrong, 12)
        val peerName = peerDisplayName()
        val visual = resolveConnectionVisual()
        sharePreviewSourceView.text = shareSourceTag
        sharePreviewDestLabel.text = "Destination · $peerName"
        sharePreviewDestLabel.setTextColor(theme.textPrimary)
        sharePreviewDestDot.background = UiDraw.pill(this, visual.dot, 10)
        sharePreviewDestState.text = visual.label
        sharePreviewDestState.setTextColor(visual.text)
        sharePreviewUnpairedNote.visibility = if (engine.peerJson == null) View.VISIBLE else View.GONE

        if (renderedShareUrisRef === pendingShareUris && sharePreviewItemsHost.childCount > 0) return
        renderedShareUrisRef = pendingShareUris
        sharePreviewItemsHost.removeAllViews()

        sharePreviewTitle.text = if (pendingShareUris.size == 1) "Send to $peerName" else "Send ${pendingShareUris.size} files"
        if (pendingShareUris.size == 1) {
            val uri = pendingShareUris.first()
            val (name, sizeBytes) = queryUriNameAndSize(uri)
            shareCustomFilename = name
            sharePreviewFilenameBlock.visibility = View.VISIBLE
            sharePreviewFilenameInput.setText(name)
            val bmp = decodePreviewBitmap(uri, name, 720)
            if (bmp != null) {
                val imgFrame = FrameLayout(this).apply {
                    background = UiDraw.card(this@SenderActivity, theme.thumbBg, theme.border, 16)
                    setPadding(dp(8), dp(8), dp(8), dp(8))
                }
                imgFrame.addView(ImageView(this).apply {
                    setImageBitmap(bmp)
                    scaleType = ImageView.ScaleType.FIT_CENTER
                    adjustViewBounds = true
                    maxHeight = dp(200)
                    clipToOutline = true
                    outlineProvider = UiDraw.roundedOutline(this@SenderActivity, 10)
                }, FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.WRAP_CONTENT, Gravity.CENTER))
                sharePreviewItemsHost.addView(imgFrame, LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { bottomMargin = dp(8) })
            }
            sharePreviewItemsHost.addView(UiKit.surfaceCard(this, theme, bg = theme.bg, radiusDp = 12) {
                addView(TextView(this@SenderActivity).apply {
                    text = name
                    textSize = 14f
                    typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
                    setTextColor(theme.textPrimary)
                    maxLines = 2
                    ellipsize = TextUtils.TruncateAt.END
                })
                sizeBytes?.let {
                    addView(TextView(this@SenderActivity).apply {
                        text = engine.formatBytes(it)
                        textSize = 12f
                        setTextColor(theme.textMuted)
                    })
                }
            })
        } else {
            sharePreviewFilenameBlock.visibility = View.GONE
            shareCustomFilename = ""
            for (uri in pendingShareUris.take(10)) {
                val (name, sizeBytes) = queryUriNameAndSize(uri)
                val row = LinearLayout(this).apply {
                    orientation = LinearLayout.HORIZONTAL
                    gravity = Gravity.CENTER_VERTICAL
                    background = UiDraw.card(this@SenderActivity, theme.bg, theme.border, 12)
                    setPadding(dp(10), dp(8), dp(10), dp(8))
                }
                val bmp = decodePreviewBitmap(uri, name, 192)
                if (bmp != null) {
                    row.addView(ImageView(this).apply {
                        setImageBitmap(bmp)
                        scaleType = ImageView.ScaleType.CENTER_CROP
                        clipToOutline = true
                        outlineProvider = UiDraw.roundedOutline(this@SenderActivity, 8)
                    }, LinearLayout.LayoutParams(dp(44), dp(44)).apply { rightMargin = dp(10) })
                } else {
                    row.addView(
                        UiKit.badge(this, UiKit.fileTypeBadge(name, "file"), theme.primarySoftBg, theme.accent, theme.primarySoftBorder),
                        LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { rightMargin = dp(10) }
                    )
                }
                val info = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
                info.addView(TextView(this).apply {
                    text = name
                    textSize = 13.5f
                    typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
                    setTextColor(theme.textPrimary)
                    maxLines = 1
                    ellipsize = TextUtils.TruncateAt.END
                })
                sizeBytes?.let {
                    info.addView(TextView(this).apply {
                        text = engine.formatBytes(it)
                        textSize = 12f
                        setTextColor(theme.textMuted)
                    })
                }
                row.addView(info, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
                sharePreviewItemsHost.addView(row, LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { bottomMargin = dp(6) })
            }
        }
    }

    private fun dismissSharePreview() {
        pendingShareUris = emptyList()
        renderedShareUrisRef = null
        sharePreviewOverlay.visibility = View.GONE
        forceRebuild = true
        render()
    }

    private fun buildClipboardReviewOverlay() {
        clipboardModalOverlay = FrameLayout(this).apply {
            visibility = View.GONE
            isClickable = true
            setOnClickListener { clipboardModalOverlay.visibility = View.GONE }
        }
        clipboardModalCard = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(18), dp(16), dp(18), dp(16))
            isClickable = true
        }
        clipboardModalCard.addView(TextView(this).apply {
            text = "Share clipboard"
            textSize = 17f
            typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
            setTextColor(theme.textPrimary)
        })
        clipboardModalCard.addView(TextView(this).apply {
            text = "Review clipboard text before sending to ${peerDisplayName()}."
            textSize = 12.5f
            setTextColor(theme.textMuted)
            setPadding(0, dp(4), 0, dp(10))
        })
        val box = ScrollView(this).apply {
            background = UiDraw.card(this@SenderActivity, theme.bg, theme.border, 12)
            setPadding(dp(12), dp(10), dp(12), dp(10))
        }
        clipboardModalTextView = TextView(this).apply { textSize = 13.5f }
        box.addView(clipboardModalTextView)
        clipboardModalCard.addView(box, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, dp(140)
        ).apply { bottomMargin = dp(12) })

        val btnRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.END
        }
        btnRow.addView(UiKit.secondaryButton(this, theme, "Cancel") {
            clipboardModalOverlay.visibility = View.GONE
        }, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { rightMargin = dp(8) })
        btnRow.addView(UiKit.primaryButton(this, theme, "Send clipboard") {
            val text = clipboardDraftText?.trim().orEmpty()
            clipboardModalOverlay.visibility = View.GONE
            if (text.isNotEmpty()) {
                engine.sendTextItem("Clipboard", text) { ok, _ ->
                    if (ok) clipboardSubmittedUntilMs = System.currentTimeMillis() + 3500L
                    shouldScrollWorkspaceToBottom = true
                    forceRebuild = true
                    render()
                }
            }
        })
        clipboardModalCard.addView(btnRow)
        clipboardModalOverlay.addView(clipboardModalCard, FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.WRAP_CONTENT, Gravity.CENTER
        ))
    }

    private fun openClipboardReviewModal() {
        val text = engine.safeClipboard()
        if (text.isNullOrEmpty()) {
            engine.sendClipboardNow()
            return
        }
        clipboardDraftText = text
        clipboardModalTextView.text = text
        clipboardModalOverlay.visibility = View.VISIBLE
    }

    private fun buildImagePreviewOverlay() {
        imagePreviewOverlay = FrameLayout(this).apply {
            visibility = View.GONE
            isClickable = true
            setOnClickListener { dismissImagePreview() }
        }
        imagePreviewCard = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(16), dp(14), dp(16), dp(16))
            isClickable = true
        }
        val topRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val titleCol = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        imagePreviewTitle = TextView(this).apply {
            textSize = 15.5f
            typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
            maxLines = 2
            ellipsize = TextUtils.TruncateAt.END
        }
        imagePreviewMeta = TextView(this).apply {
            textSize = 12f
            setPadding(0, dp(2), 0, 0)
        }
        titleCol.addView(imagePreviewTitle)
        titleCol.addView(imagePreviewMeta)
        topRow.addView(titleCol, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(8) })
        topRow.addView(UiKit.secondaryButton(this, theme, "Close") { dismissImagePreview() })
        imagePreviewCard.addView(topRow, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = dp(10) })

        val frame = FrameLayout(this).apply {
            background = UiDraw.card(this@SenderActivity, theme.bg, theme.border, 12)
            setPadding(dp(6), dp(6), dp(6), dp(6))
        }
        imagePreviewImage = ImageView(this).apply {
            scaleType = ImageView.ScaleType.FIT_CENTER
            adjustViewBounds = true
            maxHeight = dp(360)
        }
        frame.addView(imagePreviewImage, FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.WRAP_CONTENT, Gravity.CENTER
        ))
        imagePreviewCard.addView(frame, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = dp(12) })

        imagePreviewActionsRow = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        imagePreviewActionsRow.addView(UiKit.secondaryButton(this, theme, "Open externally") {
            val item = previewingImageItem ?: return@secondaryButton
            val path = previewingImageLocalPath ?: return@secondaryButton
            openLocalFile(path, item.title)
        }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(8) })
        imagePreviewActionsRow.addView(UiKit.primaryButton(this, theme, "Save to Downloads") {
            val item = previewingImageItem ?: return@primaryButton
            val path = previewingImageLocalPath ?: return@primaryButton
            exportToDownloadsWithDialog(path, item.title)
        }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        imagePreviewCard.addView(imagePreviewActionsRow)

        imagePreviewSentNote = TextView(this).apply {
            textSize = 12.5f
            visibility = View.GONE
        }
        imagePreviewCard.addView(imagePreviewSentNote)

        imagePreviewOverlay.addView(imagePreviewCard, FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.WRAP_CONTENT, Gravity.CENTER
        ))
    }

    private fun showImagePreview(item: InboxStore.InboxItem, displayPath: String, localPath: String?) {
        val bmp = decodeFullPreviewBitmap(displayPath) ?: return
        previewingImageItem = item
        previewingImageLocalPath = localPath
        imagePreviewTitle.text = item.title
        val sizePart = item.sizeBytes?.let { " · ${engine.formatBytes(it)}" } ?: ""
        imagePreviewMeta.text = "${item.arrived}$sizePart"
        imagePreviewImage.setImageBitmap(bmp)
        if (localPath != null) {
            imagePreviewActionsRow.visibility = View.VISIBLE
            imagePreviewSentNote.visibility = View.GONE
        } else {
            imagePreviewActionsRow.visibility = View.GONE
            imagePreviewSentNote.text = "Sent to ${item.sender.ifBlank { peerDisplayName() }} · Cached thumbnail"
            imagePreviewSentNote.visibility = View.VISIBLE
        }
        imagePreviewOverlay.visibility = View.VISIBLE
    }

    private fun dismissImagePreview() {
        imagePreviewOverlay.visibility = View.GONE
        previewingImageItem = null
        previewingImageLocalPath = null
        imagePreviewImage.setImageDrawable(null)
    }

    // Message Actions, Chat Switching, Pickers, and Result Handlers

    private fun chooseChat(forward: InboxStore.InboxItem?) {
        val chats = engine.chats()
        if (chats.isEmpty()) return
        UiDraw.themedAlertBuilder(this, theme)
            .setTitle(if (forward == null) "Switch active device" else "Forward to")
            .setItems(chats.map { (id, name) -> "$name · ${id.take(6)}" }.toTypedArray()) { _, index ->
                try {
                    engine.store.setPref("chat_draft", noteDraft)
                    engine.selectDevice(chats[index].first)
                    noteDraft = forward?.title ?: engine.store.getPref("chat_draft").orEmpty()
                    composerBar.setDraftText(noteDraft)
                    inboxCategory = "All"
                    inboxSearch = ""
                    manualIpDraft = engine.getManualPeerIp()
                    clipboardDraftText = null
                    clipboardModalOverlay.visibility = View.GONE
                    shouldScrollWorkspaceToBottom = true
                    forceRebuild = true
                    render()
                } catch (e: Exception) {
                    Toast.makeText(this, e.message, Toast.LENGTH_SHORT).show()
                }
            }.show()
    }

    private fun showMessageActions(item: InboxStore.InboxItem) {
        val db = engine.store
        val pinned = db.getPref("pinned_${item.id}") == "true"
        val saved = db.getPref("saved_${item.id}") == "true"
        val options = mutableListOf(
            if (pinned) "Unpin" else "Pin",
            if (saved) "Unsave" else "Save message",
            "Reply",
            "Copy"
        )
        if (item.kind == "text" && engine.chats().size > 1) options.add("Forward…")
        options.add("Remove from timeline")
        UiDraw.themedAlertBuilder(this, theme)
            .setTitle("Message options")
            .setItems(options.toTypedArray()) { _, idx ->
                when (options[idx]) {
                    "Pin", "Unpin" -> db.setPref("pinned_${item.id}", (!pinned).toString())
                    "Save message", "Unsave" -> db.setPref("saved_${item.id}", (!saved).toString())
                    "Reply" -> {
                        noteDraft = "> ${item.title.take(160)}\n$noteDraft"
                        composerBar.setDraftText(noteDraft)
                        composerBar.editText.requestFocus()
                    }
                    "Copy" -> copyText(item.title)
                    "Forward…" -> chooseChat(item)
                    else -> db.setPref("hidden_${item.id}", "true")
                }
                forceRebuild = true
                render()
            }.show()
    }

    private fun handleIncomingIntent(intent: Intent?) {
        intent ?: return
        when (intent.action) {
            Intent.ACTION_SEND -> {
                @Suppress("DEPRECATION")
                val streamUri = intent.getParcelableExtra<Uri>(Intent.EXTRA_STREAM)
                val fallbackUri = streamUri ?: extractClipDataUris(intent.clipData).firstOrNull()
                val text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString()
                if (fallbackUri != null) {
                    shareSourceTag = "From Share menu"
                    pendingShareUris = listOf(fallbackUri)
                    renderedShareUrisRef = null
                    pendingShareText = null
                    settingsOpen = false
                    tab = AppTab.WORKSPACE
                    forceRebuild = true
                } else if (!text.isNullOrBlank()) {
                    pendingShareText = text
                    noteDraft = text
                    composerBar.setDraftText(text)
                    pendingShareUris = emptyList()
                    renderedShareUrisRef = null
                    settingsOpen = false
                    tab = AppTab.WORKSPACE
                    forceRebuild = true
                }
                if (engine.peerJson != null) engine.probePeer()
            }
            Intent.ACTION_SEND_MULTIPLE -> {
                @Suppress("DEPRECATION")
                val streamUris = intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM) ?: arrayListOf()
                val uris = if (streamUris.isNotEmpty()) streamUris else extractClipDataUris(intent.clipData)
                if (uris.isNotEmpty()) {
                    shareSourceTag = "From Share menu"
                    pendingShareUris = uris
                    renderedShareUrisRef = null
                    pendingShareText = null
                    settingsOpen = false
                    tab = AppTab.WORKSPACE
                    forceRebuild = true
                    if (engine.peerJson != null) engine.probePeer()
                }
            }
        }
    }

    private fun extractClipDataUris(clip: ClipData?): List<Uri> {
        if (clip == null) return emptyList()
        return (0 until clip.itemCount).mapNotNull { clip.getItemAt(it).uri }
    }

    private fun launchQrScanner() {
        val options = ScanOptions()
            .setDesiredBarcodeFormats(ScanOptions.QR_CODE)
            .setPrompt("Scan pairing QR on Windows MeldHop")
            .setBeepEnabled(false)
        @Suppress("DEPRECATION")
        startActivityForResult(options.createScanIntent(this), REQ_SCAN_QR)
    }

    private fun launchTreePicker(initialUri: Uri?, allowWrite: Boolean) {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).apply {
            addFlags(
                Intent.FLAG_GRANT_READ_URI_PERMISSION or
                    Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION or
                    if (allowWrite) Intent.FLAG_GRANT_WRITE_URI_PERMISSION else 0
            )
            if (initialUri != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                putExtra(DocumentsContract.EXTRA_INITIAL_URI, initialUri)
            }
        }
        @Suppress("DEPRECATION")
        startActivityForResult(intent, REQ_PICK_TREE)
    }

    private fun pickFiles() {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
            putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        }
        @Suppress("DEPRECATION")
        startActivityForResult(intent, REQ_PICK_FILES)
    }

    @Deprecated("Activity result callback")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (resultCode != RESULT_OK || data == null) return
        when (requestCode) {
            REQ_SCAN_QR -> {
                val qr = data.getStringExtra("SCAN_RESULT") ?: return
                val payload = when {
                    qr.startsWith(PAIR_PREFIX_MELDHOP) -> qr.removePrefix(PAIR_PREFIX_MELDHOP)
                    qr.startsWith(PAIR_PREFIX_LEGACY) -> qr.removePrefix(PAIR_PREFIX_LEGACY)
                    qr.trimStart().startsWith("{") -> qr.trim()
                    else -> {
                        UiDraw.themedAlertBuilder(this, theme)
                            .setMessage("Open Devices -> + Add device on Windows MeldHop and scan its pairing QR.")
                            .setPositiveButton("OK", null).show()
                        return
                    }
                }
                UiDraw.themedAlertBuilder(this, theme)
                    .setMessage("Pair with the computer showing this QR?")
                    .setNegativeButton("Cancel", null)
                    .setPositiveButton("Pair") { _, _ ->
                        engine.pairWithInvitation(payload) { res ->
                            res.onFailure {
                                UiDraw.themedAlertBuilder(this, theme)
                                    .setMessage(it.message ?: "Pairing failed.")
                                    .setPositiveButton("OK", null).show()
                            }
                        }
                    }.show()
            }
            REQ_PICK_FILES -> {
                val uris = mutableListOf<Uri>()
                val clip = data.clipData
                if (clip != null) {
                    for (i in 0 until clip.itemCount) clip.getItemAt(i).uri?.let { uris.add(it) }
                } else {
                    data.data?.let { uris.add(it) }
                }
                if (uris.isNotEmpty()) {
                    shareSourceTag = "From Picker"
                    pendingShareUris = uris
                    renderedShareUrisRef = null
                    settingsOpen = false
                    tab = AppTab.WORKSPACE
                    forceRebuild = true
                    if (engine.peerJson != null) engine.probePeer()
                    render()
                }
            }
            REQ_PICK_TREE -> {
                val uri = data.data ?: return
                try {
                    val allowWrite = (data.flags and Intent.FLAG_GRANT_WRITE_URI_PERMISSION) != 0
                    engine.saf.grantTree(uri, allowWrite = allowWrite)
                    forceRebuild = true
                    render()
                } catch (e: Exception) {
                    UiDraw.themedAlertBuilder(this, theme).setMessage(e.message).setPositiveButton("OK", null).show()
                }
            }
        }
    }

    private fun loadCachedThumbnail(path: String): Bitmap? {
        thumbCache.get(path)?.let { return it }
        if (!File(path).exists()) return null
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(path, bounds)
        val maxDim = maxOf(bounds.outWidth, bounds.outHeight)
        val sample = if (maxDim > 192) (maxDim / 128).coerceAtLeast(1) else 1
        val bmp = BitmapFactory.decodeFile(path, BitmapFactory.Options().apply { inSampleSize = sample })
        if (bmp != null) thumbCache.put(path, bmp)
        return bmp
    }

    private fun decodeFullPreviewBitmap(path: String): Bitmap? {
        if (!File(path).exists()) return null
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(path, bounds)
        val maxDim = maxOf(bounds.outWidth, bounds.outHeight)
        var sample = 1
        while (maxDim / sample > 1080) sample *= 2
        return BitmapFactory.decodeFile(path, BitmapFactory.Options().apply { inSampleSize = sample })
    }

    private fun queryUriNameAndSize(uri: Uri): Pair<String, Long?> {
        var name = "Selected file"
        var size: Long? = null
        try {
            contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)
                ?.use { c ->
                    if (c.moveToFirst()) {
                        val nameIdx = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                        val sizeIdx = c.getColumnIndex(OpenableColumns.SIZE)
                        if (nameIdx >= 0) c.getString(nameIdx)?.takeIf { it.isNotBlank() }?.let { name = it }
                        if (sizeIdx >= 0 && !c.isNull(sizeIdx)) size = c.getLong(sizeIdx)
                    }
                }
        } catch (_: Exception) {
        }
        return name to size
    }

    private fun decodePreviewBitmap(uri: Uri, name: String, targetMaxPx: Int): Bitmap? {
        return try {
            val mime = contentResolver.getType(uri) ?: ""
            if (!mime.startsWith("image/") && !guessMime(name).startsWith("image/")) return null
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, bounds) }
            val maxDim = maxOf(bounds.outWidth, bounds.outHeight)
            var sample = 1
            while (maxDim > 0 && maxDim / sample > targetMaxPx) sample *= 2
            contentResolver.openInputStream(uri)?.use {
                BitmapFactory.decodeStream(it, null, BitmapFactory.Options().apply { inSampleSize = sample })
            }
        } catch (_: Exception) {
            null
        }
    }

    private fun exportToDownloadsWithDialog(localPath: String, displayName: String) {
        try {
            val msg = engine.store.exportToDownloads(localPath, displayName, guessMime(displayName))
            UiDraw.themedAlertBuilder(this, theme).setMessage(msg).setPositiveButton("OK", null).show()
        } catch (e: Exception) {
            UiDraw.themedAlertBuilder(this, theme).setMessage(e.message).setPositiveButton("OK", null).show()
        }
    }

    private fun copyText(text: String) {
        val cm = getSystemService(ClipboardManager::class.java)
        cm?.setPrimaryClip(ClipData.newPlainText("MeldHop", text))
        Toast.makeText(this, "Copied to clipboard", Toast.LENGTH_SHORT).show()
    }

    private fun guessMime(filename: String): String {
        val ext = filename.substringAfterLast('.', "").lowercase()
        return MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext) ?: "application/octet-stream"
    }

    private fun isHttpUrl(value: String): Boolean {
        val lower = value.trim().lowercase()
        return lower.startsWith("http://") || lower.startsWith("https://")
    }

    private fun openLocalFile(path: String, displayName: String) {
        try {
            val uri = FileProvider.getUriForFile(this, "dev.nexrelay.sender.fileprovider", File(path))
            val intent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, guessMime(displayName))
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            startActivity(Intent.createChooser(intent, "Open $displayName"))
        } catch (e: ActivityNotFoundException) {
            UiDraw.themedAlertBuilder(this, theme).setMessage("No app available to open $displayName.").setPositiveButton("OK", null).show()
        } catch (e: Exception) {
            UiDraw.themedAlertBuilder(this, theme).setMessage(e.message).setPositiveButton("OK", null).show()
        }
    }

    private fun openValidatedLink(url: String) {
        val trimmed = url.trim()
        if (!isHttpUrl(trimmed)) {
            UiDraw.themedAlertBuilder(this, theme).setMessage("Only http:// or https:// links can be opened.").setPositiveButton("OK", null).show()
            return
        }
        try {
            startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(trimmed)))
        } catch (e: Exception) {
            UiDraw.themedAlertBuilder(this, theme).setMessage(e.message).setPositiveButton("OK", null).show()
        }
    }
}
