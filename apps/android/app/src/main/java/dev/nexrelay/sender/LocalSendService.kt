package dev.nexrelay.sender

import android.content.Context
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.OpenableColumns
import org.json.JSONObject
import java.io.BufferedInputStream
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.io.OutputStream
import java.net.DatagramPacket
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.MulticastSocket
import java.net.ServerSocket
import java.net.Socket
import java.nio.charset.StandardCharsets
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Lightweight, original LocalSend v2 LAN discovery & HTTP(S) transfer engine on Android.
 * Interoperates with MeldHop Desktop and official LocalSend apps over local Wi-Fi
 * (UDP multicast 224.0.0.167:53317 + HTTP(S) /api/localsend/v2 endpoints).
 */
class LocalSendService(appContext: Context) {
    data class PeerDevice(
        val alias: String,
        val fingerprint: String,
        val ip: String,
        val port: Int,
        val model: String,
        val lastSeenMs: Long,
        val protocol: String = "http"
    )

    private data class UploadSession(
        val senderAlias: String,
        val senderIp: String,
        val files: MutableMap<String, Pair<JSONObject, String>>,
        val expiresAtMs: Long
    )

    private val ctx = appContext.applicationContext
    private val mainHandler = Handler(Looper.getMainLooper())
    private val pool = Executors.newCachedThreadPool()
    private val running = AtomicBoolean(false)
    @Volatile private var generation = 0L
    @Volatile private var serverSocket: ServerSocket? = null
    @Volatile private var multicastSocket: MulticastSocket? = null
    private data class Listener(val fingerprint: String, val protocol: String)
    @Volatile private var listener: Listener? = null
    private val receiveSlots = java.util.concurrent.Semaphore(12)
    private val registrationSlots = java.util.concurrent.Semaphore(3)
    private val devices = ConcurrentHashMap<String, PeerDevice>()
    private val sessions = ConcurrentHashMap<String, UploadSession>()
    val logs = mutableListOf<String>()

    var onChanged: (() -> Unit)? = null
    var onReceivedItem: ((sender: String, title: String, size: Long, isText: Boolean) -> Unit)? = null
    var onApprovalRequested: ((sender: String, summary: String, totalBytes: Long, callback: (Boolean) -> Unit) -> Unit)? = null

    private fun log(msg: String) {
        synchronized(logs) {
            if (logs.size >= 80) logs.removeAt(0)
            logs.add(msg)
        }
        mainHandler.post { onChanged?.invoke() }
    }

    fun listDevices(): List<PeerDevice> {
        val now = System.currentTimeMillis()
        devices.entries.removeIf { !LocalSendPrefs.isFavorite(ctx, it.key) && now - it.value.lastSeenMs > 180_000L }
        return devices.values.sortedBy { it.alias.lowercase() }
    }

    @Synchronized fun start() {
        if (!LocalSendPrefs.discoveryEnabled(ctx)) return
        if (!running.compareAndSet(false, true)) return
        val port = LocalSendPrefs.port(ctx)
        val id = ++generation
        val secure = LocalSendPrefs.receiveHttps(ctx)
        pool.execute { startHttpServer(port, secure, id) }
    }

    fun restart() {
        stop()
        devices.clear()
        start()
    }

    @Synchronized fun stop() {
        generation++
        running.set(false)
        listener = null
        sessions.clear()
        runCatching { serverSocket?.close() }
        serverSocket = null
        runCatching { multicastSocket?.close() }
        multicastSocket = null
    }

    fun scanNow() {
        val port = LocalSendPrefs.port(ctx)
        pool.execute {
            runCatching { sendAnnounce(port) }
            log("Multicast scan sent on port $port")
        }
    }

    fun sendUris(target: PeerDevice, uris: List<Uri>, pin: String? = null, onDone: (Result<Int>) -> Unit) {
        pool.execute {
            val res = runCatching { uploadUrisToPeer(target, uris, pin) }
            mainHandler.post { onDone(res) }
        }
    }

