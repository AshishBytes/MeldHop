"""Maintain one generated branch. Only an owner-merged bot PR can create a tag."""
import argparse
import json
import os
import re
import tomllib
from pathlib import Path

from release import ANDROID, REPO, WEB, code, git_code, history, policy, require, run, source, version

BRANCH = "automation/release"
RC = "apps/desktop/meldhop.rc"
FILES = ("Cargo.toml", "Cargo.lock", ANDROID, RC, WEB, "CHANGELOG.md")
OWNER = REPO.split("/")[0]


def next_tag(current):
    (major, minor, patch, *_), channel = version(current)
    require(channel == "stable", "Finish the current prerelease first")
    return "v1.0.0" if major == 0 else f"v{major}.{minor}.{patch + 1}"


def replace(text, pattern, value, expected=1):
    result, count = re.subn(pattern, lambda m: m[1] + value + m[2], text, flags=re.M)
    require(count == expected, f"Unexpected metadata layout ({count} matches)")
    return result


def notes(text, tag, date, changes):
    parts = re.split(r"^## \[Unreleased\][ \t]*\n", text, flags=re.M)
    require(len(parts) == 2, "Keep exactly one Unreleased heading")
    before, rest = parts
    split = re.search(r"^## ", rest, re.M)
    require(split, "Missing previous release")
    body = rest[:split.start()].strip()
    if not body:
        # Plain, reviewable text only. Never interpret titles as workflow commands.
        lines = []
        for subject in changes:
            title = re.sub(r"[^\w .,#():+/-]", " ", subject).strip()[:160]
            if title:
                lines.append("- " + title)
        require(lines, "Nothing to release")
        body = "### Changed\n" + "\n".join(lines)
    return f"{before}## [Unreleased]\n\n## [{tag[1:]}] - {date}\n\n{body}\n\n{rest[split.start():]}"


def render(files, tag, floor, date, changes):
    value = tag[1:]
    numeric, channel = version(tag)
    require(channel == "stable", "Expected a stable release")
    result = files.copy()
    result["Cargo.toml"] = replace(files["Cargo.toml"], r'^(version = ")[^"]+("$)', value)
    packages = [p for p in tomllib.loads(files["Cargo.lock"])["package"]
                if "source" not in p and p["name"].startswith("meldhop")]
    require(len(packages) >= 5, "Missing workspace packages")
    result["Cargo.lock"] = replace(files["Cargo.lock"],
        r'^(name = "meldhop(?:-[a-z0-9-]+)?"\nversion = ")[^"]+("$)', value, len(packages))
    new_code = max(code(files[ANDROID]), floor) + 1
    require(1 <= new_code <= 2100000000, "Android code exhausted")
    gradle = replace(files[ANDROID], r"^([ \t]*versionCode +)\d+($)", str(new_code))
    result[ANDROID] = replace(gradle, r"^([ \t]*versionName +')[^']+('$)", value)
    rc = replace(files[RC], r"^((?:FILE|PRODUCT)VERSION +)[\d,]+($)",
                 ",".join(map(str, (*numeric[:3], 0))), 2)
    result[RC] = replace(rc, r'^( +VALUE "(?:File|Product)Version", ")[^"]+("$)', value, 2)
    result[WEB] = replace(files[WEB], r'^(<meta name="meldhop-version" content=")[^"]+(">)$', value)
    result["CHANGELOG.md"] = notes(files["CHANGELOG.md"], tag, date, changes)
    return result


def api(endpoint, *args):
    return json.loads(run("gh", "api", f"repos/{REPO}/{endpoint}", *args))


def check_merge(pr, slug, sha, head_tree, merged_tree, files):
    require(pr["merged"] and pr["merged_by"]["login"] == OWNER
            and pr["base"]["repo"]["full_name"] == pr["head"]["repo"]["full_name"] == REPO
            and pr["base"]["ref"] == "main" and pr["head"]["ref"] == BRANCH
            and pr["user"]["login"] == f"{slug}[bot]", "Not the owner-merged release PR")
    require(re.fullmatch("[0-9a-f]{40}", sha) and sha == pr["merge_commit_sha"]
            and head_tree == merged_tree, "Merge differs from reviewed tree")
    require(set(files) == set(FILES), "Release PR must only change version metadata and notes")


def protected(rules):
    condition = rules.get("conditions", {}).get("ref_name", {})
    return (rules.get("target") == "tag" and rules.get("enforcement") == "active"
            and "refs/tags/v*" in condition.get("include", []) and not condition.get("exclude")
            and {"deletion", "update", "non_fast_forward"} <= {r["type"] for r in rules["rules"]})


def tag_merge(event, slug, floor):
    pr = event["pull_request"]
    sha = run("git", "rev-parse", "HEAD")
    head = pr["head"]["sha"]
    require(re.fullmatch("[0-9a-f]{40}", head), "Invalid PR SHA")
    # The reviewed head may disappear after squash and auto-delete. Query its tree via API.
    check_merge(pr, slug, sha, api(f"git/commits/{head}")["tree"]["sha"],
                run("git", "rev-parse", "HEAD^{tree}"),
                run("git", "diff", "--name-only", "HEAD^1", "HEAD").splitlines())
    require(api("git/ref/heads/main")["object"]["sha"] == sha, "Main advanced. Review recovery.")
    prior = tomllib.loads(run("git", "show", "HEAD^1:Cargo.toml"))["workspace"]["package"]["version"]
    tag = next_tag("v" + prior)
    current, _, _ = source(".", tag)
    require(current > max(floor, code(run("git", "show", "HEAD^1:" + ANDROID))),
            "Android versionCode must exceed all distributed builds")
    require(protected(api("rulesets/29885229")), "Release tag protection changed")
    ensure_new_tag(tag, sha, current)


