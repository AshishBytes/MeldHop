package dev.nexrelay.sender

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.DocumentsContract
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

class SafVault(private val context: Context, private val owner: String) {
    private val grants = context.getSharedPreferences("folder_grants", Context.MODE_PRIVATE)
    private val rwGrants = context.getSharedPreferences("folder_grants_rw", Context.MODE_PRIVATE)
    fun migrate() {
        if (grants.contains("migrated")) return
        val editor = grants.edit()
        for (p in context.contentResolver.persistedUriPermissions) {
            if (p.isReadPermission && DocumentsContract.isTreeUri(p.uri)) editor.putString(p.uri.toString(), owner)
        }
        check(editor.putBoolean("migrated", true).commit())
    }
    fun revokeAll() {
        for ((uri, id) in grants.all) if (id == owner) revokeTree(uri)
    }
    data class GrantedRoot(
        val id: String,
        val name: String,
        val uri: Uri,
        val writable: Boolean = false
    )

    fun isWritable(rootId: String): Boolean = rwGrants.getBoolean("${owner}_$rootId", false)

    fun setWritable(rootId: String, writable: Boolean) {
        if (writable) {
            val root = listRoots().firstOrNull { it.id == rootId }
                ?: throw SecurityException("Folder access revoked.")
            val hasWritePerm = context.contentResolver.persistedUriPermissions
                .any { it.uri == root.uri && it.isWritePermission }
            require(hasWritePerm) { "Re-select folder with write access first." }
        }
        check(rwGrants.edit().putBoolean("${owner}_$rootId", writable).commit())
    }

    fun grantTree(uri: Uri, allowWrite: Boolean = false) {
        require(owner.isNotEmpty()) { "Pair a device first." }
        val flags = Intent.FLAG_GRANT_READ_URI_PERMISSION or
            if (allowWrite) Intent.FLAG_GRANT_WRITE_URI_PERMISSION else 0
        context.contentResolver.takePersistableUriPermission(uri, flags)
        check(grants.edit().putString(uri.toString(), owner).commit())
        if (!allowWrite) {
            check(rwGrants.edit().putBoolean("${owner}_$uri", false).commit())
        }
    }

    fun revokeTree(uriString: String) {
        if (grants.getString(uriString, null) != owner) return
        check(grants.edit().remove(uriString).commit())
        check(rwGrants.edit().remove("${owner}_$uriString").commit())
        val uri = Uri.parse(uriString)
        try {
            context.contentResolver.releasePersistableUriPermission(
                uri,
                Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
            )
        } catch (_: SecurityException) {
        }
    }

    fun listRoots(): List<GrantedRoot> {
        val perms = context.contentResolver.persistedUriPermissions
        val out = mutableListOf<GrantedRoot>()
        for (p in perms) {
            if (!p.isReadPermission) continue
            val uri = p.uri
            if (!DocumentsContract.isTreeUri(uri) || owner.isEmpty() || grants.getString(uri.toString(), null) != owner) continue
            val docId = try {
                DocumentsContract.getTreeDocumentId(uri)
            } catch (_: Exception) {
                continue
            }
            val docUri = DocumentsContract.buildDocumentUriUsingTree(uri, docId)
            val name = queryDisplayName(docUri) ?: docId.substringAfterLast(':').ifEmpty { "Granted folder" }
            val canWrite = p.isWritePermission && isWritable(uri.toString())
            out.add(GrantedRoot(uri.toString(), name, uri, canWrite))
        }
        return out
    }

    fun listRootsJson(): String {
        val arr = JSONArray()
        for (r in listRoots()) {
            arr.put(JSONObject().put("id", r.id).put("name", r.name).put("writable", r.writable))
        }
        return arr.toString()
    }