    fun sendText(target: PeerDevice, text: String, pin: String? = null, onDone: (Result<Unit>) -> Unit) {
        pool.execute {
            val res = runCatching { uploadTextToPeer(target, text, pin) }
            mainHandler.post { onDone(res) }
        }
    }

    private fun startHttpServer(port: Int, secure: Boolean, id: Long) {
        val protocol = if (secure) "https" else "http"
        try {
            val tls = if (secure) LocalSendTls.server() else null
            val active = Listener(tls?.first ?: LocalSendPrefs.fingerprint(ctx), protocol)
            val server = if (tls != null) tls.second.createServerSocket() else ServerSocket()
            server.use { sock ->
                synchronized(this) {
                    if (id != generation) return
                    sock.reuseAddress = true
                    sock.bind(InetSocketAddress(port))
                    serverSocket = sock
                    listener = active
                }
                log("${protocol.uppercase()} v2 listening on :$port")
                pool.execute { startMulticast(port, id) }
                while (id == generation && running.get()) {
                    val client = sock.accept()
                    if (!receiveSlots.tryAcquire()) {
                        client.close()
                        continue
                    }
                    pool.execute {
                        try {
                            client.use {
                                if (id == generation) {
                                    try {
                                        handleHttp(it)
                                    } catch (e: Exception) {
                                        if (id == generation && running.get() && e !is java.io.EOFException) {
                                            val cause = e.cause?.javaClass?.simpleName?.let { c -> " ($c)" }.orEmpty()
                                            log("${protocol.uppercase()} request failed: ${e.javaClass.simpleName}$cause")
                                        }
                                    }
                                }
                            }
                        } finally {
                            receiveSlots.release()
                        }
                    }
                }
            }
        } catch (_: Exception) {
            synchronized(this) {
                if (generation == id) {
                    stop()
                    log("${protocol.uppercase()} :$port unavailable. Check the port and restart discovery.")
                }
            }
        }
    }

    private fun startMulticast(port: Int, id: Long) {
        try {
            val group = InetAddress.getByName("224.0.0.167")
            val ms = synchronized(this) {
                if (id != generation) return
                MulticastSocket(port).also { multicastSocket = it }
            }
            ms.reuseAddress = true
            @Suppress("DEPRECATION")
            ms.joinGroup(group)
            sendAnnounce(port)
            val buf = ByteArray(4096)
            while (id == generation && running.get()) {
                val pkt = DatagramPacket(buf, buf.size)
                try {
                    ms.receive(pkt)
                } catch (_: Exception) {
                    break
                }
                val text = String(pkt.data, pkt.offset, pkt.length, StandardCharsets.UTF_8)
                val obj = runCatching { JSONObject(text) }.getOrNull() ?: continue
                val fp = obj.optString("fingerprint")
                if (fp.isBlank() || fp.equals(listener?.fingerprint, ignoreCase = true)) continue
                val ip = pkt.address?.hostAddress ?: continue
                val dev = PeerDevice(
                    alias = obj.optString("alias", ip),
                    fingerprint = fp,
                    ip = ip,
                    port = obj.optInt("port", port),
                    model = obj.optString("deviceModel", "LocalSend"),
                    protocol = obj.optString("protocol", "http"),
                    lastSeenMs = System.currentTimeMillis()
                )
                if (dev.port !in 1..65535 || dev.protocol !in setOf("http", "https")) continue
                val previous = devices.put(fp.uppercase(), dev)
                if (obj.optBoolean("announce") && dev.lastSeenMs - (previous?.lastSeenMs ?: 0) > 2000 &&
                    registrationSlots.tryAcquire()) {
                    pool.execute {
                        try {
                            if (running.get()) register(dev, port)
                        } catch (_: java.io.IOException) {
                            // The peer can still see our regular multicast announcement.
                        } catch (_: IllegalArgumentException) {
                            // Ignore incomplete discovery metadata.
                        } finally {
                            registrationSlots.release()
                        }
                    }
                }
                log("UDP discovered ${dev.alias} ($ip:${dev.port})")
            }
        } catch (e: Exception) {
            log("Multicast unavailable (${e.message})")
        }
    }

