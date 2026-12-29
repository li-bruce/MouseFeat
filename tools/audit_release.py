"""Check a local Windows release against this checkout without extracting it.

Run from the repository after staging new public files and building -Package.
Example: python -B tools/audit_release.py dist/MouseFeat-Windows-x64.zip

Needs Git, a cached Windows GNU build toolchain and Python 3.14 or Python
3.10+ with zstandard for the compressed Blender project. No network access.
These checks detect packaging mistakes. Human review of asset provenance
and license terms is still necessary.
"""
import argparse
from io import BytesIO
import os
from pathlib import Path, PurePosixPath
import re
import subprocess
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[1]
TARGET = "x86_64-pc-windows-gnu"
BINARIES = {"MouseFeat.exe", "MouseFeat.2D.exe", "MouseFeat.3D.exe",
            "MouseFeat.Studio.exe", "mousefeat_preview.dll"}
ROOT_FILES = {"README.md", "LICENSE", "THIRD_PARTY_NOTICES.txt"}
SAMPLE_FORMATS = {".png", ".json", ".txt", ".csv"}
ASSET_FORMATS = SAMPLE_FORMATS | {".md", ".gif", ".mp4", ".glb", ".blend", ".zip"}
SPECIAL = {"docs/.nojekyll", "templates/creator.html", "templates/blender/mousefeat_rig.py"}
MARKERS = re.compile(
    rb"(?i:[a-z]:[/\\]+users[/\\]+|/(?:users|home)/[^/\x00\s]+/|file:/{3}[a-z]:/)"
    rb"|-----BEGIN (?:OPENSSH |RSA |EC )?PRIVATE KEY-----"
    rb"|\b(?:gh[pousr]_[a-zA-Z0-9]{36,}|github_pat_[a-zA-Z0-9_]{50,}|AKIA[A-Z0-9]{16}"
    rb"|sk-(?:proj-|svcacct-)?[a-zA-Z0-9_-]{40,})"
)
WIDE_MARKERS = tuple(s.encode("utf-16le") for s in (
    "\\Users\\", "/Users/", "/home/", "file:///", "github_pat_", "PRIVATE KEY-----"))


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def run(*command, env=None):
    return subprocess.check_output(command, cwd=ROOT, env=env).decode("utf-8")


def check_notices():
    """Use the actual tree for the target. Cargo.lock also lists other CPU targets."""
    env = os.environ.copy()
    rust = ROOT / "build/rust/bin"
    if (rust / "cargo.exe").exists():
        env["PATH"] = str(rust) + os.pathsep + env["PATH"]
        env["CARGO_HOME"] = str(ROOT / "build/cargo")
    cargo = str(rust / "cargo.exe") if (rust / "cargo.exe").exists() else "cargo"
    rustc = str(rust / "rustc.exe") if (rust / "rustc.exe").exists() else "rustc"
    version = run(rustc, "--version", env=env).strip()
    text = (ROOT / "THIRD_PARTY_NOTICES.txt").read_text(encoding="utf-8")
    require(version in text and TARGET in text and "--- COPYING.RUNTIME" in text,
            "Review toolchain notices with tools/GenerateNotices.ps1")
    tree = run(cargo, "tree", "--manifest-path", "native/Cargo.toml", "--locked",
               "--offline", "--target", TARGET, "--prefix", "none", "--format",
               "{p} [{l}]", "--edges", "normal,build", "--no-dedupe", env=env)
    crates = {line.replace(" (proc-macro)", "") for line in tree.splitlines()
              if not line.startswith("mousefeat ")}
    listed = {f"{name} v{ver} {terms}" for name, ver, terms in
              re.findall(r"^--- ([\w-]+) (\S+)  (\[.+\])$", text, re.MULTILINE)}
    require(crates and crates == listed,
            "Dependency versions or license expressions changed. Review tools/GenerateNotices.ps1")
    print(f"PASS  {len(crates)} target and build dependency notices, {version}")


def check_bytes(name, data):
    # Never echo a matched string, even on failure.
    require(not MARKERS.search(data) and not any(s in data for s in WIDE_MARKERS),
            f"Review possible private path or credential in {name}")
    if name.endswith(".blend") and data.startswith(b"\x28\xb5\x2f\xfd"):
        try:
            from compression import zstd
            decoded = zstd.decompress(data)
        except ImportError:
            try:
                import zstandard
            except ImportError:
                raise SystemExit("Use Python 3.14 or install zstandard to check Blender files")
            with zstandard.ZstdDecompressor().stream_reader(BytesIO(data)) as reader:
                decoded = reader.read()
        require(decoded.startswith(b"BLENDER"), f"Invalid Blender project in {name}")
        check_bytes(name + " (decompressed)", decoded)
    if name.endswith(".zip"):
        with ZipFile(BytesIO(data)) as sample:
            for item in members(sample):
                require(PurePosixPath(item).suffix.lower() in SAMPLE_FORMATS,
                        f"Unexpected sample format in {name}")
                check_bytes(name + "/" + item, sample.read(item))


def members(archive):
    # Reject paths that would alias one another on a Windows installation.
    names = archive.namelist()
    require(len({n.casefold() for n in names}) == len(names), "Duplicate ZIP entry")
    for name in names:
        require("\\" not in name and ":" not in name and
                all(part not in ("", ".", "..") and part == part.rstrip(" .")
                    for part in name.split("/")), "Invalid ZIP member name")
    return set(names)


def public_files(tracked):
    files = set(ROOT_FILES)
    for name in tracked:
        if name.startswith(("docs/", "templates/", "examples/", "pets/")):
            if name.startswith("docs/site/") or name == "docs/index.html":
                continue
            require(name in SPECIAL or PurePosixPath(name).suffix.lower() in ASSET_FORMATS,
                    f"Review new distribution format for {name}")
            files.add(name)
    return files


def check_build_inputs(tracked):
    # build.ps1 compiles and embeds entire directories. An ignored input can
    # reach a PE resource even when its filename is absent from the ZIP.
    for folder, pattern in (("src", "**/*.cs"), ("src/Studio", "*.xaml"),
                            ("pets", "*.pet.json"), ("templates", "**/*"),
                            ("native/src", "**/*.rs")):
        for path in (ROOT / folder).glob(pattern):
            if path.is_file() and path.suffix != ".pyc":
                name = path.relative_to(ROOT).as_posix()
                require(name in tracked, f"Review untracked build input {name}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    args = parser.parse_args()
    check_notices()
    tracked = set(run("git", "ls-files", "-z").rstrip("\0").split("\0"))
    check_build_inputs(tracked)
    expected = public_files(tracked)
    for name in sorted(tracked):
        path = ROOT / name
        require(path.is_file() and not path.is_symlink(), f"Review tracked path {name}")
        check_bytes(name, path.read_bytes())
    print(f"PASS  {len(tracked)} tracked files including nested samples and Blender data")
    with ZipFile(args.archive) as archive:
        names = members(archive)
        extra = names - expected - BINARIES
        missing = (expected | BINARIES) - names
        require(not extra and not missing,
                f"Review package list: unexpected {sorted(extra)}, missing {sorted(missing)}")
        for name in sorted(names):
            source = args.archive.parent if name in BINARIES else ROOT
            data = archive.read(name)
            require(data == (source / name).read_bytes(), f"Release byte mismatch for {name}")
            if name in BINARIES:
                check_bytes(name, data)
    print(f"PASS  {len(names)} package entries match the source tree and local build")


if __name__ == "__main__":
    main()
