package dev.nexrelay.sender

class AppearanceTest {
    @org.junit.Test
    fun contrastAndPersistence() = main()
}
fun main() {
    fun contrast(a: Int, b: Int, minimum: Double = 4.5) {
        val x = luminance(a) + 0.05
        val y = luminance(b) + 0.05
        check(maxOf(x, y) / minOf(x, y) >= minimum)
    }
    for (bad in listOf("", "abc", "#00ff00", "#34D399", "#10B981", "#abcdef00", "+12345", "#GGGGGG")) {
        check(runCatching { Accents.custom(bad) }.isFailure)
    }
    check(Accents.custom(" 8054db ") == "#8054DB")
    for (dark in listOf(false, true)) {
        val base = ColorScheme(dark, "Cobalt")
        for (key in Accents.presets + listOf("#8054DB", "#FFFFFF", "#000000", "#FFFF00", "#888888", "#0000FF")) {
            val p = ColorScheme(dark, key)
            check(p.surface == base.surface && p.success == base.success && p.error == base.error)
            for (tier in listOf(p.surfaceContainerLowest, p.surface, p.surfaceContainerLow,
                p.surfaceContainer, p.surfaceContainerHigh, p.surfaceContainerHighest)) {
                contrast(p.primary, tier)
                contrast(p.secondary, tier)
                contrast(p.onSurface, tier)
                contrast(p.onSurfaceVariant, tier)
            }
            contrast(p.primaryContainer, p.surfaceContainer, 3.0)
            contrast(p.onPrimaryContainer, p.primaryContainer)
            contrast(p.onPrimary, p.primary)
            contrast(p.onSecondary, p.secondary)
            contrast(p.onSecondaryContainer, p.secondaryContainer)
            contrast(p.onErrorContainer, p.errorContainer)
            contrast(p.warning, p.onWarning)
            contrast(p.success, p.successContainer)
        }
    }
    for (bad in listOf(null, "dark Emerald ", "invalid Rose ", "light #34D399 ", "junk")) {
        check(Appearance.decode(bad) == Appearance())
    }
    var prefs = Appearance(ThemeMode.DARK, "#8054DB").named("After hours").named("Evening", 0)
    for (i in 2..5) prefs = prefs.named("Theme $i")
    check(runCatching { prefs.named("Sixth") }.isFailure)
    check(runCatching { prefs.named("Default", 1) }.isFailure)
    check(Appearance.decode(prefs.encode()) == prefs)
    check(Appearance.decode(Appearance().encode()) == Appearance())
    println("Appearance contrast, validation and persistence passed")
}
