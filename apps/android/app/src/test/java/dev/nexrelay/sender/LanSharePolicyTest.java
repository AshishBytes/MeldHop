package dev.nexrelay.sender;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;
import org.junit.Test;
import java.util.HashSet;
import java.util.Set;

public final class LanSharePolicyTest {
    @Test
    public void onlyCompleteVerifiedPayloadsCanBePublished() throws Exception {
        byte[] bytes = new byte[] {97, 98, 99, 0};
        java.io.ByteArrayOutputStream dest = new java.io.ByteArrayOutputStream();
        LanSharePolicy.copyPayload(new java.io.ByteArrayInputStream(bytes), dest, 3,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assertEquals("abc", dest.toString("UTF-8"));
        org.junit.Assert.assertThrows(java.io.EOFException.class, () ->
            LanSharePolicy.copyPayload(new java.io.ByteArrayInputStream(bytes), dest, 5, null));
        org.junit.Assert.assertThrows(java.io.IOException.class, () ->
            LanSharePolicy.copyPayload(new java.io.ByteArrayInputStream(bytes), dest, 4,
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
    }

    @Test
    public void escapesHtmlAndSanitizesNames() {
        assertEquals(
            "&lt;script&gt;alert(&#39;x&#39;)&lt;/script&gt;",
            LanSharePolicy.htmlEscape("<script>alert('x')</script>")
        );
        assertEquals("a_b__c.txt", LanSharePolicy.safeHeaderFilename("a\"b\r\nc.txt"));
        Set<String> used = new HashSet<>();
        assertEquals("photo.jpg", LanSharePolicy.makeUniqueAsciiName("photo.jpg", used));
        assertEquals("photo (1).jpg", LanSharePolicy.makeUniqueAsciiName("photo.jpg", used));
    }

    @Test
    public void passwordHashCookieAndFormParsing() {
        String salt = LanSharePolicy.randomTokenHex(16);
        assertEquals(32, salt.length());
        String expected = LanSharePolicy.hashPassword(salt, "1234");
        assertTrue(LanSharePolicy.constantTimeEquals(expected, LanSharePolicy.hashPassword(salt, "1234")));
        assertFalse(LanSharePolicy.constantTimeEquals(expected, LanSharePolicy.hashPassword(salt, "0000")));
        assertEquals("my pass", LanSharePolicy.parseFormField("password=my+pass&x=1", "password"));
        assertEquals("abc", LanSharePolicy.extractCookie("other=1; meldhop_share=abc", "meldhop_share"));
        assertEquals("Chrome on Android", LanSharePolicy.summarizeClient("Mozilla/5.0 Android Chrome/120.0"));
    }
}