def ensure_new_tag(tag, sha, current):
    existing = run("git", "tag", "--list", tag)
    if existing:
        require(run("git", "rev-parse", f"refs/tags/{tag}^{{commit}}") == sha,
                "Tag already points elsewhere")
        print("Tag already exists on the reviewed commit. Check Release before recovery.")
        return
    policy(tag, current, history(), git_code)
    # GitHub's create-ref endpoint rejects races. Never update, delete or force a tag.
    ref = api("git/refs", "-X", "POST", "-f", f"ref=refs/tags/{tag}", "-f", f"sha={sha}")
    require(ref["object"]["sha"] == sha, "Unexpected tag response")


def prepare(slug, floor):
    sha = run("git", "rev-parse", "HEAD")
    require(api("git/ref/heads/main")["object"]["sha"] == sha, "Stale preparation run")
    releases = history()
    old = "v" + tomllib.loads(Path("Cargo.toml").read_text())["workspace"]["package"]["version"]
    if not any(r["tag_name"] == old and not r["draft"] for r in releases):
        print("Current source has no published release yet. Do not advance the version again.")
        return
    if run("git", "rev-parse", f"refs/tags/{old}^{{commit}}") == sha:
        return
    tag = next_tag(old)
    require(not run("git", "tag", "--list", tag), "Target tag already exists")
    floor = max([floor] + [git_code(r["tag_name"]) for r in releases if not r["draft"]
                          and any(a["name"].lower().endswith(".apk") for a in r["assets"])])
    changes = run("git", "log", "--first-parent", "--format=%s", f"{old}..HEAD").splitlines()
    date = run("git", "show", "-s", "--format=%cs", "HEAD")
    files = render({p: Path(p).read_text() for p in FILES}, tag, floor, date, changes)
    for path, data in files.items():
        Path(path).write_text(data, encoding="utf-8")
    current, _, _ = source(".", tag)
    policy(tag, current, releases, git_code)
    run("python3", "-B", "scripts/automation/release.py", tag, "--dry-run")
    run("cargo", "metadata", "--locked", "--no-deps", "--format-version", "1")
    require(set(run("git", "diff", "--name-only").splitlines()) == set(FILES), "Unexpected files")
    bot = f"{slug}[bot]"
    prs = api(f"pulls?state=open&base=main&head={OWNER}:{BRANCH}")
    require(len(prs) <= 1 and all(pr["user"]["login"] == bot for pr in prs),
            "Unmanaged release PR. Inspect the branch before retrying.")
    ref = f"refs/heads/{BRANCH}"
    old_tip = run("git", "branch", "-r", "--list", f"origin/{BRANCH}", "--format=%(objectname)")
    title = f"Release MeldHop {tag}"
    if old_tip:
        previous = api("commits/" + old_tip)
        require((previous.get("author") or {}).get("login") == bot
                and previous["commit"]["message"].startswith("Release MeldHop v"),
                "Preserving non-bot changes on the release branch")
    run("git", "add", "--", *FILES)
    if not old_tip or run("git", "write-tree") != run("git", "rev-parse", old_tip + "^{tree}"):
        uid = run("gh", "api", "users/" + bot, "--jq", ".id")
        run("git", "-c", "user.name=" + bot, "-c", f"user.email={uid}+{bot}@users.noreply.github.com",
            "commit", "-m", title)
        # Only the generated branch may be refreshed. A concurrent edit fails the lease.
        run("git", "-c", "credential.helper=", "-c", "credential.helper=!gh auth git-credential",
            "push", f"--force-with-lease={ref}:{old_tip}", "origin", f"HEAD:{ref}")
    body = (f"Proposes {tag} from {sha} with Android versionCode {current}. "
            "Check every distributed APK, release notes, CI, device sign-off and a manual Release "
            "preview on this branch. Edit Unreleased on main to change the notes. "
            "Owner merge authorizes the protected tag and starts production signing and publication.")
    if prs:
        api("pulls/" + str(prs[0]["number"]), "-X", "PATCH", "-f", "title=" + title, "-f", "body=" + body)
    else:
        api("pulls", "-X", "POST", "-f", "base=main", "-f", "head=" + BRANCH,
            "-f", "title=" + title, "-f", "body=" + body)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["prepare", "tag"])
    action = parser.parse_args().action
    require(os.environ["GITHUB_REPOSITORY"] == REPO and os.environ["GITHUB_REF"] == "refs/heads/main",
            "Only the upstream main branch may run this job")
    slug = os.environ["APP_SLUG"]
    require(re.fullmatch("[a-z0-9-]+", slug), "Invalid app slug")
    floor = int(os.getenv("DISTRIBUTED_ANDROID_CODE") or "0")
    event = os.environ["GITHUB_EVENT_NAME"]
    if action == "prepare":
        require(event in {"push", "workflow_dispatch"}, "Wrong preparation event")
        prepare(slug, floor)
    else:
        require(event == "pull_request", "A merged PR event is required")
        tag_merge(json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text()), slug, floor)


if __name__ == "__main__":
    main()
