package dev.meldhop.app

import org.junit.Assert.*
import org.junit.Test

class MessagePreviewTest {
    @Test fun labelsKeepTheHostAndOmitQueryAndFragment() {
        assertEquals(MessageLink("example.org", "/notes"),
            MessageLink.parse(" https://example.org/notes?q=hello#details "))
        assertEquals(MessageLink("example.org", "HTTPS"), MessageLink.parse("https://example.org"))
    }

    @Test fun localLinkKeepsThePortAndHidesTheInvitation() {
        assertEquals(MessageLink("192.0.2.1:3214", "Private Wi-Fi link"),
            MessageLink.parse("http://192.0.2.1:3214/s/private?key=private"))
    }

    @Test fun onlyStandaloneWebLinksBecomeCards() {
        for (text in listOf("Meet at https://example.org", "https:///oops", "file:///picture", "Note"))
            assertNull(MessageLink.parse(text))
    }

    @Test fun returningToChatOnlyAcceptsANewRecentCopy() {
        assertFalse(isFreshClipboardCopy(0, 120, 150))
        assertFalse(isFreshClipboardCopy(100, 99, 150))
        assertFalse(isFreshClipboardCopy(100, 100, 150))
        assertFalse(isFreshClipboardCopy(100, 151, 150))
        assertFalse(isFreshClipboardCopy(100, 110, 120_111))
        assertTrue(isFreshClipboardCopy(100, 110, 120_110))
    }

    @Test fun previewKeepsDetailAndBoundsLargeSources() {
        assertEquals(1, ImagePreview.sample(2400, 1600))
        assertEquals(2, ImagePreview.sample(3200, 1600))
        assertEquals(8, ImagePreview.sample(12000, 1600))
        assertEquals(1, ImagePreview.sample(200, 1600))
    }
}
