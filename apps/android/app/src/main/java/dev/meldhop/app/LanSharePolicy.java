package dev.meldhop.app;

import java.io.EOFException;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.URLDecoder;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.util.Locale;
import java.util.Set;

/** Pure-Java helpers for the temporary LocalSend-style Wi-Fi browser file share server. */
public final class LanSharePolicy {
    public static final int DEFAULT_TTL_MINUTES = 15;
    public static final String PLAIN_HTTP_WARNING =
        "Unencrypted local HTTP \u2014 use only on trusted Wi-Fi or hotspot.";
    public static final String SELF_SIGNED_HTTPS_NOTE =
        "Your browser will warn about the local self-signed certificate \u2014 compare the SHA-256 fingerprint shown below.";
    public static final String SESSION_COOKIE_NAME = "meldhop_session";
    public static final String SHARE_COOKIE_NAME = "meldhop_share";
    public static final String BROWSER_COOKIE_NAME = "meldhop_browser";

    private static final SecureRandom RNG = new SecureRandom();

    private LanSharePolicy() {}

    /** The caller publishes the temporary destination only after this succeeds. */
    static void copyPayload(InputStream src, OutputStream dest, long length, String checksum)
            throws IOException {
        if (length < 0) throw new IOException("Invalid size");
        MessageDigest digest = null;
        if (checksum != null) {
            if (!checksum.matches("[0-9a-fA-F]{64}")) throw new IOException("Invalid checksum");
            try {
                digest = MessageDigest.getInstance("SHA-256");
            } catch (java.security.NoSuchAlgorithmException e) {
                throw new IOException(e);
            }
        }
        byte[] buffer = new byte[64 * 1024];
        for (long remaining = length; remaining > 0;) {
            int n = src.read(buffer, 0, (int) Math.min(remaining, buffer.length));
            if (n <= 0) throw new EOFException("Incomplete transfer");
            if (digest != null) digest.update(buffer, 0, n);
            dest.write(buffer, 0, n);
            remaining -= n;
        }
        if (digest != null) {
            StringBuilder hex = new StringBuilder(64);
            for (byte b : digest.digest()) hex.append(String.format(Locale.ROOT, "%02x", b & 255));
            if (!hex.toString().equalsIgnoreCase(checksum)) throw new IOException("Checksum mismatch");
        }
        dest.flush();
    }

    public static String randomTokenHex(int byteLen) {
        byte[] buf = new byte[byteLen];
        RNG.nextBytes(buf);
        StringBuilder sb = new StringBuilder(byteLen * 2);
        for (byte b : buf) {
            sb.append(String.format(Locale.ROOT, "%02x", b));
        }
        return sb.toString();
    }

    public static String sha256Hex(byte[] data) {
        try {
            byte[] digest = MessageDigest.getInstance("SHA-256").digest(data);
            StringBuilder sb = new StringBuilder(digest.length * 2);
            for (byte b : digest) {
                sb.append(String.format(Locale.ROOT, "%02x", b));
            }
            return sb.toString();
        } catch (Exception ex) {
            throw new IllegalStateException("SHA-256 unavailable", ex);
        }
    }

    public static String hashPassword(String salt, String password) {
        return sha256Hex((salt + ":" + password).getBytes(StandardCharsets.UTF_8));
    }

    public static boolean constantTimeEquals(String a, String b) {
        if (a == null || b == null) return false;
        return MessageDigest.isEqual(
            a.getBytes(StandardCharsets.UTF_8),
            b.getBytes(StandardCharsets.UTF_8)
        );
    }

    public static String htmlEscape(String raw) {
        if (raw == null) return "";
        StringBuilder out = new StringBuilder(raw.length());
        for (int i = 0; i < raw.length(); i++) {
            char ch = raw.charAt(i);
            switch (ch) {
                case '&' -> out.append("&amp;");
                case '<' -> out.append("&lt;");
                case '>' -> out.append("&gt;");
                case '"' -> out.append("&quot;");
                case '\'' -> out.append("&#39;");
                default -> out.append(ch);
            }
        }
        return out.toString();
    }

    public static String safeHeaderFilename(String name) {
        if (name == null || name.isEmpty()) return "download.bin";
        StringBuilder out = new StringBuilder(Math.min(name.length(), 120));
        for (int i = 0; i < name.length() && out.length() < 120; i++) {
            char c = name.charAt(i);
            boolean ok = (c >= 'a' && c <= 'z')
                || (c >= 'A' && c <= 'Z')
                || (c >= '0' && c <= '9')
                || c == '.' || c == '-' || c == '_' || c == ' ';
            out.append(ok ? c : '_');
        }
        String trimmed = out.toString().trim().replaceAll("^\\.+|\\.+$", "");
        return trimmed.isEmpty() ? "download.bin" : trimmed;
    }

    public static String makeUniqueAsciiName(String rawName, Set<String> usedLower) {
        String base = safeHeaderFilename(rawName);
        if (usedLower.add(base.toLowerCase(Locale.ROOT))) {
            return base;
        }
        int dot = base.lastIndexOf('.');
        String stem = dot > 0 ? base.substring(0, dot) : base;
        String ext = dot > 0 ? base.substring(dot) : "";
        for (int i = 1; i < 10_000; i++) {
            String candidate = stem + " (" + i + ")" + ext;
            if (usedLower.add(candidate.toLowerCase(Locale.ROOT))) {
                return candidate;
            }
        }
        return "file-" + usedLower.size() + ".bin";
    }

