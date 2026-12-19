# Copyright 2023--present rgconf developers

import os
import subprocess
import sys
from pathlib import Path

from rgconf import resolve_ini
from rgconf._citations import cite, format_bibtex, get_citations, reset_citations, write_bibtex

REPO = Path(__file__).resolve().parents[2]
TARGET_DIR = Path(os.environ.get("CARGO_TARGET_DIR", str(REPO / "target")))
BINARY = TARGET_DIR / "debug" / "rgconf"


def _clean_env() -> dict[str, str]:
    env = os.environ.copy()
    env.pop("PYTEST_CURRENT_TEST", None)
    for key in ("NO_CITE", "RG_NO_CITE", "RGCONF_NO_CITE"):
        env.pop(key, None)
    return env


def test_citation_keys_deduplicate_and_write_bibtex(tmp_path: Path) -> None:
    reset_citations()
    cite("rgconf_software")
    cite("rfc9162_ct")
    cite("rfc9162_ct")
    cite("rgconf_software")
    assert [entry.key for entry in get_citations()] == ["rgconf_software", "rfc9162_ct"]
    bib = format_bibtex()
    assert bib.count("@software{goswami_rgconf") == 1
    assert bib.count("@misc{rfc9162_ct") == 1
    written = write_bibtex(tmp_path / "rgconf_citations.bib")
    text = written.read_text(encoding="utf-8")
    assert text.count("@misc{rfc9162_ct") == 1


def test_resolve_records_the_software_citation_once() -> None:
    reset_citations()
    assert get_citations(include_always=False) == []
    resolve_ini("rgconfCanonical", "")
    resolve_ini("rgconfCanonical", "")
    assert [entry.key for entry in get_citations(include_always=False)] == ["rgconf_software"]


def test_python_exit_notice_respects_rgconf_no_cite() -> None:
    script = (
        "from rgconf._citations import cite, enable_atexit_citations\n"
        "enable_atexit_citations()\n"
        "cite('rgconf_software')\n"
        "cite('rfc9162_ct')\n"
        "cite('rfc9162_ct')\n"
    )
    loud = subprocess.run(
        [sys.executable, "-c", script],
        capture_output=True,
        text=True,
        env=_clean_env(),
        check=True,
    )
    assert loud.stdout == ""
    assert "Please cite" in loud.stderr
    assert loud.stderr.count("doi:10.17487/RFC9162") == 1

    quiet_env = _clean_env()
    quiet_env["RGCONF_NO_CITE"] = "1"
    quiet = subprocess.run(
        [sys.executable, "-c", script],
        capture_output=True,
        text=True,
        env=quiet_env,
        check=True,
    )
    assert quiet.stderr == ""


def test_cli_cite_bibtex_and_no_cite_opt_out() -> None:
    assert BINARY.is_file(), f"build rgconf before pytest: {BINARY}"
    env = _clean_env()
    bib = subprocess.run(
        [str(BINARY), "cite", "--bibtex"],
        capture_output=True,
        text=True,
        env=env,
        check=True,
    )
    assert bib.stdout.count("@software{goswami_rgconf") == 1
    assert bib.stdout.count("@misc{rfc9162_ct") == 1
    assert "Please cite" not in bib.stderr
    assert "Please cite" not in bib.stdout

    flagged = subprocess.run(
        [str(BINARY), "--no-cite", "resolve"],
        capture_output=True,
        text=True,
        env=env,
        check=True,
    )
    assert "profile " in flagged.stdout
    assert "Please cite" not in flagged.stderr
    assert "Please cite" not in flagged.stdout

    suppressed = _clean_env()
    suppressed["RGCONF_NO_CITE"] = "1"
    quiet = subprocess.run(
        [str(BINARY), "resolve"],
        capture_output=True,
        text=True,
        env=suppressed,
        check=True,
    )
    assert "profile " in quiet.stdout
    assert "Please cite" not in quiet.stderr
