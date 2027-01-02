package dev.meldhop.app

import android.content.ContentValues
import android.content.Context
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import java.io.File
import org.json.JSONArray
import java.util.UUID

class InboxStore(private val context: Context, val scope: String = "") :
    SQLiteOpenHelper(context, resolveDatabaseName(context, scope), null, 4) {

    companion object {
        @Synchronized
        internal fun migrateDatabaseFiles(legacyDb: File, targetDb: File): Boolean {
            if (!legacyDb.exists() || targetDb.exists()) return false
            val parent = checkNotNull(targetDb.parentFile)
            check(parent.isDirectory || parent.mkdirs())
            // Publish the main database last. A retry can replace orphaned sidecars
            // only while the target database has never been opened.
            for (suffix in listOf("-wal", "-journal", "-shm", "")) {
                val src = File(legacyDb.absolutePath + suffix)
                val dst = File(targetDb.absolutePath + suffix)
                if (!src.exists() || suffix == "-shm") {
                    // SQLite rebuilds the shared-memory index from the WAL.
                    if (dst.exists()) check(dst.delete())
                    continue
                }
                val staged = File.createTempFile("migrate-", ".tmp", parent)
                try {
                    staged.outputStream().use { output ->
                        src.inputStream().use { it.copyTo(output) }
                        output.fd.sync()
                    }
                    check(staged.renameTo(dst)) { "Could not migrate inbox storage" }
                } finally {
                    staged.delete()
                }
            }
            return true
        }

        // Never copy a database after opening it in this process. If there is
        // no room for a second copy, use the original and retry on next launch.
        private val legacyInUse = mutableSetOf<File>()

        @Synchronized
        fun databaseForOpen(legacy: File, target: File): String {
            if (legacy in legacyInUse) return legacy.name
            try {
                migrateDatabaseFiles(legacy, target)
            } catch (failure: Exception) {
                if (!legacy.isFile || target.exists()) throw failure
                legacyInUse.add(legacy)
                return legacy.name
            }
            return target.name
        }

        internal fun resolveDatabaseName(context: Context, scope: String): String =
            "meldhop$scope.sqlite3"
    }

    data class InboxItem(
        val id: Long,
        val title: String,
        val sender: String,
        val arrived: String,
        val filePath: String?,
        val kind: String,
        val direction: String,
        val sizeBytes: Long?,
        val receipt: String,
        val statusDetail: String? = null
    ) {
        val category: String
            get() {
                if (kind == "clipboard") return "Clipboard"
                if (kind == "download") return "Link"
                if (filePath != null || kind == "file") {
                    val lower = title.lowercase()
                    val ext = lower.substringAfterLast('.', "")
                    val isImage = ext in setOf("png", "jpg", "jpeg", "webp", "gif", "heic", "bmp")
                    val isVideo = ext in setOf("mp4", "mkv", "mov", "webm", "avi", "m4v")
                    val isDoc = ext in setOf("pdf", "doc", "docx", "txt", "md", "rtf", "csv", "xlsx", "pptx", "odt")
                    return when {
                        isImage && lower.contains("screenshot") -> "Screenshot"
                        isImage -> "Photo"
                        isVideo -> "Video"
                        isDoc -> "Document"
                        else -> "File"
                    }
                }
                val lower = title.trim().lowercase()
                return if (lower.startsWith("http://") || lower.startsWith("https://")) "Link" else "Note"
            }
    }

    data class ClipboardItem(
        val id: Long,
        val direction: String,
        val text: String,
        val peerName: String,
        val createdAt: String,
        val filePath: String? = null
    )

    data class SyncPairItem(
        val id: Long,
        val phoneRootId: String,
        val phoneFolderName: String,
        val pcFolder: String,
        val direction: String,
        val paused: Boolean,
        val conflictPolicy: String
    )

    data class DownloadHandoffItem(
        val id: Long,
        val direction: String,
        val url: String,
        val filename: String?,
        val bytesDone: Long,
        val totalBytes: Long?,
        val resumable: Boolean,
        val status: String,
        val createdAt: String
    )

    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL(
            """CREATE TABLE IF NOT EXISTS inbox (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                title TEXT NOT NULL,
                sender TEXT NOT NULL,
                arrived TEXT NOT NULL DEFAULT (datetime('now','localtime')),
                file_path TEXT,
                kind TEXT NOT NULL DEFAULT 'file',
                direction TEXT NOT NULL DEFAULT 'received',
                size_bytes INTEGER,
                receipt TEXT NOT NULL DEFAULT 'confirmed',
                status_detail TEXT,
                msg_id TEXT
            )"""
        )
        db.execSQL("CREATE UNIQUE INDEX IF NOT EXISTS idx_inbox_msg_id ON inbox(msg_id) WHERE msg_id IS NOT NULL")
        db.execSQL(
            """CREATE TABLE IF NOT EXISTS clipboard_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                direction TEXT NOT NULL,
                text TEXT NOT NULL,
                peer_name TEXT NOT NULL,
                created_at TEXT NOT NULL DEFAULT (datetime('now','localtime')),
                file_path TEXT
            )"""
        )
        db.execSQL(
            """CREATE TABLE IF NOT EXISTS sync_pairs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                phone_root_id TEXT NOT NULL,
                phone_folder_name TEXT NOT NULL,
                pc_folder TEXT NOT NULL,
                direction TEXT NOT NULL,
                paused INTEGER NOT NULL DEFAULT 0,
                conflict_policy TEXT NOT NULL DEFAULT 'Keep newer'
            )"""
        )
        db.execSQL(
            """CREATE TABLE IF NOT EXISTS download_handoffs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                direction TEXT NOT NULL,
                url TEXT NOT NULL,
                filename TEXT,
                bytes_done INTEGER NOT NULL DEFAULT 0,
                total_bytes INTEGER,
                resumable INTEGER NOT NULL DEFAULT 0,
                status TEXT NOT NULL DEFAULT 'handed_off',
                created_at TEXT NOT NULL DEFAULT (datetime('now','localtime'))
            )"""
        )
        db.execSQL(
            """CREATE TABLE IF NOT EXISTS prefs (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            )"""
        )
    }

    override fun onUpgrade(db: SQLiteDatabase, oldVersion: Int, newVersion: Int) {
        if (oldVersion < 2) {
            db.execSQL("ALTER TABLE inbox ADD COLUMN status_detail TEXT")
        }
        if (oldVersion < 3) {
            db.execSQL("ALTER TABLE inbox ADD COLUMN msg_id TEXT")
            db.execSQL("CREATE UNIQUE INDEX IF NOT EXISTS idx_inbox_msg_id ON inbox(msg_id) WHERE msg_id IS NOT NULL")
        }
        if (oldVersion < 4) {
            db.execSQL("ALTER TABLE clipboard_history ADD COLUMN file_path TEXT")
        }
    }

    fun getPref(key: String): String? {
        readableDatabase.rawQuery("SELECT value FROM prefs WHERE key = ?", arrayOf(key)).use { c ->
            return if (c.moveToFirst()) c.getString(0) else null
        }
    }

    fun setPref(key: String, value: String) {
        val cv = ContentValues().apply {
            put("key", key)
            put("value", value)
        }
        writableDatabase.insertWithOnConflict("prefs", null, cv, SQLiteDatabase.CONFLICT_REPLACE)
    }

    fun prepareDestination(displayName: String): String {
        val dir = File(File(context.filesDir, "inbox"), UUID.randomUUID().toString())
        check(dir.mkdirs() || dir.isDirectory) { "Could not create inbox directory." }
        return File(dir, localName(displayName)).absolutePath
    }

    private fun localName(name: String): String {
        require(name.isNotBlank() && name != "." && name != ".." && '/' !in name && '\\' !in name && '\u0000' !in name)
        return name
    }

    fun pullDestination(root: String, id: String, name: String): String {
        // Keep a retry on the same partial without using a peer token as a path.
        val key = java.security.MessageDigest.getInstance("SHA-256")
            .digest(JSONArray(listOf(root, id, name)).toString().toByteArray())
            .joinToString("") { "%02x".format(it) }
        val pref = "pull_$key"
        val dir = File(context.filesDir, "inbox")
        val saved = getPref(pref)?.let { File(dir, it) }
        if (saved != null && saved.isDirectory && !File(saved, localName(name)).exists()) {
            return File(saved, name).absolutePath
        }
        val dest = prepareDestination(name)
        setPref(pref, checkNotNull(File(dest).parentFile).name)
        return dest
    }

    fun thumbFileFor(inboxId: Long): File {
        val dir = File(context.filesDir, "thumbs$scope").apply { mkdirs() }
        return File(dir, "$inboxId.jpg")
    }

    fun insertInbox(
        title: String,
        sender: String,
        filePath: String?,
        kind: String,
        direction: String,
        sizeBytes: Long?,
        receipt: String = "confirmed",
        statusDetail: String? = null,
        msgId: String? = null
    ): Long {
        if (msgId != null) {
            readableDatabase.rawQuery("SELECT id FROM inbox WHERE msg_id = ?", arrayOf(msgId)).use { c ->
                if (c.moveToFirst()) return c.getLong(0)
            }
        }
        val cv = ContentValues().apply {
            put("title", title)
            put("sender", sender)
            put("file_path", filePath)
            put("kind", kind)
            put("direction", direction)
            if (sizeBytes != null) put("size_bytes", sizeBytes) else putNull("size_bytes")
            put("receipt", receipt)
            if (statusDetail != null) put("status_detail", statusDetail) else putNull("status_detail")
            if (msgId != null) put("msg_id", msgId) else putNull("msg_id")
        }
        return writableDatabase.insertOrThrow("inbox", null, cv)
    }

    fun getMsgId(id: Long): String? {
        readableDatabase.rawQuery("SELECT msg_id FROM inbox WHERE id = ?", arrayOf(id.toString())).use { c ->
            return if (c.moveToFirst() && !c.isNull(0)) c.getString(0) else null
        }
    }

    fun listBackfillJson(limit: Int): String {
        val clamped = limit.coerceIn(1, 200)
        val arr = org.json.JSONArray()
        readableDatabase.rawQuery(
            """SELECT COALESCE(msg_id, 'android-' || id), kind, direction, title, size_bytes,
                      COALESCE(CAST(strftime('%s', arrived) AS INTEGER), 0)
               FROM inbox
               WHERE receipt IN ('confirmed', 'delivered') AND kind = 'text'
               ORDER BY id DESC LIMIT ?""",
            arrayOf(clamped.toString())
        ).use { c ->
            while (c.moveToNext()) {
                val obj = org.json.JSONObject().apply {
                    put("msg_id", c.getString(0))
                    put("kind", c.getString(1))
                    put("direction", c.getString(2))
                    put("title", c.getString(3))
                    if (c.isNull(4)) put("size_bytes", org.json.JSONObject.NULL) else put("size_bytes", c.getLong(4))
                    put("arrived_epoch_s", c.getLong(5))
                }
                arr.put(obj)
            }
        }
        return arr.toString()
    }

    fun mergeBackfillJson(peerName: String, rawJson: String): Int {
        val arr = org.json.JSONArray(rawJson)
        var added = 0
        writableDatabase.beginTransaction()
        try {
            for (i in 0 until arr.length()) {
                val m = arr.getJSONObject(i)
                val mid = m.getString("msg_id")
                val existsMid = readableDatabase.rawQuery("SELECT 1 FROM inbox WHERE msg_id = ?", arrayOf(mid)).use { it.moveToFirst() }
                if (existsMid) continue
                val remoteDir = m.getString("direction")
                val localDir = if (remoteDir == "sent") "received" else "sent"
                val kind = m.getString("kind")
                val title = m.getString("title")
                if (kind != "text" || mid.isBlank() || remoteDir !in listOf("sent", "received")) continue
                val sizeVal = if (m.isNull("size_bytes")) null else m.getLong("size_bytes")
                insertInbox(
                    title = title,
                    sender = if (localDir == "received") peerName else "My Phone",
                    filePath = null,
                    kind = kind,
                    direction = localDir,
                    sizeBytes = sizeVal,
                    receipt = "delivered",
                    statusDetail = null,
                    msgId = mid
                )
                added += 1
            }
            writableDatabase.setTransactionSuccessful()
        } finally {
            writableDatabase.endTransaction()
        }
        return added
    }

    fun updateInboxReceipt(id: Long, receipt: String, statusDetail: String? = null) {
        if (id <= 0L) return
        val cv = ContentValues().apply {
            put("receipt", receipt)
            if (statusDetail != null) put("status_detail", statusDetail) else putNull("status_detail")
        }
        writableDatabase.update("inbox", cv, "id = ?", arrayOf(id.toString()))
    }

    fun updateInboxFileInfo(id: Long, title: String, sizeBytes: Long) {
        if (id <= 0L) return
        val cv = ContentValues().apply {
            put("title", title)
            put("size_bytes", sizeBytes)
        }
        writableDatabase.update("inbox", cv, "id = ?", arrayOf(id.toString()))
    }

    fun markStaleSendingAsFailed() {
        val cv = ContentValues().apply {
            put("receipt", "failed")
            put("status_detail", "Transfer interrupted before completion.")
        }
        writableDatabase.update("inbox", cv, "receipt IN (?, ?)", arrayOf("sending", "awaiting_confirmation"))
    }

    fun nextQueued(): InboxItem? = readInbox(
        "WHERE receipt='queued' AND direction='sent' AND kind IN ('text','file') ORDER BY id LIMIT 1"
    ).firstOrNull()

    // Apply the display limit after matching so an older file is still searchable.
    fun listInbox(clipboardOnly: Boolean = false, savedOnly: Boolean = false,
                  matches: ((InboxItem) -> Boolean)? = null): List<InboxItem> {
        val query = buildString {
            append("WHERE NOT EXISTS (SELECT 1 FROM prefs WHERE key='hidden_'||inbox.id AND value='true') ")
            if (clipboardOnly) append("AND kind='clipboard' ")
            if (savedOnly) append("AND EXISTS (SELECT 1 FROM prefs WHERE key='saved_'||inbox.id AND value='true') ")
            append("ORDER BY EXISTS (SELECT 1 FROM prefs WHERE key='pinned_'||inbox.id AND value='true') DESC,id DESC")
            if (matches == null) append(" LIMIT 200")
        }
        return readInbox(query, matches)
    }

    private fun readInbox(filter: String, matches: ((InboxItem) -> Boolean)? = null): List<InboxItem> {
        val out = mutableListOf<InboxItem>()
        readableDatabase.rawQuery(
            "SELECT id, title, sender, arrived, file_path, kind, direction, size_bytes, receipt, status_detail FROM inbox $filter",
            null
        ).use { c ->
            while (out.size < 200 && c.moveToNext()) {
                val item = InboxItem(
                    id = c.getLong(0),
                    title = c.getString(1),
                    sender = c.getString(2),
                    arrived = c.getString(3),
                    filePath = c.getString(4),
                    kind = c.getString(5),
                    direction = c.getString(6),
                    sizeBytes = if (c.isNull(7)) null else c.getLong(7),
                    receipt = c.getString(8),
                    statusDetail = c.getString(9)
                )
                if (matches == null || matches(item)) out.add(item)
            }
        }
        return out
    }

    fun insertClipboard(direction: String, text: String, peerName: String, filePath: String? = null) {
        val cv = ContentValues().apply {
            put("direction", direction)
            put("text", text)
            put("peer_name", peerName)
            if (filePath != null) put("file_path", filePath)
        }
        writableDatabase.insertOrThrow("clipboard_history", null, cv)
    }

    fun clipPinned(id: Long) = getPref("clip_pin_$id") == "true"
    fun clearClipboard() {
        writableDatabase.delete("clipboard_history",null,null)
        writableDatabase.delete("prefs","key GLOB 'clip_pin_*' OR key IN ('pending_clip_apply','pending_clip_image_apply')",null)
    }
    fun listClipboard(): List<ClipboardItem> {
        writableDatabase.execSQL("DELETE FROM clipboard_history WHERE created_at < datetime('now','localtime','-7 days') AND NOT EXISTS (SELECT 1 FROM prefs WHERE key='clip_pin_'||clipboard_history.id AND value='true')")
        val out = mutableListOf<ClipboardItem>()
        readableDatabase.rawQuery(
            "SELECT id, direction, text, peer_name, created_at, file_path FROM clipboard_history ORDER BY EXISTS(SELECT 1 FROM prefs WHERE key='clip_pin_'||clipboard_history.id AND value='true') DESC, id DESC LIMIT 100",
            null
        ).use { c ->
            while (c.moveToNext()) {
                out.add(ClipboardItem(c.getLong(0), c.getString(1), c.getString(2), c.getString(3), c.getString(4), c.getString(5)))
            }
        }
        return out
    }

    fun insertSyncPair(
        phoneRootId: String,
        phoneFolderName: String,
        pcFolder: String,
        direction: String,
        conflictPolicy: String
    ) {
        val cv = ContentValues().apply {
            put("phone_root_id", phoneRootId)
            put("phone_folder_name", phoneFolderName)
            put("pc_folder", pcFolder)
            put("direction", direction)
            put("conflict_policy", conflictPolicy)
        }
        writableDatabase.insert("sync_pairs", null, cv)
    }

    fun listSyncPairs(): List<SyncPairItem> {
        val out = mutableListOf<SyncPairItem>()
        readableDatabase.rawQuery(
            "SELECT id, phone_root_id, phone_folder_name, pc_folder, direction, paused, conflict_policy FROM sync_pairs ORDER BY id DESC",
            null
        ).use { c ->
            while (c.moveToNext()) {
                out.add(
                    SyncPairItem(
                        c.getLong(0),
                        c.getString(1),
                        c.getString(2),
                        c.getString(3),
                        c.getString(4),
                        c.getInt(5) != 0,
                        c.getString(6)
                    )
                )
            }
        }
        return out
    }

    fun setSyncPairPaused(id: Long, paused: Boolean) {
        val cv = ContentValues().apply { put("paused", if (paused) 1 else 0) }
        writableDatabase.update("sync_pairs", cv, "id = ?", arrayOf(id.toString()))
    }

    fun deleteSyncPair(id: Long) {
        writableDatabase.delete("sync_pairs", "id = ?", arrayOf(id.toString()))
    }

    fun insertDownloadHandoff(
        direction: String,
        url: String,
        filename: String?,
        bytesDone: Long,
        totalBytes: Long?,
        resumable: Boolean,
        status: String
    ): Long {
        val cv = ContentValues().apply {
            put("direction", direction)
            put("url", url)
            put("filename", filename)
            put("bytes_done", bytesDone)
            if (totalBytes != null) put("total_bytes", totalBytes) else putNull("total_bytes")
            put("resumable", if (resumable) 1 else 0)
            put("status", status)
        }
        return writableDatabase.insertOrThrow("download_handoffs", null, cv)
    }

    fun listDownloadHandoffs(): List<DownloadHandoffItem> {
        val out = mutableListOf<DownloadHandoffItem>()
        readableDatabase.rawQuery(
            "SELECT id, direction, url, filename, bytes_done, total_bytes, resumable, status, created_at FROM download_handoffs ORDER BY id DESC LIMIT 100",
            null
        ).use { c ->
            while (c.moveToNext()) {
                out.add(
                    DownloadHandoffItem(
                        id = c.getLong(0),
                        direction = c.getString(1),
                        url = c.getString(2),
                        filename = c.getString(3),
                        bytesDone = c.getLong(4),
                        totalBytes = if (c.isNull(5)) null else c.getLong(5),
                        resumable = c.getInt(6) != 0,
                        status = c.getString(7),
                        createdAt = c.getString(8)
                    )
                )
            }
        }
        return out
    }

    fun exportToDownloads(sourcePath: String, displayName: String, mimeType: String): String {
        val source = File(sourcePath)
        require(source.exists()) { "Received file is no longer in app storage." }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val values = ContentValues().apply {
                put(MediaStore.Downloads.IS_PENDING, 1)
                put(MediaStore.Downloads.DISPLAY_NAME, localName(displayName))
                put(MediaStore.Downloads.MIME_TYPE, mimeType)
                put(MediaStore.Downloads.RELATIVE_PATH, "${Environment.DIRECTORY_DOWNLOADS}/MeldHop")
            }
            val uri = context.contentResolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
                ?: throw IllegalStateException("Could not create entry in Downloads.")
            try {
                context.contentResolver.openOutputStream(uri)?.use { out ->
                    source.inputStream().use { it.copyTo(out) }
                } ?: error("Could not write to Downloads.")
                val ready = ContentValues().apply { put(MediaStore.Downloads.IS_PENDING, 0) }
                check(context.contentResolver.update(uri, ready, null, null) == 1)
                return "Saved to Downloads/MeldHop/$displayName"
            } catch (e: Exception) {
                runCatching { context.contentResolver.delete(uri, null, null) }
                throw e
            }
        }
        error("Choose a destination in the file picker.")
    }
}
