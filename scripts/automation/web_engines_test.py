"""Local browser-engine matrix. Set MELDHOP_BROWSERS to installed Playwright engines."""
import os
from functools import partial
from http.server import ThreadingHTTPServer
from pathlib import Path
from threading import Thread

from playwright.sync_api import expect, sync_playwright
from browser_share_test import Handler


def check(browser, url, name):
    desktop = browser.new_page(viewport={"width": 1280, "height": 800}, color_scheme="dark")
    phone = browser.new_page(viewport={"width": 360, "height": 760})
    errors = []
    for page in [desktop, phone]:
        page.on("pageerror", lambda error: errors.append(str(error)))
        page.set_default_timeout(12000)
        page.goto(url)
        for dest in ["files", "devices", "settings", "chat"]:
            page.click(f"nav [data-page={dest}]")
            assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
            assert page.evaluate("document.querySelector('#content').scrollWidth <= document.querySelector('#content').clientWidth")
        page.click("nav [data-page=settings]")
        page.fill("#preferences", "android download")
        assert page.is_visible("#check")
        assert not page.is_visible("#mode")
        page.fill("#preferences", "nothing matches this")
        page.wait_for_selector("#noSettings")
        page.fill("#preferences", "")
        page.click("#finder")
        page.fill("#lookup", "saved")
        page.press("#lookup", "Enter")
        page.fill("#message", "Private note")
        page.click("#send")
        page.reload()
        page.click("#bookmarks" if page == phone else ".chats [data-page=saved]")
        page.get_by_text("Private note").wait_for()
        page.click("nav [data-page=chat]")
    desktop.set_viewport_size({"width": 820, "height": 800})
    width = desktop.locator("aside").bounding_box()["width"]
    desktop.click("#collapse")
    assert desktop.locator("aside").bounding_box()["width"] > width
    desktop.click("#collapse")
    desktop.set_viewport_size({"width": 1280, "height": 800})
    print(name, "navigation, settings search, saved messages, tablet and phone layout passed", flush=True)
    assert not errors, errors
    desktop.click("#create")
    if name == "webkit" and not desktop.evaluate("!!window.RTCPeerConnection"):
        desktop.get_by_text("This browser needs WebRTC support.", exact=False).wait_for()
        print("WebKit lacks WebRTC here. Fallback verified, transfer skipped.", flush=True)
        return
    desktop.wait_for_selector("#out")
    phone.goto(desktop.input_value("#out"))
    phone.click("#join button")
    phone.wait_for_selector("#out")
    desktop.fill("#reply", phone.input_value("#out"))
    desktop.click("#finish button[type=submit]")
    desktop.wait_for_selector("#workspace")
    phone.wait_for_selector("#workspace")
    desktop.click("#mini")
    desktop.wait_for_selector("#miniRestore")
    desktop.click("#miniRestore")
    payload = bytes(range(256)) * 3072
    phone.set_input_files("#files", {"name":"browser.bin","mimeType":"application/octet-stream","buffer":payload})
    phone.click("#send")
    desktop.click("#accept")
    desktop.wait_for_selector("#timeline a[download]")
    desktop.click("nav [data-page=files]")
    with desktop.expect_download() as download:
        desktop.click("#fileList a[download]")
    assert Path(download.value.path()).read_bytes() == payload
    print(name, "peer connection and file download passed", flush=True)
    if name == "chromium":
        # A generated test pattern replaces the browser's screen picker. No host screen capture.
        desktop.evaluate("""() => {
            const pattern = document.createElement("canvas");
            window.pattern = pattern;
            setInterval(() => pattern.getContext("2d").fillRect(0,0,90,90), 150);
            navigator.mediaDevices.getDisplayMedia = async () => pattern.captureStream(8);
        }""")
        desktop.click("nav [data-page=devices]")
        desktop.click("#display")
        phone.click("#viewScreen")
        expect(phone.locator("#remote")).not_to_have_js_property("videoWidth", 0, timeout=12000)
        desktop.click("#stopScreen")
        phone.wait_for_selector("#viewer", state="hidden")
        print(name, "test-pattern screen sharing and local stop passed", flush=True)
    assert not errors, errors


def main():
    site = Path(__file__).resolve().parents[2] / "site"
    server = ThreadingHTTPServer(("127.0.0.1", 0), partial(Handler, directory=str(site)))
    Thread(target=server.serve_forever, daemon=True).start()
    failures = []
    with sync_playwright() as p:
        for name in os.getenv("MELDHOP_BROWSERS", "chromium firefox webkit").split():
            browser = None
            try:
                browser = getattr(p, name).launch()
                check(browser, f"http://127.0.0.1:{server.server_port}/web.html", name)
            except Exception as error:
                failures.append(name)
                print(name, str(error)[:390], flush=True)
                if browser:
                    for ctx in browser.contexts:
                        for page in ctx.pages:
                            print(page.locator("#status").text_content(timeout=500), page.locator("#activity").text_content(timeout=500))
            finally:
                if browser:
                    browser.close()
    server.shutdown()
    assert not failures, failures


if __name__ == "__main__":
    main()
