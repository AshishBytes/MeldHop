package dev.meldhop.app

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.ConnectivityManager
import android.net.Network
import android.net.Uri
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.OpenableColumns
import androidx.core.app.NotificationCompat
import androidx.core.content.FileProvider
import org.json.JSONObject
import java.io.File
import java.util.concurrent.CopyOnWriteArraySet
import java.util.concurrent.atomic.AtomicLong

class RelayEngine(private val context: Context) {
    companion object {
        const val CHANNEL_STATUS = "meldhop_status"
        const val CHANNEL_INCOMING = "meldhop_incoming"
    }

    private val vault = DeviceVault(context)
    @Volatile var store = InboxStore(context)
        private set
    @Volatile var saf = SafVault(context, "")
        private set
    private var scopeId = ""
    private fun deviceId(peer: String): String {
        val bytes = JSONObject(peer).getJSONArray("certificate")
        return java.security.MessageDigest.getInstance("SHA-256")
            .digest(ByteArray(bytes.length()) { bytes.getInt(it).toByte() }).joinToString("") { "%02x".format(it) }
    }
    private fun savedPeers() = JSONObject(vault.read("peers") ?: "{}")
    fun chats(): List<Pair<String, String>> {
        val peers = savedPeers()
        return peers.keys().asSequence().map { it to JSONObject(peers.getString(it)).getString("name") }.toList()
    }
    @Synchronized fun selectDevice(key: String) {
        check(activeTransferId == 0L) { "Finish sending before switching chats." }
        val json = savedPeers().getString(key)
        check(key == deviceId(json))
        stopListener()
        vault.save("peer", json)
        reloadPeer()
        ensureListenerStarted()
        probePeer()
    }

    private val mainHandler = Handler(Looper.getMainLooper())
    private val listeners = CopyOnWriteArraySet<() -> Unit>()
    private val nextTransferId = AtomicLong(1)

    @Volatile private var listenerHandle: Long = 0L
    private var multicastLock: WifiManager.MulticastLock? = null
    private var networkCallback: ConnectivityManager.NetworkCallback? = null
    private var probePendingRunnable: Runnable? = null

    @Volatile var peerJson: String? = null; private set
    @Volatile var peerName: String = ""; private set
    @Volatile var peerFingerprint: String = ""; private set
    @Volatile var peerFeatures: JSONObject? = null; private set
    @Volatile var listening: Boolean = false; private set
    @Volatile var reachableIp: String? = null; private set
    @Volatile var reachableRttMs: Long? = null; private set
    @Volatile var lastSeenMs: Long = 0L; private set
    @Volatile var probeError: String = ""; private set
    @Volatile var errorMessage: String = ""; private set

    @Volatile var activeTransferId: Long = 0L; private set
    @Volatile var activeTransferLabel: String = ""; private set
    @Volatile var activeTransferred: Long = 0L; private set
    @Volatile var activeTotal: Long = 0L; private set
    @Volatile var windowFocused: Boolean = false; private set

    @Volatile var lastSharedClipText: String? = null
    @Volatile var lastSharedImageHash: String? = null
    private val sentImages = android.util.LruCache<Long, Uri>(200)
    fun sentImageSource(id: Long): Uri? = sentImages.get(id)
    private val retryFileUris = java.util.concurrent.ConcurrentHashMap<Long, Uri>()
    private val retryDownloadPayloads = java.util.concurrent.ConcurrentHashMap<Long, RetryDownload>()

    private data class RetryDownload(
        val url: String,
        val filename: String?,
        val bytesDone: Long,
        val totalBytes: Long?,
        val resumable: Boolean
    )

    init {
        ensureChannels()
        reloadPeer()
        store.markStaleSendingAsFailed()
    }

    fun clearError() {
        if (errorMessage.isNotEmpty()) {
            errorMessage = ""
            notifyObservers()
        }
    }

    fun addObserver(cb: () -> Unit) {
        listeners.add(cb)
    }

    fun removeObserver(cb: () -> Unit) {
        listeners.remove(cb)
    }

    private fun notifyObservers() {
        mainHandler.post {
            for (cb in listeners) cb()
        }
    }

    private var clipboardAwaySince = 0L
    private var clipboardAwayOwner: InboxStore? = null
    private val clipboardListener = ClipboardManager.OnPrimaryClipChangedListener {
        if (windowFocused && isSharedClipboardEnabled() && peerJson != null && activeTransferId == 0L) {
            val text = safeClipboard()
            if (!text.isNullOrBlank() && text != lastSharedClipText) {
                lastSharedClipText = text
                lastSharedImageHash = null
                sendTextItem("Clipboard", text)
            } else if (text == null) {
                val owner = store
                // Decode/copy clipboard images off the UI thread so copying feels instant.
                Thread({
                    val img = safeClipboardImage() ?: return@Thread
                    mainHandler.post {
                        if (owner === store && windowFocused && isSharedClipboardEnabled() &&
                            activeTransferId == 0L && peerJson != null && img.second != lastSharedImageHash) {
                            sendClipboardImageFile(img.first, img.second, img.third)
                        } else {
                            img.first.delete()
                        }
                    }
                }, "meldhop-clip-img").apply {
                    isDaemon = true
                    start()
                }
            }
        }
    }
    fun safeClipboard(): String? {
        val cm = context.getSystemService(ClipboardManager::class.java)
        val data = cm.primaryClip ?: return null
        if (data.description.extras?.getBoolean("android.content.extra.IS_SENSITIVE",false) == true || data.itemCount == 0) return null
        if (data.description.hasMimeType("image/*") && data.getItemAt(0).uri != null) return null
        return data.getItemAt(0).text?.toString()?.takeIf { it.length <= 65536 && RelayBridge.safeClip(it) }
    }

