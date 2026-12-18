"""Verify release outputs independently of the packaging tools."""
import argparse
import hashlib
import os
from pathlib import Path
import re
import struct
import zipfile

from release import assets, one, require, run, version

PORTABLE = {"meldhop.exe", "meldhop-desktop.exe", "portable.txt", "README-portable.txt", "README.md", "LICENSE"}


def sha(path):
    with path.open("rb") as src:
        return hashlib.file_digest(src, "sha256").hexdigest()


def machine(data):
    require(data[:2] == b"MZ" and len(data) >= 64, "Not a Windows binary")
    offset = struct.unpack_from("<I", data, 60)[0]
    require(data[offset:offset + 4] == b"PE\0\0", "Missing PE header")
    return struct.unpack_from("<H", data, offset + 4)[0]


def portable(path, arch):
    with zipfile.ZipFile(path) as archive:
        require(sorted(archive.namelist()) == sorted(PORTABLE), "Incorrect portable contents")
        for name in PORTABLE:
            data = archive.read(name)
            require(data, "Empty portable entry")
            if name.endswith(".exe"):
                require(machine(data) == {"x64": 0x8664, "arm64": 0xAA64}[arch], "Wrong Windows CPU")
            else:
                rel = Path("installer") / name if name.endswith(".txt") else Path(name)
                require(data.replace(b"\r\n", b"\n") == rel.read_bytes().replace(b"\r\n", b"\n"),
                        f"Wrong portable payload {name}")


def fingerprint(text):
    raw = one(r"^Signer #1 certificate SHA-256 digest: ([0-9a-fA-F]{64})\s*$", text, "APK signer")
    require(len(re.findall(r"^Signer #\d+ certificate SHA-256 digest:", text, re.M)) == 1,
            "Unexpected additional APK signer")
    return raw.lower()


def anchor():
    # Existing reviewed public fingerprint. Never bootstrap from this build.
    doc = Path("docs/code-signing.md").read_text(encoding="utf-8")
    pin = one(r"^\s*((?:[A-F0-9]{2}:){31}[A-F0-9]{2})\s*$", doc, "public SHA-256 certificate")
    return pin.replace(":", "").lower()


def check_cert(output, expected):
    require(fingerprint(output) == expected, "Android release signer changed. Publication blocked.")


def apk_metadata(badging, value, code):
    package = one(r"^package: (.*)$", badging, "APK package")
    for name, expected in (("name", "dev.nexrelay.sender"), ("versionCode", str(code)), ("versionName", value)):
        require(one(rf"(?:^| ){name}='([^']+)'", package, name) == expected, f"Incorrect APK {name}")
    require(one(r"^native-code:\s+(.+)$", badging, "native ABI").strip() == "'arm64-v8a'", "Wrong APK ABI")


def apk(path, value, code, prod):
    tools = Path(os.environ["ANDROID_HOME"]) / "build-tools/35.0.0"
    run(tools / "zipalign", "-c", "-P", "16", "4", path)
    signer = run(tools / "apksigner", "verify", "--print-certs", path)
    if prod:
        check_cert(signer, anchor())
    else:
        require(fingerprint(signer) != anchor(), "Preview must use an independent test key")
        print("Test-signed preview only. Production signing continuity was not verified.")
    apk_metadata(run(tools / "aapt", "dump", "badging", path), value, code)
    with zipfile.ZipFile(path) as z:
        data = z.read("lib/arm64-v8a/libmeldhop_android.so")
        require(data[:6] == b"\x7fELF\x02\x01" and data[18:20] == b"\xb7\x00", "Wrong JNI binary")


def checksums(folder, tag, generate=False):
    expected = set(assets(tag))
    manifest = folder / "SHA256SUMS.txt"
    files = list(folder.iterdir())
    require({p.name for p in files} == (expected - {manifest.name} if generate else expected),
            "Incomplete or extra release assets")
    require(all(p.is_file() and not p.is_symlink() and p.stat().st_size for p in files),
            "Empty or invalid release file")
    content = "".join(f"{sha(folder / name)}  {name}\n" for name in sorted(expected - {manifest.name}))
    if generate:
        with manifest.open("x", encoding="ascii", newline="\n") as out:
            out.write(content)
    require(manifest.read_bytes() == content.encode(), "Checksum list or file digest mismatch")
    return sha(manifest)


def verify(folder, tag, value, code, prod, expected=None):
    digest = checksums(folder, tag)
    if expected:
        require(digest == expected, "Bundle differs from previously verified build")
    _, channel = version(tag, nightly=not prod)
    require(channel == "nightly" or value == tag[1:], "Binary version mismatch")
    for arch in ("x64", "arm64"):
        prefix = folder / f"meldhop-windows-{arch}-{tag}"
        portable(Path(f"{prefix}.zip"), arch)
        # Inno's bootstrap executable can be x86 even for an ARM64 payload.
        require(machine(Path(f"{prefix}-setup.exe").read_bytes()) in (0x14c, 0x8664, 0xaa64),
                "Unknown installer architecture")
    apk(folder / assets(tag)[0], value, code, prod)
    return digest


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--generate", action="store_true")
    parser.add_argument("--compare", action="store_true")
    args = parser.parse_args()
    env = os.environ
    dist = Path("dist")
    if args.compare:
        require(checksums(dist, env["TAG"]) == env["DIGEST"], "Bundle changed")
        raise SystemExit(0)
    if args.generate:
        checksums(dist, env["TAG"], True)
    digest = verify(dist, env["TAG"], env["VERSION"], env["CODE"], env["PRODUCTION"] == "true")
    with open(env["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
        print(f"digest={digest}", file=out)
