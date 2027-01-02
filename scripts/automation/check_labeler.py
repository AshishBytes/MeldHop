"""Verify every git-tracked file under primary source trees matches .github/labeler.yml."""
from fnmatch import fnmatchcase
import subprocess
import sys

from labels import rules

PREFIXES = ("apps", "crates", "scripts", "site")


def tracked_files(prefixes=PREFIXES):
    raw = subprocess.check_output(["git", "ls-files", "-z", "--", *prefixes])
    return [entry.decode("utf-8") for entry in raw.split(b"\0") if entry]


def unmapped_files(files, config):
    patterns = [pattern.lower() for globs in config.values() for pattern in globs]
    return sorted({
        path for path in files
        if not any(fnmatchcase(path.lower(), pattern) for pattern in patterns)
    })


def main():
    files = tracked_files()
    missing = unmapped_files(files, rules())
    if missing:
        print("Files not matched by any rule in .github/labeler.yml:", file=sys.stderr)
        for path in missing:
            print(f"  {path}", file=sys.stderr)
        return 1
    print(f"Labeler covers all {len(files)} tracked files under {', '.join(p + '/' for p in PREFIXES)}.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