    internal fun safeClipboardImage(): Triple<File, String, Long>? {
        val cm = context.getSystemService(ClipboardManager::class.java) ?: return null
        val data = cm.primaryClip ?: return null
        if (data.description.extras?.getBoolean("android.content.extra.IS_SENSITIVE", false) == true || data.itemCount == 0) return null
        val item = data.getItemAt(0)
        if (!item.text.isNullOrEmpty() && !data.description.hasMimeType("image/*")) return null
        val uri = item.uri ?: return null
        if (uri.scheme != "content") return null
        val mime = runCatching { context.contentResolver.getType(uri) }.getOrNull() ?: ""
        if (!mime.startsWith("image/")) return null
        var partial: File? = null
        return try {
            val outDir = File(context.filesDir, "inbox")
            if (!outDir.isDirectory && !outDir.mkdirs()) return null
            val maxBytes = 16L * 1024L * 1024L
            val directExt = when (mime.lowercase(java.util.Locale.ROOT)) {
                "image/png" -> "png"
                "image/jpeg", "image/jpg" -> "jpg"
                else -> null
            }
            val outFile: File
            val shaHex: String
            if (directExt != null) {
                // Stream already-compressed clipboard images directly to avoid slow PNG re-encoding.
                outFile = File.createTempFile("Clipboard-", ".$directExt", outDir)
                partial = outFile
                val md = java.security.MessageDigest.getInstance("SHA-256")
                var total = 0L
                val ok = context.contentResolver.openInputStream(uri)?.use outer@{ ins ->
                    outFile.outputStream().use { fos ->
                        val buf = ByteArray(32 * 1024)
                        while (true) {
                            val n = ins.read(buf)
                            if (n < 0) break
                            if (n == 0) continue
                            total += n
                            if (total > maxBytes) {
                                return@outer false
                            }
                            md.update(buf, 0, n)
                            fos.write(buf, 0, n)
                        }
                        total > 0L
                    }
                } ?: false
                if (!ok) {
                    outFile.delete()
                    return null
                }
                shaHex = md.digest().joinToString("") { "%02x".format(it) }
            } else {
                val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                context.contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, bounds) }
                if (bounds.outWidth <= 0 || bounds.outHeight <= 0 || bounds.outWidth.toLong() * bounds.outHeight > 16_000_000L) return null
                val bmp = context.contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it) } ?: return null
                outFile = File.createTempFile("Clipboard-", ".png", outDir)
                partial = outFile
                outFile.outputStream().use { fos ->
                    if (!bmp.compress(Bitmap.CompressFormat.PNG, 95, fos)) return null
                }
                if (outFile.length() <= 0L || outFile.length() > maxBytes) {
                    outFile.delete()
                    return null
                }
                shaHex = sha256FileHex(outFile)
            }
            partial = null
            Triple(outFile, shaHex, outFile.length())
        } catch (_: Exception) {
            null
        } finally {
            partial?.delete()
        }
    }

    private fun sha256FileHex(file: File): String {
        val md = java.security.MessageDigest.getInstance("SHA-256")
        file.inputStream().use { ins ->
            val buf = ByteArray(16384)
            while (true) {
                val n = ins.read(buf)
                if (n <= 0) break
                md.update(buf, 0, n)
            }
        }
        return md.digest().joinToString("") { "%02x".format(it) }
    }

    fun setWindowFocused(focused: Boolean) {
        val cm = context.getSystemService(ClipboardManager::class.java)
        cm.removePrimaryClipChangedListener(clipboardListener)
        if (focused && isSharedClipboardEnabled()) cm.addPrimaryClipChangedListener(clipboardListener)
        // Only catch up on a new copy made while away from this same opted-in chat.
        // Never read a pre-existing clip on launch, pairing or enabling sync.
        val returning = focused && !windowFocused && clipboardAwayOwner === store
        if (!focused && windowFocused && isSharedClipboardEnabled() && peerJson != null) {
            clipboardAwaySince = System.currentTimeMillis()
            clipboardAwayOwner = store
        } else if (focused || !isSharedClipboardEnabled()) {
            clipboardAwayOwner = null
        }
        windowFocused = focused
        if (!focused) {
            approval?.result?.offer(false)
            incomingRemoteSessionId = null
        }
        if (focused && isSharedClipboardEnabled() && peerJson != null) {
            val pending = store.getPref("pending_clip_apply")
            if (!pending.isNullOrEmpty()) {
                store.setPref("pending_clip_apply", "")
                applyClipboardToSystem(pending)
            }
            val pendingImg = store.getPref("pending_clip_image_apply")
            if (returning && pending.isNullOrEmpty() && pendingImg.isNullOrEmpty() &&
                Build.VERSION.SDK_INT >= 26 && activeTransferId == 0L) {
                val copied = cm.primaryClipDescription?.timestamp ?: 0L
                if (isFreshClipboardCopy(clipboardAwaySince, copied, System.currentTimeMillis())) {
                    clipboardListener.onPrimaryClipChanged()
                }
            }
            if (!pendingImg.isNullOrEmpty()) {
                store.setPref("pending_clip_image_apply", "")
                try {
                    val obj = JSONObject(pendingImg)
                    applyClipboardImageToSystem(obj.getString("path"), obj.getString("sha256"))
                } catch (_: Exception) {
                }
            }
        }
        notifyObservers()
    }

    fun isSharedClipboardEnabled(): Boolean = store.getPref("shared_clipboard") == "true"

    fun setSharedClipboardEnabled(enabled: Boolean) {
        store.setPref("shared_clipboard", if (enabled) "true" else "false")
        if (!enabled) {
            store.setPref("pending_clip_apply","")
            store.setPref("pending_clip_image_apply", "")
        }
        setWindowFocused(windowFocused)
        notifyObservers()
    }

    fun isPermEnabled(key: String, default: Boolean): Boolean {
        return when (store.getPref(key)) {
            "true" -> true
            "false" -> false
            else -> default
        }
    }

    fun setPermEnabled(key: String, enabled: Boolean) {
        store.setPref(key, if (enabled) "true" else "false")
        if (key == "perm_remote_control" && !enabled) {
            incomingRemoteSessionId = null
        }
        if (key == "perm_browse" && !enabled) {
            store.setPref("perm_browse_write", "false")
        }
        if (key == "perm_notifications") {
            RelayNotificationService.captureEnabled = enabled
            if (!enabled) RelayNotificationService.clearAll()
        }
        notifyObservers()
    }

    fun getBlockedNotifPackages(): String = store.getPref("notif_blocked_pkgs").orEmpty()

    fun setBlockedNotifPackages(rawCsv: String) {
        store.setPref("notif_blocked_pkgs", rawCsv)
        RelayNotificationService.blockedPackages = rawCsv.split(',')
            .map { it.trim() }.filter { it.isNotEmpty() }.toSet()
        RelayNotificationService.clearAll()
        notifyObservers()
    }

    fun getManualPeerIp(): String = store.getPref("manual_peer_ip") ?: ""

    fun setManualPeerIp(ip: String) {
        store.setPref("manual_peer_ip", ip.trim())
        notifyObservers()
    }

    private fun effectiveHintIp(): String {
        val manual = getManualPeerIp()
        if (manual.isNotBlank()) return manual
        return reachableIp ?: (vault.read("ip-$scopeId") ?: "")
    }

    @Synchronized
    fun reloadPeer() {
        try {
            val selected = vault.read("peer")
            val key = selected?.let { deviceId(it) }.orEmpty()
            val fingerprint = selected?.let { RelayBridge.peerFingerprint(it) }.orEmpty()
            if (key.isNotEmpty()) {
                val peers = savedPeers()
                peers.put(key, selected)
                vault.save("peers", peers.toString())
                if (vault.read("original") == null) {
                    vault.save("original", key)
                    vault.read("peer_ip")?.let { vault.save("ip-$key", it) }
                    SafVault(context, key).migrate()
                }
            }
            if (scopeId != key) {
                // Do not expose a new peer with the previous peer's database.
                peerJson = null
                RelayNotificationService.captureEnabled = false
                RelayNotificationService.clearAll()
                incomingRemoteSessionId = null
                outgoingRemoteSessionId = null
                val suffix = if (key.isEmpty() || vault.read("original") == key) "" else "-$key"
                val nextStore = InboxStore(context, suffix)
                val nextSaf = SafVault(context, key)
                val blocked = nextStore.getPref("notif_blocked_pkgs").orEmpty().split(',')
                    .map { it.trim() }.filter { it.isNotEmpty() }.toSet()
                val capture = key.isNotEmpty() && nextStore.getPref("perm_notifications") == "true"
                store = nextStore
                saf = nextSaf
                RelayNotificationService.blockedPackages = blocked
                RelayNotificationService.captureEnabled = capture
                lastSeenMs = 0L
                reachableRttMs = null
                peerFeatures = null
                lastSharedClipText = null
                sentImages.evictAll()
                lastSharedImageHash = null
                retryFileUris.clear()
                retryDownloadPayloads.clear()
                scopeId = key
            }
            reachableIp = vault.read("ip-$key")
            peerName = selected?.let { JSONObject(it).optString("name", "My PC") }.orEmpty()
            peerFingerprint = fingerprint
            peerJson = selected
            errorMessage = ""
        } catch (_: Exception) {
            peerJson = null
            peerName = ""
            peerFingerprint = ""
            RelayNotificationService.captureEnabled = false
            errorMessage = "Could not open this device. Check storage and retry."
        }
        notifyObservers()
    }

    fun identityJson(): String {
        return vault.read("identity") ?: run {
            val name = Build.MODEL.trim().take(24).ifEmpty { "Android phone" }
            val created = RelayBridge.createIdentity(name)
            vault.save("identity", created)
            created
        }
    }

    fun deviceStateLabel(): String {
        if (peerJson == null) return "Not paired"
        val recent = lastSeenMs > 0 && (System.currentTimeMillis() - lastSeenMs) < 45_000L
        if (recent) {
            val transport = NetworkStatus.classifyPeerTransport(context, reachableIp)
            return "Reachable · $transport"
        }
        if (listening) return "Listening · Waiting for peer"
        return "Offline · Listener stopped"
    }

    @Synchronized
    fun ensureListenerStarted() {
        val pj = peerJson ?: return
        if (listenerHandle != 0L) return
        try {
            val wifi = context.applicationContext.getSystemService(WifiManager::class.java)
            if (multicastLock == null) {
                multicastLock = wifi?.createMulticastLock("MeldHop listener")?.apply {
                    setReferenceCounted(false)
                }
            }
            multicastLock?.acquire()
            val id = identityJson()
            listenerHandle = RelayBridge.startListener(id, pj, listenerHandler(pj, store, saf, peerName))
            registerNetworkSwitchWatcher()
            RelayService.startIfPossible(context)
        } catch (_: Exception) {
            receiverStartFailed()
        }
    }

    @Synchronized
    fun hasListener() = listenerHandle != 0L

    fun receiverStartFailed() {
        errorMessage = "Could not start receiver. Open MeldHop and reconnect."
        stopListener()
    }

    private fun scheduleNetworkSwitchProbe() {
        probePendingRunnable?.let { mainHandler.removeCallbacks(it) }
        val r = Runnable {
            if (peerJson != null) {
                probePeer()
            }
        }
        probePendingRunnable = r
        mainHandler.postDelayed(r, 700L)
    }

    private fun registerNetworkSwitchWatcher() {
        if (networkCallback != null) return
        try {
            val cm = context.getSystemService(ConnectivityManager::class.java) ?: return
            val cb = object : ConnectivityManager.NetworkCallback() {
                override fun onAvailable(network: Network) {
                    scheduleNetworkSwitchProbe()
                }
                override fun onLost(network: Network) {
                    scheduleNetworkSwitchProbe()
                }
            }
            cm.registerDefaultNetworkCallback(cb)
            networkCallback = cb
        } catch (_: Exception) {
        }
    }

    @Synchronized
    fun stopListener() {
        probePendingRunnable?.let { mainHandler.removeCallbacks(it) }
        probePendingRunnable = null
        networkCallback?.let { cb ->
            runCatching {
                context.getSystemService(ConnectivityManager::class.java)?.unregisterNetworkCallback(cb)
            }
        }
        networkCallback = null
        approval?.result?.offer(false)
        incomingRemoteSessionId = null
        if (listenerHandle != 0L) {
            RelayBridge.stopListener(listenerHandle)
            listenerHandle = 0L
        }
        try {
            if (multicastLock?.isHeld == true) multicastLock?.release()
        } catch (_: Exception) {
        }
        listening = false
        RelayService.stop(context)
        notifyObservers()
    }

    private fun drainQueue() {
        if (activeTransferId != 0L || !deviceStateLabel().startsWith("Reachable")) return
        val item = store.nextQueued() ?: return
        if (item.kind == "file" && !stagedFile(item.id).isFile) {
            store.updateInboxReceipt(item.id, "failed", "Staged file unavailable.")
            notifyObservers()
            mainHandler.post { drainQueue() }
            return
        }
        retryFailedItem(item) { ok, _ -> if (ok) drainQueue() }
    }
    fun cancelQueued(id: Long) {
        store.updateInboxReceipt(id,"failed","Cancelled before sending")
        notifyObservers()
    }

    @Synchronized
    fun probePeer() {
        val pj = peerJson ?: return
        val target = store
        val sender = peerName.ifBlank { "My PC" }
        val scope = scopeId
        Thread {
            withMulticastLock {
                try {
                    val raw = RelayBridge.probePeer(identityJson(), pj, effectiveHintIp())
                    if (peerJson != pj || target !== store) return@withMulticastLock
                    val obj = JSONObject(raw)
                    val ip = obj.optString("ip")
                    val rtt = obj.optLong("rttMs")
                    if (ip.isNotBlank()) {
                        vault.save("ip-$scope", ip)
                        reachableIp = ip
                    }
                    reachableRttMs = rtt
                    peerFeatures = obj.optJSONObject("features")
                    if (peerFeatures?.optBoolean("remote_control") != true) outgoingRemoteSessionId = null
                    lastSeenMs = System.currentTimeMillis()
                    probeError = ""
                    if (peerFeatures?.optBoolean("backfill_v1") == true) {
                        runCatching {
                            val backfillRaw = RelayBridge.request(
                                identityJson(),
                                pj,
                                effectiveHintIp(),
                                JSONObject().put("kind", "BackfillMessages").put("limit", 100).toString(),
                                ""
                            )
                            if (peerJson == pj && target === store) {
                                target.mergeBackfillJson(sender, backfillRaw)
                            }
                        }
                    }
                    mainHandler.post { if (peerJson==pj) drainQueue() }
                } catch (e: Exception) {
                    if (peerJson == pj) {
                        lastSeenMs = 0L
                        reachableIp = null
                        reachableRttMs = null
                        peerFeatures = null
                        incomingRemoteSessionId = null
                        outgoingRemoteSessionId = null
                        if (approval?.isSession == true) approval?.result?.offer(false)
                        probeError = "Peer unavailable on local network."
                    }
                }
                notifyObservers()
            }
        }.start()
    }

    fun pairWithInvitation(invitationJson: String, onDone: (Result<String>) -> Unit) {
        Thread {
            val res = try {
                val parsed = JSONObject(invitationJson)
                val addr = parsed.optString("address", "")
                val ip = addr.substringBefore(':').takeIf { it.isNotBlank() }
                check(activeTransferId == 0L) { "Finish sending first." }
                val approvedPeer = RelayBridge.pair(identityJson(), invitationJson)
                stopListener()
                vault.save("peer", approvedPeer)
                if (ip != null) vault.save("ip-" + deviceId(approvedPeer), ip)
                reloadPeer()
                ensureListenerStarted()
                probePeer()
                Result.success(peerName.ifBlank { "My PC" })
            } catch (e: Exception) {
                Result.failure(e)
            }
            mainHandler.post { onDone(res) }
        }.start()
    }

    fun forgetDevice() {
        stopListener()
        RelayService.stop(context)
        cancelActiveTransfer()
        saf.revokeAll()
        store.setPref("shared_clipboard", "false")
        store.setPref("pending_clip_apply", "")
        store.setPref("pending_clip_image_apply", "")
        store.setPref("phone_status", "false")
        listOf("perm_browse", "perm_browse_write", "perm_media_controls", "perm_remote_control", "perm_notifications", "perm_contacts", "perm_calls")
            .forEach { store.setPref(it, "") }
        store.listSyncPairs().forEach { store.setSyncPairPaused(it.id, true) }
        val peers = savedPeers()
        peers.remove(scopeId)
        vault.save("peers", peers.toString())
        vault.forget("ip-$scopeId")
        val nextKey = peers.keys().asSequence().firstOrNull()
        if (nextKey != null) {
            vault.save("peer", peers.getString(nextKey))
        } else {
            vault.forget("peer")
            vault.forget("peer_ip")
        }
        reachableIp = null
        reachableRttMs = null
        peerFeatures = null
        lastSeenMs = 0L
        probeError = ""
        reloadPeer()
        notifyObservers()
    }

    fun cancelActiveTransfer() {
        val tid = activeTransferId
        if (tid != 0L) {
            RelayBridge.cancelTransfer(tid)
        }
    }

    private fun stagedFile(id: Long) = File(context.filesDir, "outbox${store.scope}/$id.payload")
    fun sendFiles(
        uris: List<Uri>,
        overrideNames: List<String>? = null,
        existingRowIds: List<Long>? = null,
        onFinished: ((Boolean, String) -> Unit)? = null
    ) {
        if (uris.isEmpty()) return
        val queueOffline = existingRowIds == null && !deviceStateLabel().startsWith("Reachable")
        val pj = peerJson ?: run {
            errorMessage = "Pair a PC under Devices first."
            notifyObservers()
            onFinished?.invoke(false, errorMessage)
            return
        }
        val targetPeer = peerName.ifBlank { "My PC" }
        val rowIds = if (existingRowIds != null && existingRowIds.size == uris.size) {
            existingRowIds.also { ids ->
                for ((i, rid) in ids.withIndex()) {
                    retryFileUris[rid] = uris[i]
                    store.updateInboxReceipt(rid, "sending", null)
                }
            }
        } else {
            uris.mapIndexed { idx, uri ->
                val (metaName, approxSize) = queryUriMeta(uri)
                val displayName = overrideNames?.getOrNull(idx)?.takeIf { it.isNotBlank() } ?: metaName
                val rid = store.insertInbox(displayName, targetPeer, null, "file", "sent", approxSize, "sending")
                retryFileUris[rid] = uri
                rid
            }
        }
        val tid = nextTransferId.getAndIncrement()
        activeTransferId = tid
        activeTransferLabel = "Preparing ${uris.size} file(s)…"
        activeTransferred = 0L
        activeTotal = 0L
        errorMessage = ""
        notifyObservers()

        Thread {
            withMulticastLock {
                var allOk = true
                var summary = "Delivered and receipt confirmed."
                var currentIdx = 0
                try {
                    val idJson = identityJson()
                    val hint = effectiveHintIp()
                    for ((idx, uri) in uris.withIndex()) {
                        currentIdx = idx
                        val rowId = rowIds[idx]
                        val tempFile = stagedFile(rowId)
                        val metaName = if (tempFile.isFile) {
                            overrideNames?.getOrNull(idx) ?: error("Missing stored name")
                        } else {
                            tempFile.parentFile?.mkdirs()
                            val (label, staged, _) = try {
                                stageUriToTemp(uri)
                            } catch (_: SecurityException) {
                                error("File access expired. Choose file again.")
                            } catch (_: java.io.FileNotFoundException) {
                                error("File unavailable. Choose file again.")
                            }
                            if (!staged.renameTo(tempFile)) {
                                staged.delete()
                                error("Cannot store outgoing file.")
                            }
                            label
                        }
                        val size = tempFile.length()
                        val name = overrideNames?.getOrNull(idx)?.takeIf { it.isNotBlank() } ?: metaName
                        store.updateInboxFileInfo(rowId, name, size)
                        saveImageThumbnailIfApplicable(rowId, name, tempFile, uri)
                        if (queueOffline) {
                            store.updateInboxReceipt(rowId,"queued","Waiting for device")
                            allOk=false
                            summary="Queued until the PC reconnects."
                            notifyObservers()
                            continue
                        }
                        run {
                            activeTransferLabel = if (uris.size > 1) {
                                "Sending $name (${idx + 1}/${uris.size})"
                            } else {
                                "Sending $name"
                            }
                            activeTransferred = 0L
                            activeTotal = size
                            notifyObservers()

                            val item = JSONObject().put("kind", "File").put("name", name).toString()
                            var markedAwaiting = false
                            val ip = RelayBridge.sendShare(
                                tid, idJson, pj, item, tempFile.absolutePath, hint,
                                object : RelayBridge.TransferCallback {
                                    override fun onProgress(transferred: Long, total: Long) {
                                        activeTransferred = transferred
                                        activeTotal = total
                                        if (total > 0L && transferred >= total && !markedAwaiting) {
                                            markedAwaiting = true
                                            store.updateInboxReceipt(rowId, "awaiting_confirmation", null)
                                        }
                                        notifyObservers()
                                    }
                                }
                            )
                            if (ip.isNotBlank()) {
                                vault.save("ip-$scopeId", ip)
                                reachableIp = ip
                                lastSeenMs = System.currentTimeMillis()
                            }
                            retryFileUris.remove(rowId)
                            store.updateInboxReceipt(rowId, "delivered", null)
                            notifyObservers()
                            tempFile.delete()
                            File(tempFile.absolutePath + ".ticket").delete()
                        }
                    }
                } catch (e: Exception) {
                    allOk = false
                    summary = if (e.message?.contains("content://", ignoreCase = true) == true) {
                        "File unavailable. Choose file again."
                    } else e.message ?: "Connection lost."
                    for (i in currentIdx until rowIds.size) {
                        store.updateInboxReceipt(rowIds[i], "failed", summary)
                    }
                } finally {
                    if (activeTransferId == tid) {
                        activeTransferId = 0L
                        activeTransferLabel = ""
                    }
                    notifyObservers()
                    mainHandler.post { onFinished?.invoke(allOk, summary); if(queueOffline && peerJson==pj) probePeer() }
                }
            }
        }.start()
    }

    fun sendTextItem(
        kind: String,
        text: String,
        existingRowId: Long? = null,
        onFinished: ((Boolean, String) -> Unit)? = null
    ) {
        val pj = peerJson ?: run {
            errorMessage = "Pair a PC under Devices first."
            notifyObservers()
            onFinished?.invoke(false, errorMessage)
            return
        }
        val targetPeer = peerName.ifBlank { "My PC" }
        if (kind == "Clipboard" && !RelayBridge.safeClip(text)) {
            errorMessage = "Private or oversized clipboard content blocked."
            notifyObservers()
            onFinished?.invoke(false,errorMessage)
            return
        }
        val inboxKind = if (kind == "Clipboard") "clipboard" else "text"
        val queueOffline = kind != "Clipboard" && existingRowId == null && !deviceStateLabel().startsWith("Reachable")
        val msgId = if (inboxKind == "text") {
            (existingRowId?.let { store.getMsgId(it) }) ?: java.util.UUID.randomUUID().toString().replace("-", "")
        } else null
        val rowId = if (existingRowId != null && existingRowId > 0L) {
            store.updateInboxReceipt(existingRowId, if (queueOffline) "queued" else "sending", null)
            existingRowId
        } else {
            store.insertInbox(
                text,
                targetPeer,
                null,
                inboxKind,
                "sent",
                text.length.toLong(),
                if (queueOffline) "queued" else "sending",
                null,
                msgId
            )
        }
        if (queueOffline) {
            errorMessage = ""
            notifyObservers()
            onFinished?.invoke(true, "Queued until PC reconnects.")
            return
        }
        val tid = nextTransferId.getAndIncrement()
        activeTransferId = tid
        activeTransferLabel = if (kind == "Clipboard") "Sending clipboard…" else "Sending note / link…"
        activeTransferred = 0L
        activeTotal = 0L
        errorMessage = ""
        notifyObservers()

        Thread {
            withMulticastLock {
                var ok = true
                var detail = "Delivered and receipt confirmed."
                try {
                    val useSync = inboxKind == "text" && msgId != null && peerFeatures?.optBoolean("backfill_v1") == true
                    val item = if (useSync) {
                        JSONObject().put("kind", "SyncText").put("msg_id", msgId).put("text", text).toString()
                    } else {
                        JSONObject().put("kind", kind).put("text", text).toString()
                    }
                    val ip = RelayBridge.sendShare(
                        tid, identityJson(), pj, item, "", effectiveHintIp(),
                        object : RelayBridge.TransferCallback {
                            override fun onProgress(transferred: Long, total: Long) {}
                        }
                    )
                    if (ip.isNotBlank()) {
                        vault.save("ip-$scopeId", ip)
                        reachableIp = ip
                        lastSeenMs = System.currentTimeMillis()
                    }
                    if (kind == "Clipboard") {
                        lastSharedClipText = text
                        store.insertClipboard("sent", text, targetPeer)
                    }
                    store.updateInboxReceipt(rowId, "delivered", null)
                } catch (e: Exception) {
                    ok = false
                    detail = e.message ?: "Connection lost."
                    store.updateInboxReceipt(rowId, "failed", detail)
                    if (kind == "Clipboard") {
                        errorMessage = detail
                    }
                } finally {
                    if (activeTransferId == tid) {
                        activeTransferId = 0L
                        activeTransferLabel = ""
                    }
                    notifyObservers()
                    mainHandler.post { onFinished?.invoke(ok, detail) }
                }
            }
        }.start()
    }

    fun canRetryItem(item: InboxStore.InboxItem): Boolean {
        if (item.direction != "sent" || item.receipt != "failed") return false
        if (item.kind == "file") return retryFileUris.containsKey(item.id) || stagedFile(item.id).isFile
        return item.title.isNotBlank()
    }

    fun retryFailedItem(item: InboxStore.InboxItem, onFinished: ((Boolean, String) -> Unit)? = null) {
        if (item.kind == "file") {
            val uri = retryFileUris[item.id] ?: stagedFile(item.id).takeIf { it.isFile }?.let { Uri.fromFile(it) }
            if (uri != null) {
                sendFiles(listOf(uri), overrideNames = listOf(item.title), existingRowIds = listOf(item.id), onFinished = onFinished)
            } else {
                errorMessage = "Original file selection expired. Attach the file again."
                notifyObservers()
            }
            return
        }
        val dl = retryDownloadPayloads[item.id]
        if (dl != null) {
            retryDownloadPayloads.remove(item.id)
            sendDownloadHandoff(dl.url, dl.filename, dl.bytesDone, dl.totalBytes, dl.resumable, onFinished)
            return
        }
        val shareKind = if (item.kind == "clipboard") "Clipboard" else "Text"
        sendTextItem(shareKind, item.title, existingRowId = item.id, onFinished = onFinished)
    }

    private val downloads = java.util.concurrent.ConcurrentHashMap<File,java.util.concurrent.atomic.AtomicBoolean>()
    fun downloadPath(id: Long) = File(context.filesDir,"inbox/downloads${store.scope}/$id/download")
    fun pauseDownload(id: Long) { downloads[downloadPath(id)]?.set(true) }
    fun downloading(id: Long) = downloads.containsKey(downloadPath(id))
    fun download(item: InboxStore.DownloadHandoffItem, restart: Boolean) {
        val file = downloadPath(item.id)
        val database = store
        val pause = java.util.concurrent.atomic.AtomicBoolean(false)
        if (downloads.putIfAbsent(file,pause)!=null) return
        fun update(status: String, bytes: Long, total: Long) {
            database.writableDatabase.execSQL("UPDATE download_handoffs SET status=?, bytes_done=?, total_bytes=? WHERE id=?",
                arrayOf(status,bytes,total,item.id))
            if (database == store) notifyObservers()
        }
        Thread {
            var last = 0L
            var size = item.totalBytes ?: 0L
            try {
                ManagedDownload.run(java.net.URL(item.url),checkNotNull(file.parentFile),restart,pause) { done, total ->
                    size = total
                    val now = android.os.SystemClock.elapsedRealtime()
                    if (now-last>500L) {
                        update("Downloading",done,total)
                        last = now
                    }
                }
                if (file.exists()) update("Complete",file.length(),file.length())
                else update("Paused",File(file.parent,"content.part").length(),size)
            } catch (e: Exception) {
                update("Interrupted",File(file.parent,"content.part").length(),size)
                if (database==store) errorMessage = "Download interrupted. Resume requires a matching server version and byte range. Use Restart for a clean copy."
            } finally {
                downloads.remove(file)
                notifyObservers()
            }
        }.start()
    }

    fun sendPartial(item: InboxStore.DownloadHandoffItem, label: String) {
        val owner = peerJson ?: return
        if (peerFeatures?.optBoolean("download_partial") != true || activeTransferId != 0L) return
        val database = store
        val file = downloadPath(item.id)
        val tid = nextTransferId.getAndIncrement()
        activeTransferId = tid
        activeTransferLabel = "Verifying download checkpoint"
        notifyObservers()
        Thread {
            try {
                val dir = checkNotNull(file.parentFile)
                val prefix = ManagedDownload.verified(java.net.URL(item.url),dir)
                val offer = JSONObject().put("kind","DownloadPartial").put("url",item.url)
                    .put("filename",label).put("bytes_done",prefix.length).put("total_bytes",prefix.total)
                    .put("validator",prefix.validator).put("sha256_hex",prefix.sha256)
                check(store === database && owner == peerJson && activeTransferId == tid)
                withMulticastLock {
                    RelayBridge.sendShare(tid, identityJson(), owner, offer.toString(),
                        File(dir,"content.part").absolutePath, effectiveHintIp(), object : RelayBridge.TransferCallback {
                            override fun onProgress(transferred: Long, total: Long) {
                                if (activeTransferId == tid) activeTransferLabel = "Sending checkpoint " + formatBytes(transferred)
                            }
                        })
                }
                database.insertInbox(item.url, peerName, null, "download", "sent", prefix.length, "delivered")
            } catch (_: Exception) {
                if (store === database) errorMessage = "Checkpoint delivery unconfirmed. Check the connection and partial file."
            } finally {
                if (activeTransferId == tid) {
                    activeTransferId = 0L
                    activeTransferLabel = ""
                }
                notifyObservers()
            }
        }.start()
    }

    fun sendDownloadHandoff(
        url: String,
        filename: String?,
        bytesDone: Long,
        totalBytes: Long?,
        resumable: Boolean,
        onFinished: ((Boolean, String) -> Unit)? = null
    ) {
        val pj = peerJson ?: run {
            errorMessage = "Pair a PC under Devices first."
            notifyObservers()
            onFinished?.invoke(false, errorMessage)
            return
        }
        val targetPeer = peerName.ifBlank { "My PC" }
        val rowId = store.insertInbox(url, targetPeer, null, "download", "sent", url.length.toLong(), "sending")
        val tid = nextTransferId.getAndIncrement()
        activeTransferId = tid
        activeTransferLabel = "Sending download link…"
        errorMessage = ""
        notifyObservers()
        Thread {
            withMulticastLock {
                var ok = true
                var detail = "Download link sent to $targetPeer."
                try {
                    val obj = JSONObject()
                        .put("kind", "DownloadHandoff")
                        .put("url", url)
                        .put("bytes_done", bytesDone)
                        .put("resumable", resumable)
                    if (!filename.isNullOrBlank()) obj.put("filename", filename)
                    else obj.put("filename", JSONObject.NULL)
                    if (totalBytes != null) obj.put("total_bytes", totalBytes)
                    else obj.put("total_bytes", JSONObject.NULL)
                    val ip = RelayBridge.sendShare(
                        tid, identityJson(), pj, obj.toString(), "", effectiveHintIp(),
                        object : RelayBridge.TransferCallback {
                            override fun onProgress(transferred: Long, total: Long) {}
                        }
                    )
                    if (ip.isNotBlank()) {
                        vault.save("ip-$scopeId", ip)
                        reachableIp = ip
                        lastSeenMs = System.currentTimeMillis()
                    }
                    store.insertDownloadHandoff("sent", url, filename, bytesDone, totalBytes, resumable, "handed_off")
                    store.updateInboxReceipt(rowId, "delivered", null)
                } catch (e: Exception) {
                    ok = false
                    detail = e.message ?: "Could not send download link."
                    errorMessage = detail
                    store.updateInboxReceipt(rowId, "failed", detail)
                } finally {
                    if (activeTransferId == tid) {
                        activeTransferId = 0L
                        activeTransferLabel = ""
                    }
                    notifyObservers()
                    mainHandler.post { onFinished?.invoke(ok, detail) }
                }
            }
        }.start()
    }

    fun sendClipboardImageFile(file: File, sha256Hex: String? = null, sizeBytes: Long = file.length()) {
        val pj = peerJson
        if (pj == null) {
            errorMessage = "Pair with your PC first under Devices."
            notifyObservers()
            return
        }
        if (!file.isFile || sizeBytes <= 0L || sizeBytes > 16L * 1024L * 1024L) {
            errorMessage = "Clipboard image is missing or exceeds 16 MiB limit."
            notifyObservers()
            return
        }
        val targetPeer = peerName.ifBlank { "My PC" }
        val hash = sha256Hex ?: sha256FileHex(file)
        val rowId = store.insertInbox(
            file.name,
            targetPeer,
            file.absolutePath,
            "clipboard",
            "sent",
            sizeBytes,
            "sending"
        )
        val tid = nextTransferId.getAndIncrement()
        activeTransferId = tid
        activeTransferLabel = "Sending clipboard image…"
        activeTransferred = 0L
        activeTotal = sizeBytes
        errorMessage = ""
        notifyObservers()

        Thread {
            withMulticastLock {
                try {
                    val item = JSONObject()
                        .put("kind", "ClipboardImage")
                        .put("name", file.name)
                        .put("sha256_hex", hash)
                        .toString()
                    val ip = RelayBridge.sendShare(
                        tid, identityJson(), pj, item, file.absolutePath, effectiveHintIp(),
                        object : RelayBridge.TransferCallback {
                            override fun onProgress(transferred: Long, total: Long) {
                                activeTransferred = transferred
                                activeTotal = total
                            }
                        }
                    )
                    if (ip.isNotBlank()) {
                        vault.save("ip-$scopeId", ip)
                        reachableIp = ip
                        lastSeenMs = System.currentTimeMillis()
                    }
                    lastSharedImageHash = hash
                    lastSharedClipText = null
                    store.insertClipboard("sent", "Image · ${file.name}", targetPeer, file.absolutePath)
                    store.updateInboxReceipt(rowId, "delivered", null)
                } catch (e: Exception) {
                    val detail = e.message ?: "Connection lost."
                    store.updateInboxReceipt(rowId, "failed", detail)
                    errorMessage = detail
                } finally {
                    if (activeTransferId == tid) {
                        activeTransferId = 0L
                        activeTransferLabel = ""
                    }
                    notifyObservers()
                }
            }
        }.start()
    }

    fun applyClipboardToSystem(text: String) {
        val owner = store
        mainHandler.post {
            if (owner !== store) return@post
            try {
                val cm = context.getSystemService(ClipboardManager::class.java)
                if (!windowFocused || !isSharedClipboardEnabled() || !RelayBridge.safeClip(text)) return@post
                lastSharedClipText = text
                lastSharedImageHash = null
                cm?.setPrimaryClip(ClipData.newPlainText("MeldHop", text))
            } catch (_: Exception) {
            }
        }
    }

    fun applyClipboardImageToSystem(savedPath: String, sha256Hex: String) {
        val owner = store
        mainHandler.post {
            if (owner !== store) return@post
            try {
                val cm = context.getSystemService(ClipboardManager::class.java)
                if (!windowFocused || !isSharedClipboardEnabled()) return@post
                val file = File(savedPath)
                if (!file.isFile) return@post
                val uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", file)
                lastSharedImageHash = sha256Hex
                lastSharedClipText = null
                cm?.setPrimaryClip(ClipData.newUri(context.contentResolver, "MeldHop", uri))
            } catch (_: Exception) {
            }
        }
    }

    private fun queryUriMeta(uri: Uri): Pair<String, Long?> {
        var name = "Shared file"
        var size: Long? = null
        try {
            context.contentResolver.query(
                uri,
                arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE),
                null,
                null,
                null
            )?.use { c ->
                if (c.moveToFirst()) {
                    val nameIdx = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    val sizeIdx = c.getColumnIndex(OpenableColumns.SIZE)
                    if (nameIdx >= 0) {
                        val raw = c.getString(nameIdx)
                            ?.map { if (it.isISOControl() || it == '/' || it == '\\') '_' else it }
                            ?.joinToString("")
                            ?.trim()
                            ?.takeIf { it.isNotBlank() && it != "." && it != ".." }
                        if (raw != null) name = raw
                    }
                    if (sizeIdx >= 0 && !c.isNull(sizeIdx)) {
                        size = c.getLong(sizeIdx)
                    }
                }
            }
        } catch (_: Exception) {
        }
        return name to size
    }

    private fun saveImageThumbnailIfApplicable(rowId: Long, fileName: String, file: File, source: Uri) {
        val ext = fileName.substringAfterLast('.', "").lowercase()
        if (ext !in setOf("png", "jpg", "jpeg", "webp", "gif", "heic", "bmp")) return
        try {
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeFile(file.absolutePath, bounds)
            val maxDim = maxOf(bounds.outWidth, bounds.outHeight)
            if (maxDim <= 0) return
            sentImages.put(rowId, source)
            val preview = store.thumbFileFor(rowId)
            val temp = File.createTempFile("preview-", ".part", preview.parentFile)
            try {
                // Preserve small original screenshots byte-for-byte without allocating a bitmap.
                if (ext in setOf("png", "jpg", "jpeg", "webp") && file.length() <= 1024 * 1024 && maxDim <= 3072) {
                    file.inputStream().use { input -> temp.outputStream().use { input.copyTo(it) } }
                } else {
                    val opts = BitmapFactory.Options().apply { inSampleSize = ImagePreview.sample(maxDim, 1600) }
                    val bmp = BitmapFactory.decodeFile(file.absolutePath, opts) ?: return
                    try {
                        temp.outputStream().use { out -> check(bmp.compress(Bitmap.CompressFormat.JPEG, 94, out)) }
                    } finally {
                        bmp.recycle()
                    }
                }
                check(temp.renameTo(preview))
            } finally {
                temp.delete()
            }
        } catch (_: Exception) {
        }
    }

    private fun stageUriToTemp(uri: Uri): Triple<String, File, Long> {
        require(uri.scheme == "content") { "Choose a file from Gallery, Photos, or Files." }
        val rawName = context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
            ?.use { c -> if (c.moveToFirst()) c.getString(0) else null }
            ?.map { if (it.isISOControl() || it == '/' || it == '\\') '_' else it }
            ?.joinToString("")
            ?.trim()
            ?.takeIf { it.isNotBlank() && it != "." && it != ".." }
            ?: "Shared file"
        // Preserve full UTF-8 filename up to protocol 255-byte limit.
        var name = rawName
        while (name.toByteArray(Charsets.UTF_8).size > 250) {
            name = name.dropLast(1)
        }
        val tmp = File.createTempFile("share-", ".part", context.cacheDir)
        var total = 0L
        try {
            val input = context.contentResolver.openInputStream(uri)
                ?: throw IllegalStateException("Could not open the selected file.")
            input.use { stream ->
                tmp.outputStream().use { out ->
                    val buffer = ByteArray(65536)
                    while (true) {
                        val n = stream.read(buffer)
                        if (n < 0) break
                        total += n
                        require(total <= 64L * 1024L * 1024L * 1024L) { "File exceeds 64 GiB limit." }
                        out.write(buffer, 0, n)
                    }
                }
            }
            return Triple(name, tmp, total)
        } catch (e: Exception) {
            tmp.delete()
            throw e
        }
    }

    private inline fun withMulticastLock(block: () -> Unit) {
        val wifi = context.applicationContext.getSystemService(WifiManager::class.java)
        val lock = wifi?.createMulticastLock("MeldHop transfer")
        lock?.acquire()
        try {
            block()
        } finally {
            try {
                if (lock?.isHeld == true) lock.release()
            } catch (_: Exception) {
            }
        }
    }

    class Approval(val command: String, val isSession: Boolean = false) {
        val result = java.util.concurrent.ArrayBlockingQueue<Boolean>(1)
    }
    @Volatile var approval: Approval? = null
        private set
    @Volatile var incomingRemoteSessionId: String? = null
        private set
    @Volatile var outgoingRemoteSessionId: String? = null
        private set

    interface RemoteHostUiBridge {
        fun captureWindowJpegBase64(): Triple<Int, Int, String>?
        fun handleRemoteInput(cmdJson: String): String
    }

    @Volatile var remoteHostUiBridge: RemoteHostUiBridge? = null

    fun setOutgoingRemoteSession(sid: String?) {
        outgoingRemoteSessionId = sid
        notifyObservers()
    }

    fun stopIncomingRemoteControl() {
        incomingRemoteSessionId = null
        approval?.result?.offer(false)
        notifyObservers()
    }

    fun stopOutgoingRemoteControl() {
        val sid = outgoingRemoteSessionId
        outgoingRemoteSessionId = null
        notifyObservers()
        if (sid != null) {
            requestPc(JSONObject().put("kind", "EndControlSession").put("session_id", sid)) {}
        }
    }

    private fun deviceAction(action: String, owner: String): String {
        check(owner == peerJson)
        val audio = context.getSystemService(android.media.AudioManager::class.java)
        if (action == "Status") {
            check(store.getPref("phone_status") == "true")
            val battery = context.getSystemService(android.os.BatteryManager::class.java)
            val percent = battery.getIntProperty(android.os.BatteryManager.BATTERY_PROPERTY_CAPACITY)
            val source = if (battery.isCharging) "charging" else "on battery"
            val network = NetworkStatus.classifyPeerTransport(context, reachableIp)
            return "Battery $percent% · $source · $network · ${formatBytes(context.filesDir.usableSpace)} available"
        }
        check(isPermEnabled("perm_media_controls", true)) { "Controls disabled for this PC" }
        check(windowFocused) { "Open MeldHop on the phone" }
        when (action) {
            "VolumeUp", "VolumeDown", "Mute" -> audio.adjustStreamVolume(
                android.media.AudioManager.STREAM_MUSIC,
                when(action) {
                    "VolumeUp" -> android.media.AudioManager.ADJUST_RAISE
                    "Mute" -> android.media.AudioManager.ADJUST_TOGGLE_MUTE
                    else -> android.media.AudioManager.ADJUST_LOWER
                }, android.media.AudioManager.FLAG_SHOW_UI)
            "PlayPause", "Next", "Previous" -> {
                val key = when(action) {
                    "Next" -> android.view.KeyEvent.KEYCODE_MEDIA_NEXT
                    "Previous" -> android.view.KeyEvent.KEYCODE_MEDIA_PREVIOUS
                    else -> android.view.KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE
                }
                for (event in listOf(android.view.KeyEvent.ACTION_DOWN, android.view.KeyEvent.ACTION_UP))
                    audio.dispatchMediaKeyEvent(android.view.KeyEvent(event, key))
            }
            "Ring" -> {
                val sound = android.media.RingtoneManager.getRingtone(context,
                    android.media.RingtoneManager.getDefaultUri(android.media.RingtoneManager.TYPE_NOTIFICATION))
                    ?: error("No notification sound")
                sound.play()
                mainHandler.postDelayed({ sound.stop() }, 2500)
            }
            else -> error("Unsupported command")
        }
        return "Dispatched $action"
    }

    fun requestPc(request: JSONObject, destination: String = "", done: (Result<JSONObject>) -> Unit) {
        val peer = peerJson ?: return
        Thread {
            val response = runCatching {
                var output: JSONObject? = null
                withMulticastLock {
                    check(peer == peerJson)
                    output = JSONObject(RelayBridge.request(identityJson(), peer, effectiveHintIp(), request.toString(), destination))
                }
                checkNotNull(output)
            }
            mainHandler.post { if (peer == peerJson) done(response) }
        }.start()
    }
    private fun listenerHandler(owner: String, store: InboxStore, saf: SafVault, peerName: String) = object : RelayBridge.ListenerHandler {
        private fun phoneAccess() = PhoneAccess(
            store.getPref("phone_status") == "true",
            BuildConfig.FULL_PHONE_INTEGRATION && store.getPref("perm_notifications") == "true",
            BuildConfig.FULL_PHONE_INTEGRATION && store.getPref("perm_contacts") == "true",
            BuildConfig.FULL_PHONE_INTEGRATION && store.getPref("perm_calls") == "true"
        )
        private fun authorize() { check(owner == peerJson && store === this@RelayEngine.store) { "Device no longer active." } }
        override fun capabilitiesJson(): String {
            authorize()
            val allowBrowse = store.getPref("perm_browse") != "false"
            val allowBrowseWrite = allowBrowse && store.getPref("perm_browse_write") == "true"
            val allowMedia = store.getPref("perm_media_controls") != "false"
            val allowRemote = store.getPref("perm_remote_control") == "true"
            val allowPhoneStatus = store.getPref("phone_status") == "true"
            val allowNotifications = BuildConfig.FULL_PHONE_INTEGRATION && store.getPref("perm_notifications") == "true"
            return JSONObject().apply {
                put("resume_v1", true)
                put("browse", allowBrowse)
                put("browse_write", allowBrowseWrite)
                put("phone_status", allowPhoneStatus)
                put("media", allowMedia)
                put("remote_control", allowRemote)
                put("backfill_v1", true)
                put("notifications", allowNotifications)
                put("contacts", phoneAccess().contacts)
                put("calls", phoneAccess().calls)
                put("clipboard_image", true)
                put("sync_v2", true)
                put("sync_digest", true)
                put("download_partial", true)
            }.toString()
        }
        override fun deviceAction(action: String): String {
            authorize()
            val result = this@RelayEngine.deviceAction(action,owner)
            authorize()
            if (action == "Status") check(phoneAccess().status)
            return result
        }
        override fun approveAction(action: String): String {
            authorize()
            val pending = Approval(action)
            synchronized(this@RelayEngine) {
                if (!windowFocused || approval != null) return "no"
                approval = pending
            }
            notifyObservers()
            val allowed = try { pending.result.poll(12, java.util.concurrent.TimeUnit.SECONDS) == true }
                finally { approval = null; notifyObservers() }
            return if (allowed && owner == peerJson && windowFocused) "yes" else "no"
        }

        override fun startControlSessionJson(): String {
            authorize()
            if (!isPermEnabled("perm_remote_control", false)) {
                return JSONObject().put("approved", false)
                    .put("session_id", JSONObject.NULL)
                    .put("message", "Enable 'Allow interactive remote control' on phone first.").toString()
            }
            val pending = Approval("Interactive remote session", isSession = true)
            synchronized(this@RelayEngine) {
                if (!windowFocused || approval != null) {
                    return JSONObject().put("approved", false)
                        .put("session_id", JSONObject.NULL)
                        .put("message", "Phone must be open in MeldHop to approve.").toString()
                }
                approval = pending
            }
            notifyObservers()
            val allowed = try { pending.result.poll(15, java.util.concurrent.TimeUnit.SECONDS) == true }
                finally { approval = null; notifyObservers() }
            if (allowed && owner == peerJson && windowFocused && isPermEnabled("perm_remote_control", false)) {
                val sid = java.util.UUID.randomUUID().toString().replace("-", "")
                incomingRemoteSessionId = sid
                notifyObservers()
                return JSONObject().put("approved", true)
                    .put("session_id", sid)
                    .put("message", "Remote session approved on phone.").toString()
            }
            return JSONObject().put("approved", false)
                .put("session_id", JSONObject.NULL)
                .put("message", "Remote session denied or timed out.").toString()
        }

        override fun endControlSessionJson(sessionId: String): String {
            authorize()
            if (incomingRemoteSessionId == sessionId) {
                incomingRemoteSessionId = null
                notifyObservers()
            }
            return JSONObject().put("ok", true).put("message", "Ended").toString()
        }

        override fun controlInputJson(sessionId: String, commandJson: String): String {
            authorize()
            if (!isPermEnabled("perm_remote_control", false) || incomingRemoteSessionId != sessionId || !windowFocused) {
                incomingRemoteSessionId = null
                notifyObservers()
                return JSONObject().put("ok", false).put("message", "Session inactive or revoked").toString()
            }
            val task = java.util.concurrent.FutureTask<String> {
                authorize()
                check(incomingRemoteSessionId == sessionId && windowFocused &&
                    store.getPref("perm_remote_control") == "true") { "Session inactive" }
                val cmd = JSONObject(commandJson)
                if (cmd.optString("cmd") == "LaunchApp") {
                    val intent = when (cmd.getString("app_id")) {
                        "settings" -> Intent(android.provider.Settings.ACTION_SETTINGS)
                        "browser" -> Intent(Intent.ACTION_VIEW, Uri.parse("about:blank"))
                        "files" -> Intent(Intent.ACTION_GET_CONTENT).setType("*/*").addCategory(Intent.CATEGORY_OPENABLE)
                        "camera" -> Intent(android.provider.MediaStore.INTENT_ACTION_STILL_IMAGE_CAMERA)
                        else -> error("App unavailable")
                    }
                    context.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                    "Launch requested"
                } else {
                    checkNotNull(remoteHostUiBridge).handleRemoteInput(commandJson)
                }
            }
            mainHandler.post(task)
            return try {
                val message = task.get(2, java.util.concurrent.TimeUnit.SECONDS)
                JSONObject().put("ok", true).put("message", message).toString()
            } catch (_: Exception) {
                task.cancel(false)
                JSONObject().put("ok", false).put("message",
                    "Input unavailable, unsupported or not confirmed by Android").toString()
            }
        }

        override fun screenPreviewJson(sessionId: String): String {
            authorize()
            if (!isPermEnabled("perm_remote_control", false) || incomingRemoteSessionId != sessionId || !windowFocused) {
                return JSONObject().put("ok", false).put("width", 0).put("height", 0)
                    .put("jpeg_base64", "").put("message", "Session inactive or revoked").toString()
            }
            val frame = remoteHostUiBridge?.captureWindowJpegBase64()
            authorize()
            return if (frame != null && windowFocused && sessionId == incomingRemoteSessionId &&
                store.getPref("perm_remote_control") == "true") {
                JSONObject().put("ok", true).put("width", frame.first).put("height", frame.second)
                    .put("jpeg_base64", frame.third)
                    .put("message", "Captured MeldHop window preview (OS-wide capture requires MediaProjection consent)").toString()
            } else {
                JSONObject().put("ok", false).put("width", 0).put("height", 0)
                    .put("jpeg_base64", "").put("message", "Preview unavailable while screen is closed").toString()
            }
        }
        override fun transferRoot(): String {
            authorize()
            return File(context.filesDir, "inbox/streams${store.scope}").absolutePath
        }
        override fun onListening() {
            authorize()
            listening = true
            notifyObservers()
        }

        override fun onListenerError(message: String) {
            authorize()
            if (!listening || message.startsWith("Listener stopped:")) {
                listening = false
                mainHandler.post {
                    if (owner == peerJson && store === this@RelayEngine.store && !listening) stopListener()
                }
            }
            errorMessage = message
            notifyObservers()
        }

        override fun onPeerSeen(remoteIp: String) {
            authorize()
            if (owner == peerJson && remoteIp.isNotBlank()) {
                vault.save("ip-$scopeId", remoteIp)
                reachableIp = remoteIp
            }
            lastSeenMs = System.currentTimeMillis()
            mainHandler.post { if(owner==peerJson) drainQueue() }
            notifyObservers()
        }

        override fun prepareFileDestination(displayName: String): String {
            authorize()
            return store.prepareDestination(displayName)
        }

        override fun onIncomingFile(displayName: String, savedPath: String, sizeBytes: Long, remoteIp: String) {
            authorize()
            if (store.readableDatabase.rawQuery("SELECT 1 FROM inbox WHERE file_path=? AND direction='received'", arrayOf(savedPath)).use { it.moveToFirst() }) return
            store.insertInbox(displayName, peerName.ifBlank { "My PC" }, savedPath, "file", "received", sizeBytes, "delivered")
            postIncomingNotification("File received", displayName)
            notifyObservers()
        }

        override fun onIncomingText(text: String, remoteIp: String) {
            authorize()
            store.insertInbox(text, peerName.ifBlank { "My PC" }, null, "text", "received", text.length.toLong(), "delivered")
            postIncomingNotification("Note / link received", "Open MeldHop to review")
            notifyObservers()
        }

        override fun onIncomingSyncText(msgId: String, text: String, remoteIp: String) {
            authorize()
            store.insertInbox(text, peerName.ifBlank { "My PC" }, null, "text", "received", text.length.toLong(), "delivered", null, msgId)
            postIncomingNotification("Note / link received", "Open MeldHop to review")
            notifyObservers()
        }

        override fun backfillJson(limit: Int): String {
            authorize()
            return store.listBackfillJson(limit)
        }

        override fun onIncomingClipboard(text: String, remoteIp: String) {
            authorize()
            store.insertClipboard("received", text, peerName.ifBlank { "My PC" })
            store.insertInbox(text, peerName.ifBlank { "My PC" }, null, "clipboard", "received", text.length.toLong(), "delivered")
            if (isSharedClipboardEnabled()) {
                store.setPref("pending_clip_image_apply", "")
                if (windowFocused) {
                    applyClipboardToSystem(text)
                } else {
                    store.setPref("pending_clip_apply", text)
                }
            }
            postIncomingNotification("Clipboard received", "Open MeldHop to review")
            notifyObservers()
        }

        override fun onIncomingClipboardImage(
            name: String,
            savedPath: String,
            sha256Hex: String,
            remoteIp: String
        ) {
            authorize()
            val file = File(savedPath)
            store.insertClipboard("received", "Image · $name", peerName.ifBlank { "My PC" }, savedPath)
            store.insertInbox(name, peerName.ifBlank { "My PC" }, savedPath, "clipboard", "received", file.length(), "delivered")
            if (isSharedClipboardEnabled()) {
                store.setPref("pending_clip_apply", "")
                if (windowFocused) {
                    applyClipboardImageToSystem(savedPath, sha256Hex)
                } else {
                    store.setPref(
                        "pending_clip_image_apply",
                        JSONObject().put("path", savedPath).put("sha256", sha256Hex).toString()
                    )
                }
            }
            postIncomingNotification("Clipboard image received", name)
            notifyObservers()
        }

        override fun partialDestination(): String {
            authorize()
            return File(context.filesDir,"partial-" + java.util.UUID.randomUUID()).absolutePath
        }

        override fun importPartial(json: String, path: String): String {
            authorize()
            val obj = JSONObject(json)
            val url = obj.getString("url")
            val name = obj.getString("filename")
            val size = obj.getLong("bytes_done")
            val total = obj.getLong("total_bytes")
            val db = store.writableDatabase
            db.beginTransaction()
            try {
                val id = store.insertDownloadHandoff("received",url,name,size,total,true,"Paused")
                val dir = File(context.filesDir,"inbox/downloads${store.scope}/$id")
                check(store.insertInbox(url,peerName,null,"download","received",size,"delivered") > 0)
                ManagedDownload.adopt(java.net.URL(url),dir,File(path),size,total,
                    obj.getString("validator"),obj.getString("sha256_hex"))
                db.setTransactionSuccessful()
            } finally {
                db.endTransaction()
            }
            notifyObservers()
            return "stored"
        }

        override fun onIncomingDownload(handoffJson: String, remoteIp: String) {
            authorize()
            val obj = JSONObject(handoffJson)
            val url = obj.getString("url")
            val filename = obj.optString("filename").takeIf { it.isNotBlank() && it != "null" }
            val bytesDone = obj.optLong("bytes_done", 0L)
            val totalBytes = if (obj.isNull("total_bytes")) null else obj.optLong("total_bytes")
            val resumable = obj.optBoolean("resumable", false)
            val targetPeer = peerName.ifBlank { "My PC" }
            store.insertDownloadHandoff("received", url, filename, bytesDone, totalBytes, resumable, "received_handoff")
            store.insertInbox(url, targetPeer, null, "download", "received", url.length.toLong(), "delivered")
            postIncomingNotification("Download handed off", filename ?: url)
            notifyObservers()
        }

        override fun listRootsJson(): String = run {
            authorize()
            check(store.getPref("perm_browse") != "false") { "Folder browsing is disabled for this device." }
            saf.listRootsJson()
        }

        override fun listFolderJson(rootId: String, folderId: String): String = run {
            authorize()
            check(store.getPref("perm_browse") != "false") { "Folder browsing is disabled for this device." }
            saf.listFolderJson(rootId, folderId)
        }

        override fun fileDigest(rootId: String, fileId: String): String {
            fun checkRead() {
                authorize()
                check(store.getPref("perm_browse") != "false")
            }
            checkRead()
            return saf.digest(rootId, fileId, ::checkRead)
        }

        private fun requireBrowseRead() {
            authorize()
            check(store.getPref("perm_browse") != "false") { "Folder browsing disabled." }
        }

        override fun verifyReadGrant(rootId: String): String {
            requireBrowseRead()
            saf.checkGrant(rootId)
            return "ok"
        }

        override fun stagePullFile(rootId: String, fileId: String): String {
            verifyReadGrant(rootId)
            return saf.stagePullFile(rootId, fileId, ::requireBrowseRead)
        }

        private fun requireBrowseWrite() {
            authorize()
            check(store.getPref("perm_browse") != "false" && store.getPref("perm_browse_write") == "true") {
                "Folder write permission is disabled for this PC."
            }
        }

        override fun prepareUploadDestination(rootId: String, folderId: String, name: String): String = run {
            requireBrowseWrite()
            saf.prepareUploadTemp(rootId)
        }

        override fun commitUploadDestination(rootId: String, folderId: String, name: String, stagedPath: String): String = run {
            requireBrowseWrite()
            saf.commitUploadFromTemp(rootId, folderId, name, stagedPath, ::requireBrowseWrite)
        }

        override fun createFolderJson(rootId: String, folderId: String, name: String): String = run {
            requireBrowseWrite()
            saf.createFolderJson(rootId, folderId, name)
        }

        override fun renameEntryJson(rootId: String, entryId: String, newName: String): String = run {
            requireBrowseWrite()
            saf.renameEntryJson(rootId, entryId, newName)
        }

        override fun moveEntryJson(rootId: String, entryId: String, targetFolderId: String): String = run {
            requireBrowseWrite()
            saf.moveEntryJson(rootId, entryId, targetFolderId)
        }

        override fun deleteEntryJson(rootId: String, entryId: String): String = run {
            requireBrowseWrite()
            saf.deleteEntryJson(rootId, entryId)
        }

        override fun phoneSummaryJson(): String {
            authorize()
            val grants = phoneAccess()
            check(grants.any()) { "Phone integration disabled for this PC." }
            val json = PhoneIntegration.buildSummaryJson(context, grants, reachableIp)
            authorize()
            check(grants.stillAllowed(phoneAccess())) { "Phone permissions changed." }
            return json
        }

        override fun requestSensitivePreviewJson(itemId: String): String {
            authorize()
            check(isPermEnabled("perm_notifications", false)) { "Notifications disabled" }
            val pending = Approval("One-time sensitive notification preview", isSession = false)
            synchronized(this@RelayEngine) {
                if (!windowFocused || approval != null) {
                    return JSONObject().put("ok", false)
                        .put("message", "Open MeldHop on phone to approve sensitive preview.").toString()
                }
                approval = pending
            }
            notifyObservers()
            val allowed = try { pending.result.poll(12, java.util.concurrent.TimeUnit.SECONDS) == true }
                finally { approval = null; notifyObservers() }
            if (!allowed || owner != peerJson || !windowFocused) {
                return JSONObject().put("ok", false).put("message", "Preview request denied or expired.").toString()
            }
            authorize()
            check(phoneAccess().notifications)
            val raw = RelayNotificationService.takeEphemeralPreview(itemId)
                ?: return JSONObject().put("ok", false).put("message", "Preview unavailable or filtered (OTPs are never revealed).").toString()
            return JSONObject().put("ok", true).put("item_id", itemId).put("preview", raw).toString()
        }

        override fun setDndJson(enabled: Boolean): String {
            authorize()
            check(isPermEnabled("perm_notifications", false)) { "Notifications/DND disabled for this PC." }
            return PhoneIntegration.setDnd(context, enabled)
        }

        override fun sendSmsJson(address: String, body: String): String {
            authorize()
            if (context.checkSelfPermission(android.Manifest.permission.SEND_SMS) != android.content.pm.PackageManager.PERMISSION_GRANTED) {
                return JSONObject().put("ok", false)
                    .put("message", "SMS sending restricted: SEND_SMS runtime permission not granted or restricted by distribution policy.").toString()
            }
            return JSONObject().put("ok", false).put("message", "SMS dispatch requires explicit SMS role/consent.").toString()
        }
    }

    private fun ensureChannels() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val nm = context.getSystemService(NotificationManager::class.java) ?: return
            nm.createNotificationChannel(
                NotificationChannel(CHANNEL_STATUS, "MeldHop Local Listener", NotificationManager.IMPORTANCE_LOW)
            )
            nm.createNotificationChannel(
                NotificationChannel(CHANNEL_INCOMING, "Incoming Transfers", NotificationManager.IMPORTANCE_DEFAULT)
            )
        }
    }

    private fun postIncomingNotification(title: String, body: String) {
        val nm = context.getSystemService(NotificationManager::class.java) ?: return
        val openIntent = PendingIntent.getActivity(
            context,
            0,
            Intent(context, SenderActivity::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        val notif = NotificationCompat.Builder(context, CHANNEL_INCOMING)
            .setSmallIcon(R.drawable.ic_stat_meldhop)
            .setContentTitle(title)
            .setContentText(body)
            .setAutoCancel(true)
            .setContentIntent(openIntent)
            .build()
        try {
            nm.notify((System.currentTimeMillis() and 0x7fff).toInt(), notif)
        } catch (_: SecurityException) {
        }
    }

    fun formatBytes(bytes: Long): String {
        val b = bytes.coerceAtLeast(0).toDouble()
        return when {
            b >= 1024.0 * 1024.0 * 1024.0 -> String.format("%.2f GB", b / (1024.0 * 1024.0 * 1024.0))
            b >= 1024.0 * 1024.0 -> String.format("%.1f MB", b / (1024.0 * 1024.0))
            b >= 1024.0 -> String.format("%.1f KB", b / 1024.0)
            else -> "$bytes B"
        }
    }
}


/** Never sync an old clipboard item just because the app was opened. */
internal fun isFreshClipboardCopy(leftAt: Long, copiedAt: Long, now: Long): Boolean =
    leftAt > 0 && copiedAt > leftAt && copiedAt <= now && now - copiedAt <= 120_000L
