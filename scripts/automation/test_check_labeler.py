import contextlib
import io
import unittest
from unittest.mock import patch

import check_labeler


class CheckLabelerTest(unittest.TestCase):
    def test_unmapped_files_matches_case_insensitive_fnmatch(self):
        config = {
            "desktop": ["apps/desktop/*"],
            "website": ["site/*"],
        }
        files = [
            "apps/desktop/src/App.rs",
            "SITE/index.html",
            "apps/web/portal/upload.html",
            "apps/web/portal/shell.html",
            "apps/web/portal/shell.html",
        ]
        self.assertEqual(
            check_labeler.unmapped_files(files, config),
            ["apps/web/portal/shell.html", "apps/web/portal/upload.html"],
        )

    def test_empty_file_list(self):
        self.assertEqual(check_labeler.unmapped_files([], {"ci": ["scripts/*"]}), [])

    @patch("check_labeler.subprocess.check_output",
           return_value=b"apps/desktop/a b.rs\0crates/protocol/src/lib.rs\0")
    def test_tracked_files_uses_null_delimited_git_ls_files(self, mock_output):
        self.assertEqual(
            check_labeler.tracked_files(("apps", "crates")),
            ["apps/desktop/a b.rs", "crates/protocol/src/lib.rs"],
        )
        mock_output.assert_called_once_with(["git", "ls-files", "-z", "--", "apps", "crates"])

    def test_main_exit_codes(self):
        with (patch("check_labeler.rules", return_value={"ci": ["scripts/*"]}),
              patch("check_labeler.tracked_files", return_value=["scripts/automation/labels.py"])):
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                self.assertEqual(check_labeler.main(), 0)
            self.assertIn("1 tracked files", out.getvalue())

        with (patch("check_labeler.rules", return_value={"ci": ["scripts/*"]}),
              patch("check_labeler.tracked_files", return_value=["apps/web/portal/upload.html"])):
            err = io.StringIO()
            with contextlib.redirect_stderr(err):
                self.assertEqual(check_labeler.main(), 1)
            self.assertIn("apps/web/portal/upload.html", err.getvalue())
