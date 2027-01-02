"""Release policy. Python 3.11+, no network or signing credentials needed for local checks."""
import argparse
import datetime as dt
import json
import os
import re
import subprocess
import tomllib
from pathlib import Path

REPO = "AshishBytes/MeldHop"
ANDROID = "apps/android/app/build.gradle"
WEB = "site/web.html"
NUMBER = r"(?:0|[1-9][0-9]*)"
BASE = rf"({NUMBER})\.({NUMBER})\.({NUMBER})"
TAG = re.compile(rf"v{BASE}(?:-(alpha|beta|rc)\.({NUMBER})|-nightly\.([0-9]{{8}}))?")
SECTIONS = ("Added", "Changed", "Fixed", "Security", "Deprecated", "Removed", "Known Issues")
KNOWN_HANDLES = {"Ashish Singh": "@AshishBytes"}
NOREPLY = re.compile(r"^(?:\d+\+)?([A-Za-z0-9](?:[A-Za-z0-9-]{0,37}[A-Za-z0-9])?)@users\.noreply\.github\.com$")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def run(*args):
    return subprocess.check_output(args, text=True, encoding="utf-8").strip()


def one(pattern, text, name):
    values = re.findall(pattern, text, re.M)
    require(len(values) == 1, f"Expected one {name}")
    return values[0]


def version(tag, nightly=False):
    """Return numeric ordering plus channel. Unnumbered historical beta predates beta.0."""
    legacy = tag == "v0.3.0-beta"
    match = TAG.fullmatch(tag + ".0" if legacy else tag)
    require(match, "Expected vX.Y.Z, -alpha.N, -beta.N or -rc.N")
    major, minor, patch, label, number, date = match.groups()
    if date:
        require(nightly, "Nightlies are manual previews only")
        dt.datetime.strptime(date, "%Y%m%d")
        label, number = "nightly", date
    label = label or "stable"
    rank = ("nightly", "alpha", "beta", "rc", "stable").index(label)
    return (int(major), int(minor), int(patch), rank, -1 if legacy else int(number or 0)), label


def nightly_tag(base, date):
    (a, b, c, *_), _ = version(base)
    return f"v{a}.{b}.{c + 1}-nightly.{date:%Y%m%d}"


def assets(tag):
    version(tag, nightly=True)
    windows = [f"meldhop-windows-{arch}-{tag}{ext}"
               for arch in ("x64", "arm64") for ext in ("-setup.exe", ".zip")]
    return [f"meldhop-android-{tag}.apk", *windows, "SHA256SUMS.txt"]


def changelog(text, tag):
    version(tag)
    parts = re.split(r"^## +", text, flags=re.M)[1:]
    exact = [s.partition("\n")[2] for s in parts if re.fullmatch(
        rf"\[{re.escape(tag[1:])}\](?: - \d{{4}}-\d{{2}}-\d{{2}})?", s.split("\n")[0].strip())]
    require(len(exact) == 1, f"Missing or ambiguous CHANGELOG.md section for {tag}")
    chunks = re.split(r"^### +", exact[0], flags=re.M)
    sections = {}
    headings = set()
    for chunk in chunks[1:]:
        name, _, body = chunk.partition("\n")
        name = name.strip()
        require(name in SECTIONS and name not in headings, f"Unexpected or repeated section {name}")
        headings.add(name)
        body = re.sub(r"<!--.*?-->", "", body, flags=re.S).strip()
        if body:
            sections[name] = body
    require(sections, f"Empty changelog for {tag}")
    intro = re.sub(r"<!--.*?-->", "", chunks[0], flags=re.S).strip()
    if intro:
        sections["Summary"] = intro
    return sections


def code(gradle):
    value = int(one(r"^\s*versionCode\s+([1-9]\d*)\s*$", gradle, "Android versionCode"))
    require(value <= 2100000000, "Invalid Android versionCode")
    return value


