import contextlib
import io
import json
from pathlib import Path
import unittest
from unittest.mock import patch

from checks import aggregate, changed, classify, live, validate_product
from nightly import plan, selection
from release import REPO
from test_release import entry


class CheckTests(unittest.TestCase):
    def test_paths(self):
        for path in ("README.md", "docs/readme/screen.png", "site/index.html",
                     ".github/workflows/codeql.yml", ".github/workflows/release-pr.yml",
                     ".github/workflows/actions.lock"):
            self.assertFalse(any(classify([path]).values()), path)
        for path in ("Cargo.toml", "Cargo.lock", "apps/android/native/Cargo.toml", "crates/transfer/src/lib.rs",
                     "build.rs", ".cargo/config.toml", "assets/fonts/foo",
                     ".github/workflows/ci.yml", ".github/workflows/release.yml", "unknown"):
            self.assertTrue(all(classify([path]).values()), path)
        self.assertEqual(classify(["apps/desktop/src/app.rs", "docs/renamed.md"]), dict(windows=True, android=False))
        self.assertEqual(classify(["apps/android/app/build.gradle"]), dict(windows=False, android=True))
        self.assertTrue(all(changed("push", {}).values()))
        with patch("checks.run", return_value="a" * 40), patch("checks.subprocess.check_output", return_value=b"docs/new.md\0Cargo.lock\0"):
            for fork in [True, False]:
                self.assertTrue(all(changed("pull_request", {"pull_request": {"base": {"sha": "a"*40},
                    "head": {"sha": "b"*40, "repo": {"fork": fork}}}}).values()))

    def test_script_routing(self):
        self.assertEqual(classify(["scripts/automation/windows.ps1"]), dict(windows=True, android=False))
        for path in ("scripts/automation/android.sh", "scripts/automation/test_reports.py"):
            self.assertEqual(classify([path]), dict(windows=False, android=True), path)
        for path in (
            "scripts/check-links.ps1",
            "scripts/check-beta-capture.ps1",
            "scripts/test-beta-capture.ps1",
            "scripts/run-hotspot-test.ps1",
            "scripts/test-hotspot.ps1",
            "scripts/automation/browser_share_test.py",
            "scripts/automation/bundle.py",
            "scripts/automation/check_labeler.py",
            "scripts/automation/checks.py",
            "scripts/automation/delivery.py",
            "scripts/automation/downloads.test.cjs",
            "scripts/automation/labels.py",
            "scripts/automation/nightly.py",
            "scripts/automation/release.py",
            "scripts/automation/release_pr.py",
            "scripts/automation/test_check_labeler.py",
            "scripts/automation/test_checks.py",
            "scripts/automation/test_labels.py",
            "scripts/automation/test_release.py",
            "scripts/automation/test_release_pr.py",
            "scripts/automation/web_engines_test.py",
        ):
            self.assertEqual(classify([path]), dict(windows=False, android=False), path)
        for path in (
            "scripts/build-android.ps1",
            "scripts/automation/pc_portal_test.py",
            "scripts/automation/test_new_harness.py",
            "scripts/automation/new_helper.py",
        ):
            self.assertEqual(classify([path]), dict(windows=True, android=True), path)
        self.assertEqual(
            classify(["scripts/automation/windows.ps1", "scripts/automation/android.sh"]),
            dict(windows=True, android=True),
        )
        self.assertEqual(
            classify(["scripts/automation/windows.ps1", "scripts/automation/test_reports.py"]),
            dict(windows=True, android=True),
        )
        self.assertEqual(
            classify(["scripts/automation/windows.ps1", "scripts/automation/release.py"]),
            dict(windows=True, android=False),
        )
        self.assertEqual(
            classify(["scripts/automation/test_reports.py", "scripts/check-links.ps1"]),
            dict(windows=False, android=True),
        )
        self.assertEqual(
            classify(["scripts/automation/checks.py", "scripts/automation/downloads.test.cjs", "docs/readme/screen.png"]),
            dict(windows=False, android=False),
        )
        self.assertEqual(
            classify(["scripts/automation/release.py", "scripts/automation/unknown_script.py"]),
            dict(windows=True, android=True),
        )
        with patch("checks.run", return_value="a" * 40), patch(
            "checks.subprocess.check_output",
            return_value=b"scripts/automation/windows.ps1\0scripts/check-links.ps1\0",
        ):
            self.assertEqual(
                changed("pull_request", {"pull_request": {"base": {"sha": "a" * 40}, "head": {"sha": "b" * 40}}}),
                dict(windows=True, android=False),
            )

    def test_results(self):
        needs = {job: dict(result="success") for job in ("changes", "quality", "windows", "android", "android-emulator")}
        needs["changes"]["outputs"] = dict(windows="true", android="false")
        needs["android"]["result"] = "skipped"
        needs["android-emulator"]["result"] = "skipped"
        with contextlib.redirect_stdout(io.StringIO()):
            aggregate(needs)
            for bad in ["skipped", "failure", "cancelled", "neutral"]:
                self.assertRaises(ValueError, aggregate, {**needs, "windows": {"result": bad}})
            self.assertRaises(ValueError, aggregate, {**needs, "android": {"result": "success"}})
            self.assertRaises(ValueError, aggregate, {**needs, "android-emulator": {"result": "success"}})
            self.assertRaises(ValueError, aggregate, {**needs, "changes": {"result": "failure", "outputs": {}}})
            both = {job: dict(result="success") for job in ("changes", "quality", "windows", "android", "android-emulator")}
            both["changes"]["outputs"] = dict(windows="true", android="true")
            aggregate(both)
            self.assertRaises(ValueError, aggregate, {**both, "android-emulator": {"result": "skipped"}})

    def test_nightly(self):
        self.assertTrue(selection("b", "a", set(), ["apps/android/a.kt"]))
        self.assertFalse(selection("b", "a", set(), ["docs/build.md"]))
        self.assertFalse(selection("b", "a", {"b"}, ["crates/a.rs"]))
        self.assertFalse(selection("a", "a", set(), ["crates/a.rs"]))

    @patch("nightly.run")
    def test_nightly_history(self, command):
        previous, head = "a" * 40, "b" * 40
        runs = [{"conclusion": "success", "display_title": "MeldHop nightly preview",
                 "head_sha": previous, "head_branch": "main"}]
        command.side_effect = [json.dumps([{"workflow_runs": runs}]), previous,
                               previous, previous, previous, "apps/desktop/src/main.rs", "- Change"]
        tag, commit, sections, build = plan(head, [entry("v2.9.0"), entry("v2.10.0")])
        self.assertTrue(build)
        self.assertTrue(tag.startswith("v2.10.1-nightly."))
        self.assertEqual(previous, commit)
        self.assertIn(head, sections["Changed"])
        self.assertFalse(selection(head, previous, set(), [".github/workflows/stale.yml"]))

    def test_workflow_boundaries(self):
        directory = Path(".github/workflows")
        lockfile = (directory / "actions.lock").read_text(encoding="utf8") if (directory / "actions.lock").is_file() else ""
        for path in directory.glob("*.yml"):
            text = path.read_text(encoding="utf8")
            for line in text.splitlines():
                if line.lstrip("- ").startswith("uses:"):
                    if path.name == "pr-labels.yml" and "actions/checkout@v7.0.1" in line:
                        self.assertIn("'.github/workflows/pr-labels.yml':", lockfile)
                        self.assertIn("commit: 'sha1-3d3c42e5aac5ba805825da76410c181273ba90b1'", lockfile)
                    else:
                        self.assertRegex(line, r"@[0-9a-f]{40} # \S+")
            if path.name == "release-pr.yml":
                # No signing material is in scope for PR preparation or tagging.
                key = "private-key: ${{ secrets.RELEASE_APP_PRIVATE_KEY }}"
                self.assertEqual(text.count(key), 2)
                self.assertNotIn("secrets.", text.replace(key, ""))
                self.assertEqual(text.count("environment: release-automation"), 2)
                self.assertNotIn("pull_request_target", text)
                self.assertIn("github.event.pull_request.merged_by.login == github.repository_owner", text)
                self.assertIn("github.event.pull_request.head.repo.full_name == github.repository", text)
                self.assertNotIn("contents: write", text.replace("permission-contents: write", ""))
            elif path.name != "release.yml":
                self.assertNotIn("secrets.", text)
        labeler = (directory / "pr-labels.yml").read_text(encoding="utf8")
        self.assertIn("github.event.pull_request.base.sha", labeler)
        self.assertNotIn("pull_request.head", labeler)
        workflow = (directory / "release.yml").read_text(encoding="utf8")
        self.assertNotIn("dry_run", workflow)
        for step in workflow.split("      - ")[1:]:
            if "secrets." in step:
                self.assertIn("github.ref_protected", step)
                self.assertIn("github.event_name == 'push'", step)
                self.assertIn("needs.preflight.outputs.production == 'true'", step)
        publish = workflow.split("\n  publish:\n")[1].split("\n  post:\n")[0]
        self.assertIn("github.event_name == 'push'", publish)
        self.assertIn("github.ref_protected", publish)
        self.assertIn("needs: [preflight, package]", publish)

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
