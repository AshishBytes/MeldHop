"""Exercise proposal generation and tag gates without pushing refs or calling GitHub."""
import copy
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import release_pr as plan
from release import source

SHA = "a" * 40
TAG = "v1.0.0"


class ReleasePRTests(unittest.TestCase):
    def test_stable_sequence_and_prerelease_guard(self):
        self.assertEqual(plan.next_tag("v0.3.2"), TAG)
        self.assertEqual(plan.next_tag(TAG), "v1.0.1")
        with self.assertRaises(ValueError):
            plan.next_tag("v1.0.0-beta.1")

    def test_real_files_and_external_code_floor(self):
        root = Path(__file__).resolve().parents[2]
        before = {p: (root / p).read_text() for p in plan.FILES}
        # This test also runs on a generated release PR. Use a future version.
        tag = "v65001.42.8"
        floor = plan.code(before[plan.ANDROID]) + 100
        data = plan.render(before, tag, floor, "2026-12-30", ["Improve setup (#1)"])
        with tempfile.TemporaryDirectory() as temp:
            for path, content in {**data, "installer/meldhop.iss":
                                  (root / "installer/meldhop.iss").read_text()}.items():
                item = Path(temp) / path
                item.parent.mkdir(parents=True, exist_ok=True)
                item.write_text(content)
            self.assertEqual(source(temp, tag)[:2], (floor + 1, "stable"))
        with self.assertRaises(ValueError):
            plan.render(before, tag, 2100000000, "2026-12-30", ["Fix"])

    def test_curated_changelog_preserves_previous_notes(self):
        old = "## [Unreleased]\n\n### Fixed\n- UI\n\n## [0.3.2]\nOld\n"
        new = plan.notes(old, TAG, "2026-12-30", ["Ignore me"])
        self.assertNotIn("Ignore me", new)
        self.assertEqual(new.count("## [Unreleased]"), 1)
        self.assertTrue(new.endswith("### Fixed\n- UI\n\n## [0.3.2]\nOld\n"))
        with self.assertRaises(ValueError):
            plan.notes(old + old, TAG, "2026-12-30", [])

    def test_merge_requires_owner_bot_same_repository_exact_tree_and_paths(self):
        pr = dict(merged=True, merged_by={"login": plan.OWNER},
                  base={"repo": {"full_name": plan.REPO}, "ref": "main"},
                  head={"repo": {"full_name": plan.REPO}, "ref": plan.BRANCH},
                  user={"login": "proposer[bot]"}, merge_commit_sha=SHA)
        plan.check_merge(pr, "proposer", SHA, "tree", "tree", plan.FILES)
        fork = copy.deepcopy(pr)
        fork["head"]["repo"]["full_name"] = "other/MeldHop"
        for bad in [fork, dict(pr, merged=False), dict(pr, merged_by={"login": "other"}),
                    dict(pr, user={"login": "someone"}), dict(pr, merge_commit_sha="b" * 40)]:
            self.assertRaises(ValueError, plan.check_merge, bad, "proposer", SHA,
                              "tree", "tree", plan.FILES)
        for tree, files in [("different", plan.FILES), ("tree", plan.FILES + ("other",))]:
            self.assertRaises(ValueError, plan.check_merge, pr, "proposer", SHA, tree, "tree", files)

    def test_protection_must_be_active_and_complete(self):
        guard = dict(target="tag", enforcement="active", conditions={
            "ref_name": {"include": ["refs/tags/v*"], "exclude": []}},
            rules=[{"type": name} for name in ("update", "deletion", "non_fast_forward")])
        self.assertTrue(plan.protected(guard))
        for bad in [dict(guard, rules=[]), dict(guard, enforcement="evaluate"),
                    dict(guard, target="branch"), dict(guard, conditions={})]:
            self.assertFalse(plan.protected(bad))

    @patch("release_pr.api")
    @patch("release_pr.history", return_value=[])
    @patch("release_pr.run")
    def test_create_only_and_idempotent_tag(self, run, history, api):
        run.return_value = ""
        api.return_value = {"object": {"sha": SHA}}
        plan.ensure_new_tag(TAG, SHA, 7)
        api.assert_called_once_with("git/refs", "-X", "POST", "-f", "ref=refs/tags/v1.0.0",
                                    "-f", "sha=" + SHA)
        api.reset_mock()
        run.side_effect = [TAG, SHA, TAG, "b" * 40]
        plan.ensure_new_tag(TAG, SHA, 7)
        self.assertRaises(ValueError, plan.ensure_new_tag, TAG, SHA, 7)
        api.assert_not_called()