    private fun register(target: PeerDevice, port: Int) {
        val body = infoJson().put("port", port).toString().toByteArray()
        connect(target).use { socket ->
            socket.soTimeout = 5000
            val output = socket.getOutputStream()
            output.write(("POST /api/localsend/v2/register HTTP/1.1\r\nHost: ${target.ip}:${target.port}\r\n" +
                "Content-Type: application/json\r\nContent-Length: ${body.size}\r\nConnection: close\r\n\r\n").toByteArray())
            output.write(body)
            output.flush()
            readHeaderBlock(socket.getInputStream())
        }
    }

    private fun sendAnnounce(port: Int) {
        val ms = multicastSocket ?: return
        val active = listener ?: return
        val group = InetAddress.getByName("224.0.0.167")
        val payload = JSONObject().apply {
            put("alias", LocalSendPrefs.alias(ctx))
            put("version", "2.1")
            put("deviceModel", Build.MODEL ?: "Android")
            put("deviceType", "mobile")
            put("fingerprint", active.fingerprint)
            put("port", port)
            put("protocol", active.protocol)
            put("download", false)
            put("announce", true)
        }.toString().toByteArray(StandardCharsets.UTF_8)
        repeat(2) {
            runCatching { ms.send(DatagramPacket(payload, payload.size, group, port)) }
            Thread.sleep(120)
        }
    }

