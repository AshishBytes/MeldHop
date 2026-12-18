# MeldHop v0.3.0

Customize your workspace on Windows and Android, with fixes for folder access, remote sessions and download links.

| Platform | Download |
| --- | --- |
| Android 7+ | [ARM64](https://github.com/AshishBytes/MeldHop/releases/download/v0.3.0/meldhop-android-v0.3.0.apk) |
| Windows x64 | [Installer](https://github.com/AshishBytes/MeldHop/releases/download/v0.3.0/meldhop-windows-x64-v0.3.0-setup.exe) |
| Windows x64 | [Portable](https://github.com/AshishBytes/MeldHop/releases/download/v0.3.0/meldhop-windows-x64-v0.3.0.zip) |
| Windows ARM64 | [Installer](https://github.com/AshishBytes/MeldHop/releases/download/v0.3.0/meldhop-windows-arm64-v0.3.0-setup.exe) |
| Windows ARM64 | [Portable](https://github.com/AshishBytes/MeldHop/releases/download/v0.3.0/meldhop-windows-arm64-v0.3.0.zip) |
| All platforms | [SHA-256](https://github.com/AshishBytes/MeldHop/releases/download/v0.3.0/SHA256SUMS.txt) |

## Highlights

### Changed

- Windows and Android now share four destinations and local appearance settings. Open Devices for Remote control.
- Choose System, Light or Dark, six preset accents or a custom color, and save up to five themes. Both apps bundle Geist, Space Grotesk and Space Mono.
- MeldHop now appears in the Meld catalogue. The website includes an interactive preview.

### Fixed

- Revoking folder access clears stale listings. Ending a remote session discards late preview frames.
- Improved reachability checks, download link validation, denied-file error messages and recovery during legacy migration.
- Windows retries local UDP address conflicts and includes desktop file version metadata.

### Known Issues

- Windows builds are unsigned. SmartScreen may warn on launch.
- Android limits background clipboard access. Remote functions depend on platform permissions.

## Install or upgrade

Choose the installer for your Windows CPU or unzip the portable package into a writable folder. Keep the portable `data` folder when upgrading. Windows binaries are unsigned and SmartScreen may warn. Verify the download first.

Android needs an ARM64 device. Allow installation from the chosen source only for this install. Keep the same signing certificate and a higher version code for in-place upgrades. Uninstalling clears local data.

<details><summary>Verify checksums and build provenance</summary>

Compare the downloaded file’s hash with its entry in `SHA256SUMS.txt`.

```powershell
Get-FileHash meldhop-windows-x64-v0.3.0-setup.exe -Algorithm SHA256
gh attestation verify meldhop-windows-x64-v0.3.0-setup.exe -R AshishBytes/MeldHop
apksigner verify --print-certs meldhop-android-v0.3.0.apk
```

[Signing and verification](https://github.com/AshishBytes/MeldHop/blob/v0.3.0/docs/code-signing.md)

</details>

Thanks to Ashish Singh.

[Full changelog](https://github.com/AshishBytes/MeldHop/compare/v0.3.0-beta...v0.3.0)
