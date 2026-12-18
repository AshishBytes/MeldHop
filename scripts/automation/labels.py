"""Base-branch code only. GitHub PR filenames are data, never executable inputs."""
from fnmatch import fnmatchcase
import json
import os
from pathlib import Path
import subprocess
from urllib.parse import quote

SIZES = ["size/XS", "size/S", "size/M", "size/L", "size/XL"]
EXCLUDE = ["generated/*", "build/*", "*.lock", "*-lock.json", "*.lockfile", "*/build/*", "target/*", "*/generated/*",
           "*.min.*", "*.generated.*", "*.png", "*.webp", "*.jpg", "*.jpeg", "*.gif", "*.ico",
           "*.ttf", "*.woff*", "*.otf", "*.apk", "*.zip", "*.so", "*.exe", "*.dll", "*.jar", "*.pdf"]


def rules():
    config = json.loads(Path(".github/labeler.yml").read_bytes())
    if not isinstance(config, dict) or not config or any(
        not label or not isinstance(globs, list) or not globs or
        not all(isinstance(pattern, str) and pattern for pattern in globs)
        for label, globs in config.items()
    ):
        raise ValueError("Expected label names with nonempty lists of path patterns")
    return config


def plan(files, config, existing, current):
    paths, lines = set(), 0
    for item in files:
        path = item["filename"]
        paths.add(path)
        if "previous_filename" in item:
            paths.add(item["previous_filename"])
        if item.get("patch") and not any(fnmatchcase(path.lower(), p) for p in EXCLUDE):
            lines += item["additions"] + item["deletions"]
    desired = {label for label, patterns in config.items() if any(
        fnmatchcase(path.lower(), pattern.lower()) for path in paths for pattern in patterns)}
    size = SIZES[sum(lines >= bound for bound in (10, 50, 200, 500))]
    desired.add(size)
    remove = (current & set(SIZES)) - {size}
    return (desired & existing) - current, remove, (set(config) | set(SIZES)) - existing


def api(path, *args, body=None):
    command = ["gh", "api", "repos/" + os.environ["GITHUB_REPOSITORY"] + "/" + path, *args]
    result = subprocess.run(command, capture_output=True, text=True,
                            input=json.dumps(body) if body is not None else None)
    if result.returncode:
        if "403" in result.stderr:
            raise PermissionError("Label token has restricted access")
        raise RuntimeError("GitHub label API failed")
    return json.loads(result.stdout or "null")


def pages(path):
    return [item for page in api(path + "?per_page=100", "--paginate", "--slurp") for item in page]


def main():
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_bytes())
    number = int(event["number"])
    pull = f"pulls/{number}"
    issue = f"issues/{number}/labels"
    files = pages(pull + "/files")
    latest = api(pull)
    if latest["head"]["sha"] != event["pull_request"]["head"]["sha"] or len(files) != latest["changed_files"]:
        print("::warning::Changed file list is incomplete or superseded. Skipping label changes.")
        return
    existing = {x["name"] for x in pages("labels")}
    current = {x["name"] for x in latest["labels"]}
    add, remove, missing = plan(files, rules(), existing, current)
    if missing:
        print("::warning::Missing repository labels (skipped) " + ", ".join(sorted(missing)))
    if add:
        api(issue, "--method", "POST", "--input", "-", body={"labels": sorted(add)})
    for label in sorted(remove):
        # Remove only a superseded size assignment from this PR.
        api(issue + "/" + quote(label, safe=""), "--method", "DELETE")
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as out:
        print(f"PR #{number} · {len(files)} files · {len(add)} labels added · {len(remove)} sizes removed", file=out)


if __name__ == "__main__":
    try:
        main()
    except PermissionError:
        print("::warning::Restricted token. Review labels manually for this pull request.")
