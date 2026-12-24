"""Check or update xtop's Python and Rust release versions together."""

import argparse
from pathlib import Path
import re


ROOT = Path(__file__).resolve().parents[1]
# Match only the project records. Cargo.lock can contain other packages at the
# same version, and registry entries have a source following their version.
FIELDS = {
    "pyproject.toml": r'^\[project\]\r?\nname = "xtop"\r?\nversion = "([^"]+)"',
    "src/xtop/__init__.py": r'^__version__ = "([^"]+)"',
    "native/Cargo.toml": r'^\[package\]\r?\nname = "xtop-rpi"\r?\nversion = "([^"]+)"',
    "native/Cargo.lock": r'^\[\[package\]\]\r?\nname = "xtop-rpi"\r?\nversion = "([^"]+)"(?!\r?\nsource = )',
}


def version_tuple(version):
    parts = version.split(".")
    if len(parts) != 3 or not all(re.fullmatch(r"0|[1-9][0-9]{0,19}", part) for part in parts):
        raise ValueError(f"Expected a stable X.Y.Z version, got {version!r}")
    numbers = tuple(map(int, parts))
    if max(numbers) >= 2**64:
        raise ValueError("Version component exceeds Cargo's u64 limit")
    return numbers


def release_version(requested):
    fields = {}
    for filename, pattern in FIELDS.items():
        path = ROOT / filename
        text = path.read_bytes().decode("utf-8")
        matches = list(re.finditer(pattern, text, re.MULTILINE))
        if len(matches) != 1:
            raise ValueError(f"Expected one xtop version in {filename}")
        fields[path] = matches[0]

    versions = {match.group(1) for match in fields.values()}
    if len(versions) != 1:
        raise ValueError("Version mismatch across Python and Rust files")
    current = versions.pop()
    previous = version_tuple(current)
    if requested is None or requested == current:
        return current
    if version_tuple(requested) < previous:
        raise ValueError(f"Cannot downgrade from {current} to {requested}")

    for path, match in fields.items():
        start, end = match.span(1)
        updated = match.string[:start] + requested + match.string[end:]
        path.write_bytes(updated.encode("utf-8"))
    return requested


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("version", nargs="?", help="New stable version (X.Y.Z)")
    args = parser.parse_args()
    try:
        print(release_version(args.version))
    except ValueError as exc:
        parser.error(str(exc))
