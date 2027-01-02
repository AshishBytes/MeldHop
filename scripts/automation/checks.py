"""Read-only CI policy, website links and Meld release metadata."""
import argparse
import json
import os
import re
import subprocess
import tomllib
from pathlib import Path
from urllib.parse import urlparse

from release import REPO, assets, history, require, run, version


def classify(paths):
    """Diff --no-renames reports old and new paths separately. Unknown means both."""
    windows = android = False
    for path in paths:
        if not path:
            continue
        name = Path(path).name
        if name in ("Cargo.toml", "Cargo.lock", "build.rs", "rust-toolchain", "rust-toolchain.toml"):
            windows = android = True
        elif path.startswith(("apps/desktop/", "apps/cli/", "installer/")) or path == "scripts/automation/windows.ps1":
            windows = True
        elif path.startswith("apps/android/") or path in {"scripts/automation/android.sh",
                                                          "scripts/automation/test_reports.py"}:
            android = True
        elif (path.startswith(("docs/", "site/", ".github/ISSUE_TEMPLATE/"))
              or path in {"README.md", "CHANGELOG.md", "LICENSE", "CODE_OF_CONDUCT.md",
                          "CONTRIBUTING.md", "SECURITY.md", "AGENTS.md", "meld.json",
                          ".github/PULL_REQUEST_TEMPLATE.md", ".github/labeler.yml",
                          ".github/dependabot.yml", ".github/release.yml",
                          ".github/workflows/pages.yml", ".github/workflows/meld.yml",
                          ".github/workflows/stale.yml", ".github/workflows/pr-labels.yml",
                          ".github/workflows/advisories.yml", ".github/workflows/codeql.yml",
                          ".github/workflows/release-pr.yml", ".github/workflows/actions.lock",
                          "scripts/check-links.ps1", "scripts/check-beta-capture.ps1",
                          "scripts/test-beta-capture.ps1", "scripts/run-hotspot-test.ps1",
                          "scripts/test-hotspot.ps1",
                          "scripts/automation/browser_share_test.py",
                          "scripts/automation/bundle.py", "scripts/automation/check_labeler.py",
                          "scripts/automation/checks.py", "scripts/automation/delivery.py",
                          "scripts/automation/downloads.test.cjs",
                          "scripts/automation/labels.py", "scripts/automation/nightly.py",
                          "scripts/automation/release.py", "scripts/automation/release_pr.py",
                          "scripts/automation/test_check_labeler.py",
                          "scripts/automation/test_checks.py", "scripts/automation/test_labels.py",
                          "scripts/automation/test_release.py",
                          "scripts/automation/test_release_pr.py",
                          "scripts/automation/web_engines_test.py"}):
            continue
        else:
            windows = android = True
    return dict(windows=windows, android=android)


def changed(event, data):
    broad = dict(windows=True, android=True)
    try:
        if event == "pull_request":
            pr = data["pull_request"]
            start, end = pr["base"]["sha"], pr["head"]["sha"]
            start = run("git", "merge-base", start, end)
        elif event == "push":
            start, end = data["before"], data["after"]
        else:
            return broad
        if not all(re.fullmatch("[0-9a-f]{40}", h) for h in [start, end]):
            return broad
        raw = subprocess.check_output(["git", "diff", "--no-renames", "--name-only", "-z", start, end, "--"])
        return classify(raw.decode().split("\0")) if raw else broad
    except (KeyError, UnicodeError, subprocess.CalledProcessError):
        return broad


def aggregate(needs):
    required = {"changes", "quality", "windows", "android", "android-emulator"}
    require(set(needs) == required, "Missing or unexpected upstream results")
    plan = needs["changes"]["outputs"]
    for job in sorted(required):
        expected = "success"
        if job in ("windows", "android", "android-emulator"):
            flag = "windows" if job == "windows" else "android"
            require(plan.get(flag) in ("true", "false"), "No valid change decision")
            if plan[flag] == "false":
                expected = "skipped"
        actual = needs[job]["result"]
        print(f"{job}: {actual} (expected {expected})")
        require(actual == expected, f"{job}: {actual}, expected {expected}")


def validate_product(p):
    require(p["name"] == "MeldHop" and p["platform"] == "Android + Windows"
            and p["path"] == "/releases" and p["old"] == "NexRelay", "Invalid product identity")
    require(re.fullmatch(r"#[a-fA-F0-9]{6}", p["accent"]), "Invalid brand color")
    require(isinstance(p["steps"], list) and p["steps"] and
            all(isinstance(x, str) and x.strip() for x in [p["category"], p["summary"], p["action"], *p["steps"]]),
            "Invalid product metadata")