    private fun handleHttp(socket: Socket) {
        socket.soTimeout = 10_000
        val input = BufferedInputStream(socket.getInputStream())
        val out = socket.getOutputStream()
        val head = readHeaderBlock(input) ?: return
        val lines = head.split("\r\n")
        val parts = lines.firstOrNull()?.split(" ") ?: return
        if (parts.size < 2) return
        val method = parts[0]
        val fullTarget = parts[1]
        val path = fullTarget.substringBefore('?')
        val query = fullTarget.substringAfter('?', "")
        val headers = mutableMapOf<String, String>()
        for (i in 1 until lines.size) {
            val idx = lines[i].indexOf(':')
            if (idx > 0) headers[lines[i].substring(0, idx).trim().lowercase()] = lines[i].substring(idx + 1).trim()
        }
        val contentLen = headers["content-length"]?.toLongOrNull() ?: 0L
        if (contentLen < 0 || (path.endsWith("/register") || path.endsWith("/prepare-upload")) && contentLen > 256 * 1024) {
            writeText(out, "413 Payload Too Large", "Invalid size")
            return
        }
        val srcIp = socket.inetAddress?.hostAddress ?: "unknown"

        when {
            method == "GET" && path == "/api/localsend/v2/info" -> {
                writeJson(out, "200 OK", infoJson().toString())
            }
            method == "POST" && path == "/api/localsend/v2/register" -> {
                val raw = readExact(input, contentLen.toInt().coerceAtMost(64 * 1024))
                val obj = runCatching { JSONObject(String(raw, StandardCharsets.UTF_8)) }.getOrNull()
                if (obj != null) {
                    val fp = obj.optString("fingerprint")
                    if (fp.isNotBlank() && !fp.equals(listener?.fingerprint, ignoreCase = true)) {
                        devices[fp.uppercase()] = PeerDevice(
                            alias = obj.optString("alias", srcIp),
                            fingerprint = fp,
                            ip = srcIp,
                            port = obj.optInt("port", 53317),
                            model = obj.optString("deviceModel", "LocalSend"),
                            protocol = obj.optString("protocol", "http"),
                            lastSeenMs = System.currentTimeMillis()
                        )
                        log("HTTP register from ${obj.optString("alias", srcIp)}")
                    }
                }
                writeJson(out, "200 OK", infoJson().toString())
            }
            method == "POST" && path == "/api/localsend/v2/prepare-upload" -> {
                val expectedPin = LocalSendPrefs.receivePin(ctx)
                if (expectedPin != null) {
                    val provided = Uri.decode(LanSharePolicy.queryParam(query, "pin") ?: "")
                    if (!LanSharePolicy.constantTimeEquals(provided, expectedPin)) {
                        writeText(out, "401 Unauthorized", "Invalid PIN")
                        return
                    }
                }
                val raw = readExact(input, contentLen.toInt().coerceAtMost(256 * 1024))
                val obj = JSONObject(String(raw, StandardCharsets.UTF_8))
                val info = obj.getJSONObject("info")
                val filesObj = obj.getJSONObject("files")
                val senderFp = info.optString("fingerprint")
                val senderAlias = info.optString("alias", srcIp)
                val auto = when (LocalSendPrefs.quickSave(ctx)) {
                    LocalSendPrefs.QuickSaveMode.ALWAYS -> true
                    LocalSendPrefs.QuickSaveMode.PAIRED_ONLY -> LocalSendPrefs.isFavorite(ctx, senderFp)
                    LocalSendPrefs.QuickSaveMode.OFF -> false
                }
                var totalBytes = 0L
                val keys = filesObj.keys().asSequence().toList()
                if (keys.size !in 1..100 || keys.any { filesObj.getJSONObject(it).optLong("size", -1L) !in 0L..(64L shl 30) }) {
                    writeText(out, "400 Bad Request", "Invalid file list")
                    return
                }
                for (k in keys) totalBytes += filesObj.getJSONObject(k).getLong("size")
                val allowed = if (auto) {
                    true
                } else {
                    val latch = java.util.concurrent.CountDownLatch(1)
                    var answer = false
                    val summary = if (keys.size == 1) filesObj.getJSONObject(keys[0]).optString("fileName", "item") else "${keys.size} items"
                    val handler = onApprovalRequested
                    if (handler != null) {
                        mainHandler.post {
                            handler(senderAlias, summary, totalBytes) { ok ->
                                answer = ok
                                latch.countDown()
                            }
                        }
                        latch.await(60, java.util.concurrent.TimeUnit.SECONDS)
                    }
                    answer
                }
                if (!allowed) {
                    writeText(out, "403 Forbidden", "Declined")
                    return
                }
                val sid = LanSharePolicy.randomTokenHex(12)
                val sessionFiles = mutableMapOf<String, Pair<JSONObject, String>>()
                val respFiles = JSONObject()
                for (k in keys) {
                    val tok = LanSharePolicy.randomTokenHex(12)
                    sessionFiles[k] = filesObj.getJSONObject(k) to tok
                    respFiles.put(k, tok)
                }
                sessions.entries.removeAll { it.value.expiresAtMs <= System.currentTimeMillis() }
                sessions[sid] = UploadSession(senderAlias, srcIp, sessionFiles, System.currentTimeMillis() + 600_000L)
                val resp = JSONObject().apply {
                    put("sessionId", sid)
                    put("files", respFiles)
                }
                writeJson(out, "200 OK", resp.toString())
            }
            method == "POST" && path == "/api/localsend/v2/upload" -> {
                val sid = LanSharePolicy.queryParam(query, "sessionId") ?: ""
                val fid = LanSharePolicy.queryParam(query, "fileId") ?: ""
                val tok = LanSharePolicy.queryParam(query, "token") ?: ""
                val sess = sessions[sid]
                val entry = sess?.let {
                    synchronized(it) {
                        val candidate = it.files[fid]
                        if (candidate != null && it.senderIp == srcIp && System.currentTimeMillis() < it.expiresAtMs &&
                            LanSharePolicy.constantTimeEquals(tok, candidate.second)) it.files.remove(fid) else null
                    }
                }
                if (sess == null || entry == null) {
                    writeText(out, "403 Forbidden", "Invalid session")
                    return
                }
                val meta = entry.first
                if (headers["content-length"]?.toLongOrNull() != meta.getLong("size")) {
                    writeText(out, "400 Bad Request", "File size differs from approved offer")
                    return
                }
                val name = meta.optString("fileName", "received-file")
                val fileType = meta.optString("fileType", "application/octet-stream")
                if (fileType == "text/plain" && contentLen <= 128 * 1024 && (!meta.isNull("preview") || name == "note.txt" || name == "message.txt")) {
                    val text = String(readExact(input, contentLen.toInt()), StandardCharsets.UTF_8)
                    mainHandler.post { onReceivedItem?.invoke(sess.senderAlias, text, contentLen, true) }
                    writeText(out, "200 OK", "")
                    return
                }
                val checksum = if (meta.isNull("sha256")) null else meta.optString("sha256")
                val (savedName, written) = try {
                    LocalSendPrefs.saveStream(ctx, name, input, contentLen, checksum)
                } catch (_: java.io.IOException) {
                    writeText(out, "400 Bad Request", "File could not be verified or saved")
                    return
                }
                log("Received $savedName from ${sess.senderAlias}")
                mainHandler.post { onReceivedItem?.invoke(sess.senderAlias, savedName, written, false) }
                writeText(out, "200 OK", "")
            }
            method == "POST" && path == "/api/localsend/v2/cancel" -> {
                val sid = LanSharePolicy.queryParam(query, "sessionId") ?: ""
                if (sessions[sid]?.senderIp == srcIp) sessions.remove(sid)
                writeText(out, "200 OK", "")
            }
            else -> writeText(out, "404 Not Found", "Not found")
        }
    }

