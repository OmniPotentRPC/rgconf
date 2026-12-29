<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/source/_static/logo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/source/_static/logo-light.svg">
    <img alt="rgconf -- Cap'n Proto Configuration Single Source of Truth" src="docs/source/_static/logo-light.svg" width="380">
  </picture>
</p>

# rgconf

`rgconf` is the single-source Cap'n Proto configuration schema, 8-layer
deterministic parameter resolver, and RFC 9162 provenance library for the
OmniPotentRPC and TheochemUI ecosystem. It bundles 15 `.capnp` schemas covering
1,803 canonical parameters across 45 domains, folds defaults, compatibility
profiles, INI/TOML/JSON files, environment variables, CLI flags, and runtime
edits into one validated configuration, and audits snapshots and edits in an
RFC 9162 transparency log.

The workspace has four interfaces from one source:

- **Rust** (`rgconf`, with optional `capnp-wire` feature compiling all 15 `.capnp` schemas, and `steer` for programs that a user can steer while they run)
- **CLI** (`rgconf-cli`, binary `rgconf`: `resolve`, `explain`, `validate`, `describe`, `cite`, and as features `archive` and `steer`)
- **C11 ABI 0.2.0 & Meson** (`rgconf-c-abi`, `include/rgconf.h`, plus Cargo-free `schema_only=true` Meson wrap `rgconf-schema`)
- **Python** (`rgconf` PyO3 `_core` extension with automatic `ctypes` fallback)

## Install

Install the 0.10.0 CLI from crates.io and the matching Python package from PyPI:

```console
cargo install --locked rgconf-cli --version 0.10.0
python -m pip install "rgconf==0.10.0"
```

In Rust, add `rgconf` (optionally with `capnp-wire` to export typed Cap'n Proto
wire modules such as `rgconf::descriptor_capnp`, `rgconf::gpridge_capnp`,
`rgconf::eon_capnp`, and `rgconf::potential_capnp`):

```toml
[dependencies]
rgconf = { version = "0.10", features = ["capnp-wire"] }
```

For C, C++, or Fortran builds via Meson (or pass `-Dschema_only=true` to wrap
`rgconf-schema` without Cargo):

```console
meson setup build --buildtype=release --prefix="$HOME/.local"
meson install -C build
```

## Quick start

Resolve an eOn INI file and verify the RFC 9162 Merkle inclusion proof:

```console
rgconf resolve --profile eonLegacyIni --ini examples/lineb.ini
rgconf explain --profile eonLegacyIni --ini examples/lineb.ini
rgconf describe band.imageCount
```

In Python, layer CLI overrides onto a gpridge TOML job file:

```python
from rgconf import resolve_toml_with_cli

detailed = resolve_toml_with_cli(
    "gpridgeLegacyToml",
    '[run]\nmax_iterations = 25\n[oracle]\npotential = "lj"\n',
    ["--max-iterations", "77"],
    "gpr.toml",
)
assert detailed["fields"]["band.convergence.maxIterations"]["value"] == 77
assert detailed["fields"]["band.convergence.maxIterations"]["layer"] == "cliFlag"
```

## Documentation

The [documentation site](https://rgconf.rgoswami.me/) (authored in Org-mode
under `docs/orgmode/` and built with Sphinx + Shibuya) covers:

- **Tutorials**: [CLI quickstart](https://rgconf.rgoswami.me/tutorials/resolve.html), [Rust](https://rgconf.rgoswami.me/tutorials/getting-started-rust.html), [Python & C11 ABI](https://rgconf.rgoswami.me/tutorials/getting-started-python-c.html), [Fixed-energy LI-NEB](https://rgconf.rgoswami.me/tutorials/fixed-energy-lineb.html)
- **How-to guides**: [Ecosystem integration](https://rgconf.rgoswami.me/howto/ecosystem-integration.html), [Extending the schema](https://rgconf.rgoswami.me/howto/extend-schema.html), [Archive of a run](https://rgconf.rgoswami.me/howto/archive-a-run.html), [Steering](https://rgconf.rgoswami.me/howto/steer-a-run.html), [Deprecation & migration](https://rgconf.rgoswami.me/howto/deprecation.html)
- **Reference**: [Bundled schemas](https://rgconf.rgoswami.me/reference/schemas.html), [Parameters, profiles, units & APIs](https://rgconf.rgoswami.me/reference/parameters.html), [Rust API (rustdoc)](https://rgconf.rgoswami.me/api/rgconf/), [`include/rgconf.h`](include/rgconf.h)
- **Explanation**: [Architecture & SSoT](https://rgconf.rgoswami.me/explanation/architecture.html), [Precedence & mutability hooks](https://rgconf.rgoswami.me/explanation/precedence.html), [Upstream RFC 9162 gaps](https://rgconf.rgoswami.me/explanation/upstream.html)

See [CHANGELOG.md](CHANGELOG.md) for release notes and [CITATION.cff](CITATION.cff)
for citation metadata.

## Development

| Folder | What is in it |
|---|---|
| `crates/rgconf-core` | the library `rgconf`, with the 15 schemas in `schema/` |
| `crates/rgconf-cli`, `crates/rgconf-c-abi` | the program `rgconf` and the C interface |
| `include`, `python` | the C header and the Python package |
| `generated`, `tools` | the parameter map of the imported sources, and the scripts that write it |
| `docs/orgmode` | the pages of the manual |

`cargo test --workspace` runs the tests of the library, the program and the C interface.
[CONTRIBUTING.md](CONTRIBUTING.md) has the other commands and the rules for code.
[RELEASING.md](https://github.com/stackhands/.github/blob/main/RELEASING.md) describes a release.

## License

MIT. See [LICENSE](LICENSE).
