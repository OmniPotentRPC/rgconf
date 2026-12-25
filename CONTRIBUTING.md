# Contributing to rgconf

Bug reports, fixes, tests and pages for the manual are welcome.
Report a security problem as [SECURITY.md](SECURITY.md) describes, not in a public issue.

## Build and test

The library needs Rust 1.85 or newer.
Its features `capnp-wire` and `steer` also need the Cap'n Proto compiler, `capnp`.

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
```

The Python module is built with maturin and tested with pytest:

```bash
maturin develop --manifest-path python/Cargo.toml
pytest python/tests
```

The pages of the manual are Org files in `docs/orgmode`.
[pixi](https://pixi.sh) brings Emacs, Sphinx and Rust, and writes the site to `docs/build`:

```bash
pixi run -e docs docbld
```

## Code

- A public configuration struct is `#[non_exhaustive]`, has `Default`, and gets its values through `with_*` setters.
- A provenance leaf goes through the crate `rfc9162`.
- Production code calls neither `unwrap_or` nor `clamp`, and `clippy.toml` refuses both.
- A tolerance has a name, so a bare literal such as `1e-6` does not stand in an expression.
- A new source file begins with the line `Copyright 2023--present rgconf developers`.
- A comment stays only for a licence, a public interface, the reason why an `unsafe` block is sound, or a limit that comes from outside this repository.

## Commits and pull requests

1. Branch from `develop`.
2. Write each message as a [Conventional Commit](https://www.conventionalcommits.org/), such as `fix(input): read a tab in an INI key`.
3. Describe what a user notices in a file `docs/newsfragments/+NAME.KIND.md`. `KIND` is `added`, `changed`, `deprecated`, `removed`, `fixed` or `security`.

The workflow `policy` checks the size of new files, the workflows, the dependencies in each `Cargo.lock` and the commit messages.

## Releases

A release is a tag `vX.Y.Z` on `main`.
towncrier collects the files in `docs/newsfragments` into [CHANGELOG.md](CHANGELOG.md).
The tag publishes the crates on crates.io and the Python package on PyPI.
