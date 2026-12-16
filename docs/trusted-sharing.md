# Verify Android sharing on a physical hotspot

1. Build Windows and the Android debug APK as described in the README. Install the APK on the Nord with ADB. Open the Windows Workspace and NexRelay on Android. Join Windows to the Nord’s hotspot.
2. On Windows, find the Wi-Fi IPv4 address with `ipconfig`. In Workspace select **Add device**, enter that address and select **Show pairing QR**. Android **Add device** scans it. Tap **Pair** on Android, then approve the Nord in Workspace. Verify both devices show their saved peer.
3. Quit and reopen the Windows app. Force-stop and reopen NexRelay on Android. Turn off mobile data and USB tethering while leaving the Wi-Fi hotspot active. Disconnect Ethernet and any other upstream. Check that Windows still has its hotspot address and that neither device can load an uncached web page. USB may remain attached for ADB diagnostics.
4. Take a screenshot on the Nord. In its screenshot preview or Gallery, choose **Share → NexRelay**. Review the preview, select **My PC** and tap **Send**. Android should report delivery after Windows stores the item.
5. In Workspace verify the screenshot name, sender and local receipt time. Open it and compare to the original. Restart Windows again and confirm the entry persists. Repeat with a PDF and an HTTP(S) link. Use **Copy** on the link to verify the original text.
6. To check address changes, reconnect both devices on a different local network with peer traffic and multicast enabled. Send again using **My PC**. For a negative check, forget the Nord in Windows and confirm the old Android record can no longer send.

The discovery service uses multicast DNS on UDP 5353 and the trusted QUIC listener uses UDP 46272. The QR advertises an ephemeral UDP port for initial approval. Allow the Windows executable on the test network if the firewall prompts. Networks that isolate clients or block multicast can prevent discovery.

## Trust and receipt

The QR secret and certificate pin authorize a short-lived enrollment session. The Android confirmation and Windows approval precede persistence of the trusted peer. Android wraps the Rust identity and peer records with an Android Keystore AES-GCM key. Windows stores identity and peer records in Credential Manager. Either device can forget its peer locally. If pairing is interrupted after one device saves trust, forget the partial pairing before trying again.

Subsequent sessions use mDNS as an address hint and mutual TLS to check the stored peer certificates. Pairing and trusted sharing have distinct ALPN values. File bodies use the existing bounded length, SHA-256, FIN, and no-clobber publication checks. The inbox commits metadata before sending the storage receipt. Display filenames are stored in SQLite. Received file paths are chosen locally under unique directories. The Share target accepts text and single or multiple file shares. Verify the multi-file path independently on a physical device.

## Phase 10 acceptance on disposable data

1. Share two distinct files from Gallery. Remove and re-add one in preview, then check both names, receipts and independent hashes after restart. Drop a 2.4 MB PDF into the actual Windows composer, press Send and check Android Open and Save.
2. Switch between two enrolled PCs. Grant each phone category alone and verify the other categories stay empty. Revoke during a preview, switch peers and forget one. Use synthetic notifications only.
3. Use a disposable SAF folder. Enable the Windows schedule. Change equal-length files on both ends, repeat after restart, pause and revoke write access. Verify originals, numbered copies and safe trash. Restore permissions and check the next scan.
4. Pause a direct HTTPS download, send the prefix, then resume on the other device. Repeat in reverse. Compare final hashes, change the ETag and deny Range. Use a reachable test origin. Keep this check separate from internet-disabled sharing.
5. Test session denial, accepted text, unsupported commands, focus loss and local disconnect. Use test doubles for power commands. Check clipboard echo prevention, offline queue drain, manual IP and network switching.
6. Keep live captures separate from `target/visual-fixtures/fixture-W*.png`. Those images use generated history, a synthetic peer and staged examples. They cannot establish successful pairing, storage or delivery.
