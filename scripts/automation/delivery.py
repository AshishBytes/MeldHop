"""Production only. Every mutation is conditional on remote state and a validated tag."""
import json
import os
from pathlib import Path
import subprocess
import tempfile

from bundle import checksums, sha
from release import REPO, assets, gate, git_code, history, policy, production_context, remote_tag, require, run, source, version


def check_record(record, tag, draft):
    require(record["tag_name"] == tag and record["draft"] is draft, "Release state changed")
    require(record["prerelease"] == (version(tag)[1] != "stable"), "Wrong release channel")
    files = record["assets"]
    require(sorted(a["name"] for a in files) == sorted(assets(tag))
            and all(a["state"] == "uploaded" and a["size"] > 0 for a in files), "Incomplete remote assets")


def verify_download(record, tag, draft, expected):
    check_record(record, tag, draft)
    with tempfile.TemporaryDirectory() as directory:
        folder = Path(directory)
        for a in record["assets"]:
            path = folder / a["name"]
            with path.open("xb") as out:
                subprocess.run(["gh", "api", "-H", "Accept: application/octet-stream",
                                f"repos/{REPO}/releases/assets/{int(a['id'])}"], stdout=out, check=True)
            require(path.stat().st_size == a["size"] and sha(path) == sha(Path("dist") / path.name),
                    "Uploaded asset mismatch")
        require(checksums(folder, tag) == expected, "Downloaded checksum manifest changed")


def draft_identity(record):
    # Fetching the draft files can itself change the download counters.
    files = sorted((a["name"], a["id"], a["size"], a.get("digest")) for a in record["assets"])
    return record["id"], record["name"], record["body"], files


def publish(tag, head, digest, channel, code):
    # No --clobber, tag creation, draft adoption or update of published releases.
    pre = channel != "stable"
    args = ["gh", "release", "create", tag, "--repo", REPO, "--verify-tag", "--draft",
            "--title", f"MeldHop {tag}", "--notes-file", "release-notes.md"]
    if pre:
        args.append("--prerelease")
    response = run(*args, *[f"dist/{name}" for name in assets(tag)])
    print("Draft created. Checking immutable bundle against its downloaded files.")
    matched = [r for r in history() if r["tag_name"] == tag]
    require(response and len(matched) == 1 and matched[0]["draft"], "Ambiguous draft. Inspect manually.")
    record = matched[0]
    verify_download(record, tag, True, digest)
    url = f"repos/{REPO}/releases/{int(record['id'])}"
    fresh = json.loads(run("gh", "api", url))
    check_record(fresh, tag, True)
    require(draft_identity(fresh) == draft_identity(record) and remote_tag(tag) == head, "Draft or tag changed")
    policy(tag, code, [r for r in history() if r["id"] != record["id"]], git_code)
    require(checksums(Path("dist"), tag) == digest, "Local bundle changed")
    run("gh", "api", "--method", "PATCH", url, "-F", "draft=false",
        "-F", f"prerelease={str(pre).lower()}", "-f", f"make_latest={str(not pre).lower()}")


def main():
    env = os.environ
    tag, head, digest = env["TAG"], env["GITHUB_SHA"], env["DIGEST"]
    version(tag)
    require(env["PRODUCTION"] == "true", "Production only")
    production_context(env, tag, run("git", "rev-parse", "HEAD"), remote_tag(tag),
                       subprocess.run(["git", "merge-base", "--is-ancestor", head,
                                       "refs/remotes/origin/main"]).returncode == 0)
    code, channel, _ = source(".", tag)
    require(checksums(Path("dist"), tag) == digest, "Build checksum mismatch")
    if env["STAGE"] == "publish":
        gate(tag, code, head)
        publish(tag, head, digest, channel, code)
    else:
        require(env["STAGE"] == "post", "Invalid stage")
        record = json.loads(run("gh", "api", f"repos/{REPO}/releases/tags/{tag}"))
        verify_download(record, tag, False, digest)
        latest = json.loads(run("gh", "api", f"repos/{REPO}/releases/latest"))
        require((latest["tag_name"] == tag) == (channel == "stable"), "Incorrect latest stable pointer")


if __name__ == "__main__":
    main()
