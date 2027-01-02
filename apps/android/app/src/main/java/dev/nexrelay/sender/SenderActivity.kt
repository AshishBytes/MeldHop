package dev.nexrelay.sender

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.BitmapFactory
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
        private const val REQ_SAVE_FILE = 104
        private const val REQ_PICK_LAN_SHARE = 105
        private const val REQ_PICK_LOCALSEND_FILES = 106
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

    private var appearance = Appearance()
    private lateinit var theme: ColorScheme
    private var tab = AppTab.WORKSPACE
    private var filesSub = FilesSubTab.THIS_DEVICE
    private var settingsOpen = false

    // Root & shell views
    private lateinit var rootFrame: FrameLayout
    private lateinit var mainColumn: LinearLayout
    private lateinit var topHeaderBar: LinearLayout
    private lateinit var workspaceTabs: LinearLayout
    private var workspaceSection = 0
    private lateinit var headerLogoView: ImageView
    private lateinit var headerTitleView: TextView
    private lateinit var headerStatusPill: LinearLayout
    private lateinit var headerStatusDot: View
    private lateinit var headerStatusLabel: TextView
    private lateinit var headerSearchBtn: ImageButton
    private lateinit var headerFilterBtn: ImageButton
    private lateinit var headerAddDeviceBtn: Button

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
    private val navViews = mutableMapOf<AppTab?, NavItemViews>()

    // Overlays
    private lateinit var sharePreviewOverlay: FrameLayout
    private lateinit var sharePreviewSheet: LinearLayout
    private lateinit var sharePreviewSourceView: TextView
    private lateinit var sharePreviewTitle: TextView
    private lateinit var sharePreviewItemsHost: LinearLayout
    private lateinit var sharePreviewFilenameInput: EditText
    private lateinit var sharePreviewFilenameBlock: LinearLayout
    private lateinit var sharePreviewDestLabel: TextView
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
    private lateinit var appUpdater: AppUpdater
    private lateinit var lanShareServer: LanShareServer
    private lateinit var localSendService: LocalSendService
    private var multicastLock: android.net.wifi.WifiManager.MulticastLock? = null
    private var pendingLocalSendTargets = emptyList<LocalSendService.PeerDevice>()
    private var lanShareDialog: android.app.AlertDialog? = null
    private var lanShareDialogBody: LinearLayout? = null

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
    private var renderedTheme: ColorScheme? = null
    private var forceRebuild: Boolean = true
    private var shouldScrollWorkspaceToBottom: Boolean = true
    private var renderedShareUrisRef: List<Uri>? = null

    private var approvalBar: LinearLayout? = null
    private var remoteActiveBar: LinearLayout? = null

    private val thumbCache = LruCache<String, Bitmap>(40)
    private val observer: () -> Unit = { render() }

    private var exportSource: String? = null

    override fun onSaveInstanceState(outState: Bundle) {
        outState.putString("exportSource", exportSource)
        super.onSaveInstanceState(outState)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        exportSource = savedInstanceState?.getString("exportSource")
        engine = (application as MeldHopApp).engine
        appearance = Appearance.load(this, engine.store.getPref("theme_mode"))
        A11yState.current = AccessibilityPrefs.load(this)
        theme = ColorScheme.resolve(this, appearance)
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
        if (appearance.mode == ThemeMode.SYSTEM) {
            refreshAppearance()
        }
    }

    private fun refreshAppearance(forceShell: Boolean = false) {
        val next = ColorScheme.resolve(this, appearance)
        if (!forceShell && theme.matches(next)) {
            forceRebuild = true
            render()
            return
        }
        // Keep the current editing context when system appearance changes.
        val scrollY = contentScroll.scrollY
        val reviewingClipboard = clipboardModalOverlay.visibility == View.VISIBLE
        val editingName = shareCustomFilename.takeIf { pendingShareUris.size == 1 }
        val preview = imagePreviewImage.drawable.takeIf { imagePreviewOverlay.visibility == View.VISIBLE }
        val title = imagePreviewTitle.text
        val meta = imagePreviewMeta.text
        val note = imagePreviewSentNote.text
        val actionsVisible = imagePreviewActionsRow.visibility
        theme = next
        buildShell()
        forceRebuild = true
        applyThemeChrome()
        render()
        if (reviewingClipboard) {
            clipboardModalTextView.text = clipboardDraftText
            clipboardModalOverlay.visibility = View.VISIBLE
        }
        if (preview != null) {
            imagePreviewImage.setImageDrawable(preview)
            imagePreviewTitle.text = title
            imagePreviewMeta.text = meta
            imagePreviewSentNote.text = note
            imagePreviewActionsRow.visibility = actionsVisible
            imagePreviewSentNote.visibility = if (actionsVisible == View.VISIBLE) View.GONE else View.VISIBLE
            imagePreviewOverlay.visibility = View.VISIBLE
        }
        if (editingName != null) sharePreviewFilenameInput.setText(editingName)
        contentScroll.post { contentScroll.scrollTo(0, scrollY) }
    }

    override fun onDestroy() {
        lanShareDialog?.dismiss()
        lanShareDialog = null
        lanShareServer.onChanged = null
        lanShareServer.onReceivedFromWeb = null
        lanShareServer.stop()
        localSendService.onChanged = null
        localSendService.onReceivedItem = null
        localSendService.onApprovalRequested = null
        localSendService.stop()
        runCatching { multicastLock?.let { if (it.isHeld) it.release() } }
        multicastLock = null
        appUpdater.onStateChanged = null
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
            clipboardModalOverlay.showSurface(false)
            return
        }
        if (pendingShareUris.isNotEmpty()) {
            dismissSharePreview()
            return
        }
        if (settingsOpen) {
            if (!settingsScreen.accessibilityOpen && settingsScreen.clearSearch()) return
            if (settingsScreen.accessibilityOpen) {
                settingsScreen.accessibilityOpen = false
                forceRebuild = true
                render()
                return
            }
            settingsOpen = false
            forceRebuild = true
            render()
            return
        }
        if (tab == AppTab.WORKSPACE && (searchExpanded || filtersExpanded)) {
            if (searchExpanded) headerSearchBtn.performClick() else headerFilterBtn.performClick()
            return
        }
        @Suppress("DEPRECATION")
        super.onBackPressed()
    }

    private fun initControllers() {
        composerBar = ComposerBar(
            activity = this,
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
            onSendNote = sendNote@{ text ->
                if (awaitingNoteConfirmation) return@sendNote
                val submittedDraft = noteDraft
                val submittedShare = pendingShareText
                if (engine.peerJson == null) {
                    engine.sendTextItem("Text", text)
                } else {
                    awaitingNoteConfirmation = true
                    render()
                    engine.sendTextItem("Text", text) { ok, _ ->
                        awaitingNoteConfirmation = false
                        if (ok) {
                            if (pendingShareText == submittedShare) pendingShareText = null
                            if (noteDraft == submittedDraft) composerBar.setDraftText("")
                            shouldScrollWorkspaceToBottom = workspaceSection == 0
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
                onOpenWebDrop = { openWebDropPortal() },
                onReviewClipboard = { openClipboardReviewModal() },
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
                },
                onPickLanShareFiles = { pickLanShareFiles() },
                onOpenWebDrop = { openWebDropPortal() },
                onPickApk = { showApkPickerDialog { uris -> openLanShareSetupDialog(uris, allowUploadDefault = LocalSendPrefs.webAllowUpload(this)) } },
                isLanShareActive = { lanShareServer.isActive() },
                onShowActiveLanShare = { showActiveLanShareDialog() }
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
                onOpenRemote = { switchTab(AppTab.REMOTE) },
                onManualIpDraftChanged = { manualIpDraft = it },
                onOpenWebDrop = { openWebDropPortal() },
                onLocalSendScan = {
                    if (!LocalSendPrefs.discoveryEnabled(this)) {
                        LocalSendPrefs.setDiscoveryEnabled(this, true)
                        restartLocalSend()
                    }
                    localSendService.scanNow()
                },
                onLocalSendSendFiles = ::pickLocalSendFiles,
                onLocalSendSendApk = { dev ->
                    showApkPickerDialog { uris -> sendUrisViaLocalSend(dev, uris) }
                },
                onLocalSendSendText = { dev, note -> sendLocalNote(dev, note) },
                getLocalSendDevices = { localSendService.listDevices() },
                getLocalSendLogs = { synchronized(localSendService.logs) { localSendService.logs.toList() } }
            )
        )

        localSendService = LocalSendService(applicationContext).apply {
            onChanged = {
                if (tab == AppTab.DEVICES && !settingsOpen) {
                    forceRebuild = true
                    render()
                }
            }
            onReceivedItem = { sender, title, size, isText ->
                if (LocalSendPrefs.saveToHistory(this@SenderActivity)) {
                    engine.store.insertInbox(
                        title = title,
                        sender = "LAN · $sender",
                        filePath = null,
                        kind = if (isText) "text" else "file",
                        direction = "received",
                        sizeBytes = size,
                        receipt = "confirmed"
                    )
                }
                Toast.makeText(this@SenderActivity, "Received from $sender: ${title.take(60)}", Toast.LENGTH_LONG).show()
                if (!settingsOpen && tab == AppTab.WORKSPACE) {
                    forceRebuild = true
                    render()
                }
            }
            onApprovalRequested = { sender, summary, totalBytes, callback ->
                UiDraw.themedAlertBuilder(this@SenderActivity, theme)
                    .setTitle("Incoming LAN transfer")
                    .setMessage("$sender wants to send $summary (${engine.formatBytes(totalBytes)}).")
                    .setCancelable(false)
                    .setNegativeButton("Decline") { _, _ -> callback(false) }
                    .setPositiveButton("Accept") { _, _ -> callback(true) }
                    .show()
            }
        }
        restartLocalSend()

        lanShareServer = LanShareServer(applicationContext).apply {
            onReceivedFromWeb = { item ->
                if (LocalSendPrefs.saveToHistory(this@SenderActivity)) {
                    engine.store.insertInbox(
                        title = item.title,
                        sender = item.sender,
                        filePath = null,
                        kind = if (item.isFile) "file" else "text",
                        direction = "received",
                        sizeBytes = item.sizeBytes,
                        receipt = "confirmed"
                    )
                }
                Toast.makeText(this@SenderActivity, "${item.sender}: ${item.title.take(60)}", Toast.LENGTH_LONG).show()
                if (!settingsOpen && tab == AppTab.WORKSPACE) {
                    forceRebuild = true
                    render()
                }
            }
            onChanged = {
                val pending = snapshot().requests.count { it.decision == LanShareServer.Decision.PENDING }
                if (pending > 0 && lanShareDialog?.isShowing != true) {
                    showActiveLanShareDialog()
                } else {
                    renderActiveLanShareBody()
                }
                if (tab == AppTab.FILES && !settingsOpen) {
                    forceRebuild = true
                    render()
                }
            }
        }

        appUpdater = AppUpdater(applicationContext).apply {
            onStateChanged = {
                if (settingsOpen) {
                    forceRebuild = true
                    render()
                }
            }
        }

        settingsScreen = SettingsScreen(
            activity = this,
            onThemeSelected = { next ->
                appearance = next
                appearance.save(this)
                refreshAppearance()
            },
            updater = appUpdater,
            onA11yChanged = { next ->
                A11yState.current = next
                next.save(this)
                refreshAppearance(forceShell = true)
            },
            onQuickAction = { action ->
                when (action) {
                    SettingsScreen.QuickAction.SHARE_WIFI_LINK -> pickLanShareFiles()
                    SettingsScreen.QuickAction.SEND_CLIPBOARD -> openClipboardReviewModal()
                    SettingsScreen.QuickAction.REQUEST_FOLDER -> {
                        settingsOpen = false
                        settingsScreen.accessibilityOpen = false
                        filesSub = FilesSubTab.PAIRED_DEVICE
                        switchTab(AppTab.FILES)
                    }
                    SettingsScreen.QuickAction.PAIR_QR -> {
                        settingsOpen = false
                        settingsScreen.accessibilityOpen = false
                        switchTab(AppTab.DEVICES)
                        launchQrScanner()
                    }
                    SettingsScreen.QuickAction.RECEIVED_FILES -> {
                        settingsOpen = false
                        settingsScreen.accessibilityOpen = false
                        filesSub = FilesSubTab.THIS_DEVICE
                        switchTab(AppTab.FILES)
                    }
                    SettingsScreen.QuickAction.CHECK_UPDATES -> {
                        settingsScreen.accessibilityOpen = false
                        appUpdater.checkForUpdates()
                        forceRebuild = true
                        render()
                    }
                }
            },
            onOpenAccessibilityChanged = {
                forceRebuild = true
                render()
            },
            onLocalSendChanged = {
                restartLocalSend()
                forceRebuild = true
                render()
            }
        )
    }

    private fun restartLocalSend() {
        runCatching { multicastLock?.let { if (it.isHeld) it.release() } }
        if (LocalSendPrefs.discoveryEnabled(this)) {
            runCatching {
                val wm = applicationContext.getSystemService(android.content.Context.WIFI_SERVICE) as? android.net.wifi.WifiManager
                val lock = multicastLock ?: wm?.createMulticastLock("meldhop_localsend")?.apply { setReferenceCounted(false) }
                multicastLock = lock
                lock?.acquire()
            }
            localSendService.restart()
        } else {
            localSendService.stop()
        }
    }

    private fun openWebDropPortal() {
        openLanShareSetupDialog(emptyList(), allowUploadDefault = true)
    }

    private fun pickLocalSendFiles(targets: List<LocalSendService.PeerDevice>) {
        pendingLocalSendTargets = targets.toList()
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
            putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        }
        @Suppress("DEPRECATION")
        startActivityForResult(intent, REQ_PICK_LOCALSEND_FILES)
    }

    private fun requestLocalPin(target: LocalSendService.PeerDevice, retry: (String) -> Unit) {
        if (isFinishing || isDestroyed) return
        val input = UiKit.inputField(this, theme, "Recipient PIN", "") {}.apply {
            inputType = android.text.InputType.TYPE_CLASS_TEXT or android.text.InputType.TYPE_TEXT_VARIATION_PASSWORD
            filters = arrayOf(android.text.InputFilter.LengthFilter(32))
        }
        val warning = if (target.protocol == "http") " · Unencrypted HTTP" else " · HTTPS"
        UiDraw.themedAlertBuilder(this, theme)
            .setTitle("Send to ${target.alias}")
            .setMessage(target.ip + warning)
            .setView(input)
            .setNegativeButton("Cancel", null)
            .setPositiveButton("Try again") { _, _ -> retry(input.text.toString().trim()) }
            .show()
    }

    private fun sendLocalNote(target: LocalSendService.PeerDevice, note: String, pin: String? = null) {
        localSendService.sendText(target, note, pin) { result ->
            result.onSuccess {
                Toast.makeText(this, "Sent to ${target.alias}", Toast.LENGTH_SHORT).show()
            }.onFailure { error ->
                if (error is LocalSendService.PinRequired) requestLocalPin(target) { sendLocalNote(target, note, it) }
                else Toast.makeText(this, error.message ?: "Could not send note", Toast.LENGTH_LONG).show()
            }
        }
    }

    private fun sendUrisViaLocalSend(target: LocalSendService.PeerDevice, uris: List<Uri>, pin: String? = null) {
        if (uris.isEmpty()) return
        Toast.makeText(this, "Sending ${uris.size} item(s) to ${target.alias}…", Toast.LENGTH_SHORT).show()
        localSendService.sendUris(target, uris, pin) { res ->
            res.onSuccess { count ->
                Toast.makeText(this, "Sent $count item(s) to ${target.alias}", Toast.LENGTH_LONG).show()
            }.onFailure { err ->
                if (err is LocalSendService.PinRequired) requestLocalPin(target) { sendUrisViaLocalSend(target, uris, it) }
                else Toast.makeText(this, err.message ?: "LocalSend transfer failed", Toast.LENGTH_LONG).show()
            }
        }
    }

    private fun showApkPickerDialog(onPicked: (List<Uri>) -> Unit) {
        val pm = packageManager
        val mainIntent = Intent(Intent.ACTION_MAIN, null).addCategory(Intent.CATEGORY_LAUNCHER)
        val apps = runCatching { pm.queryIntentActivities(mainIntent, 0) }
            .getOrDefault(emptyList())
            .mapNotNull { ri ->
                val ai = ri.activityInfo?.applicationInfo ?: return@mapNotNull null
                val src = ai.sourceDir ?: return@mapNotNull null
                val f = File(src)
                if (!f.exists() || !f.canRead()) return@mapNotNull null
                val label = runCatching { ri.loadLabel(pm).toString() }.getOrDefault(ai.packageName)
                Triple(label, ai.packageName, f)
            }
            .distinctBy { it.second }
            .sortedBy { it.first.lowercase() }
        if (apps.isEmpty()) {
            Toast.makeText(this, "No shareable installed apps found.", Toast.LENGTH_SHORT).show()
            return
        }
        val selected = BooleanArray(apps.size)
        val labels = apps.map { "${it.first} (${engine.formatBytes(it.third.length())})" }.toTypedArray()
        UiDraw.themedAlertBuilder(this, theme)
            .setTitle("Share installed APK(s)")
            .setMultiChoiceItems(labels, selected) { _, which, isChecked ->
                selected[which] = isChecked
            }
            .setNegativeButton("Cancel", null)
            .setPositiveButton("Share") { _, _ ->
                val picked = apps.indices.filter { selected[it] }.map { Uri.fromFile(apps[it].third) }
                if (picked.isNotEmpty()) onPicked(picked)
            }
            .show()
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
            minimumHeight = dp(Dimen.header)
        }
        topHeaderBar.setPadding(dp(Dimen.page), dp(Dimen.xs), dp(Dimen.page), dp(Dimen.xs))

        headerLogoView = ImageView(this).apply {
            contentDescription = "MeldHop"
            setImageDrawable(BrandMarkDrawable(dp(Dimen.section)))
        }
        topHeaderBar.addView(headerLogoView, LinearLayout.LayoutParams(dp(Dimen.section), dp(Dimen.section)).apply {
            rightMargin = dp(Dimen.md)
        })

        headerTitleView = TextView(this).apply {
            role(Type.HeadlineMd)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        }
        val titleColumn = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            minimumHeight = dp(Dimen.target)
            gravity = Gravity.CENTER_VERTICAL
        }
        titleColumn.addView(headerTitleView)
        topHeaderBar.addView(titleColumn, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = dp(Dimen.sm)
        })

        headerStatusPill = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(Dimen.sm), 0, dp(Dimen.sm), 0)

        }
        headerStatusDot = View(this)
        headerStatusLabel = TextView(this).apply {
            role(Type.LabelMd)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        }
        headerStatusPill.addView(headerStatusDot, LinearLayout.LayoutParams(dp(Dimen.sm), dp(Dimen.sm)).apply { rightMargin = dp(Dimen.sm) })
        headerStatusPill.addView(headerStatusLabel)
        titleColumn.setOnClickListener {
            if (headerStatusPill.visibility == View.VISIBLE) {
                settingsOpen = false
                switchTab(AppTab.DEVICES)
            }
        }
        titleColumn.addView(headerStatusPill, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { rightMargin = dp(Dimen.xs) })

        headerSearchBtn = UiKit.iconButton(this, theme, AppIcon.SEARCH, "Search workspace", false) {
            searchExpanded = !searchExpanded
            if (!searchExpanded) inboxSearch = ""
            shouldScrollWorkspaceToBottom = false
            forceRebuild = true
            render()
            if (searchExpanded) workspaceScreen.searchEdit?.let { field ->
                field.post {
                    contentScroll.scrollTo(0, 0)
                    field.requestFocus()
                    getSystemService(android.view.inputmethod.InputMethodManager::class.java)
                        ?.showSoftInput(field, android.view.inputmethod.InputMethodManager.SHOW_IMPLICIT)
                }
            }
        }
        topHeaderBar.addView(headerSearchBtn)

        headerFilterBtn = UiKit.iconButton(this, theme, AppIcon.FILTER, "Filter timeline", false) {
            filtersExpanded = !filtersExpanded
            if (!filtersExpanded) inboxCategory = "All"
            forceRebuild = true
            render()
            if (filtersExpanded) contentScroll.post { contentScroll.scrollTo(0, 0) }
        }
        topHeaderBar.addView(headerFilterBtn)

        headerAddDeviceBtn = UiKit.primaryButton(this, theme, "Pair") {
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

        mainColumn.addView(topHeaderBar)
        workspaceTabs = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(Dimen.page), 0, dp(Dimen.page), dp(Dimen.xs))
        }
        mainColumn.addView(workspaceTabs)
        rebuildWorkspaceTabs()

        // Dismissible Error Banner
        errorBannerCard = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(Dimen.md), dp(Dimen.sm), dp(Dimen.md), dp(Dimen.sm))
            visibility = View.GONE
        }
        errorBannerText = TextView(this).apply { role(Type.BodyMd) }
        val dismissErrorBtn = UiKit.secondaryButton(this, theme, "Dismiss") { engine.clearError() }
        errorBannerCard.addView(errorBannerText, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = dp(Dimen.sm)
        })
        errorBannerCard.addView(dismissErrorBtn)
        mainColumn.addView(errorBannerCard, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { setMargins(dp(Dimen.lg), dp(Dimen.sm), dp(Dimen.lg), dp(Dimen.xs)) })

        // Active transfer strip
        activeTransferCard = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(Dimen.md), dp(Dimen.sm), dp(Dimen.md), dp(Dimen.sm))
            visibility = View.GONE
        }
        val activeRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        activeTransferText = TextView(this).apply {
            role(Type.LabelMd)
        }
        activeTransferBar = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply { max = 100 }
        activeRow.addView(activeTransferText, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
            rightMargin = dp(Dimen.sm)
        })
        activeRow.addView(UiKit.compactChip(this, theme, "Cancel") { engine.cancelActiveTransfer() })
        activeTransferCard.addView(activeRow)
        activeTransferCard.addView(activeTransferBar, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, dp(Dimen.xs)
        ).apply { topMargin = dp(Dimen.sm) })
        mainColumn.addView(activeTransferCard, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { setMargins(dp(Dimen.lg), dp(Dimen.sm), dp(Dimen.lg), dp(Dimen.xs)) })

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
            setPadding(dp(Dimen.page), dp(Dimen.md), dp(Dimen.page), dp(Dimen.page))
        }
        contentScroll.addView(contentContainer)
        contentHostFrame.addView(contentScroll, FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT
        ))

        scrollToLatestBtn = TextView(this).apply {
            text = "↓ Latest"
            role(Type.LabelMd)
            gravity = Gravity.CENTER
            minimumHeight = dp(Dimen.target)
            setPadding(dp(Dimen.lg), dp(Dimen.sm), dp(Dimen.lg), dp(Dimen.sm))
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
            rightMargin = dp(Dimen.lg)
            bottomMargin = dp(Dimen.md)
        })
        mainColumn.addView(contentHostFrame, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f))

        // Workspace composer and quick actions
        mainColumn.addView(composerBar.build(theme, noteDraft))

        // 4 Primary Destinations Bottom Bar
        bottomNavBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = dp(Dimen.nav)
            setPadding(dp(Dimen.xs), dp(Dimen.xs), dp(Dimen.xs), dp(Dimen.xs))
        }
        // Settings remains an overlay. Remote keeps its own state under Devices.
        for (navTab in listOf(AppTab.WORKSPACE, AppTab.FILES, AppTab.DEVICES, null)) {
            val title = navTab?.label ?: "Settings"
            val itemBox = LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                gravity = Gravity.CENTER
                minimumHeight = dp(Dimen.target)
                setPadding(0, dp(Dimen.xs), 0, dp(Dimen.xs))
                isFocusable = true
                contentDescription = title
                Motion.press(this)
                setOnClickListener {
                    if (navTab == null && !settingsOpen) settingsScreen.clearSearch()
                    settingsOpen = navTab == null
                    if (navTab == null) {
                        forceRebuild = true
                        render()
                    } else switchTab(navTab)
                }
            }
            val iconView = ImageView(this)
            val labelView = TextView(this).apply {
                text = title
                maxLines = 2
                ellipsize = TextUtils.TruncateAt.END
                role(Type.LabelSm)
                gravity = Gravity.CENTER
                setPadding(0, dp(Dimen.xs), 0, 0)
            }
            itemBox.addView(iconView, LinearLayout.LayoutParams(dp(Dimen.header), dp(Dimen.section)))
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
                val sys = insets.getInsets(
                    WindowInsets.Type.systemBars() or WindowInsets.Type.ime() or WindowInsets.Type.displayCutout()
                )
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
            topHeaderBar.setPadding(dp(Dimen.page), dp(Dimen.xs) + topInset, dp(Dimen.page), dp(Dimen.xs))
            mainColumn.setPadding(leftInset, 0, rightInset, bottomInset)
            val keyboard = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                insets.isVisible(WindowInsets.Type.ime())
            } else bottomInset > dp(120)
            bottomNavBar.visibility = if (keyboard) View.GONE else View.VISIBLE
            sharePreviewSheet.setPadding(dp(Dimen.lg), dp(Dimen.md), dp(Dimen.lg), dp(Dimen.lg) + bottomInset)
            imagePreviewOverlay.setPadding(dp(Dimen.lg) + leftInset, dp(Dimen.lg) + topInset, dp(Dimen.lg) + rightInset, dp(Dimen.lg) + bottomInset)
            clipboardModalOverlay.setPadding(dp(Dimen.lg) + leftInset, dp(Dimen.lg) + topInset, dp(Dimen.lg) + rightInset, dp(Dimen.lg) + bottomInset)
            insets
        }
    }

    private fun applyThemeChrome() {
        UiDraw.applySystemBars(this, theme)
        rootFrame.background = theme.workspaceBackground()
        topHeaderBar.background = null
        rebuildWorkspaceTabs()
        headerTitleView.setTextColor(theme.onSurface)
        headerTitleView.role(Type.HeadlineMd)
        bottomNavBar.background = UiDraw.topBorder(this, theme.surface, theme.hairline)
        scrollToLatestBtn.setTextColor(theme.primary)
        scrollToLatestBtn.background = UiDraw.pill(this, theme.surface, Dimen.full, theme.outlineVariant)
        errorBannerCard.background = UiDraw.card(this, theme.errorContainer, theme.outlineVariant, Dimen.bubble)
        errorBannerText.setTextColor(theme.onErrorContainer)
        activeTransferCard.background = UiDraw.card(this, theme.surfaceContainerLow, theme.outlineVariant, Dimen.bubble)
        activeTransferText.setTextColor(theme.onSurface)
        activeTransferBar.progressTintList = android.content.res.ColorStateList.valueOf(theme.primary)
        composerBar.applyTheme(theme, noteDraft)
        sharePreviewOverlay.setBackgroundColor(theme.scrim)
        sharePreviewSheet.background = UiDraw.topRoundedSheet(this, theme.surface, Dimen.sheet)
        clipboardModalOverlay.setBackgroundColor(theme.scrim)
        clipboardModalCard.background = UiDraw.card(this, theme.surface, theme.outlineVariant, Dimen.card)
        clipboardModalTextView.setTextColor(theme.onSurface)
        imagePreviewOverlay.setBackgroundColor(theme.scrim)
        imagePreviewCard.background = UiDraw.card(this, theme.surface, theme.outlineVariant, Dimen.card)
        imagePreviewTitle.setTextColor(theme.onSurface)
        imagePreviewMeta.setTextColor(theme.onSurfaceVariant)
        imagePreviewSentNote.setTextColor(theme.onSurfaceVariant)
    }

    private fun rebuildWorkspaceTabs() {
        workspaceTabs.removeAllViews()
        workspaceTabs.addView(UiKit.segments(this, theme, listOf("Chat", "Clipboard", "History"), workspaceSection) { index ->
            workspaceSection = index
            inboxCategory = "All"
            inboxSearch = ""
            searchExpanded = false
            filtersExpanded = false
            shouldScrollWorkspaceToBottom = index != 2
            rebuildWorkspaceTabs()
            forceRebuild = true
            render()
            if (index == 2) contentScroll.post { contentScroll.scrollTo(0, 0) }
        })
    }

    private fun switchTab(target: AppTab) {
        if (tab != target) {
            tab = target
            if (target == AppTab.WORKSPACE) shouldScrollWorkspaceToBottom = workspaceSection != 2
            engine.clearError()
        }
        forceRebuild = true
        render()
    }

    private fun resolveConnectionVisual(): StatusVisual {
        val state = engine.deviceStateLabel()
        return when {
            engine.peerJson == null -> StatusVisual("Unpaired", theme.surfaceContainer, theme.outlineVariant, theme.onSurfaceVariant, theme.onSurfaceVariant)
            state.startsWith("Reachable") -> StatusVisual("Reachable", theme.successContainer, theme.outlineVariant, theme.success, theme.success)
            state.startsWith("Listening") -> StatusVisual("Offline", theme.onWarning, theme.outlineVariant, theme.warning, theme.warning)
            else -> StatusVisual("Offline", theme.surfaceContainer, theme.outlineVariant, theme.onSurfaceVariant, theme.onSurfaceVariant)
        }
    }

    private fun updateHeaderChrome() {
        val visual = resolveConnectionVisual()
        headerStatusPill.background = UiDraw.pill(this, visual.bg, Dimen.full, visual.border)
        headerStatusDot.background = UiDraw.pill(this, visual.dot, Dimen.full)
        headerStatusLabel.text = visual.label
        headerStatusLabel.setTextColor(visual.text)

        val inWorkspace = !settingsOpen && tab == AppTab.WORKSPACE
        workspaceTabs.visibility = if (inWorkspace) View.VISIBLE else View.GONE
        headerTitleView.role(if (inWorkspace) Type.TitleMd else Type.HeadlineMd)
        headerLogoView.visibility = if (inWorkspace) View.VISIBLE else View.GONE
        headerSearchBtn.visibility = if (inWorkspace) View.VISIBLE else View.GONE
        headerFilterBtn.visibility = if (inWorkspace) View.VISIBLE else View.GONE
        if (settingsOpen) {
            headerAddDeviceBtn.text = "Done"
            headerAddDeviceBtn.background = UiDraw.card(this, theme.surfaceContainer, theme.outlineVariant, Dimen.bubble)
            headerAddDeviceBtn.setTextColor(theme.onSurface)
            headerAddDeviceBtn.visibility = View.VISIBLE
        } else if (tab == AppTab.DEVICES) {
            headerAddDeviceBtn.text = "Pair"
            headerAddDeviceBtn.background = UiDraw.pill(this, theme.primaryContainer, Dimen.full)
            headerAddDeviceBtn.setTextColor(theme.onPrimaryContainer)
            headerAddDeviceBtn.visibility = View.VISIBLE
        } else {
            headerAddDeviceBtn.visibility = View.GONE
        }

        headerSearchBtn.setImageDrawable(
            VectorIconDrawable(AppIcon.SEARCH, if (searchExpanded) theme.primary else theme.onSurfaceVariant, dp(Dimen.icon))
        )
        headerSearchBtn.background = UiDraw.pill(
            this, if (searchExpanded) theme.surfaceContainerLow else ColorScheme.clear, Dimen.chip,
            if (searchExpanded) theme.outlineVariant else null
        )
        headerFilterBtn.setImageDrawable(
            VectorIconDrawable(AppIcon.FILTER, if (filtersExpanded) theme.primary else theme.onSurfaceVariant, dp(Dimen.icon))
        )
        headerFilterBtn.background = UiDraw.pill(
            this, if (filtersExpanded) theme.surfaceContainerLow else ColorScheme.clear, Dimen.chip,
            if (filtersExpanded) theme.outlineVariant else null
        )

        when {
            settingsOpen -> {
                headerTitleView.text = "Settings"
                headerStatusPill.visibility = View.GONE
            }
            tab == AppTab.WORKSPACE -> {
                headerTitleView.text = if (engine.peerJson == null) "Workspace" else peerDisplayName()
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
                setBackgroundColor(theme.surfaceContainerLow)
                setPadding(dp(Dimen.lg), dp(Dimen.sm), dp(Dimen.md), dp(Dimen.sm))
                val label = when {
                    engine.incomingRemoteSessionId != null && engine.outgoingRemoteSessionId != null -> "Remote control active"
                    engine.incomingRemoteSessionId != null -> "${peerDisplayName()} remote session active"
                    else -> "Controlling ${peerDisplayName()}"
                }
                addView(TextView(context).apply {
                    text = label
                    role(Type.LabelMd)
                    setTextColor(theme.primary)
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
                setBackgroundColor(theme.surfaceContainerHigh)
                setPadding(dp(Dimen.lg), dp(Dimen.md), dp(Dimen.lg), dp(Dimen.md))
                addView(TextView(context).apply {
                    text = if (pending.isSession) {
                        "Allow ${engine.peerName} to view MeldHop previews and send navigation/keyboard inputs?"
                    } else {
                        "Allow ${engine.peerName} to use ${pending.command} once?"
                    }
                    role(Type.BodyMd)
                    setTextColor(theme.onSurface)
                    setPadding(0, 0, 0, dp(Dimen.sm))
                })
                addView(LinearLayout(context).apply {
                    orientation = LinearLayout.HORIZONTAL
                    addView(UiKit.secondaryButton(context, theme, "Deny") { pending.result.offer(false) },
                        LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(Dimen.sm) })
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
            activeTransferBar.visibility = if (engine.activeTotal > 0L) View.VISIBLE else View.GONE
            activeTransferBar.progress = pct
        } else {
            activeTransferCard.visibility = View.GONE
        }

        val inWorkspace = !settingsOpen && tab == AppTab.WORKSPACE
        composerBar.updateStatus(
            theme = theme,
            visible = inWorkspace && (workspaceSection == 0 || pendingShareText != null),
            hasStagedShare = pendingShareText != null,
            awaitingNoteConfirm = awaitingNoteConfirmation,
            clipboardSubmittedUntilMs = clipboardSubmittedUntilMs
        )

        for ((t, views) in navViews) {
            val active = if (settingsOpen) t == null else t == tab || (t == AppTab.DEVICES && tab == AppTab.REMOTE)
            views.container.isSelected = active
            val tint = if (active) theme.onSurface else theme.onSurfaceVariant
            val iconKind = when (t) {
                AppTab.WORKSPACE -> AppIcon.WORKSPACE
                AppTab.FILES -> AppIcon.FILES
                AppTab.REMOTE -> AppIcon.REMOTE
                AppTab.DEVICES -> AppIcon.DEVICES
                null -> AppIcon.SETTINGS
            }
            views.container.background = UiDraw.card(this, if (active) theme.selected else ColorScheme.clear, null, Dimen.bubble)
            views.icon.background = null
            views.icon.setPadding(dp(Dimen.md), dp(Dimen.xs), dp(Dimen.md), dp(Dimen.xs))
            views.icon.setImageDrawable(VectorIconDrawable(iconKind, tint, dp(Dimen.icon)))
            views.label.setTextColor(tint)
            views.label.role(Type.LabelSm)
        }

        updateSharePreviewModal()

        workspaceScreen.section = workspaceSection
        val key = "${workspaceSection}|${settingsOpen}|${settingsScreen.accessibilityOpen}|${tab}|${filesSub}|${engine.peerJson != null}|${searchExpanded}|${filtersExpanded}|${inboxCategory}|${pendingShareText != null}"
        if (!A11yState.current.reduceMotion && renderedScreenKey?.substringBeforeLast("|") != key.substringBeforeLast("|")) {
            contentContainer.animate().cancel()
            contentContainer.alpha = 0f
            contentContainer.animate().alpha(1f).setDuration(Motion.enter)
                .setInterpolator(Motion.easeOut).start()
        }
        val sameWorkspaceScreen = !forceRebuild &&
            renderedTheme === theme &&
            inWorkspace &&
            renderedScreenKey == key

        if (sameWorkspaceScreen) {
            workspaceScreen.refreshTimelineOnly(theme, inboxSearch, inboxCategory)
            scrollIfRequested()
            return
        }

        val stayingOnSettings = settingsOpen && renderedScreenKey == key && renderedTheme === theme
        val savedScrollY = if (stayingOnSettings) contentScroll.scrollY else 0

        val rebuildRequested = forceRebuild
        forceRebuild = false
        renderedTheme = theme
        renderedScreenKey = key

        when {
            settingsOpen -> {
                scrollToLatestBtn.visibility = View.GONE
                if (stayingOnSettings && currentFocus is EditText && !rebuildRequested) return
                settingsScreen.render(contentContainer, theme, appearance)
                contentScroll.post { contentScroll.scrollTo(0, savedScrollY) }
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
        if (shouldScrollWorkspaceToBottom && workspaceSection != 2 && !searchExpanded) {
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
        if (settingsOpen || tab != AppTab.WORKSPACE || workspaceSection == 2) {
            scrollToLatestBtn.visibility = View.GONE
            return
        }
        val child = contentScroll.getChildAt(0) ?: return
        val maxScroll = (child.height - contentScroll.height).coerceAtLeast(0)
        val distFromBottom = maxScroll - scrollY
        scrollToLatestBtn.visibility = if (maxScroll > dp(Dimen.touchpad) && distFromBottom > dp(Dimen.attachmentPreview)) View.VISIBLE else View.GONE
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
        val handle = View(this).apply { background = UiDraw.pill(this@SenderActivity, theme.outline, Dimen.full) }
        sharePreviewSheet.addView(handle, LinearLayout.LayoutParams(dp(Dimen.mark), dp(Dimen.xs)).apply {
            gravity = Gravity.CENTER_HORIZONTAL
            bottomMargin = dp(Dimen.md)
        })

        val headerRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val titleCol = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        sharePreviewSourceView = TextView(this).apply {
            role(Type.LabelMd)
            setTextColor(theme.primary)
        }
        sharePreviewTitle = TextView(this).apply {
            role(Type.HeadlineMd)
            setTextColor(theme.onSurface)
        }
        titleCol.addView(sharePreviewSourceView)
        titleCol.addView(sharePreviewTitle)
        headerRow.addView(titleCol, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        headerRow.addView(UiKit.secondaryButton(this, theme, "Cancel") { dismissSharePreview() })
        sharePreviewSheet.addView(headerRow, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = dp(Dimen.md) })

        val previewScroll = ScrollView(this)
        sharePreviewItemsHost = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        previewScroll.addView(sharePreviewItemsHost)
        sharePreviewSheet.addView(previewScroll, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = dp(Dimen.md) })

        sharePreviewFilenameBlock = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            visibility = View.GONE
        }
        sharePreviewFilenameBlock.addView(TextView(this).apply {
            text = "Filename"
            role(Type.LabelMd)
            setTextColor(theme.onSurfaceVariant)
            setPadding(dp(Dimen.xs), 0, dp(Dimen.xs), dp(Dimen.xs))
        })
        sharePreviewFilenameInput = EditText(this).apply {
            role(Type.BodyMd)
            isSingleLine = true
            minimumHeight = dp(Dimen.target)
            setPadding(dp(Dimen.md), dp(Dimen.sm), dp(Dimen.md), dp(Dimen.sm))
            addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, st: Int, c: Int, a: Int) {}
                override fun onTextChanged(s: CharSequence?, st: Int, b: Int, c: Int) {}
                override fun afterTextChanged(s: Editable?) { shareCustomFilename = s?.toString() ?: "" }
            })
        }
        sharePreviewFilenameBlock.addView(sharePreviewFilenameInput, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = dp(Dimen.md) })
        sharePreviewSheet.addView(sharePreviewFilenameBlock)

        val destCard = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = dp(Dimen.target)
            background = UiDraw.card(this@SenderActivity, theme.surface, theme.outlineVariant, Dimen.bubble)
            setPadding(dp(Dimen.md), dp(Dimen.md), dp(Dimen.md), dp(Dimen.md))
            setOnClickListener { chooseChat(null) }
        }
        sharePreviewDestLabel = TextView(this).apply {
            role(Type.LabelLg)
            setTextColor(theme.onSurface)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        }
        sharePreviewDestState = TextView(this).apply {
            role(Type.LabelMd)
        }
        destCard.addView(sharePreviewDestLabel, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(Dimen.sm) })
        destCard.addView(sharePreviewDestState)
        sharePreviewSheet.addView(destCard, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = dp(Dimen.md) })

        sharePreviewUnpairedNote = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            background = UiDraw.card(this@SenderActivity, theme.onWarning, theme.outlineVariant, Dimen.bubble)
            setPadding(dp(Dimen.md), dp(Dimen.sm), dp(Dimen.md), dp(Dimen.sm))
            visibility = View.GONE
        }
        sharePreviewUnpairedNote.addView(TextView(this).apply {
            text = "Pair a Windows PC under Devices first."
            role(Type.BodySm)
            setTextColor(theme.warning)
        }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(Dimen.sm) })
        sharePreviewUnpairedNote.addView(UiKit.compactChip(this, theme, "Devices") {
            dismissSharePreview()
            switchTab(AppTab.DEVICES)
        })
        sharePreviewSheet.addView(sharePreviewUnpairedNote, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = dp(Dimen.md) })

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
        sharePreviewSheet.addView(UiKit.secondaryButton(this, theme, "Share via Wi-Fi link (no app)") {
            val uris = pendingShareUris
            if (uris.isNotEmpty()) {
                pendingShareUris = emptyList()
                renderedShareUrisRef = null
                updateSharePreviewModal()
                openLanShareSetupDialog(uris)
            }
        }, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { topMargin = dp(Dimen.sm) })

        sharePreviewOverlay.addView(sharePreviewSheet, FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM
        ))
    }

    private fun updateSharePreviewModal() {
        if (pendingShareUris.isEmpty()) {
            sharePreviewOverlay.showSurface(false)
            renderedShareUrisRef = null
            return
        }
        sharePreviewOverlay.showSurface(true)
        sharePreviewTitle.setTextColor(theme.onSurface)
        sharePreviewSourceView.setTextColor(theme.primary)
        sharePreviewFilenameInput.setTextColor(theme.onSurface)
        sharePreviewFilenameInput.background = UiDraw.field(this, theme, theme.surface)
        val peerName = peerDisplayName()
        val visual = resolveConnectionVisual()
        sharePreviewSourceView.text = shareSourceTag
        sharePreviewDestLabel.text = "Destination · $peerName"
        sharePreviewDestLabel.setTextColor(theme.onSurface)
        sharePreviewDestState.text = visual.label
        sharePreviewDestState.setTextColor(visual.text)
        sharePreviewDestState.background = UiDraw.pill(this, visual.bg, stroke = visual.border)
        sharePreviewDestState.setPadding(dp(Dimen.sm), dp(Dimen.xs), dp(Dimen.sm), dp(Dimen.xs))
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
                    background = UiDraw.card(this@SenderActivity, theme.surfaceContainer, theme.outlineVariant, Dimen.card)
                    setPadding(dp(Dimen.sm), dp(Dimen.sm), dp(Dimen.sm), dp(Dimen.sm))
                }
                imgFrame.addView(ImageView(this).apply {
                    setImageBitmap(bmp)
                    scaleType = ImageView.ScaleType.FIT_CENTER
                    adjustViewBounds = true
                    maxHeight = dp(Dimen.modalPreview)
                    clipToOutline = true
                    outlineProvider = UiDraw.roundedOutline(this@SenderActivity, Dimen.bubble)
                }, FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.WRAP_CONTENT, Gravity.CENTER))
                sharePreviewItemsHost.addView(imgFrame, LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { bottomMargin = dp(Dimen.sm) })
            }
            sharePreviewItemsHost.addView(UiKit.surfaceCard(this, theme, bg = theme.surface, radiusDp = Dimen.bubble) {
                addView(TextView(this@SenderActivity).apply {
                    text = name
                    role(Type.LabelLg)
                    setTextColor(theme.onSurface)
                    maxLines = 2
                    ellipsize = TextUtils.TruncateAt.END
                })
                sizeBytes?.let {
                    addView(TextView(this@SenderActivity).apply {
                        text = engine.formatBytes(it)
                        role(Type.BodySm)
                        setTextColor(theme.onSurfaceVariant)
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
                    background = UiDraw.card(this@SenderActivity, theme.surface, theme.outlineVariant, Dimen.bubble)
                    setPadding(dp(Dimen.md), dp(Dimen.sm), dp(Dimen.md), dp(Dimen.sm))
                }
                val bmp = decodePreviewBitmap(uri, name, 192)
                if (bmp != null) {
                    row.addView(ImageView(this).apply {
                        setImageBitmap(bmp)
                        scaleType = ImageView.ScaleType.CENTER_CROP
                        clipToOutline = true
                        outlineProvider = UiDraw.roundedOutline(this@SenderActivity, Dimen.chip)
                    }, LinearLayout.LayoutParams(dp(Dimen.target), dp(Dimen.target)).apply { rightMargin = dp(Dimen.md) })
                } else {
                    row.addView(
                        UiKit.badge(this, UiKit.fileTypeBadge(name, "file"), theme.surfaceContainerLow, theme.primary, theme.outlineVariant),
                        LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { rightMargin = dp(Dimen.md) }
                    )
                }
                val info = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
                info.addView(TextView(this).apply {
                    text = name
                    role(Type.LabelLg)
                    setTextColor(theme.onSurface)
                    maxLines = 1
                    ellipsize = TextUtils.TruncateAt.END
                })
                sizeBytes?.let {
                    info.addView(TextView(this).apply {
                        text = engine.formatBytes(it)
                        role(Type.BodySm)
                        setTextColor(theme.onSurfaceVariant)
                    })
                }
                row.addView(info, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
                sharePreviewItemsHost.addView(row, LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { bottomMargin = dp(Dimen.sm) })
            }
        }
    }

    private fun dismissSharePreview() {
        pendingShareUris = emptyList()
        renderedShareUrisRef = null
        sharePreviewOverlay.showSurface(false)
        forceRebuild = true
        render()
    }

    private fun buildClipboardReviewOverlay() {
        clipboardModalOverlay = FrameLayout(this).apply {
            visibility = View.GONE
            isClickable = true
            setOnClickListener { clipboardModalOverlay.showSurface(false) }
        }
        clipboardModalCard = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(Dimen.lg), dp(Dimen.lg), dp(Dimen.lg), dp(Dimen.lg))
            isClickable = true
        }
        clipboardModalCard.addView(TextView(this).apply {
            text = "Share clipboard"
            role(Type.TitleMd)
            setTextColor(theme.onSurface)
        })
        clipboardModalCard.addView(TextView(this).apply {
            text = "Review clipboard text before sending to ${peerDisplayName()}."
            role(Type.BodySm)
            setTextColor(theme.onSurfaceVariant)
            setPadding(0, dp(Dimen.xs), 0, dp(Dimen.md))
        })
        val box = ScrollView(this).apply {
            background = UiDraw.card(this@SenderActivity, theme.surface, theme.outlineVariant, Dimen.bubble)
            setPadding(dp(Dimen.md), dp(Dimen.md), dp(Dimen.md), dp(Dimen.md))
        }
        clipboardModalTextView = TextView(this).apply { role(Type.BodyMd) }
        box.addView(clipboardModalTextView)
        clipboardModalCard.addView(box, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, dp(Dimen.filePreview)
        ).apply { bottomMargin = dp(Dimen.md) })

        val btnRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.END
        }
        btnRow.addView(UiKit.secondaryButton(this, theme, "Cancel") {
            clipboardModalOverlay.showSurface(false)
        }, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { rightMargin = dp(Dimen.sm) })
        btnRow.addView(UiKit.primaryButton(this, theme, "Send clipboard") {
            val text = clipboardDraftText?.trim().orEmpty()
            clipboardModalOverlay.showSurface(false)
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
            val cm = getSystemService(android.content.ClipboardManager::class.java)
            val hasImage = cm?.primaryClipDescription?.let { desc ->
                (0 until desc.mimeTypeCount).any { desc.getMimeType(it).startsWith("image/") }
            } == true
            if (hasImage) {
                UiDraw.themedAlertBuilder(this, theme)
                    .setTitle("Send clipboard image?")
                    .setMessage("Review before sending the current clipboard image to ${peerDisplayName()}.")
                    .setPositiveButton("Send") { _, _ -> engine.sendClipboardNow() }
                    .setNegativeButton("Cancel", null)
                    .show()
            } else {
                engine.sendClipboardNow()
            }
            return
        }
        clipboardDraftText = text
        clipboardModalTextView.text = text
        clipboardModalOverlay.showSurface(true)
    }

    private fun buildImagePreviewOverlay() {
        imagePreviewOverlay = FrameLayout(this).apply {
            visibility = View.GONE
            isClickable = true
            setOnClickListener { dismissImagePreview() }
        }
        imagePreviewCard = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(Dimen.lg), dp(Dimen.lg), dp(Dimen.lg), dp(Dimen.lg))
            isClickable = true
        }
        val topRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val titleCol = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        imagePreviewTitle = TextView(this).apply {
            role(Type.TitleMd)
            maxLines = 2
            ellipsize = TextUtils.TruncateAt.END
        }
        imagePreviewMeta = TextView(this).apply {
            role(Type.BodySm)
            setPadding(0, dp(Dimen.xs), 0, 0)
        }
        titleCol.addView(imagePreviewTitle)
        titleCol.addView(imagePreviewMeta)
        topRow.addView(titleCol, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(Dimen.sm) })
        topRow.addView(UiKit.secondaryButton(this, theme, "Close") { dismissImagePreview() })
        imagePreviewCard.addView(topRow, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = dp(Dimen.md) })

        val frame = FrameLayout(this).apply {
            background = UiDraw.card(this@SenderActivity, theme.surface, theme.outlineVariant, Dimen.bubble)
            setPadding(dp(Dimen.sm), dp(Dimen.sm), dp(Dimen.sm), dp(Dimen.sm))
        }
        imagePreviewImage = ImageView(this).apply {
            scaleType = ImageView.ScaleType.FIT_CENTER
            adjustViewBounds = true
            maxHeight = dp(Dimen.previewMax)
        }
        frame.addView(imagePreviewImage, FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.WRAP_CONTENT, Gravity.CENTER
        ))
        imagePreviewCard.addView(frame, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { bottomMargin = dp(Dimen.md) })

        imagePreviewActionsRow = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        imagePreviewActionsRow.addView(UiKit.secondaryButton(this, theme, "Open externally") {
            val item = previewingImageItem ?: return@secondaryButton
            val path = previewingImageLocalPath ?: return@secondaryButton
            openLocalFile(path, item.title)
        }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(Dimen.sm) })
        imagePreviewActionsRow.addView(UiKit.primaryButton(this, theme, "Save to Downloads") {
            val item = previewingImageItem ?: return@primaryButton
            val path = previewingImageLocalPath ?: return@primaryButton
            exportToDownloadsWithDialog(path, item.title)
        }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        imagePreviewCard.addView(imagePreviewActionsRow)

        imagePreviewSentNote = TextView(this).apply {
            role(Type.BodySm)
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
        imagePreviewOverlay.showSurface(true)
    }

    private fun dismissImagePreview() {
        imagePreviewOverlay.showSurface(false)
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
                    workspaceSection = 0
                    rebuildWorkspaceTabs()
                    inboxSearch = ""
                    manualIpDraft = engine.getManualPeerIp()
                    clipboardDraftText = null
                    clipboardModalOverlay.showSurface(false)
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

    private fun pickLanShareFiles() {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
            putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        }
        @Suppress("DEPRECATION")
        startActivityForResult(intent, REQ_PICK_LAN_SHARE)
    }

    private fun openLanShareSetupDialog(uris: List<Uri>, allowUploadDefault: Boolean = LocalSendPrefs.webAllowUpload(this)) {
        val netInfo = NetworkStatus.inspect(this)
        if (netInfo.ipv4Addresses.isEmpty()) {
            UiDraw.themedAlertBuilder(this, theme)
                .setTitle("No Wi-Fi network")
                .setMessage("Connect to Wi-Fi or turn on hotspot first, then try again.")
                .setPositiveButton("OK", null)
                .show()
            return
        }
        var selectedIpIdx = 0
        var mode = if (LocalSendPrefs.webAutoAccept(this)) {
            LanShareServer.ApprovalMode.ALLOW_EVERYONE
        } else {
            LanShareServer.ApprovalMode.MANUAL_APPROVE
        }
        var ttlIdx = 0
        val d = { v: Int -> UiDraw.dp(this, v) }
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(d(Dimen.page), d(Dimen.md), d(Dimen.page), d(Dimen.sm))
        }
        root.addView(TextView(this).apply {
            text = when {
                uris.isEmpty() -> "Share a link or message with a browser. Allow uploads to receive files and replies."
                uris.size == 1 -> "Sharing 1 file on your local Wi-Fi."
                else -> "Sharing ${uris.size} files (individual or .zip)."
            }
            role(Type.BodyMd)
            setTextColor(theme.onSurface)
        })
        val tint = android.content.res.ColorStateList(
            arrayOf(intArrayOf(android.R.attr.state_checked), intArrayOf()),
            intArrayOf(theme.primary, theme.onSurfaceVariant)
        )
        val firstAddr = netInfo.ipv4Addresses[0]
        val isCarrierDefault = Regex("""\((rmnet|ccmni|pdp|tun|ppp)""", RegexOption.IGNORE_CASE).containsMatchIn(firstAddr)
        var moreExpanded = isCarrierDefault
        val netLabel = TextView(this).apply {
            text = "Network: $firstAddr"
            role(Type.MonoSm)
            setTextColor(theme.onSurfaceVariant)
            setPadding(0, d(Dimen.xs), 0, d(Dimen.sm))
        }
        root.addView(netLabel)
        val messageInput = UiKit.inputField(this, theme, "Optional message or link for the browser", "") {}.apply {
            setSingleLine(false)
            maxLines = 4
            filters = arrayOf(android.text.InputFilter.LengthFilter(3000))
        }
        root.addView(messageInput)
        val defaultsSummary = TextView(this).apply {
            val askWord = if (mode == LanShareServer.ApprovalMode.MANUAL_APPROVE) "ask before access" else "allow everyone"
            val replyWord = if (allowUploadDefault) "replies on" else "send only"
            text = "Safe defaults: $askWord · $replyWord · expires in 15 min · plain HTTP (trusted Wi-Fi only)."
            role(Type.BodySm)
            setTextColor(theme.onSurfaceVariant)
            setPadding(0, d(Dimen.sm), 0, d(Dimen.xs))
        }
        root.addView(defaultsSummary)

        val moreBox = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            visibility = if (moreExpanded) View.VISIBLE else View.GONE
            setPadding(0, d(Dimen.xs), 0, 0)
        }
        lateinit var moreToggle: android.widget.Button
        moreToggle = UiKit.secondaryButton(
            this, theme,
            if (moreExpanded) "Hide more options" else "More options (network, PIN, expiry)"
        ) {
            moreExpanded = !moreExpanded
            moreBox.visibility = if (moreExpanded) View.VISIBLE else View.GONE
            moreToggle.text = if (moreExpanded) {
                "Hide more options"
            } else {
                "More options (network, PIN, expiry)"
            }
        }
        root.addView(moreToggle, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { topMargin = d(Dimen.xs); bottomMargin = d(Dimen.xs) })

        val ipGroup = android.widget.RadioGroup(this)
        if (netInfo.ipv4Addresses.size > 1) {
            moreBox.addView(TextView(this).apply {
                text = "Choose network"
                role(Type.LabelMd)
                setTextColor(theme.onSurface)
                setPadding(0, d(Dimen.xs), 0, 0)
            })
            netInfo.ipv4Addresses.forEachIndexed { idx, addr ->
                ipGroup.addView(android.widget.RadioButton(this).apply {
                    text = addr
                    id = idx + 1
                    isChecked = idx == 0
                    buttonTintList = tint
                    setTextColor(theme.onSurface)
                })
            }
            ipGroup.setOnCheckedChangeListener { _, checkedId ->
                selectedIpIdx = (checkedId - 1).coerceAtLeast(0)
                netLabel.text = "Network: ${netInfo.ipv4Addresses.getOrElse(selectedIpIdx) { firstAddr }}"
            }
            moreBox.addView(ipGroup)
        }
        val askToggle = android.widget.CheckBox(this).apply {
            text = "Ask me before each access (recommended)"
            isChecked = mode == LanShareServer.ApprovalMode.MANUAL_APPROVE
            buttonTintList = tint
            setTextColor(theme.onSurface)
            setOnCheckedChangeListener { _, checked ->
                mode = if (checked) LanShareServer.ApprovalMode.MANUAL_APPROVE else LanShareServer.ApprovalMode.ALLOW_EVERYONE
            }
        }
        moreBox.addView(askToggle)
        val allowUploadBox = android.widget.CheckBox(this).apply {
            text = "Allow browser uploads & messages (two-way)"
            isChecked = allowUploadDefault
            buttonTintList = tint
            setTextColor(theme.onSurface)
        }
        moreBox.addView(allowUploadBox)
        val oneTimeBox = android.widget.CheckBox(this).apply {
            text = "One-time download (stop after 1 download)"
            isChecked = false
            buttonTintList = tint
            setTextColor(theme.onSurface)
        }
        moreBox.addView(oneTimeBox)
        val pwInput = UiKit.inputField(this, theme, "Optional password / PIN", "") {}.apply {
            inputType = android.text.InputType.TYPE_CLASS_TEXT or android.text.InputType.TYPE_TEXT_VARIATION_PASSWORD
        }
        moreBox.addView(pwInput, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply { topMargin = d(Dimen.sm) })
        val ttlSpinner = android.widget.Spinner(this).apply {
            adapter = android.widget.ArrayAdapter(
                this@SenderActivity,
                android.R.layout.simple_spinner_dropdown_item,
                listOf("Expires in 15 min", "Expires in 1 hour", "Until stopped")
            )
            onItemSelectedListener = object : android.widget.AdapterView.OnItemSelectedListener {
                override fun onItemSelected(parent: android.widget.AdapterView<*>?, view: View?, pos: Int, id: Long) {
                    ttlIdx = pos
                }
                override fun onNothingSelected(parent: android.widget.AdapterView<*>?) {}
            }
        }
        moreBox.addView(ttlSpinner)
        root.addView(moreBox)
        val setupDlg = UiDraw.themedAlertBuilder(this, theme)
            .setTitle("Share via browser link")
            .setView(android.widget.ScrollView(this).apply { addView(root) })
            .setNegativeButton("Cancel", null)
            .setPositiveButton("Start sharing") { _, _ ->
                val ip = netInfo.ipv4Addresses.getOrElse(selectedIpIdx) { netInfo.ipv4Addresses[0] }
                val ttlMin = when (ttlIdx) {
                    0 -> 15
                    1 -> 60
                    else -> null
                }
                val res = lanShareServer.start(
                    bindIp = ip,
                    uris = uris,
                    password = pwInput.text.toString(),
                    initialMode = mode,
                    oneTimeDownload = oneTimeBox.isChecked,
                    ttlMinutes = ttlMin,
                    allowBrowserUpload = allowUploadBox.isChecked,
                    message = messageInput.text.toString()
                )
                res.onSuccess { showActiveLanShareDialog() }
                    .onFailure { err ->
                        Toast.makeText(this, err.message ?: "Could not start Wi-Fi share", Toast.LENGTH_LONG).show()
                    }
            }
            .create()
        setupDlg.show()
        UiDraw.styleDialog(setupDlg, theme)
    }

    private fun showActiveLanShareDialog() {
        if (lanShareDialog?.isShowing == true) {
            renderActiveLanShareBody()
            return
        }
        val body = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(Dimen.page), dp(Dimen.md), dp(Dimen.page), dp(Dimen.sm))
        }
        lanShareDialogBody = body
        renderActiveLanShareBody()
        val dlg = UiDraw.themedAlertBuilder(this, theme)
            .setTitle("Wi-Fi share link")
            .setView(android.widget.ScrollView(this).apply { addView(body) })
            .setNegativeButton("Hide", null)
            .setPositiveButton("Stop sharing") { _, _ -> lanShareServer.stop() }
            .setOnDismissListener {
                lanShareDialog = null
                lanShareDialogBody = null
            }
            .create()
        dlg.show()
        UiDraw.styleDialog(dlg, theme)
        lanShareDialog = dlg
    }

    private fun renderActiveLanShareBody() {
        val body = lanShareDialogBody ?: return
        val snap = lanShareServer.snapshot()
        val d = { v: Int -> UiDraw.dp(this, v) }
        body.removeAllViews()
        body.addView(TextView(this).apply {
            text = if (snap.active) "${snap.summaryName} · active" else snap.statusNote
            role(Type.TitleSm)
            setTextColor(if (snap.active) theme.onSurface else theme.error)
        })
        if (snap.active) {
            snap.qrBitmap?.let { bmp ->
                body.addView(ImageView(this).apply {
                    contentDescription = "Wi-Fi share QR code"
                    setImageBitmap(bmp)
                    scaleType = ImageView.ScaleType.FIT_CENTER
                }, LinearLayout.LayoutParams(d(190), d(190)).apply {
                    gravity = Gravity.CENTER_HORIZONTAL
                    topMargin = d(Dimen.sm)
                    bottomMargin = d(Dimen.sm)
                })
            }
            body.addView(TextView(this).apply {
                text = snap.url
                role(Type.MonoSm)
                setTextColor(theme.primary)
            })
            body.addView(UiKit.secondaryButton(this, theme, "Copy link") {
                copyText(snap.url)
                Toast.makeText(this, "Link copied", Toast.LENGTH_SHORT).show()
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { topMargin = d(Dimen.xs) })

            val modeRow = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                setPadding(0, d(Dimen.sm), 0, d(Dimen.xs))
            }
            modeRow.addView(UiKit.filterPill(
                this, theme, "Ask me first",
                snap.approvalMode == LanShareServer.ApprovalMode.MANUAL_APPROVE
            ) { lanShareServer.setApprovalMode(LanShareServer.ApprovalMode.MANUAL_APPROVE) },
                LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT)
                    .apply { marginEnd = d(Dimen.sm) })
            modeRow.addView(UiKit.filterPill(
                this, theme, "Allow everyone",
                snap.approvalMode == LanShareServer.ApprovalMode.ALLOW_EVERYONE
            ) { lanShareServer.setApprovalMode(LanShareServer.ApprovalMode.ALLOW_EVERYONE) })
            body.addView(modeRow)

            val meta = buildString {
                append(if (snap.passwordEnabled) "Password on" else "No password")
                if (snap.oneTime) append(" · One-time")
                if (snap.allowUpload) append(" · Two-way upload on")
                append(" · ${snap.downloadsCompleted} down · ${snap.uploadsCompleted} up")
                snap.expiresInSecs?.let { append(" · ${it / 60}m left") }
            }
            body.addView(TextView(this).apply {
                text = meta
                role(Type.BodySm)
                setTextColor(theme.onSurfaceVariant)
            })
        }
        if (snap.requests.isNotEmpty()) {
            body.addView(TextView(this).apply {
                text = "Incoming requests"
                role(Type.LabelLg)
                setTextColor(theme.onSurface)
                setPadding(0, d(Dimen.md), 0, d(Dimen.xs))
            })
            for (req in snap.requests) {
                val card = UiKit.surfaceCard(this, theme, padV = Dimen.sm) {
                    addView(TextView(this@SenderActivity).apply {
                        text = "${req.clientHint} · ${req.peerIp}"
                        role(Type.BodySm)
                        setTextColor(theme.onSurface)
                    })
                    when (req.decision) {
                        LanShareServer.Decision.PENDING -> {
                            val btns = LinearLayout(this@SenderActivity).apply {
                                orientation = LinearLayout.HORIZONTAL
                                setPadding(0, d(Dimen.xs), 0, 0)
                            }
                            btns.addView(UiKit.primaryButton(this@SenderActivity, theme, "Approve") {
                                lanShareServer.setDecision(req.id, LanShareServer.Decision.APPROVED)
                            }, LinearLayout.LayoutParams(
                                LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT
                            ).apply { marginEnd = d(Dimen.sm) })
                            btns.addView(UiKit.dangerButton(this@SenderActivity, theme, "Deny") {
                                lanShareServer.setDecision(req.id, LanShareServer.Decision.DENIED)
                            })
                            addView(btns)
                        }
                        LanShareServer.Decision.APPROVED -> addView(TextView(this@SenderActivity).apply {
                            text = "Approved"
                            role(Type.LabelMd)
                            setTextColor(theme.success)
                        })
                        LanShareServer.Decision.DENIED -> addView(TextView(this@SenderActivity).apply {
                            text = "Denied"
                            role(Type.LabelMd)
                            setTextColor(theme.error)
                        })
                    }
                }
                body.addView(card, LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { bottomMargin = d(Dimen.xs) })
            }
        }
    }

    @Deprecated("Activity result callback")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == REQ_SAVE_FILE) {
            val path = exportSource ?: return
            exportSource = null
            val uri = data?.data ?: return
            if (resultCode != RESULT_OK || uri.scheme != "content") return
            Thread {
                val saved = runCatching {
                    checkNotNull(contentResolver.openOutputStream(uri)).use { output ->
                        File(path).inputStream().use { it.copyTo(output) }
                    }
                }.isSuccess
                runOnUiThread {
                    Toast.makeText(this, if (saved) "File saved" else "Could not save file", Toast.LENGTH_LONG).show()
                }
            }.start()
            return
        }
        if (resultCode != RESULT_OK || data == null) {
            if (requestCode == REQ_PICK_LOCALSEND_FILES) pendingLocalSendTargets = emptyList()
            return
        }
        when (requestCode) {
            REQ_SCAN_QR -> {
                val qr = data.getStringExtra("SCAN_RESULT") ?: return
                val payload = when {
                    qr.startsWith(PAIR_PREFIX_MELDHOP) -> qr.removePrefix(PAIR_PREFIX_MELDHOP)
                    qr.startsWith(PAIR_PREFIX_LEGACY) -> qr.removePrefix(PAIR_PREFIX_LEGACY)
                    qr.trimStart().startsWith("{") -> qr.trim()
                    else -> {
                        UiDraw.themedAlertBuilder(this, theme)
                            .setMessage("Open Devices and choose Add device on Windows and scan its pairing QR.")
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
            REQ_PICK_LAN_SHARE -> {
                val uris = mutableListOf<Uri>()
                val clip = data.clipData
                if (clip != null) {
                    for (i in 0 until clip.itemCount) clip.getItemAt(i).uri?.let { uris.add(it) }
                } else {
                    data.data?.let { uris.add(it) }
                }
                if (uris.isNotEmpty()) {
                    openLanShareSetupDialog(uris)
                }
            }
            REQ_PICK_LOCALSEND_FILES -> {
                val targets = pendingLocalSendTargets
                pendingLocalSendTargets = emptyList()
                if (targets.isNotEmpty()) {
                    val uris = mutableListOf<Uri>()
                    val clip = data.clipData
                    if (clip != null) {
                        for (i in 0 until clip.itemCount) clip.getItemAt(i).uri?.let { uris.add(it) }
                    } else {
                        data.data?.let { uris.add(it) }
                    }
                    targets.forEach { sendUrisViaLocalSend(it, uris) }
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
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
                exportSource = localPath
                startActivityForResult(Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
                    addCategory(Intent.CATEGORY_OPENABLE)
                    type = guessMime(displayName)
                    putExtra(Intent.EXTRA_TITLE, displayName)
                }, REQ_SAVE_FILE)
                return
            }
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