    class PinRequired : java.io.IOException("The receiver needs a PIN")

    // LocalSend discovery advertises the SHA-256 digest of a self-signed
    // certificate. Check that exact certificate before sending any metadata.
    private fun connect(target: PeerDevice): Socket {
        val raw = Socket()
        try {
            raw.connect(InetSocketAddress(target.ip, target.port), 5000)
            raw.soTimeout = 90_000
            if (target.protocol == "http") return raw
            require(target.protocol == "https") { "Unsupported transfer protocol" }
            val expected = target.fingerprint.replace(":", "").lowercase()
            require(expected.matches(Regex("[0-9a-f]{64}"))) { "Invalid certificate fingerprint" }
            val trust = object : javax.net.ssl.X509TrustManager {
                override fun getAcceptedIssuers() = emptyArray<java.security.cert.X509Certificate>()
                override fun checkClientTrusted(chain: Array<java.security.cert.X509Certificate>, type: String) {
                    throw java.security.cert.CertificateException()
                }
                override fun checkServerTrusted(chain: Array<java.security.cert.X509Certificate>, type: String) {
                    val leaf = chain.firstOrNull() ?: throw java.security.cert.CertificateException()
                    val actual = LocalSendTls.fingerprint(leaf)
                    if (actual != expected) throw java.security.cert.CertificateException("LocalSend certificate changed")
                }
            }
            val context = javax.net.ssl.SSLContext.getInstance("TLS")
            context.init(null, arrayOf<javax.net.ssl.TrustManager>(trust), null)
            val tls = context.socketFactory.createSocket(raw, target.ip, target.port, true) as javax.net.ssl.SSLSocket
            tls.startHandshake()
            return tls
        } catch (failure: Exception) {
            raw.close()
            throw failure
        }
    }

