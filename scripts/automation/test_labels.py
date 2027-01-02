import unittest
from labels import SIZES, parse_kind, plan, rules


class LabelsTest(unittest.TestCase):
    def test_areas(self):
        config = rules()
        examples = dict(android="apps/android/app/build.gradle", desktop="apps/desktop/src/app.rs",
                        documentation="README.md", protocol="crates/protocol/src/lib.rs",
                        transfer="crates/transfer/src/trusted.rs", dependencies="apps/cli/Cargo.toml",
                        ci=".github/workflows/ci.yml", accessibility="ui/a11y.rs", security="SECURITY.md",
                        installer="installer/meldhop.iss", website="site/index.html")
        self.assertEqual(set(examples), set(config))
        for label, path in examples.items():
            add, remove, missing = plan([{"filename": path}], config, {label}, {"manual", "size/XL"})
            self.assertEqual(add, {label})
            self.assertEqual(remove, {"size/XL"})
            self.assertEqual(missing, (set(config) | set(SIZES)) - {label})
        add, remove, missing = plan([{"filename": "apps/web/portal/upload.html"}], config, {"android", "desktop", "size/XS"}, set())
        self.assertEqual((add, remove), ({"android", "desktop", "size/XS"}, set()))

    def test_renames_and_sizes(self):
        config = rules()
        existing = set(config) | set(SIZES)
        for limit, size in zip([9, 10, 50, 200, 500], SIZES):
            files = [dict(filename=p, additions=1000, deletions=0, patch="diff")
                     for p in ["Cargo.lock", "app/generated/path", "docs/p.png", "file.min.js"]]
            files += [dict(filename="no-patch", additions=900, deletions=0),
                      dict(filename="docs/file.md", previous_filename="site/old",
                           additions=limit - 1, deletions=1, patch="diff")]
            add, remove, missing = plan(files, config, existing, {"bug"})
            self.assertEqual(add, {"website", "documentation", "dependencies", size})
            self.assertFalse(remove or missing)

    def test_parse_kind_safety_and_edge_cases(self):
        self.assertEqual(parse_kind(None), (None, False))
        self.assertEqual(parse_kind(""), (None, False))
        self.assertEqual(parse_kind("## Type of Change\n- [x] Bug fix\n"), (None, False))
        self.assertEqual(parse_kind("<!-- ## Kind\n- [x] Fix: hidden\n-->\n"), (None, False))
        self.assertEqual(parse_kind("## Kind\n<!--\n- [x] Fix: hidden\n- [ ] New or changed:\n"), (None, False))
        self.assertEqual(parse_kind("```markdown\n## Kind\n- [x] Fix: example\n```\n"), (None, False))
        self.assertEqual(parse_kind("## Kind\n- [x] Fix:\n- [ ] New or changed:\n## Kind\n- [ ] Fix:\n- [x] New or changed:\n"), (None, False))
        self.assertEqual(parse_kind("## Kind\r\n<!-- comment -->\r\n- [x] Fix: keep draft\r\n- [ ] New or changed:\r\n"), ("bug", False))
        self.assertEqual(parse_kind("## Kind\n- [ ] Fix:\n- [X] New or changed: add favorites\n"), ("enhancement", False))
        self.assertEqual(parse_kind("## Kind\n- [ ] Fix: <!-- note -->\n- [ ] New or changed: <!-- note -->\n"), (None, True))
        self.assertEqual(parse_kind("## Kind\n- [x] Fix: a\n- [x] New or changed: b\n"), (None, False))
        self.assertEqual(parse_kind("## Kind\n- [ ] Fix:\n"), (None, False))
        self.assertEqual(parse_kind("## Kind\n- [x] Fix: a\n- [ ] Fix: dup\n- [ ] New or changed:\n"), (None, False))
        self.assertEqual(parse_kind("## Kind\n### Notes\n- [x] Fix: nested heading ignored\n"), (None, False))

    def test_kind_labels_in_plan(self):
        config = rules()
        base_existing = set(config) | set(SIZES)
        existing = base_existing | {"bug", "enhancement"}
        files = [{"filename": "README.md"}]
        fix_body = "## Kind\n- [x] Fix: crash on paste\n- [ ] New or changed:\n"
        new_body = "## Kind\n- [ ] Fix:\n- [x] New or changed: add shortcut\n"
        clear_body = "## Kind\n- [ ] Fix:\n- [ ] New or changed:\n"
        both_body = "## Kind\n- [x] Fix: a\n- [x] New or changed: b\n"

        # Opened PR adds selected kind only when the label exists in the repo.
        add, remove, missing = plan(files, config, existing, {"size/XS", "documentation"}, body=fix_body, action="opened")
        self.assertEqual((add, remove, missing), ({"bug"}, set(), set()))
        add, remove, missing = plan(files, config, base_existing, {"size/XS", "documentation"}, body=fix_body, action="opened")
        self.assertEqual((add, remove, missing), (set(), set(), {"bug"}))

        # Non-edited event does not remove existing opposite kind label.
        add, remove, missing = plan(files, config, existing, {"size/XS", "documentation", "enhancement"}, body=fix_body, action="synchronize")
        self.assertEqual((add, remove, missing), ({"bug"}, set(), set()))

        # Edited PR removes opposite label when clearly switched or both unchecked.
        add, remove, missing = plan(files, config, existing, {"size/XS", "documentation", "enhancement"}, body=fix_body, action="edited")
        self.assertEqual((add, remove, missing), ({"bug"}, {"enhancement"}, set()))
        add, remove, missing = plan(files, config, existing, {"size/XS", "documentation", "bug"}, body=new_body, action="edited")
        self.assertEqual((add, remove, missing), ({"enhancement"}, {"bug"}, set()))
        add, remove, missing = plan(files, config, existing, {"size/XS", "documentation", "bug"}, body=clear_body, action="edited")
        self.assertEqual((add, remove, missing), (set(), {"bug"}, set()))

        # Missing/empty/ambiguous bodies leave manual kind labels untouched on edits.
        for body in (None, "", "## Summary\nJust text", both_body):
            add, remove, missing = plan(files, config, existing, {"size/XS", "documentation", "bug"}, body=body, action="edited")
            self.assertEqual((add, remove, missing), (set(), set(), set()))
