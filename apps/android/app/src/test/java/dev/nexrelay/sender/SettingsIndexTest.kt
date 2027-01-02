package dev.nexrelay.sender

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SettingsIndexTest {
    @Test fun searchesLabelsAndAliasesWithoutDependingOnOrder() {
        val receive = SettingsIndex.terms("Receive & LocalSend Receive PIN Quick Save Web share")
        for (query in listOf("pin localsent", "WEB-drop", "https", "save quick", "")) {
            assertTrue(query, SettingsIndex.matches(receive, query))
        }
        assertFalse(SettingsIndex.matches(receive, "dark mode"))
        assertTrue(SettingsIndex.matches(SettingsIndex.terms("Appearance"), "dark theme"))
        assertTrue(SettingsIndex.matches(SettingsIndex.terms("Updates"), "apk version"))
    }
}
