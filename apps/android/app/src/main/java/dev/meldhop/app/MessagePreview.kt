package dev.meldhop.app

import java.net.URI

internal data class MessageLink(val domain: String, val path: String) {
    companion object {
        fun parse(text: String): MessageLink? {
            val value = text.trim()
            if (!value.startsWith("https://", true) && !value.startsWith("http://", true)) return null
            val uri = runCatching { URI(value) }.getOrNull() ?: return null
            val host = uri.host ?: return null
            val domain = host + (if (uri.port >= 0) ":${uri.port}" else "")
            // A private share token or query does not belong in the compact label.
            val path = uri.rawPath.orEmpty()
            return MessageLink(domain, when {
                path.startsWith("/s/") -> "Private Wi-Fi link"
                path.isEmpty() || path == "/" -> uri.scheme.uppercase()
                else -> path
            })
        }
    }
}

internal object ImagePreview {
    // BitmapFactory rounds down to a power of two. Keep the decode bounded
    // without shrinking portrait screenshots to a tiny square.
    fun sample(maxDimension: Int, target: Int): Int {
        require(target > 0)
        var sample = 1
        while (maxDimension.toLong() > target.toLong() * sample * 3 / 2 && sample < (1 shl 29)) sample *= 2
        return sample
    }
}
