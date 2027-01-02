package dev.nexrelay.sender;

import java.io.IOException;
import java.net.MalformedURLException;
import java.net.URL;
import java.util.List;
import java.util.Locale;

/** Pure-Java policy and manifest verification helpers for the opt-in GitHub Releases updater. */
public final class UpdateManifest {
    public static final String RELEASES_LATEST_URL =
        "https://api.github.com/repos/AshishBytes/MeldHop/releases/latest";
    public static final String EXPECTED_PACKAGE = "dev.nexrelay.sender";
    public static final String PINNED_CERT_SHA256 =
        "d840c6b74b3075160890ce940bd413de5040bae1d3515aef2ae3add4a10bd91a";
    public static final int MAX_RELEASE_JSON_BYTES = 512 * 1024;
    public static final int MAX_CHECKSUMS_BYTES = 64 * 1024;
    public static final long MAX_PAYLOAD_BYTES = 128L * 1024L * 1024L;
    public static final int MAX_REDIRECTS = 3;
    private static final int MAX_NOTES_CHARS = 2000;

    private UpdateManifest() {}

    public static final class AssetEntry {
        public final String name;
        public final String downloadUrl;
        public final long size;

        public AssetEntry(String name, String downloadUrl, long size) {
            this.name = name == null ? "" : name;
            this.downloadUrl = downloadUrl == null ? "" : downloadUrl;
            this.size = size;
        }
    }

    public static final class UpdateInfo {
        public final String tag;
        public final String version;
        public final String assetName;
        public final String assetUrl;
        public final long assetSize;
        public final String checksumsUrl;
        public final String releaseNotes;
        public final String htmlUrl;

        public UpdateInfo(
            String tag,
            String version,
            String assetName,
            String assetUrl,
            long assetSize,
            String checksumsUrl,
            String releaseNotes,
            String htmlUrl
        ) {
            this.tag = tag;
            this.version = version;
            this.assetName = assetName;
            this.assetUrl = assetUrl;
            this.assetSize = assetSize;
            this.checksumsUrl = checksumsUrl;
            this.releaseNotes = releaseNotes;
            this.htmlUrl = htmlUrl;
        }
    }

    public static long[] parseVersion(String raw) {
        if (raw == null) return null;
        String trimmed = raw.trim();
        if (trimmed.isEmpty()) return null;
        String stripped = (trimmed.charAt(0) == 'v' || trimmed.charAt(0) == 'V')
            ? trimmed.substring(1)
            : trimmed;
        String[] parts = stripped.split("\\.", -1);
        if (parts.length != 3) return null;
        long[] out = new long[3];
        for (int i = 0; i < 3; i++) {
            String part = parts[i];
            if (part.isEmpty()) return null;
            for (int j = 0; j < part.length(); j++) {
                char c = part.charAt(j);
                if (c < '0' || c > '9') return null;
            }
            try {
                out[i] = Long.parseLong(part);
            } catch (NumberFormatException ex) {
                return null;
            }
        }
        return out;
    }

    public static boolean isNewer(String remote, String current) {
        long[] r = parseVersion(remote);
        long[] c = parseVersion(current);
        if (r == null || c == null) return false;
        for (int i = 0; i < 3; i++) {
            if (r[i] != c[i]) return r[i] > c[i];
        }
        return false;
    }

    private static boolean isValidDnsName(String host) {
        if (host == null || host.isEmpty() || host.length() > 253) return false;
        if (host.charAt(0) == '.' || host.charAt(host.length() - 1) == '.') return false;
        String[] labels = host.split("\\.", -1);
        for (String label : labels) {
            if (label.isEmpty() || label.charAt(0) == '-' || label.charAt(label.length() - 1) == '-') {
                return false;
            }
            for (int i = 0; i < label.length(); i++) {
                char ch = label.charAt(i);
                boolean ok = (ch >= 'a' && ch <= 'z') || (ch >= '0' && ch <= '9') || ch == '-';
                if (!ok) return false;
            }
        }
        return true;
    }

    public static boolean isAllowedHost(String host, boolean metadataOnly) {
        if (host == null) return false;
        String lower = host.toLowerCase(Locale.ROOT);
        if (!isValidDnsName(lower)) return false;
        if (metadataOnly) {
            return "api.github.com".equals(lower);
        }
        return "github.com".equals(lower)
            || lower.endsWith(".github.com")
            || lower.endsWith(".githubusercontent.com");
    }

    public static URL validateUpdateUrl(String raw, boolean metadataOnly) throws IOException {
        if (raw == null) throw new IOException("Missing update URL");
        String trimmed = raw.trim();
        if (trimmed.isEmpty() || trimmed.length() > 2048) {
            throw new IOException("Invalid update URL length");
        }
        for (int i = 0; i < trimmed.length(); i++) {
            char ch = trimmed.charAt(i);
            if (ch <= 0x20 || ch == 0x7f || ch == '\\') {
                throw new IOException("Invalid characters in update URL");
            }
        }
        if (!trimmed.startsWith("https://")) {
            throw new IOException("Update URL must use HTTPS");
        }
        URL url;
        try {
            url = new URL(trimmed);
        } catch (MalformedURLException ex) {
            throw new IOException("Malformed update URL", ex);
        }
        if (!"https".equalsIgnoreCase(url.getProtocol())) {
            throw new IOException("Update URL must use HTTPS");
        }
        if (url.getUserInfo() != null && !url.getUserInfo().isEmpty()) {
            throw new IOException("Credentials are not allowed in update URL");
        }
        int port = url.getPort();
        if (port != -1 && port != 443) {
            throw new IOException("Update URL must use port 443");
        }
        String host = url.getHost().toLowerCase(Locale.ROOT);
        if (!isAllowedHost(host, metadataOnly)) {
            throw new IOException("Blocked update host: " + host);
        }
        return url;
    }

