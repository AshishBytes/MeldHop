import unittest
from labels import SIZES, plan, rules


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
