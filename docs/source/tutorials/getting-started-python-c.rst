===========================================
Getting started with Python and the C11 ABI
===========================================


``rgconf`` exposes identical resolution semantics across Python (``rgconf._core``
PyO3 extension with automatic ``ctypes`` fallback to ``librgconf_c_abi``), C11
(``include/rgconf.h``, ABI 0.2.0), and Meson subproject builds (including a
Cargo-free ``schema_only`` mode).

Python bindings
---------------

Install from PyPI
~~~~~~~~~~~~~~~~~

.. code:: bash

    python -m pip install "rgconf==0.6.0"

When building from a local checkout, run
``maturin develop --manifest-path python/Cargo.toml``.
That installs the native PyO3 ``_core`` extension beside
``python/rgconf/__init__.py``.
If ``_core`` is not compiled, the package falls back to ``librgconf_c_abi.so``
(searched via ``RGCONF_C_ABI``, then ``target/debug`` and ``target/release``). A
nanobind module in ``bind/ext.cpp`` also wraps the C ABI for C++ Python builds.

Resolve INI, TOML, JSON, and CLI overlays
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~

.. code:: python

    from rgconf import (
        abi_version,
        catalog,
        profile_defaults,
        resolve_ini_detailed,
        resolve_ini_fields,
        resolve_json_fields,
        resolve_toml_with_cli,
    )

    # Check compiled ABI contract (0.2.0 -> 0x000200).
    assert abi_version() == ((0 << 16) | (2 << 8) | 0)

    # Flat canonical dictionary with native Python scalar/list types.
    fields = resolve_ini_fields(
        "eonLegacyIni",
        "[Optimizer]\nconverged_force = 0.03\n[Nudged Elastic Band]\nimages = 7\n",
        "client.ini",
    )
    assert fields["optimizer.convergence.forceToleranceEvPerAngstrom"] == 0.03
    assert fields["band.imageCount"] == 9

    # Detailed provenance envelope with status, layer, origin, via, unit, mutability.
    detailed = resolve_ini_detailed(
        "eonLegacyIni",
        "[Optimizer]\nconverged_force = 0.03\n",
        "client.ini",
    )
    entry = detailed["fields"]["band.convergence.forceToleranceEvPerAngstrom"]
    assert entry["value"] == 0.03
    assert entry["status"] == "derivedFromUnset"

    # Layer CLI flags on top of a gpridge TOML file.
    toml_doc = '[run]\nmax_iterations = 25\n[oracle]\npotential = "lj"\n'
    layered = resolve_toml_with_cli(
        "gpridgeLegacyToml",
        toml_doc,
        ["--max-iterations", "77"],
        "gpr.toml",
    )
    assert layered["fields"]["band.convergence.maxIterations"]["value"] == 77
    assert layered["fields"]["band.convergence.maxIterations"]["layer"] == "cliFlag"

    # JSON input and catalog / profile introspection.
    from_json = resolve_json_fields(
        "eonLegacyIni",
        '{"Optimizer": {"converged_force": 0.025}}',
        "client.json",
    )
    assert from_json["optimizer.convergence.forceToleranceEvPerAngstrom"] == 0.025

    cat = catalog()
    assert cat["paramCount"] == 1623
    defaults = profile_defaults("gpridgeLegacyToml")
    assert defaults["band.convergence.maxIterations"] == 200

C11 ABI 0.2.0
-------------

The public C header is ``include/rgconf.h``. Every function that allocates a
returned string writes a NUL-terminated heap buffer to ``\*out_text``, returns
``0`` on success (non-zero on failure with ``\*out_text = NULL``), and records the
diagnostic in thread-local storage readable via ``rgconf_last_error()``. Release
every returned buffer with ``rgconf_free()`` (``rgconf_free(NULL)`` is a safe
no-op).

Minimal C11 example
~~~~~~~~~~~~~~~~~~~

.. code:: c

    #include "rgconf.h"

    #include <stdio.h>

    int main(void) {
        if (rgconf_abi_version() != RGCONF_ABI_VERSION) {
            fprintf(stderr, "ABI mismatch: runtime=0x%x header=0x%x\n",
                    rgconf_abi_version(), RGCONF_ABI_VERSION);
            return 1;
        }

        const char *toml = "[run]\nmax_iterations = 25\n[oracle]\npotential = \"lj\"\n";
        const char *argv[] = {"--max-iterations", "77"};
        char *json_out = NULL;

        if (rgconf_resolve_toml_with_cli_json(
                "gpridgeLegacyToml", toml, "gpr.toml", 2, argv, &json_out) != 0) {
            fprintf(stderr, "rgconf error: %s\n", rgconf_last_error());
            return 1;
        }

        printf("%s\n", json_out);
        rgconf_free(json_out);
        return 0;
    }

Build and install with Meson
~~~~~~~~~~~~~~~~~~~~~~~~~~~~

Build ``librgconf_c_abi.so`` (or ``.dylib`` on macOS), install ``include/rgconf.h``,
install all 15 ``.capnp`` schemas to ``${datadir}/rgconf/schema``, and emit
``rgconf.pc``:

.. code:: bash

    meson setup build --buildtype=release --prefix="$HOME/.local"
    meson compile -C build
    meson test -C build
    meson install -C build

Link against an installed prefix with ``pkg-config``:

.. code:: bash

    cc -std=c11 app.c $(pkg-config --cflags --libs rgconf) -o app

Use Meson subproject dependencies (full vs schema\_only)
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~

C/C++/Fortran repositories consuming ``rgconf`` as a Meson subproject can choose
between the compiled C ABI and the Cargo-free schema bundle:

.. code:: meson

    # Full C11 ABI + headers + schema variables (requires Cargo):
    rgconf_dep = dependency('rgconf', fallback: ['rgconf', 'rgconf_dep'])

    # Schema files only -- skips Cargo and rustc completely:
    rgconf_schema = dependency(
      'rgconf-schema',
      fallback: ['rgconf', 'rgconf_schema_dep'],
      default_options: ['schema_only=true'],
    )
    schema_dir = rgconf_schema.get_variable('schemadir')
    potential_capnp = rgconf_schema.get_variable('potential_schema')
    common_capnp = rgconf_schema.get_variable('common_schema')

C prototypes are declared in ``include/rgconf.h``. Python exports are the
``__all__`` list in ``python/rgconf/__init__.py`` (15 callables, including
``cite``, ``get_citations``, and ``write_bibtex``). Parameter definitions:
:doc:`/reference/parameters`. Multi-repo recipes:
:doc:`/howto/ecosystem-integration`.