    private fun readResponse(socket: Socket, json: Boolean): String {
        val input = BufferedInputStream(socket.getInputStream())
        val header = requireNotNull(readHeaderBlock(input)) { "Missing receiver response" }
        when (header.substringBefore("\r\n").split(" ").getOrNull(1)) {
            "401" -> if (json) throw PinRequired() else error("Upload authorization failed")
            "204" -> return ""
            "200" -> Unit
            else -> error("Receiver rejected the transfer")
        }
        if (!json) return ""
        val fields = header.lines().associate { it.substringBefore(':').lowercase() to it.substringAfter(':').trim() }
        val max = 256 * 1024
        val body = ByteArrayOutputStream()
        if (fields["transfer-encoding"].equals("chunked", true)) {
            while (true) {
                val line = StringBuilder()
                while (true) {
                    val b = input.read()
                    require(b >= 0 && line.length < 128)
                    if (b == 10) break
                    line.append(b.toChar())
                }
                val count = line.toString().substringBefore(';').trim().toInt(16)
                if (count == 0) break
                require(count in 1..(max - body.size()))
                body.write(readExact(input, count))
                require(input.read() == 13 && input.read() == 10)
            }
        } else {
            val count = fields["content-length"]?.toInt()
            if (count != null) {
                require(count in 1..max)
                body.write(readExact(input, count))
            } else {
                val buffer = ByteArray(4096)
                while (true) {
                    val n = input.read(buffer)
                    if (n < 0) break
                    require(body.size() + n <= max)
                    body.write(buffer, 0, n)
                }
            }
        }
        require(body.size() > 0) { "Missing LocalSend response" }
        return body.toString("UTF-8")
    }

    private fun prepare(target: PeerDevice, files: JSONObject, pin: String?): JSONObject? {
        val payload = JSONObject().put("info", infoJson().put("port", LocalSendPrefs.port(ctx)))
            .put("files", files).toString().toByteArray()
        val suffix = pin?.let { "?pin=" + Uri.encode(it) }.orEmpty()
        return connect(target).use { sock ->
            val out = sock.getOutputStream()
            out.write(("POST /api/localsend/v2/prepare-upload$suffix HTTP/1.1\r\nHost: ${target.ip}:${target.port}\r\n" +
                "Content-Type: application/json\r\nContent-Length: ${payload.size}\r\nConnection: close\r\n\r\n").toByteArray())
            out.write(payload)
            out.flush()
            readResponse(sock, true).takeIf { it.isNotEmpty() }?.let { JSONObject(it) }
        }
    }

    private fun uploadUrisToPeer(target: PeerDevice, uris: List<Uri>, pin: String?): Int {
        val filesJson = JSONObject()
        val items = mutableListOf<Triple<String, Uri, Long>>()
        uris.forEachIndexed { idx, uri ->
            val (name, sz) = queryMeta(uri)
            val id = "f$idx"
            require(sz >= 0L) { "The selected file has no known size. Save it locally first." }
            val size = sz
            filesJson.put(id, JSONObject().apply {
                put("id", id)
                put("fileName", name)
                put("size", size)
                put("fileType", ctx.contentResolver.getType(uri) ?: "application/octet-stream")
            })
            items.add(Triple(id, uri, size))
        }
        val json = requireNotNull(prepare(target, filesJson, pin)) { "Receiver accepted no files" }
        val sid = json.getString("sessionId")
        val tokens = json.getJSONObject("files")
        var sent = 0
        for ((fid, uri, size) in items) {
            if (!tokens.has(fid)) continue
            val tok = tokens.getString(fid)
            connect(target).use { sock ->
                sock.soTimeout = 60_000
                val out = sock.getOutputStream()
                val reqHead = "POST /api/localsend/v2/upload?sessionId=${Uri.encode(sid)}&fileId=${Uri.encode(fid)}&token=${Uri.encode(tok)} HTTP/1.1\r\n" +
                    "Host: ${target.ip}:${target.port}\r\nContent-Type: application/octet-stream\r\nContent-Length: $size\r\nConnection: close\r\n\r\n"
                out.write(reqHead.toByteArray())
                val stream = if (uri.scheme == "file" && uri.path != null) {
                    java.io.FileInputStream(java.io.File(uri.path!!))
                } else {
                    ctx.contentResolver.openInputStream(uri)
                }
                requireNotNull(stream).use { ins ->
                    var remaining = size
                    val buf = ByteArray(32 * 1024)
                    while (remaining > 0) {
                        val n = ins.read(buf, 0, minOf(remaining, buf.size.toLong()).toInt())
                        if (n <= 0) throw java.io.EOFException("File changed while sending")
                        remaining -= n
                        out.write(buf, 0, n)
                    }
                }
                out.flush()
                readResponse(sock, false)
                sent++
            }
        }
        require(sent > 0) { "The receiver did not accept any files" }
        return sent
    }

