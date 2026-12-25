# Copyright 2023--present rgconf developers
"""Write the page of the manual that lists every imported parameter.

The page comes from generated/parameter_map.tsv, and the repository does not keep it.
"""

from pathlib import Path

from fetch_sources import read_tsv

ROOT = Path(__file__).resolve().parents[1]
PARAMETER_MAP = ROOT / "generated" / "parameter_map.tsv"
PAGE = ROOT / "docs" / "source" / "reference" / "source-parameter-map.rst"


def render() -> str:
    lines = [
        "Imported source parameter map",
        "=============================",
        "",
        "Generated from ``generated/parameter_map.tsv``. Each entry records the",
        "source declaration, type, default, and source section. A blank default",
        "means the source declaration has no default. Units remain those stated",
        "by the named source API when the source map has no unit annotation.",
        "Entries that carry a mapping name the rgconf schema field (``unmapped``",
        "when rgconf has none, ``abi`` for ABI bookkeeping) and the eOn option",
        "(``none`` when eOn has no counterpart).",
        "",
    ]
    for row in read_tsv(PARAMETER_MAP):
        default = row["default"] or "(no source default)"
        section = f"; section {row['section']}" if row["section"] else ""
        mapping = ""
        if row["rgconf"]:
            mapping = f"; rgconf ``{row['rgconf']}``; eOn ``{row['eon']}``. {row['note']}"
        lines.append(
            f"* ``{row['repo']}:{row['struct']}.{row['field']}`` -- "
            f"``{row['type']}``, default ``{default}``; "
            f"``{row['relpath']}:{row['line']}``{section}{mapping}"
        )
    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    PAGE.parent.mkdir(parents=True, exist_ok=True)
    PAGE.write_text(render(), encoding="utf-8")
