"""Exercise the Windows portal with the loopback-only live_phone_portal Rust test."""
from pathlib import Path
import os
import time
import sys
from playwright.sync_api import sync_playwright, expect


def run(url, folder):
    output = Path("target/web-checks")
    output.mkdir(parents=True, exist_ok=True)
    errors = []
    with sync_playwright() as playwright:
        firefox = os.environ.get("MELDHOP_PORTAL_BROWSER") == "firefox"
        browser = (playwright.firefox if firefox else playwright.chromium).launch()
        suffix = "-firefox" if firefox else ""
        page = browser.new_page(viewport={"width": 393, "height": 852}, has_touch=True,
                                color_scheme="dark" if firefox else "light", is_mobile=not firefox)
        page.set_default_timeout(12000)
        # A private LAN HTTP page lacks secure-context-only browser APIs.
        page.add_init_script("""Object.defineProperty(navigator, 'locks', {value:undefined});
            Object.defineProperty(crypto, 'randomUUID', {value:undefined});""")
        page.on("pageerror", lambda error: errors.append(str(error)))
        page.on("dialog", lambda dialog: dialog.accept())
        page.goto(url)
        page.get_by_role("button", name="Request access").click()
        page.wait_for_selector("#pages")
        page.set_input_files("#files", {"name":"from-phone.txt","mimeType":"text/plain","buffer":b"to PC"})
        page.click("#send")
        expect(page.locator("#status")).to_contain_text("Received by host")
        page.fill("#note", "https://example.org/test")
        page.click("#message button")
        expect(page.locator("#result")).to_contain_text("Message received")
        page.click("[data-view=browse]")
        expect(page.locator("#entries")).to_contain_text("Samples.bin")
        page.fill("#query", "notes")
        assert page.locator("#entries a").count() == 0
        page.fill("#query", "")
        with page.expect_download() as download:
            page.locator("#entries a").click()
        assert Path(download.value.path()).read_bytes() == bytes([63])*900001
        page.locator("#entries button").click()
        expect(page.locator("#entries")).to_contain_text("Report.txt")
        page.click("#sync")
        expect(page.locator("#syncStatus")).to_contain_text("Up to date")
        # Wait for the download and verify its bytes. Firefox may keep a
        # navigation pending indefinitely for a blob: download.
        with page.expect_download() as first:
            page.locator("#copies a").click(no_wait_after=True)
        assert Path(first.value.path()).read_bytes() == b"First draft"
        page.click("[data-view=exchange]")
        source = folder / "Project files/Notes"
        (source / "Report.txt").write_bytes(b"Updated report")
        # Exercise multi-chunk copies and optionally exceed the former web limit.
        photo_size = 68 * 1024 * 1024 + 1 if os.environ.get("MELDHOP_BIG_TEST") else 1200001
        with (source / "Photo.bin").open("wb") as photo:
            for offset in range(0, photo_size, 1024 * 1024):
                photo.write(bytes([81]) * min(photo_size - offset, 1024 * 1024))
        # Let automatic polling pick up actual new and modified bytes while
        # the user is on another portal tab.
        expect(page.locator("#copies a")).to_have_count(2, timeout=60000)
        expect(page.locator("#now")).to_be_enabled()
        page.click("[data-view=browse]")
        with page.expect_download() as updated:
            page.locator("#copies a",has_text="Report.txt").click(no_wait_after=True)
        assert Path(updated.value.path()).read_bytes() == b"Updated report"
        with page.expect_download() as photo:
            page.locator("#copies a",has_text="Photo.bin").click(no_wait_after=True)
        received = Path(photo.value.path())
        assert received.stat().st_size == photo_size
        with received.open("rb") as stream:
            while chunk := stream.read(1024 * 1024):
                assert chunk == bytes([81]) * len(chunk)
        print(f"PASS · verified {photo_size} bytes of the new synced file", flush=True)
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        page.screenshot(path=output/f"pc-folder{suffix}.png",full_page=True)
        page.click("#sync")
        expect(page.locator("#syncStatus")).to_contain_text("Paused")
        (source / "Report.txt").unlink()
        (source / "New.txt").write_bytes(b"New")
        page.click("#sync")
        expect(page.locator("#copies a")).to_have_count(3)
        page.click("#forget")
        expect(page.locator("#copies a")).to_have_count(0)
        page.wait_for_function("""async () => !indexedDB.databases ||
            !(await indexedDB.databases()).some(db => db.name.startsWith('meldhop-incoming-'))""")
        page.click("[data-view=remote]")
        page.click("#requestMedia")
        page.wait_for_selector("#keys")
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        page.screenshot(path=output/f"pc-remote{suffix}.png")
        page.click("[data-action=play]")
        expect(page.locator("#remoteStatus")).to_contain_text("Sent")
        page.click("#endMedia")
        assert not page.is_visible("#keys")
        (folder / "revoke").touch()
        deadline = time.monotonic() + 4
        while not (folder / "revoked").exists():
            assert time.monotonic() < deadline
            time.sleep(0.02)
        page.click("[data-view=browse]")
        # A second refresh proves that an old approved browser cannot relist.
        page.click("#refresh")
        expect(page.locator("#listingStatus")).to_contain_text("unavailable")
        assert not errors, errors
        browser.close()
    print("PASS · share, upload, URL, browse, download, changed files, resume, remote, revoke")


if __name__ == "__main__":
    # No private link in process arguments or test logs.
    link = sys.stdin.readline().strip()
    assert link.startswith("http://127.0.0.1:")
    run(link, Path(sys.argv[1]))
