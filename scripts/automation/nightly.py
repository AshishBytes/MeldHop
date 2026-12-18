"""A manual preview labels the archive, never an installed application."""
import datetime as dt
import json
from release import REPO, run, version, nightly_tag, require


def selection(head, baseline, successful, paths):
    app_changed = any(path.startswith(("apps/", "crates/", "assets/", "installer/", ".cargo/"))
                      or path in {"Cargo.lock", "Cargo.toml", "rust-toolchain", "rust-toolchain.toml",
                                  "scripts/build-android.ps1", "scripts/automation/windows.ps1",
                                  "scripts/automation/android.sh"} for path in paths)
    return head != baseline and head not in successful and app_changed


def plan(head, releases):
    stable = max((r["tag_name"] for r in releases if not r["prerelease"] and not r["draft"]), key=version)
    tag = nightly_tag(stable, dt.datetime.now(dt.timezone.utc))
    pages = json.loads(run("gh", "api", "--paginate", "--slurp",
                           f"repos/{REPO}/actions/workflows/release.yml/runs?event=workflow_dispatch&per_page=100"))
    runs = [r for page in pages for r in page["workflow_runs"]
            if r["conclusion"] == "success" and r["display_title"] == "MeldHop nightly preview"
            and r["head_branch"] == "main"]
    base = run("git", "rev-parse", f"refs/tags/{stable}^{{commit}}")
    for r in runs:
        commit = r["head_sha"]
        if run("git", "merge-base", head, commit) == commit and run("git", "merge-base", commit, base) == base:
            base = commit
            break
    require(run("git", "merge-base", base, head) == base, "Missing nightly history")
    paths = run("git", "diff", "--no-renames", "--name-only", "-z", base, head).split("\0")
    build = selection(head, base, {r["head_sha"] for r in runs}, paths)
    changes = run("git", "log", "--format=- %s (%h)", f"{base}..{head}")
    return tag, base, {"Changed": f"Source commit `{head}`\n\n{changes}"}, build
