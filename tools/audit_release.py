"""Check a local Windows release against this checkout without extracting it.

Run from the repository after staging new public files and building -Package.
Example: python -B tools/audit_release.py dist/MouseFeat-Windows-x64.zip

Before committing, scan the *staged* blobs (not the working copies):
    python -B tools/audit_release.py --staged
Use --history to scan all locally reachable commit trees and commit messages.
These are offline heuristic checks. They never print matched values.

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

# Also reject force-added settings, renamed files, encrypted keys and settings
# nested inside a sample ZIP. This is independent of the user's gitignore.
PRIVATE_PATH = re.compile(
    r"(?i)(?:^|/)(?:(?:\.?secrets|credentials)/|(?:\.env(?:\..*)?|.*\.env"
    r"|(?:studio-api|api-settings|api-config|api-keys|endpoint\.local|model\.local|credentials|secrets?)\..*"
    r"|api\.(?:json|toml|ya?ml)|endpoint\.json"
    r"|.*\.local\.(?:json|toml|ya?ml)|.*(?:credentials|secrets)\.json.*|.*\.(?:key|pfx|p12|pem))$)")
ASSIGNMENT = re.compile(
    r"""(?ix)\b((?:\w+[_-])?(?:api[_-]?key|access[_-]?token|auth[_-]?token|client[_-]?secret
    |protectedkey|protectedprofile|base[_-]?url|endpoint|api[_-]?(?:url|model)|reasoning[_-]?effort)
    |(?:default|service|cloud)(?:endpoint|model|effort|url)
    |model|token|effort)\b["']?\s*[:=]\s*@?["']([^"'\r\n]+)["']""")
ENV_ASSIGNMENT = re.compile(
    r"(?im)^[ \t]*(?:export[ \t]+)?(?:\$env:)?(?:\w+[_-])?"
    r"(?:api[_-]?key|access[_-]?token|api[_-]?model|api[_-]?url|base[_-]?url|endpoint(?=[ \t]*[:=][ \t]*https?://))"
    r"[ \t]*[:=][ \t]*([^\s'\x22]+)")
BEARER = re.compile(r"(?i)\bbearer +([a-z0-9._~+/-]{12,})")
SERVICE_URL = re.compile(r"""(?i)https?://[^\s"'<>]+?/(?:v\d+/)?(?:chat/completions|responses|messages)\b""")
API_CONTEXT = re.compile(r"(?i)api[_-]?key|endpoint|protectedkey|chat/completions|reasoning[_-]?effort")
MODEL_ID = re.compile(r"(?i)\bgpt[-_ ]?\d+(?:\.\d+)?\b")


def placeholder(value):
    return value.startswith(("$", "{", "<", "fake-", "test-", "demo-")) or value.casefold() in {
        "example", "placeholder", "your_api_key", "your_model", "redacted", "***"}


def synthetic_url(value):
    return re.fullmatch(
        r"(?i)https?://(?:[\w.-]+\.(?:invalid|test|example)|(?:[\w.-]+\.)?example\.(?:com|net|org))"
        r"(?::\d+)?(?:/[\w./-]*)?", value) is not None


def api_setting(data):
    """Distinguish API configuration from animation model names and field definitions."""
    if data.startswith((b"\xff\xfe", b"\xfe\xff")):
        data = data.decode("utf-16", errors="replace").encode()
    elif b"\0" in data[:2048]:
        # Managed binaries store literal URLs as UTF-16LE, without field names.
        if b"MZ" != data[:2]:
            return False
        data = b"\n".join(re.findall(rb"(?:[\x20-\x7e]\0){8,}", data)).replace(b"\0", b"")
    text = data.decode("utf-8", errors="replace").replace('\\"', '"')
    if any(not synthetic_url(m[0]) for m in SERVICE_URL.finditer(text)):
        return True
    if any(not placeholder(m[1]) for m in BEARER.finditer(text)):
        return True
    if any(not placeholder(m[1]) and not synthetic_url(m[1]) for m in ENV_ASSIGNMENT.finditer(text)):
        return True
    context = API_CONTEXT.search(text)
    if context and MODEL_ID.search(text):
        return True
    for key, value in ASSIGNMENT.findall(text):
        # WPF LinearGradientBrush.EndPoint is a pair of drawing coordinates.
        # Keep string endpoints, including URLs elsewhere in XAML, in scope.
        if (key == "EndPoint" and "<LinearGradientBrush" in text
                and re.fullmatch(r"(?:\d+(?:\.\d+)?|\.\d+),\s*(?:\d+(?:\.\d+)?|\.\d+)", value)):
            continue
        key = key.casefold()
        if key in {"model", "token", "effort"} and not context:
            continue
        if key.endswith(("url", "endpoint")) and synthetic_url(value):
            continue
        if not placeholder(value):
            return True
    return False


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
    require(not PRIVATE_PATH.search(name), f"Private settings file in {name}")
    require(not MARKERS.search(data) and not any(s in data for s in WIDE_MARKERS),
            f"Review possible private path or credential in {name}")
    require(not api_setting(data), f"Review literal API parameters in {name}")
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


def index_blobs(changes_only):
    changed = set(run("git", "diff", "--cached", "--no-renames", "--name-only",
                      "--diff-filter=ACMRT", "-z").split("\0")) if changes_only else None
    for entry in run("git", "ls-files", "--stage", "-z").split("\0"):
        if not entry:
            continue
        metadata, name = entry.split("\t", 1)
        mode, oid, stage = metadata.split()
        require(stage == "0" and mode.startswith("100"), f"Review Git entry {name}")
        if changed is None or name in changed:
            yield name, oid


def history_blobs():
    # A blob can be referenced by different paths in different commits.
    for commit in run("git", "rev-list", "--all").splitlines():
        for entry in run("git", "ls-tree", "-rz", commit).split("\0"):
            if entry:
                metadata, name = entry.split("\t", 1)
                _, kind, oid = metadata.split()
                if kind == "blob":
                    yield name, oid


def check_git(blobs):
    unique = sorted(set(blobs))
    with subprocess.Popen(["git", "cat-file", "--batch"], cwd=ROOT,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
        try:
            for name, oid in unique:
                proc.stdin.write((oid + "\n").encode("ascii"))
                proc.stdin.flush()
                header = proc.stdout.readline().split()
                require(len(header) == 3 and header[1] == b"blob", f"Missing Git blob for {name}")
                data = proc.stdout.read(int(header[2]))
                require(proc.stdout.read(1) == b"\n", f"Truncated Git blob for {name}")
                check_bytes(name, data)
        finally:
            proc.stdin.close()
    require(proc.returncode == 0, "Git object scan failed")
    print(f"PASS  {len(unique)} Git file versions checked")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("archive", nargs="?", type=Path)
    mode.add_argument("--staged", action="store_true")
    mode.add_argument("--history", action="store_true")
    args = parser.parse_args()
    if args.staged:
        check_git(index_blobs(True))
        return
    if args.history:
        check_bytes("commit messages", run("git", "log", "--all", "--format=%B", "-z").replace("\0", "\n").encode())
        check_git(history_blobs())
        return
    check_git(index_blobs(True))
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
