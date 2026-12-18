# Copyright 2023--present rgconf developers
"""Write llms.txt, llms-full.txt, and AGENTS.md from docs/orgmode."""

import csv
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORG = ROOT / "docs" / "orgmode"
PAGES = [
    "index.org",
    "tutorials/resolve.org",
    "tutorials/getting-started-rust.org",
    "tutorials/getting-started-python-c.org",
    "tutorials/fixed-energy-lineb.org",
    "howto/ecosystem-integration.org",
    "howto/extend-schema.org",
    "howto/deprecation.org",
    "reference/schemas.org",
    "reference/parameters.org",
    "explanation/architecture.org",
    "explanation/precedence.org",
    "explanation/upstream.org",
    "stats.org",
    "changelog.org",
    "citation.org",
]
PARAMETER_MAP = ROOT / "generated" / "parameter_map.tsv"
PARAMETER_REFERENCE = ROOT / "docs" / "source" / "reference" / "source-parameter-map.rst"
_INLINE_RST_RE = re.compile(r"@@rst:([^@]+)@@")


def body(path: Path) -> str:
    """Extract clean plain-text prose and code blocks from an Org-mode page."""
    lines = []
    in_export = False
    for raw in path.read_text(encoding="utf-8").splitlines():
        upper = raw.strip().upper()
        if upper.startswith("#+BEGIN_EXPORT"):
            in_export = True
            continue
        if upper.startswith("#+END_EXPORT"):
            in_export = False
            continue
        if in_export:
            continue
        if upper.startswith("#+TITLE:"):
            title = raw.split(":", 1)[1].strip()
            lines.append(f"## {title}")
            lines.append("")
            continue
        if raw.startswith("#+OPTIONS:") or raw.startswith("#+"):
            if upper.startswith("#+BEGIN_SRC"):
                lang = raw.strip().split()[1] if len(raw.strip().split()) > 1 else ""
                lines.append(f"```{lang}")
                continue
            if upper.startswith("#+END_SRC"):
                lines.append("```")
                continue
            continue
        cleaned = _INLINE_RST_RE.sub(r"\1", raw)
        lines.append(cleaned)
    return "\n".join(lines).strip() + "\n"


def parameter_reference() -> str:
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
    with PARAMETER_MAP.open(newline="", encoding="utf-8") as stream:
        for row in csv.DictReader(stream, delimiter="\t"):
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


def main() -> None:
    parts = []
    index = [
        "# rgconf",
        "",
        "> Single-source Cap'n Proto configuration schema (15 bundled schemas, 1,602 parameters across 41 domains), 8-layer deterministic resolver, CODATA 2018 units, and RFC 9162 provenance for Rust, C11 ABI 0.2.0, Python, Meson, and CLI.",
        "",
        "Generated from docs/orgmode. Do not edit by hand.",
        "",
        "## Documentation pages",
        "",
    ]
    for rel in PAGES:
        path = ORG / rel
        text = body(path)
        slug = rel.removesuffix(".org")
        url = "https://rgconf.rgoswami.me/" if slug == "index" else f"https://rgconf.rgoswami.me/{slug}.html"
        index.append(f"- [docs/orgmode/{rel}]({url})")
        parts.append(f"# {rel}\n\n{text}")
    source_parameters = parameter_reference()
    PARAMETER_REFERENCE.write_text(source_parameters, encoding="utf-8")
    index.append(
        "- [docs/source/reference/source-parameter-map.rst]"
        "(https://rgconf.rgoswami.me/reference/source-parameter-map.html)"
    )
    parts.append(f"# reference/source-parameter-map.rst\n\n{source_parameters}")
    (ROOT / "docs" / "llms.txt").write_text("\n".join(index) + "\n", encoding="utf-8")
    (ROOT / "docs" / "llms-full.txt").write_text("\n".join(parts), encoding="utf-8")
    agents = """# Agents

Generated from docs/orgmode by tools/generate_llm_docs.py.

Build with cargo. The workspace crate is `rgconf`. The C ABI is `rgconf-c-abi` and the header is `include/rgconf.h`. Python lives in `python/` (PyO3, module `_core`) and `bind/ext.cpp` (nanobind).

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
emacs --batch -l docs/export.el
python3 tools/generate_llm_docs.py
sphinx-build -b html -W -n docs/source docs/build
```

Public config structs are `#[non_exhaustive]` with `Default` and `with_*` setters. Provenance leaves go through the `rfc9162` crate. Production code does not call `unwrap_or` or `clamp`, and it does not introduce a bare `1e-N` literal. New files carry `Copyright 2023--present rgconf developers`.

"""
    agents += "\n".join(parts)
    (ROOT / "AGENTS.md").write_text(agents, encoding="utf-8")
    print("wrote docs/llms.txt docs/llms-full.txt AGENTS.md")


if __name__ == "__main__":
    main()
