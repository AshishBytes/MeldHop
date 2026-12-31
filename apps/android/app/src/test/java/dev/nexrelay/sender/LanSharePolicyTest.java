package dev.nexrelay.sender;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;
import org.junit.Test;
import java.util.HashSet;
import java.util.Set;

public final class LanSharePolicyTest {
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
