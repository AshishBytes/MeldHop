package dev.nexrelay.sender

object RelayBridge {
    init {
        System.loadLibrary("meldhop_android")
    }

    interface TransferCallback {
        fun onProgress(transferred: Long, total: Long)
    }

    interface ListenerHandler {
        fun capabilitiesJson(): String
        fun approveAction(action: String): String
        fun startControlSessionJson(): String
        fun endControlSessionJson(sessionId: String): String
        fun controlInputJson(sessionId: String, commandJson: String): String
        fun screenPreviewJson(sessionId: String): String
        fun deviceAction(action: String): String
        fun transferRoot(): String
        fun onListening()
        fun onListenerError(message: String)
        fun onPeerSeen(remoteIp: String)
        fun prepareFileDestination(displayName: String): String
        fun onIncomingFile(displayName: String, savedPath: String, sizeBytes: Long, remoteIp: String)
        fun onIncomingText(text: String, remoteIp: String)
        fun onIncomingSyncText(msgId: String, text: String, remoteIp: String)
        fun backfillJson(limit: Int): String
        fun onIncomingClipboard(text: String, remoteIp: String)
        fun onIncomingClipboardImage(name: String, savedPath: String, sha256Hex: String, remoteIp: String)
        fun partialDestination(): String
        fun importPartial(json: String, path: String): String
        fun onIncomingDownload(handoffJson: String, remoteIp: String)
        fun listRootsJson(): String
        fun listFolderJson(rootId: String, folderId: String): String
        fun fileDigest(rootId: String, fileId: String): String
        fun verifyReadGrant(rootId: String): String
        fun stagePullFile(rootId: String, fileId: String): String
        fun prepareUploadDestination(rootId: String, folderId: String, name: String): String
        fun commitUploadDestination(rootId: String, folderId: String, name: String, stagedPath: String): String
        fun createFolderJson(rootId: String, folderId: String, name: String): String
        fun renameEntryJson(rootId: String, entryId: String, newName: String): String
        fun moveEntryJson(rootId: String, entryId: String, targetFolderId: String): String
        fun deleteEntryJson(rootId: String, entryId: String): String
        fun phoneSummaryJson(): String
        fun requestSensitivePreviewJson(itemId: String): String
        fun setDndJson(enabled: Boolean): String
        fun sendSmsJson(address: String, body: String): String
    }

    external fun request(identityJson: String, peerJson: String, hint: String, request: String, dest: String): String
    external fun safeClip(text: String): Boolean
    external fun createIdentity(name: String): String
    external fun peerFingerprint(peerJson: String): String
    external fun pair(identityJson: String, invitationJson: String): String
    external fun probePeer(identityJson: String, peerJson: String, hintIp: String): String
    external fun sendShare(
        transferId: Long,
        identityJson: String,
        peerJson: String,
        itemJson: String,
        sourcePath: String,
        hintIp: String,
        callback: TransferCallback
    ): String
    external fun cancelTransfer(transferId: Long)
    external fun startListener(identityJson: String, peerJson: String, handler: ListenerHandler): Long
    external fun stopListener(handle: Long)
}