    private fun uploadTextToPeer(target: PeerDevice, text: String, pin: String?) {
        val bytes = text.toByteArray(StandardCharsets.UTF_8)
        val fid = "note0"
        require(text.length <= 3000) { "The message exceeds 3,000 characters" }
        val filesJson = JSONObject().put(fid, JSONObject().apply {
            put("preview", text.take(3000))
            put("id", fid)
            put("fileName", "note.txt")
            put("size", bytes.size.toLong())
            put("fileType", "text/plain")
        })
        val json = prepare(target, filesJson, pin) ?: return
        val sid = json.getString("sessionId")
        val tok = json.getJSONObject("files").getString(fid)
        connect(target).use { sock ->
            sock.soTimeout = 30_000
            val out = sock.getOutputStream()
            val reqHead = "POST /api/localsend/v2/upload?sessionId=${Uri.encode(sid)}&fileId=${Uri.encode(fid)}&token=${Uri.encode(tok)} HTTP/1.1\r\n" +
                "Host: ${target.ip}:${target.port}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: ${bytes.size}\r\nConnection: close\r\n\r\n"
            out.write(reqHead.toByteArray())
            out.write(bytes)
            out.flush()
            readResponse(sock, false)
        }
    }

    private fun queryMeta(uri: Uri): Pair<String, Long> {
        if (uri.scheme == "file" && uri.path != null) {
            val f = java.io.File(uri.path!!)
            return f.name to f.length()
        }
        var name = uri.lastPathSegment?.substringAfterLast('/') ?: "file.bin"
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

    private fun infoJson(): JSONObject = JSONObject().apply {
        val active = requireNotNull(listener) { "LocalSend listener unavailable" }
        put("protocol", active.protocol)
        put("alias", LocalSendPrefs.alias(ctx))
        put("version", "2.1")
        put("deviceModel", Build.MODEL ?: "Android")
        put("deviceType", "mobile")
        put("fingerprint", active.fingerprint)
        put("download", false)
    }

    private fun readHeaderBlock(input: InputStream): String? {
        val buf = ByteArrayOutputStream()
        var state = 0
        while (buf.size() < 16 * 1024) {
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
        return if (state == 4) buf.toString(StandardCharsets.UTF_8.name()) else null
    }

    private fun readExact(input: InputStream, len: Int): ByteArray {
        val out = ByteArray(len)
        var off = 0
        while (off < len) {
            val n = input.read(out, off, len - off)
            if (n <= 0) break
            off += n
        }
        if (off != len) throw java.io.EOFException("Incomplete transfer")
        return out
    }

    private fun writeJson(out: OutputStream, status: String, body: String) {
        val bytes = body.toByteArray(StandardCharsets.UTF_8)
        out.write("HTTP/1.1 $status\r\nContent-Type: application/json\r\nContent-Length: ${bytes.size}\r\nConnection: close\r\n\r\n".toByteArray())
        out.write(bytes)
        out.flush()
    }

    private fun writeText(out: OutputStream, status: String, body: String) {
        val bytes = body.toByteArray(StandardCharsets.UTF_8)
        out.write("HTTP/1.1 $status\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: ${bytes.size}\r\nConnection: close\r\n\r\n".toByteArray())
        out.write(bytes)
        out.flush()
    }
}
