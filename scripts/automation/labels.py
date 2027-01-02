"""Base-branch code only. GitHub PR filenames are data, never executable inputs."""
from fnmatch import fnmatchcase
import json
import os
from pathlib import Path
import re
import subprocess
from urllib.parse import quote

SIZES = ["size/XS", "size/S", "size/M", "size/L", "size/XL"]
KIND_MAP = {"fix": "bug", "new or changed": "enhancement"}
KIND_LABELS = frozenset(KIND_MAP.values())
HEADING_RE = re.compile(r"^#{1,6}[ \t]+")
KIND_HEADING_RE = re.compile(r"^##[ \t]+Kind[ \t]*#*[ \t]*$", re.IGNORECASE)
KIND_OPTION_RE = re.compile(r"^[ ]{0,3}[-*][ \t]+\[([ xX])\][ \t]+(Fix|New or changed):", re.IGNORECASE)
FENCE_RE = re.compile(r"^[ ]{0,3}(`{3,}|~{3,})")
EXCLUDE = ["generated/*", "build/*", "*.lock", "*-lock.json", "*.lockfile", "*/build/*", "target/*", "*/generated/*",
           "*.min.*", "*.generated.*", "*.png", "*.webp", "*.jpg", "*.jpeg", "*.gif", "*.ico",
           "*.ttf", "*.woff*", "*.otf", "*.apk", "*.zip", "*.so", "*.exe", "*.dll", "*.jar", "*.pdf"]


def strip_html_comments(text):
    parts, pos = [], 0
    while True:
        start = text.find("<!--", pos)
        if start == -1:
            parts.append(text[pos:])
            break
        parts.append(text[pos:start])
        end = text.find("-->", start + 4)
        if end == -1:
            break
        pos = end + 3
    return "".join(parts)


def parse_kind(body):
    if not isinstance(body, str) or not body:
        return None, False
    cleaned = strip_html_comments(body.replace("\r\n", "\n").replace("\r", "\n"))
    sections, current_section, fence = [], None, None
    for line in cleaned.split("\n"):
        marker = FENCE_RE.match(line)
        if fence is not None:
            if (marker and marker.group(1)[0] == fence[0] and len(marker.group(1)) >= len(fence)
                    and not line[marker.end():].strip()):
                fence = None
            continue
        if marker:
            fence = marker.group(1)
            continue
        if KIND_HEADING_RE.match(line):
            current_section = []
            sections.append(current_section)
        elif HEADING_RE.match(line):
            current_section = None
        elif current_section is not None:
            current_section.append(line)
    if len(sections) != 1:
        return None, False
    states = {}
    for line in sections[0]:
        match = KIND_OPTION_RE.match(line)
        if not match:
            continue
        key = match.group(2).lower()
        if key in states:
            return None, False
        states[key] = match.group(1).lower() == "x"
    checked = [KIND_MAP[key] for key, value in states.items() if value]
    if len(checked) == 1:
        return checked[0], False
    if len(checked) == 0 and set(states) == set(KIND_MAP):
        return None, True
    return None, False


def rules():
    config = json.loads(Path(".github/labeler.yml").read_bytes())
    if not isinstance(config, dict) or not config or any(
        not label or not isinstance(globs, list) or not globs or
        not all(isinstance(pattern, str) and pattern for pattern in globs)
        for label, globs in config.items()
    ):
        raise ValueError("Expected label names with nonempty lists of path patterns")
    return config


def plan(files, config, existing, current, body=None, action=""):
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
    selected, cleared = parse_kind(body)
    if selected is not None:
        desired.add(selected)
        if action == "edited":
            remove |= (current & KIND_LABELS) - {selected}
    elif cleared and action == "edited":
        remove |= current & KIND_LABELS
    wanted = set(config) | set(SIZES) | (desired & KIND_LABELS)
    return (desired & existing) - current, remove, wanted - existing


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
    action = event.get("action") if isinstance(event.get("action"), str) else ""
    add, remove, missing = plan(files, rules(), existing, current, body=latest.get("body"), action=action)
    if missing:
        print("::warning::Missing repository labels (skipped) " + ", ".join(sorted(missing)))
    if add:
        api(issue, "--method", "POST", "--input", "-", body={"labels": sorted(add)})
    for label in sorted(remove):
        # Remove only a superseded size or switched/cleared kind label from this PR.
        api(issue + "/" + quote(label, safe=""), "--method", "DELETE")
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as out:
        print(f"PR #{number} · {len(files)} files · {len(add)} labels added · {len(remove)} labels removed", file=out)


if __name__ == "__main__":
    try:
        main()
    except PermissionError:
        print("::warning::Restricted token. Review labels manually for this pull request.")
