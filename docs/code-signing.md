# Code Signing & Binary Verification

This document describes the cryptographic signing status, verification steps, and certificate fingerprints for official MeldHop (formerly NexRelay) releases published on [GitHub Releases](https://github.com/AshishBytes/MeldHop/releases).

## Signing Status by Platform

| Platform | Artifact Pattern | Signing Status | Verification Method |
| --- | --- | --- | --- |
| **Android (arm64-v8a)** | `meldhop-android-<tag>.apk` | **Signed (`v0.2.0+`)** with the pinned release keystore (`RSA-2048` / `SHA256withRSA`) | `apksigner verify --print-certs`, `SHA256SUMS.txt`, GitHub Attestations |
| **Windows (x64 & ARM64)** | `meldhop-windows-*-<tag>-setup.exe`, `meldhop-windows-*-<tag>.zip` | **Unsigned** (no EV/OV Authenticode certificate) | `SHA256SUMS.txt`, `gh attestation verify` |

> [!NOTE]
The original v0.1.0 APK was unsigned. Official APKs since v0.2.0 use a continuous release signer. The public fingerprint below predates this automation change. Independently compare it with a known-good, previously distributed APK and the maintainer's release records before authorizing production. Never learn the expected signer from a candidate build.

## Android Release Certificate Fingerprint

Official signed APKs (`v0.2.0` and later) verify against the following X.509 signing certificate:

- **Owner / Issuer (preserved legacy certificate CN):** `CN=NexRelay Release, O=AshishBytes, C=US`
- **Signature Algorithm:** `SHA256withRSA` (`RSA 2048`)
- **SHA-256 Fingerprint:**
  ```text
  D8:40:C6:B7:4B:30:75:16:08:90:CE:94:0B:D4:13:DE:50:40:BA:E1:D3:51:5A:EF:2A:E3:AD:D4:A1:0B:D9:1A
  ```
- **SHA-1 Fingerprint:**
  ```text
  4E:F1:A9:B9:05:E9:67:19:87:57:C6:17:69:AF:32:EF:BE:2A:D0:25
  ```

### Verifying the Android APK

Before sideloading `meldhop-android-<tag>.apk`, inspect the embedded certificate using Android SDK Build Tools:

```powershell
apksigner verify --print-certs meldhop-android-<tag>.apk
```

Confirm that the printed SHA-256 digest matches `D8:40:C6:B7:4B:30:75:16:08:90:CE:94:0B:D4:13:DE:50:40:BA:E1:D3:51:5A:EF:2A:E3:AD:D4:A1:0B:D9:1A`. Starting in `v0.6.0`, Android uses the `dev.meldhop.app` application ID (earlier `v0.2.0`–`v0.5.1` builds used `dev.nexrelay.sender`, so moving to `v0.6.0` is a fresh install and requires pairing again).

*(Note: Android's APK signing certificate is separate from MeldHop's per-device mTLS identity keys, which are generated locally on each device and wrapped inside Android Keystore / Windows Credential Manager.)*

## Verifying Windows Downloads & Build Provenance

Windows installers and portable executables do not yet carry a commercial Authenticode signature, so Windows Defender SmartScreen may show **Windows protected your PC** on first launch.

Always verify integrity against the release checksums and GitHub build provenance before opening any downloaded executable:

1. **SHA-256 checksums (`SHA256SUMS.txt`):**

   On Windows PowerShell:
   ```powershell
   Get-FileHash meldhop-windows-x64-<tag>-setup.exe -Algorithm SHA256
   Get-Content SHA256SUMS.txt
   ```

   On Linux, macOS, or Git Bash:
   ```bash
   sha256sum -c SHA256SUMS.txt --ignore-missing
   ```

2. **GitHub Build Provenance Attestation:**

   Every `v0.2.0+` release generates SLSA build provenance attestations directly from GitHub Actions (`actions/attest-build-provenance`):

   ```powershell
   gh attestation verify meldhop-windows-x64-<tag>-setup.exe -R AshishBytes/MeldHop
   gh attestation verify meldhop-android-<tag>.apk -R AshishBytes/MeldHop
   ```

## Future Windows Signing Path

Community open-source Windows binaries may adopt trusted code signing (such as SignPath Foundation, Azure Trusted Signing, or an OSS certificate) in a future release once maintainer verification is complete. Until then, `SHA256SUMS.txt` + `gh attestation verify` provide cryptographic proof that binaries match GitHub Actions builds from tagged commits.


## Production trust boundary

The validation step checks the protected tag, repository, push event, main ancestry, local and remote peeled commit, version resources, changelog, published history and prior Android codes. The package job checks again before making the four existing Android signing inputs available to the single production signing step. No build script or Gradle task receives production credentials. The standalone signing script uses a temporary directory and removes its temporary key on exit.

The verifier requires exactly one APK signer, a matching public fingerprint, package identity, embedded versions, alignment and the ARM64 JNI library. Missing, multiple or mismatched certificates block promotion. Test-signed previews check signature integrity while explicitly omitting production continuity. No preview build supplies a production artifact.

Only the publication job receives release write and attestation permissions. It verifies the manifest and attestations against the exact workflow, SHA and tag, creates a draft for an existing tag, then downloads and hashes all six assets. It rechecks draft identity, remote tag and release ordering before promoting the draft. Prereleases cannot become latest. Post-verification is read-only.

## Recovery

1. Freeze further publication. Record the run URL, commit, tag and expected manifest digest. Do not copy secrets or signing output into an issue. Inspect the release and any private draft with authorized read access.
2. Before a draft exists, correct transient infrastructure problems and retry the failed jobs against the unchanged trusted tag only after rechecking the commit and release state. If any source change is needed, use a separately reviewed future version.
3. An interrupted draft blocks a fresh publication. Compare its ID, metadata, every downloaded byte, signer, checksums and attestations with the original run. Leave it unpublished and escalate for an explicit maintainer recovery decision. The automation never adopts, overwrites or deletes an existing draft.
4. If already published, run only read-only checks. Inspect the recovery artifact and job summary, re-download the public assets and verify provenance, tag and stable pointer. A temporary API or catalogue failure calls for another metadata check. A confirmed integrity or identity failure calls for private incident response and a separately versioned correction. Never republish over the old files.
5. On a signer mismatch, stop immediately. Verify the trusted fingerprint and key custody independently. Keep existing production installations intact. A new Android signer cannot silently upgrade them.

See the [release procedure](../CONTRIBUTING.md#release-process) and [automation audit](automation-audit.md).