    fun listFolderJson(rootId: String, folderId: String): String {
        val root = listRoots().firstOrNull { it.id == rootId }
            ?: throw SecurityException("Folder access was revoked or not granted.")
        val parentDocId = folderId.ifBlank { DocumentsContract.getTreeDocumentId(root.uri) }
        val childrenUri = DocumentsContract.buildChildDocumentsUriUsingTree(root.uri, parentDocId)
        val entries = JSONArray()
        val projection = arrayOf(
            DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_MIME_TYPE,
            DocumentsContract.Document.COLUMN_SIZE,
            DocumentsContract.Document.COLUMN_LAST_MODIFIED
        )
        checkNotNull(context.contentResolver.query(childrenUri, projection, null, null, null)).use { c ->
            check(!c.extras.getBoolean(DocumentsContract.EXTRA_LOADING) && !c.extras.containsKey(DocumentsContract.EXTRA_ERROR))
            val idxId = c.getColumnIndex(DocumentsContract.Document.COLUMN_DOCUMENT_ID)
            val idxName = c.getColumnIndex(DocumentsContract.Document.COLUMN_DISPLAY_NAME)
            val idxMime = c.getColumnIndex(DocumentsContract.Document.COLUMN_MIME_TYPE)
            val idxSize = c.getColumnIndex(DocumentsContract.Document.COLUMN_SIZE)
            val idxMod = c.getColumnIndex(DocumentsContract.Document.COLUMN_LAST_MODIFIED)
            while (c.moveToNext()) {
                val id = if (idxId >= 0) c.getString(idxId) else continue
                val name = if (idxName >= 0) c.getString(idxName) ?: "Unnamed" else "Unnamed"
                val mime = if (idxMime >= 0) c.getString(idxMime) ?: "" else ""
                val isDir = mime == DocumentsContract.Document.MIME_TYPE_DIR
                val size = if (idxSize >= 0 && !c.isNull(idxSize)) c.getLong(idxSize) else 0L
                val mod = if (idxMod >= 0 && !c.isNull(idxMod)) c.getLong(idxMod) else null
                val obj = JSONObject()
                    .put("id", id)
                    .put("name", name)
                    .put("is_dir", isDir)
                    .put("size", size)
                if (mod != null) obj.put("modified_ms", mod)
                entries.put(obj)
            }
        }
        val stat = android.os.StatFs(context.filesDir.absolutePath)
        return JSONObject()
            .put("root_id", rootId)
            .put("folder_id", if (folderId.isBlank()) JSONObject.NULL else folderId)
            .put("entries", entries)
            .put("free_bytes", stat.availableBytes)
            .put("total_bytes", stat.totalBytes)
            .toString()
    }

    private fun requireWritableRoot(rootId: String): GrantedRoot {
        val root = listRoots().firstOrNull { it.id == rootId }
            ?: throw SecurityException("Folder access was revoked or not granted.")
        check(root.writable) { "Shared folder is read-only." }
        return root
    }

    private fun sanitizeName(raw: String): String {
        val clean = raw.trim().replace(Regex("[/\\\\:*?\"<>|\\x00-\\x1F]"), "_")
        require(clean.isNotEmpty() && clean != "." && clean != "..") { "Invalid name." }
        return clean.take(180)
    }

    fun createFolderJson(rootId: String, folderId: String, name: String): String {
        val root = requireWritableRoot(rootId)
        val parentDocId = folderId.ifBlank { DocumentsContract.getTreeDocumentId(root.uri) }
        val parentUri = DocumentsContract.buildDocumentUriUsingTree(root.uri, parentDocId)
        val safeName = sanitizeName(name)
        val created = DocumentsContract.createDocument(
            context.contentResolver,
            parentUri,
            DocumentsContract.Document.MIME_TYPE_DIR,
            safeName
        ) ?: throw IllegalStateException("Could not create folder.")
        val docId = DocumentsContract.getDocumentId(created)
        return JSONObject()
            .put("id", docId)
            .put("name", queryDisplayName(created) ?: safeName)
            .put("is_dir", true)
            .put("size", 0L)
            .toString()
    }

    fun renameEntryJson(rootId: String, entryId: String, newName: String): String {
        val root = requireWritableRoot(rootId)
        val treeId = DocumentsContract.getTreeDocumentId(root.uri)
        require(entryId != treeId) { "Cannot rename root folder." }
        val targetUri = DocumentsContract.buildDocumentUriUsingTree(root.uri, entryId)
        val safeName = sanitizeName(newName)
        val renamed = DocumentsContract.renameDocument(context.contentResolver, targetUri, safeName)
            ?: throw IllegalStateException("Could not rename item.")
        val newId = DocumentsContract.getDocumentId(renamed)
        val mime = context.contentResolver.getType(renamed) ?: ""
        return JSONObject()
            .put("id", newId)
            .put("name", queryDisplayName(renamed) ?: safeName)
            .put("is_dir", mime == DocumentsContract.Document.MIME_TYPE_DIR)
            .put("size", 0L)
            .toString()
    }

    fun moveEntryJson(rootId: String, entryId: String, targetFolderId: String): String {
        val root = requireWritableRoot(rootId)
        val treeId = DocumentsContract.getTreeDocumentId(root.uri)
        require(entryId != treeId) { "Cannot move root folder." }
        require(android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.N) {
            "Move requires Android 7.0+"
        }
        val targetId = targetFolderId.ifBlank { treeId }
        val srcUri = DocumentsContract.buildDocumentUriUsingTree(root.uri, entryId)
        val dstParentUri = DocumentsContract.buildDocumentUriUsingTree(root.uri, targetId)
        val srcParentUri = DocumentsContract.buildDocumentUriUsingTree(root.uri, treeId)
        val moved = DocumentsContract.moveDocument(context.contentResolver, srcUri, srcParentUri, dstParentUri)
            ?: throw IllegalStateException("Could not move item inside tree.")
        val newId = DocumentsContract.getDocumentId(moved)
        val mime = context.contentResolver.getType(moved) ?: ""
        return JSONObject()
            .put("id", newId)
            .put("name", queryDisplayName(moved) ?: "Moved")
            .put("is_dir", mime == DocumentsContract.Document.MIME_TYPE_DIR)
            .put("size", 0L)
            .toString()
    }

