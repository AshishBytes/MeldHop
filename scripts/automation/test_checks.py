import contextlib
import io
import unittest
from unittest.mock import patch

from checks import aggregate, changed, classify, live, validate_product
from nightly import selection
from release import REPO
from test_release import entry


class CheckTests(unittest.TestCase):
    def test_paths(self):
        for path in ("README.md", "docs/readme/screen.png", "site/index.html"):
            self.assertFalse(any(classify([path]).values()))
        for path in ("Cargo.toml", "Cargo.lock", "apps/android/native/Cargo.toml", "crates/transfer/src/lib.rs",
                     ".cargo/config.toml", "assets/fonts/foo", "scripts/automation/windows.ps1",
                     ".github/workflows/ci.yml", ".github/workflows/release.yml", "unknown"):
            self.assertTrue(all(classify([path]).values()), path)
        self.assertEqual(classify(["apps/desktop/src/app.rs", "docs/renamed.md"]), dict(windows=True, android=False))
        self.assertEqual(classify(["apps/android/app/build.gradle"]), dict(windows=False, android=True))
        self.assertTrue(all(changed("push", {}).values()))
        with patch("checks.run", return_value="a" * 40), patch("checks.subprocess.check_output", return_value=b"docs/new.md\0Cargo.lock\0"):
            for fork in [True, False]:
                self.assertTrue(all(changed("pull_request", {"pull_request": {"base": {"sha": "a"*40},
                    "head": {"sha": "b"*40, "repo": {"fork": fork}}}}).values()))

    def test_results(self):
        needs = {job: dict(result="success") for job in ("changes", "quality", "windows", "android")}
        needs["changes"]["outputs"] = dict(windows="true", android="false")
        needs["android"]["result"] = "skipped"
        with contextlib.redirect_stdout(io.StringIO()):
            aggregate(needs)
            for bad in ["skipped", "failure", "cancelled", "neutral"]:
                self.assertRaises(ValueError, aggregate, {**needs, "windows": {"result": bad}})
            self.assertRaises(ValueError, aggregate, {**needs, "android": {"result": "success"}})
            self.assertRaises(ValueError, aggregate, {**needs, "changes": {"result": "failure", "outputs": {}}})

    def test_nightly(self):
        self.assertTrue(selection("b", "a", set(), ["apps/android/a.kt"]))
        self.assertFalse(selection("b", "a", set(), ["docs/build.md"]))
        self.assertFalse(selection("b", "a", {"b"}, ["crates/a.rs"]))
        self.assertFalse(selection("a", "a", set(), ["crates/a.rs"]))

    def test_catalogue(self):
        tag = "v4.0.0"
        latest = entry(tag)
        for a in latest["assets"]:
            a["browser_download_url"] = f"https://github.com/{REPO}/releases/download/{tag}/{a['name']}"
        live([latest, entry("v4.1.0-beta.1")], latest)
        self.assertRaises(ValueError, live, [latest, entry("v5.0.0")], latest)
        latest["assets"][0]["browser_download_url"] = "https://example.invalid"
        self.assertRaises(ValueError, live, [latest], latest)
        self.assertRaises(ValueError, validate_product, {"name": "Other"})
