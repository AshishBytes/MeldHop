package dev.nexrelay.sender

import androidx.test.ext.junit.runners.AndroidJUnit4
import java.io.IOException
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class BridgeTest {
    @Test
    fun invalidCallsThrowAndTheNativeLibraryStaysUsable() {
        val identity = RelayBridge.createIdentity("Test phone")
        val peer = JSONObject(identity).getJSONObject("peer").toString()
        val fingerprint = RelayBridge.peerFingerprint(peer)
        assertTrue(fingerprint.isNotBlank())
        for (bad in listOf("", "null", "[]", "{}", "{", "⚠", "x".repeat(300_000))) {
            assertThrows(IOException::class.java) { RelayBridge.peerFingerprint(bad) }
            assertThrows(IOException::class.java) { RelayBridge.pair(identity, bad) }
            assertThrows(IOException::class.java) { RelayBridge.request(identity, peer, "", bad, "") }
        }
        assertThrows(IOException::class.java) { RelayBridge.createIdentity("") }
        assertThrows(IOException::class.java) { RelayBridge.probePeer(identity, peer, "bad IP") }
        assertFalse(RelayBridge.safeClip(""))
        assertEquals(fingerprint, RelayBridge.peerFingerprint(peer))
    }
}
