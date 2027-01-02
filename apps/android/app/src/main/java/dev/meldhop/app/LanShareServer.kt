package dev.meldhop.app

import android.content.Context
import android.graphics.Bitmap
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.provider.OpenableColumns
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import org.json.JSONObject
import com.google.zxing.BarcodeFormat
import com.journeyapps.barcodescanner.BarcodeEncoder
import java.io.BufferedInputStream
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.io.OutputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.nio.charset.StandardCharsets
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.Principal
import java.security.PrivateKey
import java.security.cert.X509Certificate
import java.security.spec.ECGenParameterSpec
import java.util.concurrent.Executors
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLEngine
import javax.net.ssl.SSLServerSocketFactory
import javax.net.ssl.SSLSocket
import javax.net.ssl.X509ExtendedKeyManager

/**
 * Temporary, opt-in LocalSend-style Wi-Fi browser file share server on Android.
 * Supports multi-file downloads (individual or .zip), optional password/PIN with lockout,
 * auto-expiry, one-time download, QR code, and live Ask-first / Allow-everyone toggle.
 */
class LanShareServer(appContext: Context) {
    enum class ApprovalMode { MANUAL_APPROVE, ALLOW_EVERYONE }
    enum class Decision { PENDING, APPROVED, DENIED }

    data class SharedUriItem(
        val uri: Uri,
        val displayName: String,
        val asciiName: String,
        val sizeBytes: Long
    )

    data class RequestEntry(
        val id: String,
        val peerIp: String,
        val clientHint: String,
        var decision: Decision
    )

    data class BrowserSessionEntry(
        val id: String,
        val label: String,
        val peerIp: String,
        val clientHint: String,
        val connectedAtMs: Long,
        val approvedAtMs: Long?,
        val requestId: String?,
        val revoked: Boolean
    )

    private class PortalSession(
        var entry: BrowserSessionEntry,
        val cookieToken: String,
        var pwAuthed: Boolean
    )

    data class WebReceived(val sender: String, val title: String, val sizeBytes: Long, val isFile: Boolean)

    data class Snapshot(
        val active: Boolean,
        val url: String,
        val summaryName: String,
        val fileCount: Int,
        val totalBytes: Long,
        val approvalMode: ApprovalMode,
        val passwordEnabled: Boolean,
        val oneTime: Boolean,
        val allowUpload: Boolean,
        val expiresInSecs: Long?,
        val downloadsCompleted: Int,
        val uploadsCompleted: Int,
        val statusNote: String,
        val requests: List<RequestEntry>,
        val qrBitmap: Bitmap?,
        val useHttps: Boolean = false,
        val certFingerprint: String? = null,
        val certFingerprintHex: String? = null,
        val bootstrapConsumed: Boolean = false,
        val sessions: List<BrowserSessionEntry> = emptyList()
    )

