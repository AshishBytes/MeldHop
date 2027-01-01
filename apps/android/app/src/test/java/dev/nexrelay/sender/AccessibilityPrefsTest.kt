package dev.nexrelay.sender

class AccessibilityPrefsTest {
    @org.junit.Test
    fun encodeDecodeAndDefaults() {
        val defaults = AccessibilityPrefs.decode(null)
        check(defaults == AccessibilityPrefs())
        check(defaults.statusLabelsAndShapes)
        check(!defaults.highContrast)
        check(defaults.textSize == TextSizePreset.DEFAULT)

        val custom = AccessibilityPrefs(
            textSize = TextSizePreset.XL,
            highContrast = true,
            reduceMotion = true,
            spaciousControls = true,
            alwaysShowActions = true,
            statusLabelsAndShapes = false
        )
        check(AccessibilityPrefs.decode(custom.encode()) == custom)
        check(TextSizePreset.COMPACT.scale == 0.92f)
        check(TextSizePreset.LARGE.scale == 1.15f)
        check(TextSizePreset.XL.scale == 1.30f)

        for (bad in listOf("", "invalid", "large,1,0,0,0", "huge,1,0,0,0,1", "default,2,0,0,0,1")) {
            check(AccessibilityPrefs.decode(bad) == AccessibilityPrefs())
        }
    }
}
