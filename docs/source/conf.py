# Copyright 2023--present rgconf developers
"""Sphinx configuration for the rgconf documentation site."""

from __future__ import annotations

import importlib.util
import json
import os
import re
import tomllib
from pathlib import Path

_SOURCE_DIR = Path(__file__).resolve().parent
_DOCS_DIR = _SOURCE_DIR.parent
_REPO_ROOT = _DOCS_DIR.parent

project = "rgconf"
copyright = "2023--present rgconf developers"
author = "Rohit Goswami"
version = tomllib.loads((_REPO_ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"][
    "package"
]["version"]
release = version

extensions = [
    "sphinx.ext.intersphinx",
    "sphinx.ext.mathjax",
]
for _ext in ("sphinx_copybutton", "sphinx_design", "sphinx_sitemap"):
    if importlib.util.find_spec(_ext):
        extensions.append(_ext)

templates_path = ["_templates"]
exclude_patterns = ["_build", "Thumbs.db", ".DS_Store"]

# -- Intersphinx -------------------------------------------------------------
intersphinx_timeout = 5
intersphinx_mapping = {
    "python": ("https://docs.python.org/3", None),
    "rgpot": ("https://rgpot.rgoswami.me", None),
    "rgdesc": ("https://rgdesc.rgoswami.me", None),
    "rgmin": ("https://rgmin.rgoswami.me", None),
    "rgsaddle": ("https://rgsaddle.rgoswami.me", None),
    "rgsafemath": ("https://rgsafemath.rgoswami.me", None),
}

# -- HTML output (Shibuya theme) ---------------------------------------------
html_theme = "shibuya" if importlib.util.find_spec("shibuya") else "alabaster"
html_title = "rgconf"
html_baseurl = "https://rgconf.rgoswami.me/"
sitemap_url_scheme = "{link}"
sitemap_excludes = ["search.html", "genindex.html"]
html_static_path = ["_static"]
html_css_files = ["custom.css"]
html_favicon = "_static/favicon.svg"
html_extra_path = [".nojekyll", "robots.txt", "../llms.txt", "../llms-full.txt"]

html_context = {
    "source_type": "github",
    "source_user": "OmniPotentRPC",
    "source_repo": "rgconf",
    "source_version": "main",
    "source_docs_path": "/docs/orgmode/",
}

if html_theme == "shibuya":
    html_theme_options = {
        "show_ai_links": False,
        "accent_color": "amber",
        "color_mode": "dark",
        "dark_code": True,
        "globaltoc_expand_depth": 1,
        "light_logo": "_static/logo-light.svg",
        "dark_logo": "_static/logo-dark.svg",
        "github_url": "https://github.com/OmniPotentRPC/rgconf",
        "nav_links": [
            {"title": "Tutorials", "url": "tutorials/resolve"},
            {"title": "How-to", "url": "howto/ecosystem-integration"},
            {"title": "Reference", "url": "reference/schemas"},
            {"title": "Explanation", "url": "explanation/architecture"},
            {"title": "Stats", "url": "stats"},
            {
                "title": "API",
                "children": [
                    {
                        "title": "Rust API (rustdoc)",
                        "url": "https://rgconf.rgoswami.me/api/rgconf/",
                        "summary": "Generated rustdoc for rgconf and capnp-wire modules",
                        "external": True,
                    },
                    {
                        "title": "C11 ABI 0.2.0 (rgconf.h)",
                        "url": "https://github.com/OmniPotentRPC/rgconf/blob/main/include/rgconf.h",
                        "summary": "Stable C11 ABI header and Meson rgconf-schema contract",
                        "external": True,
                    },
                    {
                        "title": "PyPI (rgconf)",
                        "url": "https://pypi.org/project/rgconf/",
                        "summary": "PyO3 _core and ctypes bindings for Python",
                        "external": True,
                    },
                    {
                        "title": "crates.io (rgconf)",
                        "url": "https://crates.io/crates/rgconf",
                        "summary": "Core resolver crate, CLI, and C ABI cdylib",
                        "external": True,
                    },
                ],
            },
            {
                "title": "Ecosystem",
                "children": [
                    {
                        "title": "Research Portal",
                        "url": "https://research.rgoswami.me/software/",
                        "summary": "Catalog of research software",
                    },
                    {
                        "title": "SciMap",
                        "url": "https://scimap.rgoswami.me/",
                        "summary": "Cross-section of repositories, features, and dependencies",
                    },
                    {
                        "title": "eOn",
                        "url": "https://eondocs.org/",
                        "summary": "Adaptive kinetic Monte Carlo for long-timescale dynamics",
                    },
                    {
                        "title": "GPRidge",
                        "url": "https://gpridge.rgoswami.me/",
                        "summary": "Gaussian-process surrogate saddle and NEB engine",
                    },
                    {
                        "title": "rgpot",
                        "url": "https://rgpot.rgoswami.me/",
                        "summary": "Potential-energy library and Cap'n Proto RPC server",
                    },
                    {
                        "title": "rgdesc",
                        "url": "https://rgdesc.rgoswami.me/",
                        "summary": "Atomistic structural descriptors (SOAP, ACE, pair, Steinhardt)",
                    },
                    {
                        "title": "rgmin",
                        "url": "https://rgmin.rgoswami.me/",
                        "summary": "Local first-order minimization over eindir objectives",
                    },
                    {
                        "title": "rgsaddle",
                        "url": "https://rgsaddle.rgoswami.me/",
                        "summary": "Band, minimum-mode, and IRC saddle sessions over rgmin",
                    },
                    {
                        "title": "cpmdc",
                        "url": "https://cpmdc.rgoswami.me/",
                        "summary": "Stable C ABI and Cap'n Proto interface for embedding OpenCPMD",
                    },
                    {
                        "title": "rgsafemath",
                        "url": "https://rgsafemath.rgoswami.me/",
                        "summary": "Certified IEEE-754 kernels, ReproAcc, and Q16.112 Ozaki-II GEMM",
                    },
                    {
                        "title": "d-SEAMS",
                        "url": "https://docs.dseams.info/",
                        "summary": "Ice, clathrate, and ring topology for molecular-dynamics trajectories",
                    },
                    {
                        "title": "rgpycrumbs",
                        "url": "https://rgpycrumbs.rgoswami.me/",
                        "summary": "Fit surfaces, match structures, and plot atomistic simulations",
                    },
                    {
                        "title": "chemparseplot",
                        "url": "https://chemparseplot.rgoswami.me/",
                        "summary": "Read electronic-structure and reaction-path output into Python",
                    },
                    {
                        "title": "anneal",
                        "url": "https://anneal.rgoswami.me/",
                        "summary": "Bound-constrained global optimization and simulated annealing",
                    },
                    {
                        "title": "rsx-rs",
                        "url": "https://rsx.rgoswami.me/",
                        "summary": "RAD-seq marker depth tables and two-group association tests",
                    },
                ],
            },
        ],
    }

    html_sidebars = {
        "**": [
            "sidebars/localtoc.html",
            "sidebars/repo-stats.html",
            "sidebars/edit-this-page.html",
        ],
    }

copybutton_prompt_text = r"\$ "
copybutton_prompt_is_regexp = True

linkcheck_ignore = [
    r"https://doi\.org/.*",
    r"https://rgconf\.rgoswami\.me/api/.*",
]

_SITE_ORIGIN = "https://rgconf.rgoswami.me/"
_DESCRIPTION_LIMIT = 155
_DEFAULT_DESCRIPTION = (
    "Single-source Cap'n Proto configuration schema, 8-layer deterministic "
    "resolver, CODATA 2018 units, and RFC 9162 provenance for Rust, C11, and Python."
)
_PUNCT_TO_ASCII = str.maketrans(
    {
        "\u2014": "-",
        "\u2013": "-",
        "\u2018": "'",
        "\u2019": "'",
        "\u201c": '"',
        "\u201d": '"',
        "\u2026": "...",
        "\u00a0": " ",
        "\u2212": "-",
    }
)

_RGCONF_FAQ = (
    (
        "Why use one Cap'n Proto schema instead of per-repo configuration files?",
        "Maintaining parallel INI, TOML, and Cap'n Proto tables across solvers "
        "causes silent default drift and conflicting unit conventions. rgconf "
        "bundles 15 Cap'n Proto schemas covering 1,602 parameters across 41 "
        "domains, folding 8 layers with 6 compatibility profiles and recording "
        "every resolved field and runtime edit in an RFC 9162 transparency log.",
    ),
    (
        "Does a C, C++, or Fortran consumer need Cargo just to use rgconf schemas?",
        "No. Passing -Dschema_only=true to the Meson subproject exports the "
        "rgconf-schema dependency with schemadir, potential_schema, common_schema, "
        "gpridge_schema, and eon_schema variables without invoking Cargo or rustc.",
    ),
    (
        "How do Rust solver crates adopt rgconf without overriding crate-local defaults?",
        "Enable the capnp-wire feature on rgconf and decode presence-aware Patch "
        "structs (OptFloat64, OptUInt32, OptBool). Each union discriminates unset "
        "from value, so solver crates overlay only fields explicitly supplied by "
        "the caller and leave crate defaults untouched.",
    ),
    (
        "What happened to potentials-schema and eon-schema?",
        "OmniPotentRPC/potentials-schema is consolidated into potential.capnp and "
        "common.capnp at protocol minor 7, and eon-schema is retired into eon.capnp "
        "plus INI aliases on RgConf. Existing INI and TOML job files keep loading "
        "through compatibility profiles with explicit deprecation reporting.",
    ),
)


def _ascii_text(text: str) -> str:
    text = text.translate(_PUNCT_TO_ASCII)
    text = "".join(ch if ord(ch) < 128 else " " for ch in text)
    return re.sub(r"\s+", " ", text).strip()


_DANGLING_WORDS = {
    "a",
    "an",
    "and",
    "as",
    "at",
    "by",
    "for",
    "from",
    "in",
    "of",
    "on",
    "or",
    "such",
    "than",
    "the",
    "to",
    "with",
}


def _tidy_clip(window: str) -> str:
    if window.count("(") > window.count(")"):
        cut = window.rfind("(")
        if cut >= 40:
            window = window[:cut]
    window = window.rstrip(" ,;:-")
    words = window.split(" ")
    while len(words) > 6 and words[-1].strip(" ,;:").casefold() in _DANGLING_WORDS:
        words.pop()
    return " ".join(words).rstrip(" ,;:-")


def _clip_description(text: str, limit: int = _DESCRIPTION_LIMIT) -> str:
    text = _ascii_text(text)
    if len(text) <= limit:
        return text
    window = text[:limit]
    sentence_at = -1
    for idx, ch in enumerate(window):
        if ch in ".!?" and idx >= 40:
            nxt = window[idx + 1] if idx + 1 < len(window) else " "
            if nxt.isspace() or idx + 1 == len(window):
                sentence_at = idx
    if sentence_at >= 40:
        return _tidy_clip(window[: sentence_at + 1].strip())
    space = window.rfind(" ")
    if space >= 40:
        return _tidy_clip(window[:space])
    return _tidy_clip(window)


def _first_paragraph(doctree) -> str:
    if doctree is None:
        return ""
    from docutils import nodes

    paragraphs = (
        doctree.findall(nodes.paragraph)
        if hasattr(doctree, "findall")
        else doctree.traverse(nodes.paragraph)
    )
    for node in paragraphs:
        parent = getattr(node, "parent", None)
        if parent is not None and parent.__class__.__name__ in {"caption", "legend"}:
            continue
        text = _ascii_text(node.astext())
        if len(text) < 40 or len(text.split()) < 6:
            continue
        return text
    return ""


def _software_jsonld() -> str:
    payload = {
        "@context": "https://schema.org",
        "@type": "SoftwareSourceCode",
        "name": "rgconf",
        "version": release,
        "codeRepository": "https://github.com/OmniPotentRPC/rgconf",
        "url": "https://rgconf.rgoswami.me",
        "license": "https://opensource.org/licenses/MIT",
        "programmingLanguage": ["Rust", "C", "C++", "Python", "Cap'n Proto"],
        "author": {
            "@type": "Person",
            "@id": "https://research.rgoswami.me/#person",
            "name": "Rohit Goswami",
            "url": "https://research.rgoswami.me/",
            "sameAs": [
                "https://orcid.org/0000-0002-2393-8056",
                "https://github.com/HaoZeke",
                "https://rgoswami.me/",
            ],
        },
    }
    return json.dumps(payload, ensure_ascii=True).replace("<", "\\u003c")


def _faq_jsonld() -> str:
    payload = {
        "@context": "https://schema.org",
        "@type": "FAQPage",
        "mainEntity": [
            {
                "@type": "Question",
                "name": question,
                "acceptedAnswer": {"@type": "Answer", "text": answer},
            }
            for question, answer in _RGCONF_FAQ
        ],
    }
    return json.dumps(payload, ensure_ascii=True).replace("<", "\\u003c")


def _inject_seo_context(app, pagename, templatename, context, doctree) -> None:
    del app, templatename
    canonical = _SITE_ORIGIN if pagename == "index" else f"{_SITE_ORIGIN}{pagename}.html"
    paragraph = _first_paragraph(doctree)
    chosen = _DEFAULT_DESCRIPTION if pagename == "index" else (paragraph or _DEFAULT_DESCRIPTION)
    description = _clip_description(chosen) or _clip_description(_DEFAULT_DESCRIPTION)
    meta = context.get("meta")
    if not isinstance(meta, dict):
        meta = {}
        context["meta"] = meta
    meta["description"] = description
    context["pageurl"] = canonical
    context["rgconf_description"] = description
    context["rgconf_canonical_url"] = canonical
    context["rgconf_software_jsonld"] = _software_jsonld()
    if pagename in {"index", "explanation/architecture"}:
        context["rgconf_faq_jsonld"] = _faq_jsonld()


def _edit_org_source(app, pagename, templatename, context, doctree) -> None:
    del app, templatename, doctree
    org = _DOCS_DIR / "orgmode" / f"{pagename}.org"
    if not org.is_file():
        context["edit_source_link"] = lambda filename: None
        return
    url = (
        "https://github.com/"
        f"{html_context['source_user']}/{html_context['source_repo']}/blob/"
        f"{html_context['source_version']}{html_context['source_docs_path']}"
        f"{pagename}.org"
    )
    context["edit_source_link"] = lambda filename: url


def _sync_llms_files(app, exception) -> None:
    if exception is not None or app.builder.format != "html":
        return
    outdir = Path(app.outdir)
    for name in ("llms.txt", "llms-full.txt"):
        src = _DOCS_DIR / name
        if src.exists():
            dst = outdir / name
            if not dst.exists() or os.path.getmtime(src) > os.path.getmtime(dst):
                dst.write_text(src.read_text(encoding="utf-8"), encoding="utf-8")


def _keep_content_ids(app, doctree, docname):
    """Keep permalinks on tables and equations inside Shibuya scroll containers."""
    from docutils import nodes

    for box in doctree.findall(nodes.container):
        if len(box) != 1 or not box["ids"]:
            continue
        if not {"table-wrapper", "math-wrapper"}.intersection(box["classes"]):
            continue
        child = box[0]
        if isinstance(child, (nodes.table, nodes.math_block)):
            box["ids"] = [key for key in box["ids"] if key not in child["ids"]]


def setup(app) -> None:
    app.connect("doctree-resolved", _keep_content_ids)
    app.connect("html-page-context", _inject_seo_context)
    app.connect("html-page-context", _edit_org_source, priority=900)
    app.connect("build-finished", _sync_llms_files)