    companion object {
        private const val TLS_ALIAS = "meldhop.lanshare.tls.v1"
        private const val PORTAL_BASE = "/p"
        private const val MAX_PORTAL_SESSIONS = 64

        @Synchronized
        private fun createTlsServer(): Pair<String, SSLServerSocketFactory> {
            val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
            if (!store.containsAlias(TLS_ALIAS)) {
                val spec = KeyGenParameterSpec.Builder(TLS_ALIAS, KeyProperties.PURPOSE_SIGN)
                    .setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
                    .setDigests(
                        KeyProperties.DIGEST_NONE,
                        KeyProperties.DIGEST_SHA256,
                        KeyProperties.DIGEST_SHA384,
                        KeyProperties.DIGEST_SHA512
                    )
                    .build()
                KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, "AndroidKeyStore").apply {
                    initialize(spec)
                    generateKeyPair()
                }
            }
            val cert = store.getCertificate(TLS_ALIAS) as X509Certificate
            val key = store.getKey(TLS_ALIAS, null) as PrivateKey
            val manager = object : X509ExtendedKeyManager() {
                override fun getClientAliases(type: String?, issuers: Array<out Principal>?) = null
                override fun chooseClientAlias(types: Array<out String>?, issuers: Array<out Principal>?, socket: Socket?) = null
                override fun getServerAliases(type: String?, issuers: Array<out Principal>?) =
                    if (type == "EC") arrayOf(TLS_ALIAS) else null
                override fun chooseServerAlias(type: String?, issuers: Array<out Principal>?, socket: Socket?) =
                    if (type == "EC") TLS_ALIAS else null
                override fun chooseEngineServerAlias(type: String?, issuers: Array<out Principal>?, engine: SSLEngine?) =
                    if (type == "EC") TLS_ALIAS else null
                override fun getCertificateChain(alias: String?) = if (alias == TLS_ALIAS) arrayOf(cert) else null
                override fun getPrivateKey(alias: String?) = if (alias == TLS_ALIAS) key else null
            }
            val tls = SSLContext.getInstance("TLS")
            tls.init(arrayOf(manager), null, null)
            return LanSharePolicy.sha256Hex(cert.encoded) to tls.serverSocketFactory
        }
    }

    private val ctx = appContext.applicationContext
    private val mainHandler = Handler(Looper.getMainLooper())
    private val pool = Executors.newCachedThreadPool()
    private val lock = Any()

    private var serverSocket: ServerSocket? = null
    private var active = false
    private var token = ""
    private var shareUrl = ""
    private var files: List<SharedUriItem> = emptyList()
    private var summaryName = ""
    private var hostNote = ""
    private var totalBytes = 0L
    private var approvalMode = ApprovalMode.MANUAL_APPROVE
    private var passwordSalt: String? = null
    private var passwordHash: String? = null
    private var oneTime = false
    private var allowUpload = true
    private var expiresAtMs: Long? = null
    private var downloadsCompleted = 0
    private var uploadsCompleted = 0
    private var statusNote = "Waiting for devices on your local network."
    private var qrBitmap: Bitmap? = null
    private var useHttps = false
    private var certFingerprintHex: String? = null
    private var certFingerprintFormatted: String? = null
    private var bootstrapConsumed = false
    private var nextSessionNum = 1
    private val requests = mutableListOf<RequestEntry>()
    private val authSessions = mutableListOf<String>()
    private val portalSessions = mutableListOf<PortalSession>()
    private val failedAuth = mutableMapOf<String, Pair<Int, Long>>()

    var onChanged: (() -> Unit)? = null
    var onReceivedFromWeb: ((WebReceived) -> Unit)? = null

    private fun notifyChanged() {
        mainHandler.post { onChanged?.invoke() }
    }

    fun isActive(): Boolean = synchronized(lock) { active }

    fun snapshot(): Snapshot = synchronized(lock) {
        val rem = expiresAtMs?.let { ((it - System.currentTimeMillis()).coerceAtLeast(0L)) / 1000L }
        Snapshot(
            active = active,
            url = shareUrl,
            summaryName = summaryName,
            fileCount = files.size,
            totalBytes = totalBytes,
            approvalMode = approvalMode,
            passwordEnabled = passwordHash != null,
            oneTime = oneTime,
            allowUpload = allowUpload,
            expiresInSecs = rem,
            downloadsCompleted = downloadsCompleted,
            uploadsCompleted = uploadsCompleted,
            statusNote = statusNote,
            requests = requests.map { it.copy() },
            qrBitmap = qrBitmap,
            useHttps = useHttps,
            certFingerprint = certFingerprintFormatted,
            certFingerprintHex = certFingerprintHex,
            bootstrapConsumed = bootstrapConsumed,
            sessions = portalSessions.map { it.entry.copy() }
        )
    }

    fun setApprovalMode(mode: ApprovalMode) {
        synchronized(lock) {
            if (approvalMode != mode) requests.removeAll { it.id.startsWith("ls-") }
            approvalMode = mode
        }
        notifyChanged()
    }

    fun setDecision(reqId: String, decision: Decision) {
        val now = System.currentTimeMillis()
        synchronized(lock) {
            requests.firstOrNull { it.id == reqId }?.decision = decision
            for (ps in portalSessions) {
                if (ps.entry.requestId == reqId) {
                    if (decision == Decision.APPROVED) {
                        ps.entry = ps.entry.copy(approvedAtMs = now, revoked = false)
                    } else {
                        ps.entry = ps.entry.copy(revoked = true)
                        ps.pwAuthed = false
                    }
                }
            }
        }
        notifyChanged()
    }

    fun revokeSession(sessionId: String) {
        synchronized(lock) {
            var linkedReq: String? = null
            for (ps in portalSessions) {
                if (ps.entry.id == sessionId) {
                    linkedReq = ps.entry.requestId
                    ps.entry = ps.entry.copy(revoked = true)
                    ps.pwAuthed = false
                }
            }
            if (linkedReq != null) {
                requests.firstOrNull { it.id == linkedReq }?.decision = Decision.DENIED
            }
        }
        notifyChanged()
    }

    fun revokeAllSessions() {
        synchronized(lock) {
            for (ps in portalSessions) {
                ps.entry = ps.entry.copy(revoked = true)
                ps.pwAuthed = false
            }
            authSessions.clear()
            for (req in requests) {
                req.decision = Decision.DENIED
            }
            bootstrapConsumed = true
        }
        notifyChanged()
    }

    fun allowAdditionalBrowser() {
        synchronized(lock) {
            bootstrapConsumed = false
        }
        notifyChanged()
    }

    fun stop() {
        val sock: ServerSocket?
        synchronized(lock) {
            if (active) statusNote = "Share stopped."
            active = false
            hostNote = ""
            sock = serverSocket
            serverSocket = null
        }
        runCatching { sock?.close() }
        notifyChanged()
    }

    fun start(
        bindIp: String,
        uris: List<Uri>,
        password: String?,
        initialMode: ApprovalMode,
        oneTimeDownload: Boolean,
        ttlMinutes: Int? = LanSharePolicy.DEFAULT_TTL_MINUTES,
        allowBrowserUpload: Boolean = true,
        message: String = "",
        enableHttps: Boolean = false
    ): Result<String> {
        if (message.length > 3000) return Result.failure(IllegalArgumentException("Shorten the message to 3,000 characters."))
        if (uris.isEmpty() && !allowBrowserUpload && message.isBlank()) return Result.failure(IllegalArgumentException("Choose at least one file or enable browser uploads."))
        val trimmedIp = bindIp.substringBefore(" ").trim()
        val inet = runCatching { InetAddress.getByName(trimmedIp) }.getOrNull()
            ?: return Result.failure(IllegalArgumentException("No local Wi-Fi IPv4 address available."))
        if (inet.isLoopbackAddress || inet.isAnyLocalAddress) {
            return Result.failure(IllegalArgumentException("Connect to Wi-Fi or hotspot first."))
        }

        val usedNames = mutableSetOf<String>()
        val resolved = mutableListOf<SharedUriItem>()
        var total = 0L
        for (uri in uris) {
            val (rawName, sz) = queryMeta(uri)
            val safe = rawName.ifBlank { "shared-file" }
            val ascii = LanSharePolicy.makeUniqueAsciiName(safe, usedNames)
            total += sz.coerceAtLeast(0L)
            resolved.add(SharedUriItem(uri, safe, ascii, sz.coerceAtLeast(-1L)))
        }

        val cleanPw = password?.trim()?.takeIf { it.isNotEmpty() }
        if (cleanPw != null && cleanPw.length > 128) {
            return Result.failure(IllegalArgumentException("Password must be 128 characters or fewer."))
        }
        val salt = cleanPw?.let { LanSharePolicy.randomTokenHex(16) }
        val hash = if (cleanPw != null && salt != null) LanSharePolicy.hashPassword(salt, cleanPw) else null

        stop()
        return runCatching {
            val (fpHex, fpFmt, sock) = if (enableHttps) {
                val (hex, factory) = createTlsServer()
                val fmt = LanSharePolicy.formatFingerprint(hex)
                Triple(hex, fmt, factory.createServerSocket(0, 16, inet))
            } else {
                Triple(null, null, ServerSocket(0, 16, inet))
            }
            val tok = LanSharePolicy.randomTokenHex(16)
            val scheme = if (enableHttps) "https" else "http"
            val url = if (fpHex != null) {
                "$scheme://$trimmedIp:${sock.localPort}/s/$tok#fp=$fpHex"
            } else {
                "$scheme://$trimmedIp:${sock.localPort}/s/$tok"
            }
            val qr = runCatching {
                BarcodeEncoder().encodeBitmap(url, BarcodeFormat.QR_CODE, 480, 480)
            }.getOrNull()
            synchronized(lock) {
                serverSocket = sock
                active = true
                token = tok
                shareUrl = url
                files = resolved
                hostNote = message.trim()
                summaryName = when {
                    resolved.isEmpty() && hostNote.isNotEmpty() -> "Message or link"
                    resolved.isEmpty() -> "Web drop (receive files & notes)"
                    resolved.size == 1 -> resolved[0].displayName
                    else -> "${resolved.size} files"
                }
                totalBytes = total
                approvalMode = initialMode
                passwordSalt = salt
                passwordHash = hash
                oneTime = oneTimeDownload
                allowUpload = allowBrowserUpload
                expiresAtMs = ttlMinutes?.let { System.currentTimeMillis() + it * 60_000L }
                downloadsCompleted = 0
                uploadsCompleted = 0
                statusNote = "Waiting for devices on your local network."
                qrBitmap = qr
                useHttps = enableHttps
                certFingerprintHex = fpHex
                certFingerprintFormatted = fpFmt
                bootstrapConsumed = false
                nextSessionNum = 1
                requests.clear()
                authSessions.clear()
                portalSessions.clear()
                failedAuth.clear()
            }
            pool.execute { acceptLoop(sock) }
            notifyChanged()
            url
        }
    }

    private fun openUriStream(uri: Uri): InputStream? {
        if (uri.scheme == "file" && uri.path != null) {
            return runCatching { java.io.FileInputStream(java.io.File(uri.path!!)) }.getOrNull()
        }
        return ctx.contentResolver.openInputStream(uri)
    }

    private fun queryMeta(uri: Uri): Pair<String, Long> {
        if (uri.scheme == "file" && uri.path != null) {
            val f = java.io.File(uri.path!!)
            return f.name to f.length()
        }
        var name = uri.lastPathSegment?.substringAfterLast('/') ?: "shared-file"
        var size = -1L
        runCatching {
            ctx.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { c ->
                if (c.moveToFirst()) {
                    val ni = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    val si = c.getColumnIndex(OpenableColumns.SIZE)
                    if (ni >= 0 && !c.isNull(ni)) name = c.getString(ni)
                    if (si >= 0 && !c.isNull(si)) size = c.getLong(si)
                }
            }
        }
        return name to size
    }

    private fun acceptLoop(sock: ServerSocket) {
        try {
            sock.soTimeout = 1000
            while (isActive()) {
                val expired = synchronized(lock) {
                    val exp = expiresAtMs
                    exp != null && System.currentTimeMillis() >= exp
                }
                if (expired) {
                    synchronized(lock) {
                        active = false
                        statusNote = "Share link expired."
                    }
                    notifyChanged()
                    break
                }
                val client = try {
                    sock.accept()
                } catch (_: java.net.SocketTimeoutException) {
                    continue
                } catch (_: Exception) {
                    break
                }
                pool.execute {
                    client.use { s ->
                        runCatching { handleClient(s) }
                    }
                }
            }
        } finally {
            runCatching { sock.close() }
        }
    }

    private fun downloadDecision(expectedToken: String, peer: String, id: String): Decision = synchronized(lock) {
        if (!active || token != expectedToken || !id.startsWith("ls-") ||
            passwordHash != null || expiresAtMs?.let { it <= System.currentTimeMillis() } == true) Decision.DENIED
        else requests.firstOrNull { it.peerIp == peer && it.id == id }?.decision ?: Decision.DENIED
    }

    // LocalSend v2 clients use the private link token as the PIN. Never expose
    // a password-protected share, a SAF URI or a path in this response.
    private fun prepareDownload(out: OutputStream, peer: String, query: String, expectedToken: String) {
        fun reject(status: String) = writeResponse(out, status, "text/plain", emptyList(), ByteArray(0))
        val existing = LanSharePolicy.queryParam(query, "sessionId")
        val id = existing ?: run {
            if (!LanSharePolicy.constantTimeEquals(LanSharePolicy.queryParam(query, "pin"), expectedToken)) {
                return reject("401 Unauthorized")
            }
            val key = "ls-" + LanSharePolicy.randomTokenHex(16)
            val added = synchronized(lock) {
                if (token != expectedToken || !active || requests.size >= 32) false
                else {
                    val decision = if (approvalMode == ApprovalMode.ALLOW_EVERYONE) Decision.APPROVED else Decision.PENDING
                    requests.add(RequestEntry(key, peer, "LocalSend download", decision))
                }
            }
            if (!added) return reject("429 Too Many Requests")
            notifyChanged()
            key
        }
        val started = android.os.SystemClock.elapsedRealtime()
        while (existing == null && downloadDecision(expectedToken, peer, id) == Decision.PENDING &&
            android.os.SystemClock.elapsedRealtime() - started < 60_000) {
            Thread.sleep(150)
        }
        val granted = synchronized(lock) {
            if (downloadDecision(expectedToken, peer, id) == Decision.APPROVED) files else null
        }
        if (granted == null) {
            if (existing == null) {
                synchronized(lock) { requests.removeAll { it.id == id } }
                notifyChanged()
            }
            return reject("403 Forbidden")
        }
        val metadata = JSONObject()
        granted.forEachIndexed { index, item ->
            if (item.sizeBytes >= 0) {
                metadata.put(index.toString(), JSONObject().put("id", index.toString())
                    .put("fileName", item.displayName).put("size", item.sizeBytes)
                    .put("fileType", "application/octet-stream"))
            }
        }
        val info = JSONObject().put("alias", "MeldHop").put("version", "2.1").put("deviceType", "mobile")
            .put("fingerprint", LanSharePolicy.sha256Hex(expectedToken.toByteArray())).put("download", true)
        val body = JSONObject().put("info", info).put("sessionId", id).put("files", metadata)
        writeResponse(out, "200 OK", "application/json", emptyList(), body.toString().toByteArray())
    }

    private fun handleClient(socket: Socket) {
        socket.soTimeout = 5000
        if (socket is SSLSocket) {
            socket.useClientMode = false
            socket.startHandshake()
        }
        val input = BufferedInputStream(socket.getInputStream())
        val out = socket.getOutputStream()
        val req = readRequest(input) ?: run {
            writeResponse(out, "400 Bad Request", "text/plain; charset=utf-8", emptyList(), "Bad request".toByteArray())
            return
        }
        if (req.method != "GET" && req.method != "POST") {
            writeResponse(out, "405 Method Not Allowed", "text/plain; charset=utf-8", emptyList(), "Method not allowed".toByteArray())
            return
        }
        val (stateSnap, curToken) = synchronized(lock) { snapshot() to token }
        val tlsOn = stateSnap.useHttps
        val fpFmt = stateSnap.certFingerprint
        val tokenBase = "/s/$curToken"
        if (!stateSnap.active || (stateSnap.expiresInSecs != null && stateSnap.expiresInSecs <= 0L)) {
            writeResponse(out, "410 Gone", "text/html; charset=utf-8", emptyList(),
                pageShell("Link ended", "<h1>Share ended</h1><p>This link expired or was stopped.</p>", tlsOn, fpFmt).toByteArray())
            return
        }
        val qIdx = req.target.indexOf('?')
        var path = if (qIdx >= 0) req.target.substring(0, qIdx) else req.target
        var query = if (qIdx >= 0) req.target.substring(qIdx + 1) else ""
        val peerIp = socket.inetAddress?.hostAddress ?: return
        val api = !stateSnap.passwordEnabled && stateSnap.fileCount > 0
        if (api && path == "/api/localsend/v2/prepare-download" && req.method == "POST") {
            return prepareDownload(out, peerIp, query, curToken)
        }
        val apiDownload = api && path == "/api/localsend/v2/download" && req.method == "GET"
        if (apiDownload) {
            val id = LanSharePolicy.queryParam(query, "sessionId").orEmpty()
            val index = LanSharePolicy.queryParam(query, "fileId")?.toIntOrNull()
            if (downloadDecision(curToken, peerIp, id) != Decision.APPROVED) {
                return writeResponse(out, "403 Forbidden", "text/plain", emptyList(), ByteArray(0))
            }
            if (index == null || index !in 0 until stateSnap.fileCount) {
                return writeResponse(out, "404 Not Found", "text/plain", emptyList(), ByteArray(0))
            }
            path = "$tokenBase/file"
            query = "req=$id&i=$index"
        }

        val incomingSessionTok = LanSharePolicy.extractCookie(req.headers["cookie"], LanSharePolicy.SESSION_COOKIE_NAME)

        // One-time bootstrap exchange: trade /s/<token> for an HttpOnly; SameSite=Strict
        // session cookie on Path=/ and redirect to /p/ so the secret leaves the URL bar,
        // history, screenshots, and Referer headers immediately.
        if (req.method == "GET" && (path == tokenBase || path == "$tokenBase/")) {
            if (LanSharePolicy.isPrefetchHeader(req.headers["sec-purpose"], req.headers["purpose"])) {
                writeResponse(out, "204 No Content", "text/plain", emptyList(), ByteArray(0))
                return
            }
            val ua = req.headers["user-agent"] ?: ""
            var outcome = "issued"
            var issuedCookie = ""
            synchronized(lock) {
                val existing = incomingSessionTok?.let { tok ->
                    portalSessions.firstOrNull {
                        it.entry.peerIp == peerIp && LanSharePolicy.constantTimeEquals(it.cookieToken, tok)
                    }
                }
                when {
                    existing != null && existing.entry.revoked -> outcome = "revoked"
                    existing != null -> outcome = "reuse"
                    bootstrapConsumed && (approvalMode == ApprovalMode.MANUAL_APPROVE || oneTime) -> outcome = "consumed"
                    portalSessions.size >= MAX_PORTAL_SESSIONS -> outcome = "full"
                    else -> {
                        val cookieTok = LanSharePolicy.randomTokenHex(24)
                        val sessId = LanSharePolicy.randomTokenHex(8)
                        val now = System.currentTimeMillis()
                        val label = "Browser #${nextSessionNum++}"
                        bootstrapConsumed = true
                        portalSessions.add(
                            PortalSession(
                                entry = BrowserSessionEntry(
                                    id = sessId,
                                    label = label,
                                    peerIp = peerIp,
                                    clientHint = LanSharePolicy.summarizeClient(ua),
                                    connectedAtMs = now,
                                    approvedAtMs = if (approvalMode == ApprovalMode.ALLOW_EVERYONE) now else null,
                                    requestId = null,
                                    revoked = false
                                ),
                                cookieToken = cookieTok,
                                pwAuthed = passwordHash == null
                            )
                        )
                        issuedCookie = cookieTok
                    }
                }
            }
            notifyChanged()
            when (outcome) {
                "reuse" -> writeResponse(out, "303 See Other", "text/plain; charset=utf-8",
                    listOf("Location: $PORTAL_BASE/"), ByteArray(0))
                "issued" -> writeResponse(out, "303 See Other", "text/plain; charset=utf-8",
                    listOf(
                        LanSharePolicy.buildSessionCookieHeader(LanSharePolicy.SESSION_COOKIE_NAME, issuedCookie, tlsOn),
                        "Location: $PORTAL_BASE/"
                    ), ByteArray(0))
                "revoked" -> writeResponse(out, "403 Forbidden", "text/html; charset=utf-8",
                    listOf(LanSharePolicy.buildClearCookieHeader(LanSharePolicy.SESSION_COOKIE_NAME, tlsOn)),
                    pageShell("Access revoked", "<h1>Access revoked</h1><p>The host ended this browser session.</p>", tlsOn, fpFmt).toByteArray())
                "consumed" -> writeResponse(out, "410 Gone", "text/html; charset=utf-8", emptyList(),
                    pageShell("Link already used", "<h1>Link already used</h1><p>This one-time link has already started a browser session. Ask the host to allow another browser or create a new link.</p>", tlsOn, fpFmt).toByteArray())
                else -> writeResponse(out, "429 Too Many Requests", "text/plain; charset=utf-8", emptyList(),
                    "Too many browser sessions".toByteArray())
            }
            return
        }

        val isPortal = path == PORTAL_BASE || path.startsWith("$PORTAL_BASE/")
        val base: String
        val subpath: String
        var activeSessionId: String? = null
        var sessionPwAuthed = false
        if (isPortal) {
            if (incomingSessionTok == null) {
                writeResponse(out, "403 Forbidden", "text/html; charset=utf-8", emptyList(),
                    pageShell("Session required", "<h1>Open link from host</h1><p>Scan the QR code or open the link from the host device to start a session.</p>", tlsOn, fpFmt).toByteArray())
                return
            }
            val found = synchronized(lock) {
                portalSessions.firstOrNull {
                    it.entry.peerIp == peerIp && LanSharePolicy.constantTimeEquals(it.cookieToken, incomingSessionTok)
                }?.let { Triple(it.entry.id, it.entry.revoked, it.pwAuthed) }
            }
            if (found == null) {
                writeResponse(out, "403 Forbidden", "text/plain; charset=utf-8",
                    listOf(LanSharePolicy.buildClearCookieHeader(LanSharePolicy.SESSION_COOKIE_NAME, tlsOn)),
                    "Invalid session".toByteArray())
                return
            }
            if (found.second) {
                writeResponse(out, "403 Forbidden", "text/html; charset=utf-8",
                    listOf(LanSharePolicy.buildClearCookieHeader(LanSharePolicy.SESSION_COOKIE_NAME, tlsOn)),
                    pageShell("Access revoked", "<h1>Access revoked</h1><p>The host ended this browser session.</p>", tlsOn, fpFmt).toByteArray())
                return
            }
            activeSessionId = found.first
            sessionPwAuthed = found.third
            base = PORTAL_BASE
            subpath = path.removePrefix(PORTAL_BASE)
        } else {
            if (!path.startsWith(tokenBase)) {
                writeResponse(out, "404 Not Found", "text/plain; charset=utf-8", emptyList(), "Not found".toByteArray())
                return
            }
            val providedTok = path.removePrefix("/s/").substringBefore('/')
            if (!LanSharePolicy.constantTimeEquals(providedTok, curToken)) {
                writeResponse(out, "404 Not Found", "text/plain; charset=utf-8", emptyList(), "Not found".toByteArray())
                return
            }
            if (incomingSessionTok != null) {
                val found = synchronized(lock) {
                    portalSessions.firstOrNull {
                        it.entry.peerIp == peerIp && LanSharePolicy.constantTimeEquals(it.cookieToken, incomingSessionTok)
                    }?.let { Triple(it.entry.id, it.entry.revoked, it.pwAuthed) }
                }
                if (found != null && found.second) {
                    writeResponse(out, "403 Forbidden", "text/plain; charset=utf-8",
                        listOf(LanSharePolicy.buildClearCookieHeader(LanSharePolicy.SESSION_COOKIE_NAME, tlsOn)),
                        "Access revoked".toByteArray())
                    return
                }
                if (found != null) {
                    activeSessionId = found.first
                    sessionPwAuthed = found.third
                }
            }
            base = tokenBase
            subpath = path.removePrefix(tokenBase)
        }

        val authed = synchronized(lock) {
            if (passwordHash == null || sessionPwAuthed) true
            else {
                val cookie = LanSharePolicy.extractCookie(req.headers["cookie"], LanSharePolicy.SHARE_COOKIE_NAME)
                cookie != null && authSessions.any { LanSharePolicy.constantTimeEquals(it, cookie) }
            }
        }

        if (subpath == "/unlock" && req.method == "POST") {
            handleUnlock(out, peerIp, base, req.body, activeSessionId, tlsOn, fpFmt)
            return
        }
        if (!authed) {
            val html = pageShell("Password required",
                "<h1>MeldHop Share</h1><p>Enter the password or PIN from the host device.</p>" +
                    "<form method=\"post\" action=\"$base/unlock\">" +
                    "<input type=\"password\" name=\"password\" placeholder=\"Password or PIN\" required autofocus>" +
                    "<button class=\"btn\" type=\"submit\">Unlock</button></form>", tlsOn, fpFmt)
            writeResponse(out, "200 OK", "text/html; charset=utf-8", emptyList(), html.toByteArray())
            return
        }

        if (subpath.isEmpty() || subpath == "/") {
            val body = if (stateSnap.approvalMode == ApprovalMode.ALLOW_EVERYONE) {
                shareContents(base, "", stateSnap, curToken)
            } else {
                "<h1>MeldHop local portal</h1><p>Request access to this temporary share.</p>" +
                    "<form method=\"post\" action=\"$base/request\"><button class=\"btn\" type=\"submit\">Request access</button></form>" +
                    "<p>The host must approve your request before sharing starts.</p>"
            }
            writeResponse(out, "200 OK", "text/html; charset=utf-8", emptyList(), pageShell("Local share", body, tlsOn, fpFmt).toByteArray())
            return
        }

        if (subpath == "/request" && req.method == "POST") {
            if (stateSnap.approvalMode == ApprovalMode.ALLOW_EVERYONE) {
                writeResponse(out, "303 See Other", "text/plain; charset=utf-8", listOf("Location: $base/"), ByteArray(0))
                return
            }
            val ua = req.headers["user-agent"] ?: ""
            val reqId = LanSharePolicy.randomTokenHex(8)
            val queued = synchronized(lock) {
                if (requests.size >= 32) false
                else {
                    val hint = LanSharePolicy.summarizeClient(ua)
                    requests.add(RequestEntry(reqId, peerIp, hint, Decision.PENDING))
                    if (activeSessionId != null) {
                        portalSessions.firstOrNull { it.entry.id == activeSessionId }?.let { ps ->
                            ps.entry = ps.entry.copy(requestId = reqId, clientHint = hint)
                        }
                    }
                    true
                }
            }
            if (!queued) {
                writeResponse(out, "429 Too Many Requests", "text/plain; charset=utf-8", emptyList(), "Too many pending requests".toByteArray())
                return
            }
            notifyChanged()
            writeResponse(out, "303 See Other", "text/plain; charset=utf-8", listOf("Location: $base/wait?req=$reqId"), ByteArray(0))
            return
        }

        if (subpath == "/wait") {
            val reqId = LanSharePolicy.queryParam(query, "req") ?: ""
            val decision = if (stateSnap.approvalMode == ApprovalMode.ALLOW_EVERYONE) {
                Decision.APPROVED
            } else {
                synchronized(lock) { requests.firstOrNull { it.id == reqId && it.peerIp == peerIp }?.decision }
            }
            when (decision) {
                Decision.PENDING -> writeResponse(
                    out, "200 OK", "text/html; charset=utf-8",
                    listOf("Refresh: 2; url=$base/wait?req=$reqId"),
                    pageShell("Waiting for approval",
                        "<h1>Waiting for host approval…</h1>" +
                            "<div class=\"file\">Match this code on the host <strong>${LanSharePolicy.sha256Hex(reqId.toByteArray()).take(6).uppercase(java.util.Locale.ROOT)}</strong></div>" +
                            "<p>Approve this device in MeldHop on Android. This page updates automatically.</p>", tlsOn, fpFmt).toByteArray()
                )
                Decision.APPROVED -> {
                    val suffix = if (stateSnap.approvalMode == ApprovalMode.MANUAL_APPROVE) "req=$reqId" else ""
                    val html = shareContents(base, suffix, stateSnap, curToken)
                    writeResponse(out, "200 OK", "text/html; charset=utf-8", emptyList(),
                        pageShell("Approved", html, tlsOn, fpFmt).toByteArray())
                }
                else -> writeResponse(out, "200 OK", "text/html; charset=utf-8", emptyList(),
                    pageShell("Denied", "<h1>Request denied</h1><p>The host did not approve this download.</p>", tlsOn, fpFmt).toByteArray())
            }
            return
        }

        if (subpath == "/note" && req.method == "POST") {
            if (!stateSnap.allowUpload) {
                writeResponse(out, "403 Forbidden", "text/plain; charset=utf-8", emptyList(), "Uploads disabled".toByteArray())
                return
            }
            if (stateSnap.approvalMode == ApprovalMode.MANUAL_APPROVE) {
                val reqId = LanSharePolicy.queryParam(query, "req") ?: ""
                val allowed = synchronized(lock) { requests.any { it.id == reqId && it.peerIp == peerIp && it.decision == Decision.APPROVED } }
                if (!allowed) {
                    writeResponse(out, "403 Forbidden", "text/plain; charset=utf-8", emptyList(), "Host approval required".toByteArray())
                    return
                }
            }
            val text = LanSharePolicy.parseFormField(req.body, "text")?.trim().orEmpty()
            if (text.isEmpty()) {
                writeResponse(out, "400 Bad Request", "text/plain; charset=utf-8", emptyList(), "Empty message".toByteArray())
                return
            }
            val sender = "Web · ${LanSharePolicy.summarizeClient(req.headers["user-agent"] ?: "")}"
            synchronized(lock) { uploadsCompleted += 1 }
            mainHandler.post { onReceivedFromWeb?.invoke(WebReceived(sender, text, text.toByteArray().size.toLong(), false)) }
            notifyChanged()
            val reqQ = LanSharePolicy.queryParam(query, "req")?.takeIf { it.matches(Regex("[a-f0-9]{16}")) }?.let { "/wait?req=$it" } ?: ""
            writeResponse(out, "200 OK", "text/html; charset=utf-8", listOf("X-MeldHop-Accepted: note"),
                pageShell("Sent", "<h1>Message sent</h1><div class=\"file\">${LanSharePolicy.htmlEscape(text)}</div><a class=\"btn\" href=\"$base$reqQ\">Back to portal</a>", tlsOn, fpFmt).toByteArray())
            return
        }

        if (subpath == "/upload" && req.method == "POST") {
            if (!stateSnap.allowUpload) {
                writeResponse(out, "403 Forbidden", "text/plain; charset=utf-8", emptyList(), "Uploads disabled".toByteArray())
                return
            }
            if (stateSnap.approvalMode == ApprovalMode.MANUAL_APPROVE) {
                val reqId = LanSharePolicy.queryParam(query, "req") ?: ""
                val allowed = synchronized(lock) { requests.any { it.id == reqId && it.peerIp == peerIp && it.decision == Decision.APPROVED } }
                if (!allowed) {
                    writeResponse(out, "403 Forbidden", "text/plain; charset=utf-8", emptyList(), "Host approval required".toByteArray())
                    return
                }
            }
            val contentLen = req.headers["content-length"]?.toLongOrNull() ?: -1L
            if (contentLen < 0L || contentLen > 1024L * 1024L * 1024L) {
                writeResponse(out, "413 Payload Too Large", "text/plain; charset=utf-8", emptyList(), "Invalid file size".toByteArray())
                return
            }
            val rawName = LanSharePolicy.queryParam(query, "name")
                ?.let { java.net.URLDecoder.decode(it, "UTF-8") }
                ?: "web-upload.bin"
            val (savedName, written) = LocalSendPrefs.saveStream(ctx, rawName, input, contentLen)
            val sender = "Web · ${LanSharePolicy.summarizeClient(req.headers["user-agent"] ?: "")}"
            synchronized(lock) { uploadsCompleted += 1 }
            mainHandler.post { onReceivedFromWeb?.invoke(WebReceived(sender, savedName, written, true)) }
            notifyChanged()
            writeResponse(out, "200 OK", "text/plain; charset=utf-8", emptyList(), "OK".toByteArray())
            return
        }

        if ((subpath == "/file" || subpath == "/all.zip") && req.method == "GET") {
            if (stateSnap.approvalMode == ApprovalMode.MANUAL_APPROVE) {
                val reqId = LanSharePolicy.queryParam(query, "req") ?: ""
                val allowed = synchronized(lock) {
                    requests.any { it.id == reqId && it.peerIp == peerIp && it.decision == Decision.APPROVED }
                }
                if (!allowed) {
                    writeResponse(out, "403 Forbidden", "text/plain; charset=utf-8", emptyList(), "Host approval required".toByteArray())
                    return
                }
            }
            val sharedList = synchronized(lock) {
                if (!active || curToken != token) return
                if (activeSessionId != null && portalSessions.firstOrNull { it.entry.id == activeSessionId }?.entry?.revoked == true) return
                if (apiDownload && downloadDecision(curToken, peerIp,
                        LanSharePolicy.queryParam(query, "req").orEmpty()) != Decision.APPROVED) return
                files
            }
            if (subpath == "/all.zip") {
                val head = "HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\n" +
                    "Content-Disposition: attachment; filename=\"meldhop-share.zip\"\r\n" +
                    "X-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\n" +
                    "Referrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\nConnection: close\r\n\r\n"
                out.write(head.toByteArray(StandardCharsets.UTF_8))
                ZipOutputStream(out).use { zos ->
                    val buf = ByteArray(32 * 1024)
                    for (item in sharedList) {
                        zos.putNextEntry(ZipEntry(item.asciiName))
                        openUriStream(item.uri)?.use { ins ->
                            while (true) {
                                val n = ins.read(buf)
                                if (n < 0) break
                                zos.write(buf, 0, n)
                            }
                        }
                        zos.closeEntry()
                    }
                    zos.finish()
                }
            } else {
                val idx = LanSharePolicy.queryParam(query, "i")?.toIntOrNull() ?: 0
                val item = sharedList.getOrNull(idx) ?: run {
                    writeResponse(out, "404 Not Found", "text/plain; charset=utf-8", emptyList(), "File not found".toByteArray())
                    return
                }
                if (apiDownload && item.sizeBytes < 0) {
                    return writeResponse(out, "404 Not Found", "text/plain", emptyList(), ByteArray(0))
                }
                val lenHeader = if (item.sizeBytes >= 0L) "Content-Length: ${item.sizeBytes}\r\n" else ""
                val head = "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\n$lenHeader" +
                    "Content-Disposition: attachment; filename=\"${item.asciiName}\"\r\n" +
                    "X-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\n" +
                    "Referrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\nConnection: close\r\n\r\n"
                out.write(head.toByteArray(StandardCharsets.UTF_8))
                val buf = ByteArray(32 * 1024)
                openUriStream(item.uri)?.use { ins ->
                    while (true) {
                        val n = ins.read(buf)
                        if (n < 0) break
                        out.write(buf, 0, n)
                    }
                }
                out.flush()
            }
            var shouldClose: ServerSocket? = null
            synchronized(lock) {
                if (curToken != token) return
                downloadsCompleted += 1
                if (oneTime) {
                    active = false
                    statusNote = "One-time download completed. Share stopped."
                    shouldClose = serverSocket
                    serverSocket = null
                }
            }
            runCatching { shouldClose?.close() }
            notifyChanged()
        }
    }

    private fun handleUnlock(
        out: OutputStream,
        peerIp: String,
        base: String,
        body: String,
        activeSessionId: String?,
        tlsOn: Boolean,
        fpFmt: String?
    ) {
        val now = System.currentTimeMillis()
        val (salt, expectedHash, locked) = synchronized(lock) {
            val fail = failedAuth[peerIp]
            val isLocked = fail != null && fail.second > now
            Triple(passwordSalt, passwordHash, isLocked)
        }
        if (salt == null || expectedHash == null) {
            writeResponse(out, "303 See Other", "text/plain; charset=utf-8", listOf("Location: $base/"), ByteArray(0))
            return
        }
        if (locked) {
            writeResponse(out, "429 Too Many Requests", "text/html; charset=utf-8", emptyList(),
                pageShell("Locked", "<h1>Temporarily locked</h1><p>Too many wrong passwords. Wait a minute.</p>", tlsOn, fpFmt).toByteArray())
            return
        }
        val pw = LanSharePolicy.parseFormField(body, "password") ?: ""
        val actual = LanSharePolicy.hashPassword(salt, pw)
        if (LanSharePolicy.constantTimeEquals(actual, expectedHash)) {
            val sess = LanSharePolicy.randomTokenHex(16)
            synchronized(lock) {
                failedAuth.remove(peerIp)
                authSessions.add(sess)
                if (activeSessionId != null) {
                    portalSessions.firstOrNull { it.entry.id == activeSessionId }?.pwAuthed = true
                }
            }
            writeResponse(out, "303 See Other", "text/plain; charset=utf-8",
                listOf(
                    LanSharePolicy.buildSessionCookieHeader(LanSharePolicy.SHARE_COOKIE_NAME, sess, tlsOn),
                    "Location: $base/"
                ),
                ByteArray(0))
            return
        }
        val lockedNow = synchronized(lock) {
            val cur = failedAuth[peerIp]?.first ?: 0
            val next = cur + 1
            if (next >= 5) {
                failedAuth[peerIp] = next to (now + 60_000L)
                true
            } else {
                failedAuth[peerIp] = next to 0L
                false
            }
        }
        val code = if (lockedNow) "429 Too Many Requests" else "401 Unauthorized"
        val msg = if (lockedNow) "Too many wrong passwords. Locked for 60 seconds." else "Wrong password. Please try again."
        val html = pageShell("Password required",
            "<h1>Protected share</h1><p class=\"err\">$msg</p>" +
                "<form method=\"post\" action=\"$base/unlock\">" +
                "<input type=\"password\" name=\"password\" placeholder=\"Password or PIN\" required>" +
                "<button class=\"btn\" type=\"submit\">Unlock</button></form>", tlsOn, fpFmt)
        writeResponse(out, code, "text/html; charset=utf-8", emptyList(), html.toByteArray())
    }

    private fun fileListHtml(base: String, reqSuffix: String): String {
        val list = synchronized(lock) { files }
        val sb = StringBuilder()
        for ((idx, f) in list.withIndex()) {
            val name = LanSharePolicy.htmlEscape(f.displayName)
            val sz = if (f.sizeBytes >= 0L) LanSharePolicy.formatBytes(f.sizeBytes) else ""
            val sep = if (reqSuffix.isEmpty()) "" else "&"
            val href = "$base/file?i=$idx$sep$reqSuffix"
            sb.append("<div class=\"file\"><div style=\"display:flex;justify-content:space-between;gap:10px;align-items:center\">")
            sb.append("<div style=\"min-width:0\"><div>$name</div><div style=\"color:#94a3b8;font-weight:400;font-size:12px\">$sz</div></div>")
            sb.append("<a class=\"btn-sm\" href=\"$href\">Download</a></div></div>")
        }
        if (list.size > 1) {
            val q = if (reqSuffix.isEmpty()) "" else "?$reqSuffix"
            sb.append("<a class=\"btn\" href=\"$base/all.zip$q\">Download all (.zip)</a>")
        }
        return sb.toString()
    }

    private data class HttpRequest(
        val method: String,
        val target: String,
        val headers: Map<String, String>,
        val body: String
    )

    private fun readRequest(input: InputStream): HttpRequest? {
        val buf = ByteArrayOutputStream()
        var state = 0
        while (buf.size() < 8192) {
            val b = input.read()
            if (b < 0) return null
            buf.write(b)
            state = when {
                state == 0 && b == '\r'.code -> 1
                state == 1 && b == '\n'.code -> 2
                state == 2 && b == '\r'.code -> 3
                state == 3 && b == '\n'.code -> 4
                b == '\r'.code -> 1
                else -> 0
            }
            if (state == 4) break
        }
        if (state != 4) return null
        val headText = buf.toString(StandardCharsets.UTF_8.name())
        val lines = headText.split("\r\n")
        val first = lines.firstOrNull()?.split(" ") ?: return null
        if (first.size < 2) return null
        val headers = mutableMapOf<String, String>()
        for (i in 1 until lines.size) {
            val line = lines[i]
            val idx = line.indexOf(':')
            if (idx > 0) headers[line.substring(0, idx).trim().lowercase()] = line.substring(idx + 1).trim()
        }
        val isUpload = first[0] == "POST" && first[1].contains("/upload")
        val contentLen = headers["content-length"]?.toIntOrNull() ?: 0
        if (isUpload) {
            return HttpRequest(first[0], first[1], headers, "")
        }
        val limit = if (first[0] == "POST" && first[1].contains("/note")) 32 * 1024 else 1024
        if (contentLen < 0 || contentLen > limit) return null
        val bodyBytes = ByteArray(contentLen)
        var read = 0
        while (read < contentLen) {
            val n = input.read(bodyBytes, read, contentLen - read)
            if (n < 0) break
            read += n
        }
        if (read != contentLen) return null
        return HttpRequest(first[0], first[1], headers, String(bodyBytes, 0, read, StandardCharsets.UTF_8))
    }

    private fun writeResponse(
        out: OutputStream,
        status: String,
        contentType: String,
        extraHeaders: List<String>,
        body: ByteArray
    ) {
        val sb = StringBuilder()
        sb.append("HTTP/1.1 ").append(status).append("\r\n")
        sb.append("Content-Type: ").append(contentType).append("\r\n")
        sb.append("Content-Length: ").append(body.size).append("\r\n")
        sb.append("X-Content-Type-Options: nosniff\r\n")
        sb.append("Cache-Control: no-store\r\n")
        sb.append("Referrer-Policy: no-referrer\r\n")
        sb.append("X-Frame-Options: DENY\r\n")
        sb.append("Connection: close\r\n")
        for (h in extraHeaders) sb.append(h).append("\r\n")
        sb.append("\r\n")
        out.write(sb.toString().toByteArray(StandardCharsets.UTF_8))
        out.write(body)
        out.flush()
    }

    private fun template(name: String) = ctx.assets.open("portal/$name.html").bufferedReader().use { it.readText() }
    private val shell by lazy { template("shell").split("{{body}}", limit = 2) }
    private val panel by lazy { template("upload") }

    private fun shareContents(base: String, suffix: String, snap: Snapshot, expectedToken: String): String =
        synchronized(lock) {
            check(active && token == expectedToken)
            buildString {
                append("<h1>Shared with you</h1>")
                if (hostNote.isNotEmpty()) append("<div class=\"file host-text\">${LanSharePolicy.htmlEscape(hostNote)}</div>")
                if (snap.fileCount > 0) append(fileListHtml(base, suffix))
                if (snap.allowUpload) {
                    val query = if (suffix.isEmpty()) "" else "?$suffix"
                    val sep = if (suffix.isEmpty()) "?" else "&"
                    append(panel.replace("{{note}}", "$base/note$query")
                        .replace("{{upload}}", "$base/upload$query${sep}name="))
                }
            }
        }

    private fun pageShell(title: String, bodyHtml: String, useHttps: Boolean, certFingerprint: String?): String {
        val styleExtra = "<style>" +
            ".mh-warn,.mh-tls{border-radius:12px;padding:10px 14px;margin-bottom:14px;font-size:13px;line-height:1.4;overflow-wrap:anywhere}" +
            ".mh-warn{background:#fff3cd;color:#5c3d00;border:1px solid #e6c665}" +
            ".mh-tls{background:#e7f0ff;color:#15366b;border:1px solid #9ab9ee}" +
            "@media(prefers-color-scheme:dark){.mh-warn{background:#3d2f0a;color:#fde68a;border-color:#926f1d}.mh-tls{background:#172947;color:#bfdbfe;border-color:#355996}}" +
            ".mh-fp{font-family:ui-monospace,Consolas,monospace;font-size:12px;word-break:break-all}" +
            "</style>"
        val head = shell[0]
            .replace("{{version}}", BuildConfig.VERSION_NAME)
            .replace("{{title}}", LanSharePolicy.htmlEscape(title))
            .replace("</head>", "$styleExtra</head>")
        val banner = LanSharePolicy.buildSecurityBannerHtml(useHttps, certFingerprint)
        val footerText = if (useHttps) {
            "Direct over local Wi-Fi · Encrypted local HTTPS (self-signed certificate). Compare SHA-256 fingerprint with host."
        } else {
            "Direct over local Wi-Fi · Unencrypted local HTTP — use only on trusted Wi-Fi or hotspot."
        }
        val tail = shell[1]
            .replace(Regex("<footer>.*?</footer>", RegexOption.DOT_MATCHES_ALL), "<footer>$footerText</footer>")
            .replace("</body>", LanSharePolicy.buildHistoryStripScript() + "</body>")
        return head + banner + bodyHtml + tail
    }
}