def source(root, tag):
    def read(path):
        return (Path(root) / path).read_text(encoding="utf-8")
    numeric, channel = version(tag)
    value = tag[1:]
    require(tomllib.loads(read("Cargo.toml"))["workspace"]["package"]["version"] == value,
            "Cargo version mismatch")
    packages = {p["name"]: p["version"] for p in tomllib.loads(read("Cargo.lock"))["package"]
                if "source" not in p and p["name"].startswith("meldhop")}
    require(len(packages) >= 5 and set(packages.values()) == {value}, "Stale workspace lockfile")
    require(one(r'^<meta name="meldhop-version" content="([^"]+)">$',
                read(WEB), "web version") == value, "Web version mismatch")
    gradle = read(ANDROID)
    require(one(r"""^\s*versionName\s+['"]([^'"]+)['"]\s*$""", gradle, "versionName") == value,
            "Android versionName mismatch")
    require(one(r"""^\s*applicationId\s+['"]([^'"]+)['"]\s*$""", gradle, "applicationId")
            == "dev.meldhop.app", "Android identity mismatch")
    rc = read("apps/desktop/meldhop.rc")
    require(max(numeric[:3]) <= 65535, "Windows version components exceed 16 bits")
    for key in ("FileVersion", "ProductVersion"):
        require(one(rf'^\s*VALUE "{key}", "([^"]+)"\s*$', rc, key) == value, f"Wrong {key}")
        require(one(rf"^{key.upper()}\s+([0-9,]+)$", rc, key) ==
                ",".join(map(str, (*numeric[:3], 0))), f"Wrong numeric {key}")
    installer = read("installer/meldhop.iss")
    for setting in ("AppVersion={#AppVersion}", "VersionInfoVersion={#NumericVersion}",
                    "VersionInfoTextVersion={#AppVersion}", "VersionInfoProductTextVersion={#AppVersion}",
                    "OutputBaseFilename=meldhop-windows-{#Arch}-{#Tag}-setup"):
        require(setting in installer.splitlines(), f"Missing installer metadata: {setting}")
    return code(gradle), channel, changelog(read("CHANGELOG.md"), tag)


def policy(tag, current_code, releases, previous_code, production=True):
    order, channel = version(tag)
    previous = []
    for entry in releases:
        prior = entry["tag_name"]
        if production:
            require(prior != tag, f"Release or interrupted draft already exists for {tag}")
        if entry["draft"] or (not production and prior == tag):
            continue
        key, kind = version(prior)
        require(entry["prerelease"] == (kind != "stable"), "Published channel inconsistency")
        if not entry["prerelease"]:
            if channel == "stable":
                require(order > key, "Stable version must exceed every existing stable release")
        if any(a["name"].lower().endswith(".apk") for a in entry["assets"]):
            require(current_code > previous_code(prior), f"versionCode must exceed {prior}")
        previous.append((key, prior))
    return max(previous, default=(None, None))[1]


def production_context(env, tag, head, remote, ancestor):
    require(env.get("GITHUB_REPOSITORY") == REPO and env.get("GITHUB_EVENT_NAME") == "push"
            and env.get("GITHUB_REF") == f"refs/tags/{tag}"
            and env.get("GITHUB_REF_PROTECTED") == "true" and env.get("GITHUB_SHA") == head
            and re.fullmatch("[0-9a-f]{40}", head) and head == remote and ancestor,
            "Require a protected existing tag pointing at this build on main")
    version(tag)


def remote_tag(tag):
    version(tag)
    ref = json.loads(run("gh", "api", f"repos/{REPO}/git/ref/tags/{tag}"))["object"]
    if ref["type"] == "tag":
        ref = json.loads(run("gh", "api", f"repos/{REPO}/git/tags/{ref['sha']}"))["object"]
    require(ref["type"] == "commit", "Invalid release tag target")
    return ref["sha"]


def history():
    pages = json.loads(run("gh", "api", "--paginate", "--slurp",
                           f"repos/{REPO}/releases?per_page=100"))
    releases = [r for page in pages for r in page]
    require(any(r["tag_name"] == "v0.3.0" and not r["draft"] for r in releases),
            "Published history unavailable or incomplete")
    return releases


def git_code(tag):
    return code(run("git", "show", f"refs/tags/{tag}:{ANDROID}"))


def gate(tag, current_code, expected):
    head = run("git", "rev-parse", "HEAD")
    require(head == expected == run("git", "rev-parse", f"refs/tags/{tag}^{{commit}}"),
            "Tag does not match checkout")
    ancestor = subprocess.run(["git", "merge-base", "--is-ancestor", head,
                               "refs/remotes/origin/main"]).returncode == 0
    production_context(os.environ, tag, head, remote_tag(tag), ancestor)
    return policy(tag, current_code, history(), git_code)


def contributor_label(name, email=""):
    lower = name.lower()
    if lower.endswith(("bot", "[bot]")) or "[bot]" in email.lower():
        return None
    owner = "@" + REPO.split("/")[0].lower()
    if match := NOREPLY.fullmatch(email.strip()):
        label = "@" + match.group(1)
    elif name in KNOWN_HANDLES:
        label = KNOWN_HANDLES[name]
    else:
        label = name if re.fullmatch(r"[\w .-]{1,64}", name) else None
    if label and label.lower() == owner:
        return None
    return label


