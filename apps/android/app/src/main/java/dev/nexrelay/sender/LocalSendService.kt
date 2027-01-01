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
 * Lightweight, original LocalSend v2 LAN discovery & HTTP transfer engine on Android.
 * Interoperates with MeldHop Desktop and official LocalSend apps over local Wi-Fi
 * (UDP multicast 224.0.0.167:53317 + HTTP /api/localsend/v2 endpoints).
 */
class LocalSendService(appContext: Context) {
    data class PeerDevice(
        val alias: String,
        val fingerprint: String,
        val ip: String,
        val port: Int,
        val model: String,
        val lastSeenMs: Long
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
    private var serverSocket: ServerSocket? = null
    private var multicastSocket: MulticastSocket? = null
    private val devices = ConcurrentHashMap<String, PeerDevice>()
    private val sessions = ConcurrentHashMap<String, UploadSession>()
    val logs = mutableListOf<String>()

    var onChanged: (() -> Unit)? = null
    var onReceivedItem: ((sender: String, title: String, size: Long) -> Unit)? = null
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

    fun start() {
        if (!LocalSendPrefs.discoveryEnabled(ctx)) return
        if (!running.compareAndSet(false, true)) return
        val port = LocalSendPrefs.port(ctx)
        pool.execute { startHttpServer(port) }
        pool.execute { startMulticast(port) }
    }

    fun restart() {
        stop()
        devices.clear()
        start()
    }

    fun stop() {
        running.set(false)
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

    fun sendUris(target: PeerDevice, uris: List<Uri>, onDone: (Result<Int>) -> Unit) {
        pool.execute {
            val res = runCatching { uploadUrisToPeer(target, uris) }
            mainHandler.post { onDone(res) }
        }
    }

    fun sendText(target: PeerDevice, text: String, onDone: (Result<Unit>) -> Unit) {
        pool.execute {
            val res = runCatching { uploadTextToPeer(target, text) }
            mainHandler.post { onDone(res) }
        }
    }

    private fun startHttpServer(port: Int) {
        try {
            val sock = ServerSocket()
            sock.reuseAddress = true
            sock.bind(InetSocketAddress(port))
            serverSocket = sock
            log("HTTP v2 listening on :$port")
            while (running.get()) {
                val client = try { sock.accept() } catch (_: Exception) { break }
                pool.execute { client.use { s -> runCatching { handleHttp(s) } } }
            }
        } catch (e: Exception) {
            log("HTTP :$port unavailable (${e.message})")
        }
    }

    private fun startMulticast(port: Int) {
        try {
            val group = InetAddress.getByName("224.0.0.167")
            val ms = MulticastSocket(port)
            ms.reuseAddress = true
            @Suppress("DEPRECATION")
            ms.joinGroup(group)
            multicastSocket = ms
            sendAnnounce(port)
            val buf = ByteArray(4096)
            while (running.get()) {
                val pkt = DatagramPacket(buf, buf.size)
                try {
                    ms.receive(pkt)
                } catch (_: Exception) {
                    break
                }
                val text = String(pkt.data, pkt.offset, pkt.length, StandardCharsets.UTF_8)
                val obj = runCatching { JSONObject(text) }.getOrNull() ?: continue
                val fp = obj.optString("fingerprint")
                if (fp.isBlank() || fp.equals(LocalSendPrefs.fingerprint(ctx), ignoreCase = true)) continue
                val ip = pkt.address?.hostAddress ?: continue
                val dev = PeerDevice(
                    alias = obj.optString("alias", ip),
                    fingerprint = fp,
                    ip = ip,
                    port = obj.optInt("port", port),
                    model = obj.optString("deviceModel", "LocalSend"),
                    lastSeenMs = System.currentTimeMillis()
                )
                devices[fp.uppercase()] = dev
                log("UDP discovered ${dev.alias} ($ip:${dev.port})")
            }
        } catch (e: Exception) {
            log("Multicast unavailable (${e.message})")
        }
    }

    private fun sendAnnounce(port: Int) {
        val ms = multicastSocket ?: return
        val group = InetAddress.getByName("224.0.0.167")
        val payload = JSONObject().apply {
            put("alias", LocalSendPrefs.alias(ctx))
            put("version", "2.1")
            put("deviceModel", Build.MODEL ?: "Android")
            put("deviceType", "mobile")
            put("fingerprint", LocalSendPrefs.fingerprint(ctx))
            put("port", port)
            put("protocol", "http")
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
                    if (fp.isNotBlank() && !fp.equals(LocalSendPrefs.fingerprint(ctx), ignoreCase = true)) {
                        devices[fp.uppercase()] = PeerDevice(
                            alias = obj.optString("alias", srcIp),
                            fingerprint = fp,
                            ip = srcIp,
                            port = obj.optInt("port", 53317),
                            model = obj.optString("deviceModel", "LocalSend"),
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
                    val provided = LanSharePolicy.queryParam(query, "pin") ?: ""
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
                for (k in keys) totalBytes += filesObj.getJSONObject(k).optLong("size", 0L)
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
                val entry = sess?.files?.remove(fid)
                if (sess == null || entry == null || sess.senderIp != srcIp || System.currentTimeMillis() > sess.expiresAtMs || !LanSharePolicy.constantTimeEquals(tok, entry.second)) {
                    writeText(out, "403 Forbidden", "Invalid session")
                    return
                }
                val meta = entry.first
                val name = meta.optString("fileName", "received-file")
                val fileType = meta.optString("fileType", "application/octet-stream")
                if (fileType == "text/plain" && contentLen <= 128 * 1024) {
                    val text = String(readExact(input, contentLen.toInt()), StandardCharsets.UTF_8)
                    mainHandler.post { onReceivedItem?.invoke(sess.senderAlias, text, contentLen) }
                    writeText(out, "200 OK", "")
                    return
                }
                val (savedName, written) = LocalSendPrefs.saveStream(ctx, name, input, contentLen.coerceAtLeast(0L))
                log("Received $savedName from ${sess.senderAlias}")
                mainHandler.post { onReceivedItem?.invoke(sess.senderAlias, savedName, written) }
                writeText(out, "200 OK", "")
            }
            method == "POST" && path == "/api/localsend/v2/cancel" -> {
                val sid = LanSharePolicy.queryParam(query, "sessionId") ?: ""
                sessions.remove(sid)
                writeText(out, "200 OK", "")
            }
            else -> writeText(out, "404 Not Found", "Not found")
        }
    }

    private fun uploadUrisToPeer(target: PeerDevice, uris: List<Uri>): Int {
        val filesJson = JSONObject()
        val items = mutableListOf<Triple<String, Uri, Long>>()
        uris.forEachIndexed { idx, uri ->
            val (name, sz) = queryMeta(uri)
            val id = "f$idx"
            val size = sz.coerceAtLeast(0L)
            filesJson.put(id, JSONObject().apply {
                put("id", id)
                put("fileName", name)
                put("size", size)
                put("fileType", ctx.contentResolver.getType(uri) ?: "application/octet-stream")
            })
            items.add(Triple(id, uri, size))
        }
        val prepBody = JSONObject().apply {
            put("info", infoJson().put("port", LocalSendPrefs.port(ctx)).put("protocol", "http"))
            put("files", filesJson)
        }.toString().toByteArray(StandardCharsets.UTF_8)

        val prepResp = Socket().use { sock ->
            sock.connect(InetSocketAddress(target.ip, target.port), 5000)
            sock.soTimeout = 90_000
            val out = sock.getOutputStream()
            out.write(("POST /api/localsend/v2/prepare-upload HTTP/1.1\r\nHost: ${target.ip}:${target.port}\r\nContent-Type: application/json\r\nContent-Length: ${prepBody.size}\r\nConnection: close\r\n\r\n").toByteArray())
            out.write(prepBody)
            out.flush()
            String(sock.getInputStream().readBytes(), StandardCharsets.UTF_8)
        }
        val headLine = prepResp.substringBefore("\r\n")
        if (!headLine.contains(" 200")) throw IllegalStateException("Receiver returned: $headLine")
        val json = JSONObject(prepResp.substringAfter("\r\n\r\n"))
        val sid = json.getString("sessionId")
        val tokens = json.getJSONObject("files")
        var sent = 0
        for ((fid, uri, size) in items) {
            if (!tokens.has(fid)) continue
            val tok = tokens.getString(fid)
            Socket().use { sock ->
                sock.connect(InetSocketAddress(target.ip, target.port), 5000)
                sock.soTimeout = 60_000
                val out = sock.getOutputStream()
                val reqHead = "POST /api/localsend/v2/upload?sessionId=$sid&fileId=$fid&token=$tok HTTP/1.1\r\n" +
                    "Host: ${target.ip}:${target.port}\r\nContent-Type: application/octet-stream\r\nContent-Length: $size\r\nConnection: close\r\n\r\n"
                out.write(reqHead.toByteArray())
                val stream = if (uri.scheme == "file" && uri.path != null) {
                    java.io.FileInputStream(java.io.File(uri.path!!))
                } else {
                    ctx.contentResolver.openInputStream(uri)
                }
                stream?.use { ins ->
                    val buf = ByteArray(32 * 1024)
                    while (true) {
                        val n = ins.read(buf)
                        if (n < 0) break
                        out.write(buf, 0, n)
                    }
                }
                out.flush()
                val resp = String(sock.getInputStream().readBytes(), StandardCharsets.UTF_8)
                if (!resp.substringBefore("\r\n").contains(" 200")) {
                    throw IllegalStateException("Upload rejected: ${resp.substringBefore("\r\n")}")
                }
                sent++
            }
        }
        return sent
    }

    private fun uploadTextToPeer(target: PeerDevice, text: String) {
        val bytes = text.toByteArray(StandardCharsets.UTF_8)
        val fid = "note0"
        val filesJson = JSONObject().put(fid, JSONObject().apply {
            put("id", fid)
            put("fileName", "note.txt")
            put("size", bytes.size.toLong())
            put("fileType", "text/plain")
        })
        val prepBody = JSONObject().apply {
            put("info", infoJson().put("port", LocalSendPrefs.port(ctx)).put("protocol", "http"))
            put("files", filesJson)
        }.toString().toByteArray(StandardCharsets.UTF_8)
        val prepResp = Socket().use { sock ->
            sock.connect(InetSocketAddress(target.ip, target.port), 5000)
            sock.soTimeout = 90_000
            val out = sock.getOutputStream()
            out.write(("POST /api/localsend/v2/prepare-upload HTTP/1.1\r\nHost: ${target.ip}:${target.port}\r\nContent-Type: application/json\r\nContent-Length: ${prepBody.size}\r\nConnection: close\r\n\r\n").toByteArray())
            out.write(prepBody)
            out.flush()
            String(sock.getInputStream().readBytes(), StandardCharsets.UTF_8)
        }
        val headLine = prepResp.substringBefore("\r\n")
        if (!headLine.contains(" 200")) throw IllegalStateException("Receiver returned: $headLine")
        val json = JSONObject(prepResp.substringAfter("\r\n\r\n"))
        val sid = json.getString("sessionId")
        val tok = json.getJSONObject("files").getString(fid)
        Socket().use { sock ->
            sock.connect(InetSocketAddress(target.ip, target.port), 5000)
            sock.soTimeout = 30_000
            val out = sock.getOutputStream()
            val reqHead = "POST /api/localsend/v2/upload?sessionId=$sid&fileId=$fid&token=$tok HTTP/1.1\r\n" +
                "Host: ${target.ip}:${target.port}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: ${bytes.size}\r\nConnection: close\r\n\r\n"
            out.write(reqHead.toByteArray())
            out.write(bytes)
            out.flush()
            val resp = String(sock.getInputStream().readBytes(), StandardCharsets.UTF_8)
            if (!resp.substringBefore("\r\n").contains(" 200")) {
                throw IllegalStateException("Note rejected: ${resp.substringBefore("\r\n")}")
            }
        }
    }

    private fun queryMeta(uri: Uri): Pair<String, Long> {
        if (uri.scheme == "file" && uri.path != null) {
            val f = java.io.File(uri.path!!)
            return f.name to f.length()
        }
        var name = uri.lastPathSegment?.substringAfterLast('/') ?: "file.bin"
        var size = 0L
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
        put("alias", LocalSendPrefs.alias(ctx))
        put("version", "2.1")
        put("deviceModel", Build.MODEL ?: "Android")
        put("deviceType", "mobile")
        put("fingerprint", LocalSendPrefs.fingerprint(ctx))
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
        return out.copyOf(off)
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
