package dev.nexrelay.sender

import android.content.Context
import android.graphics.Bitmap
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.provider.OpenableColumns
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
import java.util.concurrent.Executors
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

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
        val qrBitmap: Bitmap?
    )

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
    private val requests = mutableListOf<RequestEntry>()
    private val authSessions = mutableListOf<String>()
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
            qrBitmap = qrBitmap
        )
    }

    fun setApprovalMode(mode: ApprovalMode) {
        synchronized(lock) { approvalMode = mode }
        notifyChanged()
    }

    fun setDecision(reqId: String, decision: Decision) {
        synchronized(lock) {
            requests.firstOrNull { it.id == reqId }?.decision = decision
        }
        notifyChanged()
    }

    fun stop() {
        val sock: ServerSocket?
        synchronized(lock) {
            if (active) statusNote = "Share stopped."
            active = false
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
        ttlMinutes: Int?,
        allowBrowserUpload: Boolean = true
    ): Result<String> {
        if (uris.isEmpty() && !allowBrowserUpload) return Result.failure(IllegalArgumentException("Choose at least one file or enable browser uploads."))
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
            val sock = ServerSocket(0, 16, inet)
            val tok = LanSharePolicy.randomTokenHex(16)
            val url = "http://$trimmedIp:${sock.localPort}/s/$tok"
            val qr = runCatching {
                BarcodeEncoder().encodeBitmap(url, BarcodeFormat.QR_CODE, 480, 480)
            }.getOrNull()
            synchronized(lock) {
                serverSocket = sock
                active = true
                token = tok
                shareUrl = url
                files = resolved
                summaryName = when {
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
                requests.clear()
                authSessions.clear()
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

    private fun handleClient(socket: Socket) {
        socket.soTimeout = 5000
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
        val stateSnap = snapshot()
        val curToken = synchronized(lock) { token }
        val base = "/s/$curToken"
        if (!stateSnap.active || (stateSnap.expiresInSecs != null && stateSnap.expiresInSecs <= 0L)) {
            writeResponse(out, "410 Gone", "text/html; charset=utf-8", emptyList(),
                pageShell("Link ended", "<h1>Share ended</h1><p>This link expired or was stopped.</p>").toByteArray())
            return
        }
        val qIdx = req.target.indexOf('?')
        val path = if (qIdx >= 0) req.target.substring(0, qIdx) else req.target
        val query = if (qIdx >= 0) req.target.substring(qIdx + 1) else ""
        if (!path.startsWith(base)) {
            writeResponse(out, "404 Not Found", "text/plain; charset=utf-8", emptyList(), "Not found".toByteArray())
            return
        }
        val providedTok = path.removePrefix("/s/").substringBefore('/')
        if (!LanSharePolicy.constantTimeEquals(providedTok, curToken)) {
            writeResponse(out, "404 Not Found", "text/plain; charset=utf-8", emptyList(), "Not found".toByteArray())
            return
        }
        val subpath = path.removePrefix(base)
        val peerIp = socket.inetAddress?.hostAddress ?: "unknown"
        val authed = synchronized(lock) {
            if (passwordHash == null) true
            else {
                val cookie = LanSharePolicy.extractCookie(req.headers["cookie"], "meldhop_share")
                cookie != null && authSessions.any { LanSharePolicy.constantTimeEquals(it, cookie) }
            }
        }

        if (subpath == "/unlock" && req.method == "POST") {
            handleUnlock(out, peerIp, base, req.body)
            return
        }
        if (!authed) {
            val html = pageShell("Password required",
                "<h1>MeldHop Share</h1><p>Enter the password or PIN from the phone.</p>" +
                    "<form method=\"post\" action=\"$base/unlock\">" +
                    "<input type=\"password\" name=\"password\" placeholder=\"Password or PIN\" required autofocus>" +
                    "<button class=\"btn\" type=\"submit\">Unlock</button></form>")
            writeResponse(out, "200 OK", "text/html; charset=utf-8", emptyList(), html.toByteArray())
            return
        }

        val safeSummary = LanSharePolicy.htmlEscape(stateSnap.summaryName)
        val sizeText = if (stateSnap.totalBytes > 0L) LanSharePolicy.formatBytes(stateSnap.totalBytes) else "Unknown size"

        if (subpath.isEmpty() || subpath == "/") {
            val body = if (stateSnap.approvalMode == ApprovalMode.ALLOW_EVERYONE) {
                buildString {
                    append("<h1>MeldHop local portal</h1>")
                    if (stateSnap.fileCount > 0) {
                        append("<p>$safeSummary · $sizeText</p>")
                        append(fileListHtml(base, ""))
                    }
                    if (stateSnap.allowUpload) append(uploadPanelHtml(base, ""))
                }
            } else {
                "<h1>MeldHop local portal</h1><div class=\"file\">$safeSummary<br><span class=\"sub\">$sizeText</span></div>" +
                    "<form method=\"post\" action=\"$base/request\"><button class=\"btn\" type=\"submit\">Request access</button></form>" +
                    "<p>The host must approve your request before downloading or uploading starts.</p>"
            }
            writeResponse(out, "200 OK", "text/html; charset=utf-8", emptyList(), pageShell(stateSnap.summaryName, body).toByteArray())
            return
        }

        if (subpath == "/request" && req.method == "POST") {
            if (stateSnap.approvalMode == ApprovalMode.ALLOW_EVERYONE) {
                writeResponse(out, "303 See Other", "text/plain; charset=utf-8", listOf("Location: $base"), ByteArray(0))
                return
            }
            val ua = req.headers["user-agent"] ?: ""
            val reqId = LanSharePolicy.randomTokenHex(8)
            val queued = synchronized(lock) {
                if (requests.size >= 32) false
                else {
                    requests.add(RequestEntry(reqId, peerIp, LanSharePolicy.summarizeClient(ua), Decision.PENDING))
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
                        "<h1>Waiting for host approval…</h1><div class=\"file\">$safeSummary</div>" +
                            "<p>Approve this device in MeldHop on Android. This page updates automatically.</p>").toByteArray()
                )
                Decision.APPROVED -> {
                    val suffix = if (stateSnap.approvalMode == ApprovalMode.MANUAL_APPROVE) "req=$reqId" else ""
                    val html = buildString {
                        append("<h1>Approved</h1>")
                        if (stateSnap.fileCount > 0) append(fileListHtml(base, suffix))
                        if (stateSnap.allowUpload) append(uploadPanelHtml(base, suffix))
                    }
                    writeResponse(out, "200 OK", "text/html; charset=utf-8", emptyList(),
                        pageShell("Approved", html).toByteArray())
                }
                else -> writeResponse(out, "200 OK", "text/html; charset=utf-8", emptyList(),
                    pageShell("Denied", "<h1>Request denied</h1><p>The host did not approve this download.</p>").toByteArray())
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
            val reqQ = LanSharePolicy.queryParam(query, "req")?.let { "/wait?req=$it" } ?: ""
            writeResponse(out, "200 OK", "text/html; charset=utf-8", emptyList(),
                pageShell("Sent", "<h1>Message sent</h1><div class=\"file\">${LanSharePolicy.htmlEscape(text)}</div><a class=\"btn\" href=\"$base$reqQ\">Back to portal</a>").toByteArray())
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
            val contentLen = req.headers["content-length"]?.toLongOrNull() ?: 0L
            if (contentLen <= 0L || contentLen > 1024L * 1024L * 1024L) {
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
            val sharedList = synchronized(lock) { files }
            if (subpath == "/all.zip") {
                val head = "HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\n" +
                    "Content-Disposition: attachment; filename=\"meldhop-share.zip\"\r\n" +
                    "X-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\n" +
                    "Referrer-Policy: no-referrer\r\nConnection: close\r\n\r\n"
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
                val lenHeader = if (item.sizeBytes >= 0L) "Content-Length: ${item.sizeBytes}\r\n" else ""
                val head = "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\n$lenHeader" +
                    "Content-Disposition: attachment; filename=\"${item.asciiName}\"\r\n" +
                    "X-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\n" +
                    "Referrer-Policy: no-referrer\r\nConnection: close\r\n\r\n"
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

    private fun handleUnlock(out: OutputStream, peerIp: String, base: String, body: String) {
        val now = System.currentTimeMillis()
        val (salt, expectedHash, locked) = synchronized(lock) {
            val fail = failedAuth[peerIp]
            val isLocked = fail != null && fail.second > now
            Triple(passwordSalt, passwordHash, isLocked)
        }
        if (salt == null || expectedHash == null) {
            writeResponse(out, "303 See Other", "text/plain; charset=utf-8", listOf("Location: $base"), ByteArray(0))
            return
        }
        if (locked) {
            writeResponse(out, "429 Too Many Requests", "text/html; charset=utf-8", emptyList(),
                pageShell("Locked", "<h1>Temporarily locked</h1><p>Too many wrong passwords. Wait a minute.</p>").toByteArray())
            return
        }
        val pw = LanSharePolicy.parseFormField(body, "password") ?: ""
        val actual = LanSharePolicy.hashPassword(salt, pw)
        if (LanSharePolicy.constantTimeEquals(actual, expectedHash)) {
            val sess = LanSharePolicy.randomTokenHex(16)
            synchronized(lock) {
                failedAuth.remove(peerIp)
                authSessions.add(sess)
            }
            writeResponse(out, "303 See Other", "text/plain; charset=utf-8",
                listOf("Set-Cookie: meldhop_share=$sess; Path=$base; HttpOnly; SameSite=Strict", "Location: $base"),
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
                "<button class=\"btn\" type=\"submit\">Unlock</button></form>")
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

    private fun uploadPanelHtml(base: String, reqSuffix: String): String {
        val q = if (reqSuffix.isEmpty()) "" else "?$reqSuffix"
        val sep = if (reqSuffix.isEmpty()) "?" else "&"
        return "<div class=\"section\"><div class=\"sec-title\">Send to host (no app needed)</div>" +
            "<label class=\"drop\" id=\"dz\"><input id=\"fp\" type=\"file\" multiple style=\"display:none\">" +
            "<div><strong>Tap or drop files here</strong><div class=\"sub\">Saves to phone Downloads/MeldHop (or Gallery)</div></div></label>" +
            "<div id=\"upstat\" class=\"sub\" style=\"margin-top:8px\"></div>" +
            "<div id=\"barwrap\" style=\"display:none;height:6px;background:#0d0e12;border-radius:99px;margin-top:6px;overflow:hidden\">" +
            "<div id=\"bar\" style=\"height:100%;width:0%;background:#3b82f6\"></div></div>" +
            "<form method=\"post\" action=\"$base/note$q\" style=\"margin-top:12px\">" +
            "<input type=\"text\" name=\"text\" maxlength=\"8192\" placeholder=\"Send a text message or link…\" required>" +
            "<button class=\"btn btn-alt\" type=\"submit\">Send message</button></form></div>" +
            "<script>(function(){var dz=document.getElementById('dz'),fp=document.getElementById('fp')," +
            "st=document.getElementById('upstat'),bw=document.getElementById('barwrap'),bar=document.getElementById('bar');" +
            "function sendFiles(list){if(!list||!list.length)return;var i=0;function next(){if(i>=list.length){" +
            "st.textContent='All '+list.length+' file(s) sent.';bw.style.display='none';return;}" +
            "var f=list[i++];bw.style.display='block';bar.style.width='0%';st.textContent='Sending '+f.name+'…';" +
            "var x=new XMLHttpRequest();x.open('POST','$base/upload$q${sep}name='+encodeURIComponent(f.name));" +
            "x.upload.onprogress=function(e){if(e.lengthComputable){var p=Math.round(e.loaded*100/e.total);" +
            "bar.style.width=p+'%';st.textContent='Sending '+f.name+' ('+p+'%)';}};" +
            "x.onload=function(){if(x.status===200){next();}else{st.textContent='Failed: '+x.responseText;}};" +
            "x.onerror=function(){st.textContent='Network error while sending '+f.name;};x.send(f);}next();}" +
            "fp.addEventListener('change',function(){sendFiles(fp.files);fp.value='';});" +
            "dz.addEventListener('dragover',function(e){e.preventDefault();dz.style.borderColor='#3b82f6';});" +
            "dz.addEventListener('dragleave',function(){dz.style.borderColor='#34353c';});" +
            "dz.addEventListener('drop',function(e){e.preventDefault();dz.style.borderColor='#34353c';sendFiles(e.dataTransfer.files);});})();</script>"
    }

    private fun pageShell(title: String, bodyHtml: String): String {
        val t = LanSharePolicy.htmlEscape(title)
        return "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">" +
            "<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>$t</title>" +
            "<style>body{margin:0;background:#0d0e12;color:#f4f4f7;font-family:system-ui,-apple-system,sans-serif;" +
            "display:flex;align-items:center;justify-content:center;min-height:100vh;padding:16px}" +
            ".card{max-width:480px;width:100%;background:#191a20;border:1px solid #2b2c32;border-radius:16px;padding:22px;box-sizing:border-box}" +
            "h1{font-size:18px;margin:0 0 6px}p,.sub{color:#bab9c6;font-size:13px;line-height:1.45}" +
            ".file{background:#0d0e12;border:1px solid #2b2c32;border-radius:10px;padding:11px 12px;margin:8px 0;word-break:break-word;font-weight:600}" +
            ".section{margin-top:16px;padding-top:14px;border-top:1px solid #2b2c32}" +
            ".sec-title{font-size:12px;font-weight:600;color:#bab9c6;text-transform:uppercase;letter-spacing:.04em;margin-bottom:8px}" +
            ".drop{display:flex;align-items:center;justify-content:center;text-align:center;min-height:84px;padding:14px;border:1.5px dashed #34353c;border-radius:12px;background:#1d1e24;cursor:pointer;color:#f4f4f7}" +
            ".btn{display:inline-block;width:100%;text-align:center;box-sizing:border-box;background:#2563eb;color:#fff;border:0;border-radius:99px;padding:11px 16px;font-size:14px;font-weight:600;text-decoration:none;cursor:pointer;margin-top:8px}" +
            ".btn-alt{background:#2b2c32;color:#f4f4f7}" +
            ".btn-sm{display:inline-block;background:#2563eb;color:#fff;border-radius:99px;padding:7px 14px;font-size:12px;font-weight:600;text-decoration:none;white-space:nowrap}" +
            "input{width:100%;box-sizing:border-box;padding:10px 12px;border-radius:10px;border:1px solid #34353c;background:#0d0e12;color:#fff;font-size:14px;margin:4px 0}.err{color:#ffb4ab;font-size:13px}</style>" +
            "</head><body><div class=\"card\">$bodyHtml</div></body></html>"
    }
}