    fun deleteEntryJson(rootId: String, entryId: String): String {
        val root = requireWritableRoot(rootId)
        val treeId = DocumentsContract.getTreeDocumentId(root.uri)
        require(entryId != treeId) { "Cannot delete root folder." }
        val targetUri = DocumentsContract.buildDocumentUriUsingTree(root.uri, entryId)
        val ok = DocumentsContract.deleteDocument(context.contentResolver, targetUri)
        check(ok) { "Could not delete item." }
        return "Deleted"
    }

    fun prepareUploadTemp(rootId: String): String {
        requireWritableRoot(rootId)
        // Rust creates the file exclusively after validating the payload.
        return File(context.cacheDir, "upload-${java.util.UUID.randomUUID()}.part").absolutePath
    }

    fun checkGrant(rootId: String, write: Boolean = false) {
        check(grants.getString(rootId, null) == owner && owner.isNotEmpty())
        check(!write || isWritable(rootId))
        check(context.contentResolver.persistedUriPermissions.any {
            it.uri.toString() == rootId && it.isReadPermission && (!write || it.isWritePermission)
        }) { "Folder access revoked." }
    }

    fun commitUploadFromTemp(
        rootId: String, folderId: String, displayName: String, tempPath: String, authorize: () -> Unit
    ): String {
        val tempFile = File(tempPath)
        try {
            val root = requireWritableRoot(rootId)
            val parentDocId = folderId.ifBlank { DocumentsContract.getTreeDocumentId(root.uri) }
            val parentUri = DocumentsContract.buildDocumentUriUsingTree(root.uri, parentDocId)
            val safeName = sanitizeName(displayName)
            val created = DocumentsContract.createDocument(
                context.contentResolver,
                parentUri,
                "application/octet-stream",
                safeName
            ) ?: throw IllegalStateException("Could not create destination document.")
            try {
                context.contentResolver.openOutputStream(created)?.use { out ->
                    tempFile.inputStream().use { input ->
                        val buffer = ByteArray(65536)
                        while (true) {
                            val n = input.read(buffer)
                            if (n < 0) break
                            authorize()
                            check(grants.getString(rootId, null) == owner && isWritable(rootId))
                            out.write(buffer, 0, n)
                        }
                    }
                } ?: throw IllegalStateException("Could not open destination output stream.")
                authorize()
                checkGrant(rootId, write = true)
            } catch (e: Exception) {
                runCatching { DocumentsContract.deleteDocument(context.contentResolver, created) }
                throw e
            }
            return DocumentsContract.getDocumentId(created)
        } finally {
            tempFile.delete()
        }
    }

    fun digest(rootId: String, fileId: String, authorize: () -> Unit): String {
        val root = listRoots().firstOrNull { it.id == rootId }
            ?: throw SecurityException("Folder access was revoked or not granted.")
        val uri = DocumentsContract.buildDocumentUriUsingTree(root.uri, fileId)
        val hash = java.security.MessageDigest.getInstance("SHA-256")
        checkNotNull(context.contentResolver.openInputStream(uri)).use { input ->
            val buf = ByteArray(65536)
            var size = 0L
            while (true) {
                authorize()
                check(grants.getString(rootId, null) == owner)
                val n = input.read(buf)
                if (n < 0) break
                size += n
                require(size <= 64L * 1024 * 1024 * 1024)
                hash.update(buf, 0, n)
            }
        }
        return hash.digest().joinToString("") { "%02x".format(it) }
    }

    fun stagePullFile(rootId: String, fileId: String, authorize: () -> Unit): String {
        val root = listRoots().firstOrNull { it.id == rootId }
            ?: throw SecurityException("Folder access was revoked or not granted.")
        val docUri = DocumentsContract.buildDocumentUriUsingTree(root.uri, fileId)
        val tmp = File.createTempFile("pull-", ".part", context.cacheDir)
        try {
            val input = context.contentResolver.openInputStream(docUri)
                ?: throw IllegalStateException("Could not open requested file.")
            input.use { stream ->
                tmp.outputStream().use { out ->
                    val buf = ByteArray(65536)
                    var total = 0L
                    while (true) {
                        authorize()
                        check(grants.getString(rootId, null) == owner) { "Access revoked." }
                        val n = stream.read(buf)
                        if (n < 0) break
                        total += n
                        require(total <= 64L * 1024L * 1024L * 1024L) { "File exceeds 64 GiB limit." }
                        out.write(buf, 0, n)
                    }
                }
            }
            return tmp.absolutePath
        } catch (e: Exception) {
            tmp.delete()
            throw e
        }
    }

    private fun queryDisplayName(uri: Uri): String? {
        return try {
            context.contentResolver.query(
                uri,
                arrayOf(DocumentsContract.Document.COLUMN_DISPLAY_NAME),
                null,
                null,
                null
            )?.use { c -> if (c.moveToFirst()) c.getString(0) else null }
        } catch (_: Exception) {
            null
        }
    }
}
