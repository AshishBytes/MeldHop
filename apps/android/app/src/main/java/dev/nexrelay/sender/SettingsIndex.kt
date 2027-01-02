package dev.nexrelay.sender

internal object SettingsIndex {
    private val separators = Regex("[^\\p{L}\\p{N}]+")
    private fun normalize(text: String) = text.lowercase().replace(separators, " ").trim()

    fun terms(text: String): String {
        val labels = normalize(text)
        val aliases = when {
            "receive localsend" in labels || "nearby localsend" in labels ->
                "receive localsend localsent web drop webdrop wi fi wifi https encryption password pin port gallery quick save nearby advanced"
            "accessibility" in labels -> "shortcuts quick actions motion status text size contrast qr clipboard"
            "appearance" in labels -> "themes colour color light dark system accent"
            "updates" in labels -> "about version download apk release"
            "storage downloads" in labels -> "folder exports"
            else -> ""
        }
        return "$labels $aliases"
    }

    fun matches(terms: String, query: String) = normalize(query).split(' ').all { it in terms }
}
