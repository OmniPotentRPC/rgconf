# Copyright 2023--present rgconf developers
"""The manual of rgconf. CITATION.cff and meerkat.toml give what is not here."""

extensions = ["sphinx_ookcite", "meerkat.sphinx_site"]
copyright = "2023--present rgconf developers"

ookcite_collections = {"eon": "vHUlEf95XzN2"}
intersphinx_mapping = {
    "python": ("https://docs.python.org/3", None),
    "rgpot": ("https://rgpot.rgoswami.me", None),
    "rgdesc": ("https://rgdesc.rgoswami.me", None),
    "rgmin": ("https://rgmin.rgoswami.me", None),
    "rgsaddle": ("https://rgsaddle.rgoswami.me", None),
    "rgsafemath": ("https://rgsafemath.rgoswami.me", None),
}

html_theme_options = {"accent_color": "amber", "color_mode": "dark"}
meerkat_api_pages = {"api": "target/doc"}
meerkat_nav_links = [
    {
        "title": "API",
        "children": [
            {
                "title": "Rust API (rustdoc)",
                "url": "api/rgconf/index.html",
                "resource": True,
                "summary": "Generated rustdoc for rgconf and capnp-wire modules",
            },
            {
                "title": "C11 ABI 0.2.0 (rgconf.h)",
                "url": "https://github.com/OmniPotentRPC/rgconf/blob/main/include/rgconf.h",
                "summary": "Stable C11 ABI header and Meson rgconf-schema contract",
            },
            {
                "title": "PyPI (rgconf)",
                "url": "https://pypi.org/project/rgconf/",
                "summary": "PyO3 _core and ctypes bindings for Python",
            },
            {
                "title": "crates.io (rgconf)",
                "url": "https://crates.io/crates/rgconf",
                "summary": "Core resolver crate, CLI, and C ABI cdylib",
            },
        ],
    }
]

meerkat_programming_languages = ["Rust", "C", "C++", "Python", "Cap'n Proto"]
_QUESTIONS = [
    {
        "question": "Why use one Cap'n Proto schema instead of per-repo configuration files?",
        "answer": "Maintaining parallel INI, TOML, and Cap'n Proto tables across solvers "
        "causes silent default drift and conflicting unit conventions. rgconf "
        "bundles 15 Cap'n Proto schemas covering 1,803 parameters across 45 "
        "domains, folding 8 layers with 6 compatibility profiles and recording "
        "every resolved field and runtime edit in an RFC 9162 transparency log.",
    },
    {
        "question": "Does a C, C++, or Fortran consumer need Cargo just to use rgconf schemas?",
        "answer": "No. Passing -Dschema_only=true to the Meson subproject exports the "
        "rgconf-schema dependency with schemadir, potential_schema, common_schema, "
        "gpridge_schema, and eon_schema variables without invoking Cargo or rustc.",
    },
    {
        "question": "How do Rust solver crates adopt rgconf without overriding crate-local defaults?",
        "answer": "Enable the capnp-wire feature on rgconf and decode presence-aware Patch "
        "structs (OptFloat64, OptUInt32, OptBool). Each union discriminates unset "
        "from value, so solver crates overlay only fields explicitly supplied by "
        "the caller and leave crate defaults untouched.",
    },
    {
        "question": "What happened to potentials-schema and eon-schema?",
        "answer": "OmniPotentRPC/potentials-schema is consolidated into potential.capnp and "
        "common.capnp at protocol minor 10, and eon-schema is retired into eon.capnp "
        "plus INI aliases on RgConf. Existing INI and TOML job files keep loading "
        "through compatibility profiles with explicit deprecation reporting.",
    },
]
meerkat_faq_pages = dict.fromkeys(("index", "explanation/architecture"), _QUESTIONS)