def notes(tag, sections, previous=None, contributors=(), preview=False, commit="main"):
    files = assets(tag)
    url = f"https://github.com/{REPO}"
    labels = ["Android 7+ · ARM64", "Windows x64 · Installer", "Windows x64 · Portable",
              "Windows ARM64 · Installer", "Windows ARM64 · Portable", "All platforms · SHA-256"]
    out = [f"Questions, bugs, or feedback? Open an [issue]({url}/issues) or [discussion]({url}/discussions).", ""]
    if preview:
        out += ["> **Preview only.** Download the workflow artifact. Its test-signed APK cannot update a production install.", ""]
    sections = sections.copy()
    headline = sections.pop("Summary", None)
    if headline:
        out += [headline, ""]
    elif not preview:
        out += [f"Get MeldHop {tag} for Windows and Android. Review the changes and verify your download below.", ""]
    out += ["## Which file do I download?", "",
            "Pick the installer for your Windows CPU, the portable zip if you prefer no install, "
            "or the APK for Android 7+ (ARM64).", "",
            "| Platform | Download |", "| --- | --- |"]
    for label, name in zip(labels, files):
        href = name if preview else f"{url}/releases/download/{tag}/{name}"
        platform, kind = label.split(" · ")
        out.append(f"| {platform} | [{kind}]({href}) |")
    out.append("")
    for title, body in sections.items():
        out += [f"## {title}", "", body, ""]
    out += ["## Install or upgrade", "",
            "Choose the installer for your Windows CPU or unzip the portable package into a writable folder. "
            "Keep the portable `data` folder when upgrading. Windows binaries are unsigned and SmartScreen may warn. Verify the download first.",
            "", "Android needs an ARM64 device. Allow installation from the chosen source only for this install. "
            "Keep the same signing certificate and a higher version code for in-place upgrades. Uninstalling clears local data.",
            "", "<details><summary>Verify checksums and build provenance</summary>", "",
            "Compare the downloaded file’s hash with its entry in `SHA256SUMS.txt`.", "", "```powershell",
            f"Get-FileHash {files[1]} -Algorithm SHA256"]
    if not preview:
        out += [f"gh attestation verify {files[1]} -R {REPO}", f"apksigner verify --print-certs {files[0]}"]
    out += ["```", "", f"[Signing and verification]({url}/blob/{'main' if preview else tag}/docs/code-signing.md)", "", "</details>", ""]
    owner = "@" + REPO.split("/")[0].lower()
    others = [c for c in contributors if c.lower() != owner]
    if others:
        out += ["## Thank you", "", "Thanks to " + ", ".join(others) + ".", ""]
    if previous:
        out.append(f"[Full changelog]({url}/compare/{previous}...{commit if preview else tag})")
    return "\n".join(out).strip() + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tag", nargs="?")
    parser.add_argument("--dry-run", action="store_true", help="Validate without writing files or changing refs")
    parser.add_argument("--ci", action="store_true")
    parser.add_argument("--notes", type=Path)
    args = parser.parse_args()
    env = os.environ
    prod = args.ci and env.get("GITHUB_EVENT_NAME") == "push"
    nightly = args.ci and not prod and env.get("PREVIEW") == "nightly"
    if args.ci:
        require(prod or env.get("GITHUB_EVENT_NAME") == "workflow_dispatch", "Unsupported event")
    base = "v" + tomllib.loads(Path("Cargo.toml").read_text())["workspace"]["package"]["version"]
    tag = env["GITHUB_REF_NAME"] if prod else args.tag or base
    current, channel, sections = source(".", tag)
    head = run("git", "rev-parse", "HEAD")
    build = True
    if prod:
        previous = gate(tag, current, env["GITHUB_SHA"])
    elif args.ci:
        require(head == env["GITHUB_SHA"], "Preview commit mismatch")
        entries = history()
        if nightly:
            from nightly import plan
            tag, previous, sections, build = plan(head, entries)
            channel = "nightly"
        else:
            previous = policy(tag, current, entries, git_code, False)
    else:
        tags = run("git", "tag", "--list", "v*").splitlines()
        entries = [{"tag_name": t, "draft": False, "prerelease": "-" in t,
                    "assets": [{"name": "historical.apk"}]} for t in tags if TAG.fullmatch(t) or t == "v0.3.0-beta"]
        previous = policy(tag, current, entries, git_code, False)
        if not entries:
            print("No local release tags. Remote history and signing checks remain mandatory.")
    meta = dict(tag=tag, version=base[1:], code=current, channel=channel, sha=head,
                production=str(prod).lower(), build=str(build).lower())
    print(json.dumps(meta))
    if args.dry_run:
        return
    if args.notes or args.ci:
        people = []
        if previous:
            raw = run("git", "log", "--format=%aN%x00%aE", f"{previous}..HEAD").splitlines()
            labels = set()
            for entry in raw:
                name, _, email = entry.partition("\0")
                if label := contributor_label(name.strip(), email):
                    labels.add(label)
            people = sorted(labels, key=str.lower)
        target = args.notes or Path("release-notes.md")
        target.write_text(notes(tag, sections, previous, people, args.ci and not prod, head), encoding="utf-8")
    if args.ci:
        with open(env["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
            for k, v in meta.items():
                print(f"{k}={v}", file=out)
        with open(env["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as out:
            print(f"### {tag} · {channel} · {head}\n", file=out)
            if not prod:
                print("Preview only. Production signing continuity was not verified.", file=out)
            if not build:
                print("No new application changes to preview.", file=out)


if __name__ == "__main__":
    main()
