import json
import shutil
import struct
import tempfile
import unittest
import zipfile
from datetime import date
from pathlib import Path
from unittest.mock import patch

import bundle
import delivery
import release

TAG = "v2.10.0"
SHA = "a" * 40


def entry(tag, draft=False):
    return dict(tag_name=tag, draft=draft, prerelease="-" in tag, id=5, name=tag, body="notes",
                assets=[dict(name=s, state="uploaded", size=1, id=i) for i, s in enumerate(release.assets(tag))])


class ReleaseTests(unittest.TestCase):
    def test_versions(self):
        tags = ["v0.3.0-beta", "v0.3.0", "v2.9.0", "v2.10.0-alpha.1",
                "v2.10.0-beta.2", "v2.10.0-beta.10", "v2.10.0-rc.1", TAG]
        self.assertEqual(sorted(reversed(tags), key=release.version), tags)
        for tag in tags:
            self.assertEqual(len(set(release.assets(tag))), 6)
            self.assertEqual("stable" == release.version(tag)[1], "-" not in tag)
            self.assertIn(f"meldhop-windows-arm64-{tag}-setup.exe", release.assets(tag))
        for bad in ["2.4.4", "v2.0", "v01.0.0", "v2.0.0-rc", "v1.0.0-beta",
                    "v1.0.0-beta.03", TAG + "\n", "v1.0.0-foo.1", "v2.4.4+data", TAG + "/x"]:
            self.assertRaises(ValueError, release.version, bad)

    def test_nightly_never_production(self):
        tag = release.nightly_tag("v2.9.9", date(2026, 12, 18))
        self.assertEqual(tag, "v2.9.10-nightly.20261218")
        self.assertEqual(release.version(tag, True)[1], "nightly")
        self.assertRaises(ValueError, release.version, tag)
        self.assertRaises(ValueError, release.version, "v2.5.0-nightly.20260230", True)

    def test_changelog(self):
        for tag in [TAG, "v2.9.0-alpha.3", "v0.3.0-beta", "v2.9.0-rc.1"]:
            section = f"## [{tag[1:]}] - 2026-01-02\n### Added\n- Item\n"
            unreleased = "## [Unreleased]\n### Added\n- Future\n"
            near = "## [2.10.00]\n### Added\n- Wrong\n"
            self.assertEqual(release.changelog(unreleased + section + near, tag), {"Added": "- Item"})
            for bad in [unreleased, near, section * 2, section.replace("- Item", "<!-- TODO -->"), ""]:
                self.assertRaises(ValueError, release.changelog, bad, tag)
            sections = release.changelog(section.replace("### Added", "Overview.\n### Added"), tag)
            notes = release.notes(tag, sections, "v0.2.0", ["@AshishBytes", "Fixture"])
            self.assertNotIn(f"# MeldHop {tag}", notes)
            self.assertIn("Which file do I download?", notes)
            self.assertIn("- **Windows** (most PCs): [Installer](", notes)
            self.assertIn("- **Android** (7+, ARM64): [APK](", notes)
            self.assertNotIn("| Platform | Download |", notes)
            self.assertNotIn("## Install or upgrade", notes)
            self.assertIn("## Added", notes)
            self.assertNotIn("### Added", notes)
            self.assertIn("## Thank you", notes)
            self.assertNotIn("@AshishBytes", notes)
            self.assertIn("Thanks to Fixture.", notes)
            self.assertNotIn("## Thank you", release.notes(tag, sections, "v0.2.0", ["@AshishBytes"]))
            self.assertEqual(notes.count("Overview."), 1)
            self.assertNotIn("### Summary", notes)
            self.assertIn("compare/v0.2.0...", notes)
            self.assertNotIn("Unreleased", notes)
            for name in release.assets(tag):
                self.assertIn("/" + name, notes)
        self.assertEqual(release.contributor_label("SuNeK9", "128136804+SuNeK9@users.noreply.github.com"), "@SuNeK9")
        self.assertIsNone(release.contributor_label("Ashish Singh", "other@example.invalid"))
        self.assertEqual(release.contributor_label("Fixture", "user@example.invalid"), "Fixture")
        self.assertIsNone(release.contributor_label("dependabot[bot]", "bot@users.noreply.github.com"))

    def test_workspace(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name in ("Cargo.toml", "Cargo.lock", release.ANDROID, release.WEB,
                         "apps/desktop/meldhop.rc", "installer/meldhop.iss", "CHANGELOG.md"):
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(name, root / name)
            import tomllib
            tag = "v" + tomllib.loads(Path("Cargo.toml").read_text())["workspace"]["package"]["version"]
            release.source(root, tag)
            for name, old in [("Cargo.toml", "version ="), ("Cargo.lock", 'name = "meldhop"'),
                              (release.WEB, "meldhop-version"),
                              (release.ANDROID, "versionName"), (release.ANDROID, "versionCode"),
                              ("apps/desktop/meldhop.rc", "FILEVERSION"), ("installer/meldhop.iss", "AppVersion={#AppVersion}")]:
                orig = (root / name).read_bytes()
                (root / name).write_bytes(orig.replace(old.encode(), b"invalid", 1))
                with self.assertRaises((ValueError, KeyError), msg=name):
                    release.source(root, tag)
                (root / name).write_bytes(orig)

    def test_production_gate(self):
        env = dict(GITHUB_REPOSITORY=release.REPO, GITHUB_REF="refs/tags/" + TAG,
                   GITHUB_REF_PROTECTED="true", GITHUB_EVENT_NAME="push", GITHUB_SHA=SHA)
        release.production_context(env, TAG, SHA, SHA, True)
        for key in env:
            self.assertRaises(ValueError, release.production_context, {**env, key: "workflow_dispatch"},
                              TAG, SHA, SHA, True)
        self.assertRaises(ValueError, release.production_context, env, TAG, SHA, "b" * 40, True)
        self.assertRaises(ValueError, release.production_context, env, TAG, SHA, SHA, False)

    def test_distributed_history_and_conflicts(self):
        prior = [entry("v2.9.0"), entry("v0.3.0-beta"), entry("v2.10.0-rc.1")]
        codes = {"v2.9.0": 7, "v0.3.0-beta": 9, "v2.10.0-rc.1": 8}
        release.policy(TAG, 10, prior, codes.get)
        self.assertRaises(ValueError, release.policy, TAG, 9, prior, codes.get)
        self.assertRaises(ValueError, release.policy, "v2.8.0", 11, prior, codes.get)
        for draft in (True, False):
            self.assertRaises(ValueError, release.policy, TAG, 10, prior + [entry(TAG, draft)], codes.get)
        release.policy(TAG, 10, prior + [entry(TAG)], codes.get, production=False)

    @patch("release.history")
    @patch("release.run")
    def test_manual_preview(self, command, history):
        import os
        import sys
        import tomllib
        from contextlib import redirect_stdout
        from io import StringIO
        version = tomllib.loads(Path("Cargo.toml").read_text())["workspace"]["package"]["version"]
        tag = "v" + version
        command.return_value = SHA
        history.return_value = [entry(tag)]
        with tempfile.TemporaryDirectory() as tmp:
            notes = Path(tmp) / "notes.md"
            output = Path(tmp) / "out"
            summary = Path(tmp) / "summary"
            env = dict(GITHUB_EVENT_NAME="workflow_dispatch", PREVIEW="release", GITHUB_SHA=SHA,
                       GITHUB_OUTPUT=str(output), GITHUB_STEP_SUMMARY=str(summary))
            with patch.dict(os.environ, env, clear=True), patch.object(sys, "argv",
                    ["release.py", "--ci", "--notes", str(notes)]), redirect_stdout(StringIO()):
                release.main()
            self.assertIn("production=false", output.read_text())
            self.assertIn("test-signed", notes.read_text(encoding="utf-8"))
            self.assertNotIn("/releases/download/", notes.read_text(encoding="utf-8"))
            self.assertIn("Production signing continuity was not verified", summary.read_text())
            command.assert_called_once_with("git", "rev-parse", "HEAD")

    def test_certificate_and_apk(self):
        self.assertEqual(len(bundle.anchor()), 64)
        line = "Signer #1 certificate SHA-256 digest: " + "a" * 64
        bundle.check_cert(line, "a" * 64)
        for bad in ["", line + "\n" + line.replace("#1", "#2"), line.replace("aaa", "bbb")]:
            self.assertRaises(ValueError, bundle.check_cert, bad, "a" * 64)
        apk = "package: name='dev.meldhop.app' versionCode='9' versionName='2.10.0'\nnative-code: 'arm64-v8a'\n"
        bundle.apk_metadata(apk, TAG[1:], 9)
        for field in ["arm64-v8a", "dev.meldhop.app", "2.10.0", "'9'"]:
            self.assertRaises(ValueError, bundle.apk_metadata, apk.replace(field, "bad"), TAG[1:], 9)

    def test_checksum_and_asset_failures(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            for name in release.assets(TAG)[:-1]:
                (folder / name).write_bytes(b"fixture")
            digest = bundle.checksums(folder, TAG, True)
            self.assertEqual(digest, bundle.checksums(folder, TAG))
            p = folder / release.assets(TAG)[0]
            for bad in [b"tampered", b""]:
                p.write_bytes(bad)
                self.assertRaises(ValueError, bundle.checksums, folder, TAG)
            p.unlink()
            self.assertRaises(ValueError, bundle.checksums, folder, TAG)
            (folder / "unexpected").write_bytes(b"fake")
            self.assertRaises(ValueError, bundle.checksums, folder, TAG)

    def test_portable(self):
        exe = bytearray(256)
        exe[:2] = b"MZ"
        struct.pack_into("<I", exe, 60, 128)
        exe[128:134] = b"PE\0\0\x64\x86"
        with tempfile.TemporaryDirectory() as tmp:
            file = Path(tmp) / "archive.zip"
            with zipfile.ZipFile(file, "w") as z:
                for name in bundle.PORTABLE:
                    if name.endswith(".exe"):
                        z.writestr(name, exe)
                    else:
                        z.write(("installer/" if name.endswith(".txt") else "") + name, name)
            bundle.portable(file, "x64")
            self.assertRaises(ValueError, bundle.portable, file, "arm64")
            with zipfile.ZipFile(file, "a") as z:
                z.writestr("data/private", "wrong")
            self.assertRaises(ValueError, bundle.portable, file, "x64")

    @patch("delivery.remote_tag", return_value=SHA)
    @patch("delivery.checksums", return_value="verified")
    @patch("delivery.verify_download")
    @patch("delivery.history")
    @patch("delivery.run")
    def test_mock_publication_and_interruption(self, command, history, download, *_):
        for tag in (TAG, TAG + "-beta.2"):
            command.reset_mock()
            draft = entry(tag, True)
            history.return_value = [draft]
            fresh = json.loads(json.dumps(draft))
            fresh["assets"][0]["download_count"] = 1
            fresh["assets"].reverse()
            command.return_value = json.dumps(fresh)
            delivery.publish(tag, SHA, "verified", release.version(tag)[1], 10)
            self.assertIn("--verify-tag", command.call_args_list[0].args)
            self.assertIn("--draft", command.call_args_list[0].args)
            self.assertIn("make_latest=" + str("-" not in tag).lower(), command.call_args.args)
        command.reset_mock()
        fresh["assets"][0]["id"] = 100
        command.return_value = json.dumps(fresh)
        self.assertRaises(ValueError, delivery.publish, tag, SHA, "verified", "beta", 10)
        self.assertNotIn("PATCH", str(command.call_args_list))
        download.side_effect = ValueError("download mismatch")
        self.assertRaises(ValueError, delivery.publish, tag, SHA, "verified", "beta", 10)
        self.assertNotIn("PATCH", str(command.call_args_list))
        draft["assets"].pop()
        self.assertRaises(ValueError, delivery.check_record, draft, tag, True)
