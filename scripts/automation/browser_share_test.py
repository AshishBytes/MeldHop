"""Optional local acceptance test. Requires Playwright for Python and Chromium."""
from functools import partial
import hashlib
import os
import tempfile
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Thread

from playwright.sync_api import sync_playwright


class Handler(SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass


def main():
    root = Path(__file__).resolve().parents[2]
    output = root / "target" / "web-checks"
    output.mkdir(parents=True, exist_ok=True)
    server = ThreadingHTTPServer(("127.0.0.1", 0), partial(Handler, directory=str(root / "site")))
    Thread(target=server.serve_forever, daemon=True).start()
    with sync_playwright() as p:
        browser = p.chromium.launch()
        desktop = browser.new_page(viewport={"width": 1280, "height": 800})
        phone = browser.new_page(viewport={"width": 393, "height": 852}, color_scheme="dark")
        errors = []
        for page in [desktop, phone]:
            page.on("pageerror", lambda err: errors.append(str(err)))
            page.set_default_timeout(12000)
            page.goto(f"http://127.0.0.1:{server.server_port}/web.html")
            assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
            page.screenshot(path=output / ("desktop.png" if page == desktop else "phone.png"))
        phone.fill("#invite", "bad")
        phone.click("#join button")
        assert "Invalid" in phone.inner_text("#status")
        desktop.click("#create")
        desktop.wait_for_selector("#out")
        assert desktop.is_visible("#qr")
        invitation = desktop.input_value("#out")
        phone.goto(invitation)
        phone.wait_for_function("document.getElementById('invite').value.startsWith('MH1.')")
        assert "#" not in phone.url
        phone.click("#join button")
        phone.wait_for_selector("#out")
        desktop.fill("#reply", phone.input_value("#out"))
        desktop.click("#finish button[type=submit]")
        for page in [desktop, phone]:
            page.wait_for_selector("#workspace")
        desktop.click("nav [data-page=settings]")
        desktop.click("#updates summary")
        desktop.click("#check")
        desktop.get_by_text("You are up to date", exact=False).wait_for()
        desktop.click("nav [data-page=chat]")
        phone.fill("#message", "https://example.org/hello")
        phone.click("#send")
        desktop.wait_for_selector('#timeline a[href="https://example.org/hello"]')
        desktop.click("#search")
        desktop.fill("#find", "no match")
        assert desktop.is_visible("#empty")
        desktop.fill("#find", "HELLO")
        assert desktop.is_visible("#timeline a")
        desktop.fill("#find", "")
        # Exercise the click without reading or overwriting the user's clipboard.
        desktop.evaluate("""Object.defineProperty(navigator, 'clipboard', {value: {
          writeText: async text => { window.testCopy = text; }
        }})""")
        desktop.click(".copyText")
        desktop.get_by_text("Copied", exact=True).wait_for()
        assert desktop.evaluate("window.testCopy") == "https://example.org/hello"
        from io import BytesIO
        from zipfile import ZipFile
        sample = BytesIO()
        with ZipFile(sample, "w") as archive:
            archive.writestr("sample.bin", bytes(range(256)) * 5000)
        payload = sample.getvalue()
        desktop.set_input_files("#files", [
            {"name": "Archive.zip", "mimeType": "application/octet-stream", "buffer": payload},
            {"name": "Notes.txt", "mimeType": "text/plain", "buffer": b"unused"},
            {"name": "Private.txt", "mimeType": "text/plain", "buffer": b"not shared"},
        ])
        desktop.click("#selection")
        desktop.get_by_role("button", name="Remove Private.txt").click()
        assert desktop.locator("#fileQueue .fileRow").count() == 2
        desktop.get_by_role("button", name="Done").click()
        assert "2 files" in desktop.inner_text("#selection")
        desktop.click("#send")
        phone.click("#accept")
        phone.wait_for_selector("#timeline a[download]")
        phone.click("#reject")
        desktop.locator("#timeline article",has_text="Notes.txt").get_by_text("Declined",exact=False).wait_for()
        with phone.expect_download() as saved:
            phone.click("#timeline a[download]")
        assert Path(saved.value.path()).read_bytes() == payload
        check_save_as(desktop, phone)
        desktop.fill("#message", "The archive and reference notes are ready.")
        desktop.click("#send")
        phone.get_by_text("The archive and reference notes are ready.").wait_for()
        phone.fill("#message", "Got them. Thanks!")
        phone.click("#send")
        desktop.get_by_text("Got them. Thanks!").wait_for()
        phone.screenshot(path=output / "received.png", animations="disabled")
        desktop.screenshot(path=output / "sent.png", full_page=True, animations="disabled")
        phone.click("#filter")
        phone.select_option("#kind", "file")
        phone.click("nav [data-page=files]")
        phone.click("nav [data-page=chat]")
        assert phone.is_visible("#kind") and phone.input_value("#kind") == "file"
        assert phone.locator("#timeline article").count() == 2
        phone.click("#filter")
        assert phone.input_value("#kind") == ""
        if os.environ.get("MELDHOP_BIG_TEST"):
            check_stream(desktop, phone)
        phone.on("dialog", lambda dialog: dialog.accept())
        phone.click("nav [data-page=devices]")
        phone.click("#connect")
        phone.wait_for_function("""async () => {
            const root = await navigator.storage.getDirectory();
            const box = await root.getDirectoryHandle("meldhop-incoming");
            for await (const name of box.keys()) return false;
            return true;
        }""")
        desktop.locator("#leave",has_text="Clear session").wait_for()
        desktop.click("#leave")
        assert not desktop.locator("#timeline article").count()
        # The offline cache contains only UI assets, never session or download data.
        desktop.click("nav [data-page=settings]")
        desktop.wait_for_selector("#offline")
        cached = desktop.evaluate("""async () => {
            const keys = await caches.keys();
            const cache = await caches.open(keys.find(key => key.startsWith('meldhop-web-')));
            return (await cache.keys()).map(r => new URL(r.url).pathname).sort();
        }""")
        assert cached == ["/fonts/Geist_400Regular.ttf", "/fonts/Geist_600SemiBold.ttf", "/mark.svg", "/screen.js", "/temporary.js", "/transfer.js", "/vendor/qrcode.js", "/web.css", "/web.html", "/web.js", "/workspace.js"]
        desktop.context.set_offline(True)
        desktop.reload()
        desktop.wait_for_selector("#create")
        desktop.click("nav [data-page=settings]")
        desktop.click("#updates summary")
        desktop.click("#check")
        desktop.get_by_text("Unable to check right now", exact=False).wait_for()
        assert not desktop.locator("#timeline article").count()
        desktop.context.set_offline(False)
        # A downloaded copy should work without a server and never expose a local path.
        desktop.goto((root / "site/web.html").as_uri())
        desktop.click("#create")
        desktop.wait_for_selector("#out")
        assert desktop.input_value("#out").startswith("MH1.")
        assert desktop.inner_text("#copy") == "Copy code"
        phone.goto((root / "site/web.html").as_uri())
        phone.fill("#invite", desktop.input_value("#out"))
        phone.click("#join button")
        phone.wait_for_selector("#out")
        desktop.fill("#reply", phone.input_value("#out"))
        desktop.click("#finish button[type=submit]")
        desktop.wait_for_selector("#workspace")
        phone.wait_for_selector("#workspace")
        # Chromium blocks the private file system on file: pages. Force that
        # condition even on builds that support local file storage.
        phone.evaluate("""() => {
            navigator.storage.getDirectory = async () => { throw new DOMException('Denied', 'SecurityError'); };
        }""")
        if os.environ.get("MELDHOP_BIG_TEST"):
            check_stream(desktop, phone)
        else:
            desktop.set_input_files("#files", {"name":"local.txt","mimeType":"text/plain","buffer":b"local test"})
            desktop.click("#send")
            phone.click("#accept")
            with phone.expect_download() as received:
                phone.click("#timeline a[download]")
            assert Path(received.value.path()).read_bytes() == b"local test"
        phone.click("nav [data-page=devices]")
        phone.click("#connect")
        phone.wait_for_function("""async () =>
            !(await indexedDB.databases()).some(db => db.name.startsWith('meldhop-incoming-'))""")
        print("PASS · downloaded copy transfer and temporary database cleanup", flush=True)
        check_downloads(desktop, server.server_port)
        check_portal(phone, server.server_port, root, output)
        assert not errors, errors
        browser.close()
    server.shutdown()
    print("PASS · two browsers, invitation, search, copy, file integrity, decline, disconnect, offline reload, local file, releases and portal")


def check_save_as(sender, receiver):
    # Substitute a sandboxed destination for the OS picker, keeping real disk writes.
    receiver.evaluate("""() => {
        window.showSaveFilePicker = async () => {
            if (!window.pickerAttempted) {
                window.pickerAttempted = true;
                throw new DOMException('Cancelled', 'AbortError');
            }
            const root = await navigator.storage.getDirectory();
            return root.getFileHandle('local-save', {create:true});
        };
    }""")
    receiver.click('[data-section="history"]')
    sender.set_input_files("#files", {"name":"direct.txt", "mimeType":"text/plain", "buffer":b"save to disk"})
    sender.click("#send")
    receiver.click("#saveAs")
    assert receiver.is_visible("#offer")
    receiver.click("#saveAs")
    sender.locator("#timeline article", has_text="direct.txt").get_by_text("Saved", exact=False).wait_for()
    assert "direct.txt" in receiver.locator("#timeline article").first.inner_text()
    assert receiver.evaluate("""async () => {
        const root = await navigator.storage.getDirectory();
        const handle = await root.getFileHandle('local-save');
        return (await handle.getFile()).text();
    }""") == "save to disk"
    receiver.click('[data-section="chat"]')
    print("PASS · review attachments, cancel picker, save to disk, newest first in History", flush=True)


def check_stream(sender, receiver):
    with tempfile.TemporaryDirectory() as tmp:
        source = Path(tmp) / "large.bin"
        with source.open("wb") as stream:
            for _ in range(132):
                stream.write(bytes(range(256)) * 4096)
            stream.write(b"unaligned tail")
        sender.set_input_files("#files", source)
        sender.click("#send")
        receiver.click("#accept")
        link = receiver.locator("#timeline a[download]", has_text=source.name)
        link.wait_for(timeout=180000)
        with receiver.expect_download() as got:
            link.click()
        with source.open("rb") as expected, Path(got.value.path()).open("rb") as actual:
            assert hashlib.file_digest(expected, "sha256").digest() == hashlib.file_digest(actual, "sha256").digest()
        print("PASS ·", source.stat().st_size, "bytes streamed and verified", flush=True)
        sender.set_input_files("#files", source)
        sender.click("#send")
        receiver.click("#accept")
        receiver.click("#cancelTransfer")
        sender.locator("#timeline article",has_text="Stopped").wait_for()
        assert link.count() == 1
        sender.set_input_files("#files", {"name":"empty.txt","mimeType":"text/plain","buffer":b""})
        sender.click("#send")
        receiver.click("#accept")
        receiver.locator("#timeline a[download]",has_text="empty.txt").wait_for()
        print("PASS · cancellation and subsequent zero-byte transfer", flush=True)


def check_downloads(page, port):
    tag = "v9.8.7"
    base = "https://github.com/AshishBytes/MeldHop/releases"
    names = ["SHA256SUMS.txt", f"meldhop-android-{tag}.apk"]
    names += [f"meldhop-windows-{arch}-{tag}{suffix}" for arch in ["x64", "arm64"]
              for suffix in [".zip", "-setup.exe"]]
    release = {"draft": False, "prerelease": False, "tag_name": tag, "assets": [
        {"name": name, "size": 120, "state": "uploaded",
         "browser_download_url": f"{base}/download/{tag}/{name}"} for name in names
    ]}
    page.route("https://**/*", lambda route: route.abort())
    page.route("https://api.github.com/**", lambda route: route.fulfill(
        json=release if route.request.url.endswith("/latest") else []))
    page.goto(f"http://127.0.0.1:{port}/index.html")
    page.get_by_text("Latest stable release", exact=False).wait_for()
    assert page.get_attribute("#release-notes", "href") == f"{base}/tag/{tag}"
    assert page.get_attribute("[data-asset=apk]", "href").endswith(".apk")
    release["assets"].pop()
    page.click("#refresh-releases")
    page.get_by_text("Direct downloads unavailable", exact=False).wait_for()
    assert all(a.get_attribute("href") == base for a in page.locator("[data-asset]").all())


def check_portal(page, port, root, output):
    # Render the actual shared assets with test-only loopback responses.
    portal = root / "apps/web/portal"
    panel = (portal / "upload.html").read_text(encoding="utf-8")
    panel = panel.replace("{{note}}", "/note").replace("{{upload}}", "/upload?name=")
    shell = (portal / "shell.html").read_text(encoding="utf-8")
    content = '<h1>Shared with you</h1><div class="file host-text">https://example.org/a</div>'
    doc = shell.replace("{{version}}", "test").replace("{{title}}", "Test").replace("{{body}}", content + panel)
    page.route("**/portal", lambda route: route.fulfill(content_type="text/html", body=doc))
    uploads = []

    def upload(route):
        uploads.append(route.request.post_data_buffer)
        route.fulfill(body="OK")

    page.route("**/upload?*", upload)
    page.route("**/note", lambda route: route.fulfill(headers={"X-MeldHop-Accepted": "note"}, body="OK"))
    page.goto(f"http://127.0.0.1:{port}/portal")
    assert page.get_attribute(".host-text a", "href") == "https://example.org/a"
    data = [b"one", b"two"]
    page.set_input_files("#files", [
        {"name": f"{i}.txt", "mimeType": "text/plain", "buffer": body} for i, body in enumerate(data)
    ])
    assert not uploads
    page.screenshot(path=output / "portal.png")
    page.click("#send")
    page.get_by_text("Received by host", exact=False).wait_for()
    assert uploads == data
    page.fill("#note", "Reply with a link")
    page.click("#message button")
    page.get_by_text("Message received by host").wait_for()
    assert not page.input_value("#note")


if __name__ == "__main__":
    main()