def live(releases, latest):
    stable = []
    for r in releases:
        if r["draft"]:
            continue
        order, channel = version(r["tag_name"])
        require(r["prerelease"] == (channel != "stable"), "Incorrect release classification")
        if channel == "stable":
            stable.append((order, r))
    require(stable and max(stable, key=lambda item: item[0])[1]["tag_name"] == latest["tag_name"],
            "Latest release does not match highest stable version")
    tag = latest["tag_name"]
    require(not latest["draft"] and not latest["prerelease"], "Latest must be stable")
    require(sorted(a["name"] for a in latest["assets"]) == sorted(assets(tag)), "Incomplete release")
    for asset in latest["assets"]:
        expected = f"https://github.com/{REPO}/releases/download/{tag}/{asset['name']}"
        require(asset["state"] == "uploaded" and asset["size"] and
                asset["browser_download_url"] == expected, "Missing or invalid download")
    print(f"MeldHop {tag} metadata ready for the Meld catalogue poll")


def links():
    readme = Path("README.md").read_text(encoding="utf-8")
    site = Path("site/index.html").read_text(encoding="utf-8")
    web = Path("site/web.html").read_text(encoding="utf-8")
    package = tomllib.loads(Path("Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]
    require(f'<meta name="meldhop-version" content="{package["version"]}">' in web,
            "Update the web version in site/web.html alongside the native apps")
    for asset in ("web.js", "web.css", "vendor/qrcode.js", "transfer.js", "workspace.js", "screen.js", "mark.svg"):
        require((Path("site") / asset).is_file() and f'"./{asset}"' in web, f"Missing web asset {asset}")
    offline = Path("site/offline.js").read_text(encoding="utf-8")
    for asset in ("web.html", "web.js", "web.css", "workspace.js", "temporary.js", "transfer.js", "screen.js", "vendor/qrcode.js", "mark.svg", "fonts/Geist_400Regular.ttf", "fonts/Geist_600SemiBold.ttf"):
        require((Path("site") / asset).is_file(), f"Missing offline file {asset}")
        require(f'"{asset}"' in offline, f"Missing offline asset {asset}")
    anchors = {re.sub(r"[^\w -]", "", x.lower()).replace(" ", "-")
               for x in re.findall(r"^#{1,6} (.+)$", readme, re.M)}
    ids = set(re.findall(r'\bid="([^"]+)"', site))
    for doc, body, local in [("README", readme, anchors), ("site", site, ids)]:
        urls = re.findall(r'(?:href|src)="([^"]+)"|\]\(([^)\s]+)\)', body)
        for html, md in urls:
            url = html or md
            parsed = urlparse(url)
            if url.startswith("#"):
                require(parsed.fragment in local, f"Broken {doc} anchor {url}")
            elif parsed.netloc:
                require(parsed.scheme == "https" and parsed.hostname in {
                    "github.com", "ashishbytes.github.io", "img.shields.io", "fonts.googleapis.com",
                    "fonts.gstatic.com", "docs.github.com", "rustup.rs", "developer.android.com",
                    "learn.microsoft.com", "jrsoftware.org", "localsend.org", "support.apple.com",
                    "www.microsoft.com", "support.google.com", "developer.chrome.com",
                    "developer.mozilla.org"}, f"Unexpected {doc} URL {url}")
                if url.startswith(f"https://github.com/{REPO}#"):
                    require(parsed.fragment in anchors, f"Missing README heading {url}")
                if url.startswith(f"https://ashishbytes.github.io/MeldHop/#"):
                    require(parsed.fragment in ids, f"Missing Pages heading {url}")
            else:
                require(not parsed.scheme and not url.startswith("/"), "Use project-relative site links")
                target = Path("site" if doc == "site" else ".") / parsed.path
                require(target.is_file(), f"Missing {url}")
    require("include_prereleases" not in readme and site.count("data-asset=") == 6, "Download contract changed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    for mode in ["changes", "aggregate", "live"]:
        parser.add_argument("--" + mode, action="store_true")
    args = parser.parse_args()
    if args.changes:
        outputs = changed(os.environ["GITHUB_EVENT_NAME"], json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_bytes()))
        with open(os.environ["GITHUB_OUTPUT"], "a") as out:
            for key, value in outputs.items():
                print(f"{key}={str(value).lower()}", file=out)
        print(outputs)
    elif args.aggregate:
        aggregate(json.loads(os.environ["RESULTS"]))
    else:
        validate_product(json.loads(Path("meld.json").read_bytes()))
        links()
        if args.live:
            live(history(), json.loads(run("gh", "api", f"repos/{REPO}/releases/latest")))