    public static String summarizeClient(String ua) {
        String lower = ua == null ? "" : ua.toLowerCase(Locale.ROOT);
        String os;
        if (lower.contains("android")) os = "Android";
        else if (lower.contains("iphone") || lower.contains("ipad")) os = "iPhone/iPad";
        else if (lower.contains("windows")) os = "Windows";
        else if (lower.contains("mac os") || lower.contains("macintosh")) os = "macOS";
        else if (lower.contains("linux")) os = "Linux";
        else os = "Device";

        String browser;
        if (lower.contains("edg/")) browser = "Edge";
        else if (lower.contains("chrome/") || lower.contains("crios/")) browser = "Chrome";
        else if (lower.contains("firefox/")) browser = "Firefox";
        else if (lower.contains("safari/")) browser = "Safari";
        else browser = "Browser";
        return browser + " on " + os;
    }

    public static String parseFormField(String body, String key) {
        if (body == null || key == null) return null;
        for (String pair : body.split("&")) {
            int eq = pair.indexOf('=');
            if (eq < 0) continue;
            String k = decodeForm(pair.substring(0, eq));
            if (key.equals(k)) {
                return decodeForm(pair.substring(eq + 1));
            }
        }
        return null;
    }

    public static String queryParam(String query, String key) {
        if (query == null || key == null) return null;
        for (String pair : query.split("&")) {
            int eq = pair.indexOf('=');
            if (eq < 0) continue;
            if (key.equals(pair.substring(0, eq))) {
                return pair.substring(eq + 1);
            }
        }
        return null;
    }

    public static String extractCookie(String cookieHeader, String name) {
        if (cookieHeader == null || name == null) return null;
        for (String part : cookieHeader.split(";")) {
            int eq = part.indexOf('=');
            if (eq < 0) continue;
            if (name.equals(part.substring(0, eq).trim())) {
                return part.substring(eq + 1).trim();
            }
        }
        return null;
    }

    public static String formatFingerprint(String rawHex) {
        if (rawHex == null) return "";
        StringBuilder clean = new StringBuilder(rawHex.length());
        for (int i = 0; i < rawHex.length(); i++) {
            char c = rawHex.charAt(i);
            if (c == ':' || Character.isWhitespace(c)) continue;
            if ((c >= '0' && c <= '9') || (c >= 'a' && c <= 'f') || (c >= 'A' && c <= 'F')) {
                clean.append(Character.toUpperCase(c));
            } else {
                return "";
            }
        }
        if (clean.length() == 0 || (clean.length() % 2) != 0) return "";
        StringBuilder out = new StringBuilder(clean.length() + clean.length() / 2);
        for (int i = 0; i < clean.length(); i += 2) {
            if (i > 0) out.append(':');
            out.append(clean.charAt(i)).append(clean.charAt(i + 1));
        }
        return out.toString();
    }

    public static String buildSessionCookieHeader(String name, String value, boolean secure) {
        StringBuilder sb = new StringBuilder();
        sb.append("Set-Cookie: ").append(name).append('=').append(value)
            .append("; Path=/; HttpOnly; SameSite=Strict");
        if (secure) sb.append("; Secure");
        return sb.toString();
    }

    public static String buildClearCookieHeader(String name, boolean secure) {
        StringBuilder sb = new StringBuilder();
        sb.append("Set-Cookie: ").append(name).append("=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0");
        if (secure) sb.append("; Secure");
        return sb.toString();
    }

    public static boolean isPrefetchHeader(String secPurpose, String purpose) {
        String sp = secPurpose == null ? "" : secPurpose.toLowerCase(Locale.ROOT);
        String p = purpose == null ? "" : purpose.toLowerCase(Locale.ROOT);
        return sp.contains("prefetch") || sp.contains("preview")
            || p.contains("prefetch") || p.contains("preview");
    }

    public static String buildSecurityBannerHtml(boolean useHttps, String formattedFingerprint) {
        if (useHttps) {
            String fp = htmlEscape(formattedFingerprint == null ? "" : formattedFingerprint);
            return "<div class=\"mh-tls\" role=\"status\"><strong>Encrypted local HTTPS</strong>"
                + " (self-signed certificate). Compare SHA-256 fingerprint with host: "
                + "<code class=\"mh-fp\">" + fp + "</code></div>";
        }
        return "<div class=\"mh-warn\" role=\"alert\"><strong>Unencrypted local HTTP</strong>"
            + " \u2014 use only on trusted Wi-Fi or hotspot.</div>";
    }

    public static String buildHistoryStripScript() {
        return "<script>try{if(location.pathname.startsWith('/s/')){"
            + "history.replaceState(null,'','/p/');"
            + "}else if(location.hash){"
            + "history.replaceState(null,'',location.pathname+location.search);"
            + "}}catch{}</script>";
    }

    public static String formatBytes(long bytes) {
        if (bytes < 1024L) return bytes + " B";
        double kb = bytes / 1024.0;
        if (kb < 1024.0) return String.format(Locale.ROOT, "%.1f KB", kb);
        double mb = kb / 1024.0;
        if (mb < 1024.0) return String.format(Locale.ROOT, "%.1f MB", mb);
        return String.format(Locale.ROOT, "%.2f GB", mb / 1024.0);
    }

    private static String decodeForm(String raw) {
        try {
            return URLDecoder.decode(raw, StandardCharsets.UTF_8.name());
        } catch (Exception ex) {
            return raw;
        }
    }
}
