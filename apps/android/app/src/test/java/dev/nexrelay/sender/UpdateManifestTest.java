package dev.nexrelay.sender;

import java.io.IOException;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;

public final class UpdateManifestTest {
    private static void expectIo(IoRunnable r, String label) {
        try {
            r.run();
        } catch (IOException ex) {
            return;
        }
        throw new AssertionError("Expected IOException: " + label);
    }

    private interface IoRunnable {
        void run() throws IOException;
    }

    @org.junit.Test
    public void runChecks() throws Exception {
        main(new String[0]);
    }

    public static void main(String[] args) throws Exception {
        // Semver parsing and strict ordering
        if (!Arrays.equals(UpdateManifest.parseVersion("v0.3.2"), new long[]{0, 3, 2})) {
            throw new AssertionError("parseVersion failed");
        }
        if (UpdateManifest.parseVersion("0.3.2-rc.1") != null
            || UpdateManifest.parseVersion("v0.3") != null
            || UpdateManifest.parseVersion("v0.3.2+build") != null) {
            throw new AssertionError("invalid version accepted");
        }
        if (!UpdateManifest.isNewer("v0.3.3", "0.3.2")
            || !UpdateManifest.isNewer("v0.10.0", "0.9.9")
            || UpdateManifest.isNewer("v0.3.2", "0.3.2")
            || UpdateManifest.isNewer("v0.3.1", "0.3.2")
            || UpdateManifest.isNewer("v0.4.0-beta.1", "0.3.2")) {
            throw new AssertionError("version comparison failed");
        }

        // Host allowlist and HTTPS validation
        if (!UpdateManifest.isAllowedHost("api.github.com", true)
            || UpdateManifest.isAllowedHost("github.com", true)
            || !UpdateManifest.isAllowedHost("release-assets.githubusercontent.com", false)
            || UpdateManifest.isAllowedHost("githubusercontent.com", false)
            || UpdateManifest.isAllowedHost("evilgithub.com", false)
            || UpdateManifest.isAllowedHost("github.com.evil.test", false)) {
            throw new AssertionError("host allowlist mismatch");
        }
        UpdateManifest.validateUpdateUrl(UpdateManifest.RELEASES_LATEST_URL, true);
        expectIo(() -> UpdateManifest.validateUpdateUrl("http://api.github.com/x", true), "http");
        expectIo(() -> UpdateManifest.validateUpdateUrl("https://api.github.com:8443/x", true), "port");
        expectIo(() -> UpdateManifest.validateUpdateUrl("https://user@github.com/x", false), "userinfo");

        // SHA256SUMS.txt parsing & rejections
        String digest = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        String other = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        String sums = digest + "  meldhop-android-v0.3.3.apk\n"
            + other + "  meldhop-windows-x64-v0.3.3-setup.exe\n";
        if (!digest.equals(UpdateManifest.parseSha256Sums(sums, "meldhop-android-v0.3.3.apk"))) {
            throw new AssertionError("valid checksum rejected");
        }
        expectIo(() -> UpdateManifest.parseSha256Sums(sums, "missing.apk"), "missing");
        expectIo(() -> UpdateManifest.parseSha256Sums(sums + other + "  meldhop-android-v0.3.3.apk\n", "meldhop-android-v0.3.3.apk"), "dup");
        expectIo(() -> UpdateManifest.parseSha256Sums("bad  a.apk\n", "a.apk"), "malformed");
        expectIo(() -> UpdateManifest.parseSha256Sums(digest + "  ../a.apk\n", "a.apk"), "traversal");

        // Release filtering and asset validation
        List<UpdateManifest.AssetEntry> assets = Arrays.asList(
            new UpdateManifest.AssetEntry(
                "meldhop-android-v0.3.3.apk",
                "https://github.com/AshishBytes/MeldHop/releases/download/v0.3.3/meldhop-android-v0.3.3.apk",
                12345L
            ),
            new UpdateManifest.AssetEntry(
                "SHA256SUMS.txt",
                "https://github.com/AshishBytes/MeldHop/releases/download/v0.3.3/SHA256SUMS.txt",
                128L
            )
        );
        if (UpdateManifest.selectRelease("v0.3.3", true, false, "notes", "", assets, "0.3.2") != null) {
            throw new AssertionError("draft accepted");
        }
        if (UpdateManifest.selectRelease("v0.3.3", false, true, "notes", "", assets, "0.3.2") != null) {
            throw new AssertionError("prerelease accepted");
        }
        if (UpdateManifest.selectRelease("v0.3.2", false, false, "notes", "", assets, "0.3.2") != null) {
            throw new AssertionError("equal version accepted");
        }
        UpdateManifest.UpdateInfo info = UpdateManifest.selectRelease("v0.3.3", false, false, "Release notes", "https://github.com/AshishBytes/MeldHop/releases/tag/v0.3.3", assets, "0.3.2");
        if (info == null || !"0.3.3".equals(info.version)) {
            throw new AssertionError("valid update rejected");
        }

        List<UpdateManifest.AssetEntry> mixed = Arrays.asList(
            assets.get(0), new UpdateManifest.AssetEntry("SHA256SUMS.txt",
                "https://github.com/AshishBytes/MeldHop/releases/download/v0.3.2/SHA256SUMS.txt", 128L));
        expectIo(() -> UpdateManifest.selectRelease("v0.3.3", false, false, "", "", mixed, "0.3.2"),
            "checksums from a different release");
        // Redirect status check
        if (!UpdateManifest.isRedirectStatus(302) || UpdateManifest.isRedirectStatus(200)) {
            throw new AssertionError("redirect check mismatch");
        }

        // Single pinned production signer enforcement
        if (!UpdateManifest.verifySignerDigests(Collections.singletonList(UpdateManifest.PINNED_CERT_SHA256))) {
            throw new AssertionError("pinned signer rejected");
        }
        if (UpdateManifest.verifySignerDigests(Collections.singletonList(other))
            || UpdateManifest.verifySignerDigests(Arrays.asList(UpdateManifest.PINNED_CERT_SHA256, other))
            || UpdateManifest.verifySignerDigests(Collections.emptyList())) {
            throw new AssertionError("invalid signer accepted");
        }

        expectIo(() -> UpdateManifest.expectedApkName("0.3.3"), "missing v prefix");

        System.out.println("Passed: UpdateManifest semver, host allowlist, redirects, SHA256SUMS, filtering and signer pin");
    }
}