    public static boolean isRedirectStatus(int statusCode) {
        return statusCode == 301
            || statusCode == 302
            || statusCode == 303
            || statusCode == 307
            || statusCode == 308;
    }

    public static String expectedApkName(String tag) throws IOException {
        if (tag == null) throw new IOException("Missing release tag");
        String trimmed = tag.trim();
        if (!trimmed.startsWith("v") || parseVersion(trimmed) == null) {
            throw new IOException("Invalid release tag: " + tag);
        }
        return "meldhop-android-" + trimmed + ".apk";
    }

    public static String parseSha256Sums(String text, String targetName) throws IOException {
        if (text == null || targetName == null || targetName.isEmpty()
            || targetName.contains("/") || targetName.contains("\\")) {
            throw new IOException("Invalid checksum manifest input");
        }
        String matched = null;
        String[] lines = text.split("\\n", -1);
        for (String rawLine : lines) {
            String line = rawLine.endsWith("\r")
                ? rawLine.substring(0, rawLine.length() - 1)
                : rawLine;
            if (line.isEmpty()) continue;
            int sep = line.indexOf("  ");
            if (sep != 64) {
                throw new IOException("Malformed SHA256SUMS.txt line");
            }
            String digest = line.substring(0, 64);
            for (int i = 0; i < digest.length(); i++) {
                char ch = digest.charAt(i);
                boolean hex = (ch >= '0' && ch <= '9')
                    || (ch >= 'a' && ch <= 'f')
                    || (ch >= 'A' && ch <= 'F');
                if (!hex) throw new IOException("Malformed SHA-256 digest in SHA256SUMS.txt");
            }
            String name = line.substring(66);
            if (name.isEmpty() || name.contains("/") || name.contains("\\")) {
                throw new IOException("Malformed filename in SHA256SUMS.txt");
            }
            for (int i = 0; i < name.length(); i++) {
                char ch = name.charAt(i);
                if (ch <= 0x20 || ch == 0x7f) {
                    throw new IOException("Malformed filename in SHA256SUMS.txt");
                }
            }
            if (targetName.equals(name)) {
                if (matched != null) {
                    throw new IOException("Duplicate checksum entry for " + targetName);
                }
                matched = digest.toLowerCase(Locale.ROOT);
            }
        }
        if (matched == null) {
            throw new IOException("Missing checksum entry for " + targetName);
        }
        return matched;
    }

    public static String truncateNotes(String raw) {
        if (raw == null) return "";
        String trimmed = raw.trim();
        if (trimmed.length() <= MAX_NOTES_CHARS) return trimmed;
        int end = MAX_NOTES_CHARS;
        if (Character.isHighSurrogate(trimmed.charAt(end - 1))) {
            end -= 1;
        }
        return trimmed.substring(0, end) + "…";
    }

    public static UpdateInfo selectRelease(
        String rawTag,
        boolean draft,
        boolean prerelease,
        String body,
        String htmlUrl,
        List<AssetEntry> assets,
        String currentVersion
    ) throws IOException {
        if (draft || prerelease) return null;
        String tag = rawTag == null ? "" : rawTag.trim();
        long[] parsed = parseVersion(tag);
        if (parsed == null || !tag.equals("v" + parsed[0] + "." + parsed[1] + "." + parsed[2])) {
            throw new IOException("Release tag is not a valid semver version: " + tag);
        }
        if (!isNewer(tag, currentVersion)) return null;

        String apkName = expectedApkName(tag);
        AssetEntry apk = null;
        AssetEntry sums = null;
        if (assets != null) {
            for (AssetEntry asset : assets) {
                if (apkName.equals(asset.name)) {
                    if (apk != null) throw new IOException("Duplicate APK asset in release " + tag);
                    apk = asset;
                } else if ("SHA256SUMS.txt".equals(asset.name)) {
                    if (sums != null) throw new IOException("Duplicate SHA256SUMS.txt in release " + tag);
                    sums = asset;
                }
            }
        }
        if (apk == null) {
            throw new IOException("Release " + tag + " is missing " + apkName);
        }
        if (sums == null) {
            throw new IOException("Release " + tag + " is missing SHA256SUMS.txt");
        }
        String base = "https://github.com/AshishBytes/MeldHop/releases/download/" + tag + "/";
        if (!apk.downloadUrl.equals(base + apkName) || !sums.downloadUrl.equals(base + "SHA256SUMS.txt")) {
            throw new IOException("Update files must belong to this MeldHop release");
        }
        if (apk.size <= 0 || apk.size > MAX_PAYLOAD_BYTES) {
            throw new IOException("Release APK size is out of allowed bounds");
        }
        validateUpdateUrl(apk.downloadUrl, false);
        validateUpdateUrl(sums.downloadUrl, false);
        String safeHtml = "https://github.com/AshishBytes/MeldHop/releases/tag/" + tag;
        String version = parsed[0] + "." + parsed[1] + "." + parsed[2];
        return new UpdateInfo(
            tag,
            version,
            apkName,
            apk.downloadUrl,
            apk.size,
            sums.downloadUrl,
            truncateNotes(body),
            safeHtml
        );
    }

    public static boolean verifySignerDigests(List<String> signerSha256HexList) {
        if (signerSha256HexList == null || signerSha256HexList.size() != 1) return false;
        String candidate = signerSha256HexList.get(0);
        if (candidate == null) return false;
        return PINNED_CERT_SHA256.equals(candidate.toLowerCase(Locale.ROOT));
    }
}
