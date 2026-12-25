# Copyright 2023--present rgconf developers
"""Fetch each upstream named in generated/sources.tsv at its pinned commit.

Every tree lands in its own directory under the destination, named as the
first column of the pin file, which is the layout import_parameters.py and
the map tests read.
"""

from __future__ import annotations

import argparse
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PINS = ROOT / "generated" / "sources.tsv"
_REPO_RE = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]*")
_COMMIT_RE = re.compile(r"[0-9a-f]{40}")


def _visible(value: str) -> bool:
    return bool(value) and value.isascii() and all(32 < ord(ch) < 127 for ch in value)


def read_tsv(path: Path) -> list[dict[str, str]]:
    """Read raw TSV. Quote characters are data, not csv syntax."""
    lines = path.read_text(encoding="utf-8").splitlines()
    if not lines:
        raise SystemExit(f"{path} is empty")
    header = lines[0].split("\t")
    if len(header) != len(set(header)):
        raise SystemExit(f"{path}: duplicate TSV header")
    rows: list[dict[str, str]] = []
    for number, line in enumerate(lines[1:], start=2):
        if not line:
            continue
        fields = line.split("\t")
        if len(fields) != len(header):
            raise SystemExit(
                f"{path}:{number}: {len(fields)} fields, expected {len(header)}"
            )
        rows.append(dict(zip(header, fields)))
    return rows


def _check_pin(repo: str, pin: dict[str, str]) -> None:
    if repo in {".", ".."} or not _REPO_RE.fullmatch(repo):
        raise SystemExit(f"unsafe repo name: {repo!r}")
    url = pin.get("url") or ""
    commit = pin.get("commit") or ""
    ref = pin.get("ref") or ""
    if not url.startswith("https://github.com/") or not _visible(url):
        raise SystemExit(f"unsafe git url for {repo}")
    if not _COMMIT_RE.fullmatch(commit):
        raise SystemExit(f"unsafe commit for {repo}")
    if not _visible(ref):
        raise SystemExit(f"unsafe ref for {repo}")


def read_pins(path: Path = PINS) -> dict[str, dict[str, str]]:
    pins: dict[str, dict[str, str]] = {}
    for row in read_tsv(path):
        try:
            repo = row["repo"]
        except KeyError as exc:
            raise SystemExit(f"{path}: pin row missing {exc}") from None
        _check_pin(repo, row)
        if repo in pins:
            raise SystemExit(f"duplicate pin for {repo}")
        pins[repo] = row
    return pins


def git(*args: str, cwd: Path) -> str:
    done = subprocess.run(
        ["git", *args],
        cwd=cwd,
        check=True,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    return done.stdout.strip()


def head(root: Path) -> str:
    """The commit that ``root`` is at, or an empty text if it has none."""
    done = subprocess.run(
        ["git", "rev-parse", "--verify", "-q", "HEAD"], cwd=root, capture_output=True, text=True
    )
    return done.stdout.strip()


def _repo_dest(parent: Path, repo: str) -> Path:
    if repo in {".", ".."} or not _REPO_RE.fullmatch(repo):
        raise SystemExit(f"unsafe repo name: {repo!r}")
    root = parent.resolve()
    target = (root / repo).resolve()
    if not target.is_relative_to(root):
        raise SystemExit(f"{repo} escapes {parent}")
    return root / repo


def fetch(pin: dict[str, str], dest: Path) -> None:
    _check_pin(pin["repo"], pin)
    dest.mkdir(parents=True, exist_ok=True)
    if not (dest / ".git").exists():
        git("init", "-q", cwd=dest)
        git("remote", "add", "--", "origin", pin["url"], cwd=dest)
    if head(dest) == pin["commit"]:
        return
    git("fetch", "-q", "--depth", "1", "--", "origin", pin["commit"], cwd=dest)
    git("checkout", "-q", "--detach", "FETCH_HEAD", cwd=dest)
    if head(dest) != pin["commit"]:
        raise SystemExit(f"{pin['repo']}: fetched {head(dest)}, expected {pin['commit']}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dest", type=Path)
    args = parser.parse_args()
    for repo, pin in read_pins().items():
        fetch(pin, _repo_dest(args.dest, repo))
        print(f"{repo} {pin['ref']} {pin['commit']}")


if __name__ == "__main__":
    main()
