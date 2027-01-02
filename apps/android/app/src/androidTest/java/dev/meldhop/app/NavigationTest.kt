package dev.meldhop.app

import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import androidx.test.espresso.Espresso.onView
import androidx.test.espresso.action.ViewActions.click
import androidx.test.espresso.action.ViewActions.replaceText
import androidx.test.espresso.action.ViewActions.closeSoftKeyboard
import androidx.test.espresso.action.ViewActions.scrollTo
import androidx.test.espresso.assertion.ViewAssertions.matches
import androidx.test.espresso.matcher.ViewMatchers.*
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.hamcrest.Matchers.allOf
import org.hamcrest.Matchers.not
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class NavigationTest {
    private fun tab(label: String) {
        onView(allOf(withContentDescription(label), isClickable(), isDisplayed())).perform(click())
    }

    private fun visible(label: String) {
        onView(withText(label)).check(matches(isDisplayed()))
    }

    @Test
    fun navigateAndRecoverFromOfflineWithoutARealPeer() {
        val app = ApplicationProvider.getApplicationContext<MeldHopApp>()
        check(app.packageName.endsWith(".uitest")) { "Use the isolated emulator variant" }
        val engine = app.engine
        check(engine.peerJson == null && engine.chats().isEmpty())
        val peer = JSONObject(RelayBridge.createIdentity("Test PC")).getJSONObject("peer").toString()
        ActivityScenario.launch(SenderActivity::class.java).use { scenario ->
            visible("Connect another device")
            tab("Search workspace")
            onView(withHint("Search messages, files, links…")).perform(replaceText("project"), closeSoftKeyboard())
            visible("No messages match this filter.")
            tab("Search workspace")
            tab("Filter timeline")
            onView(withText("Link")).check { chip, error ->
                if (error != null) throw error
                val strip = chip.parent.parent as android.widget.HorizontalScrollView
                strip.scrollTo(Int.MAX_VALUE, 0)
                val offset = strip.scrollX
                chip.performClick()
                assertTrue(chip.isAttachedToWindow)
                assertEquals(offset, strip.scrollX)
            }
            tab("Filter timeline")
            onView(withHint("Message or link…")).check { field, error ->
                if (error != null) throw error
                val info = android.view.inputmethod.EditorInfo()
                assertNotNull(field.onCreateInputConnection(info))
                assertTrue("image/*" in androidx.core.view.inputmethod.EditorInfoCompat.getContentMimeTypes(info))
            }
            onView(withText("Clipboard")).perform(click())
            visible("Clipboard items you share or receive appear here.")
            onView(withText("History")).perform(click())
            visible("Your most recent transfers will appear here.")
            onView(withText("Chat")).perform(click())
            onView(withContentDescription("Attach files, media, or clipboard")).check(matches(isDisplayed()))
            tab("Files")
            onView(withText("Paired PC")).perform(click())
            onView(withText("Browse PC folders")).check(matches(not(isEnabled())))
            tab("Settings")
            onView(withHint("Search settings")).perform(replaceText("dark theme"), closeSoftKeyboard())
            visible("Appearance")
            onView(withHint("Search settings")).perform(replaceText("localsent PIN"), closeSoftKeyboard())
            onView(withHint("Receive PIN (optional)")).perform(scrollTo()).check(matches(isDisplayed()))
            tab("Devices")
            visible("Pair a computer")
            onView(withText("Remote control")).perform(scrollTo(), click())
            visible("No device paired")
            try {
                // Only the public peer is enrolled. No host is running.
                scenario.onActivity {
                    DeviceVault(app).save("peer", peer)
                    engine.reloadPeer()
                }
                tab("Workspace")
                visible("Offline")
                tab("Devices")
                onView(withText("Remote control")).perform(scrollTo(), click())
                visible("Test PC is offline. Remote controls require an active local connection.")
                visible("Reconnect")
                assertNull(engine.outgoingRemoteSessionId)
                tab("Workspace")
                visible("Offline")
            } finally {
                scenario.onActivity {
                    if (engine.peerJson == peer) engine.forgetDevice()
                }
            }
        }
    }
}
