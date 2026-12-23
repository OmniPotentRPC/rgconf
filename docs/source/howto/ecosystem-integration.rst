=====================================
Integrate rgconf across the ecosystem
=====================================


``rgconf`` is the single source of truth for Cap'n Proto configuration and
potential wire schemas across 13 OmniPotentRPC and TheochemUI repositories.
Each consumer category adopts ``rgconf`` through the narrowest surface it needs:
Cargo-free Meson schemas for C/C++ engine shims, the C11 ABI or Python
bindings for legacy INI/TOML hosts, and feature-gated ``capnp-wire`` patch
overlays for Rust solver crates.

Integration matrix
------------------

.. table::

    +------------------+------------------------------------------------------------------------------------+---------------------------------------------------------------------+------------------------------------------------------------------------------------------------------------------+
    | Repository group | Repositories                                                                       | Integration surface                                                 | Profile / schema                                                                                                 |
    +==================+====================================================================================+=====================================================================+==================================================================================================================+
    | SSoT             | ``rgconf``                                                                         | Workspace crates, CLI, C11 ABI 0.2.0, Python, 15 ``.capnp``         | All 6 profiles                                                                                                   |
    +------------------+------------------------------------------------------------------------------------+---------------------------------------------------------------------+------------------------------------------------------------------------------------------------------------------+
    | Engine shims     | ``cpmdc``, ``lammpc``, ``nwchemc``, ``orcac``, ``qmcpackc``                        | Meson ``rgconf-schema`` overlay (``schema_only=true`` on new wraps) | ``potential.capnp``, ``common.capnp`` (protocol minor 7)                                                         |
    +------------------+------------------------------------------------------------------------------------+---------------------------------------------------------------------+------------------------------------------------------------------------------------------------------------------+
    | Surrogate driver | ``gpridge`` / ``gpr_optim``                                                        | C11 ABI 0.2.0 / Python + ``gpridge.capnp``                          | ``gpridgeLegacyToml``, ``gpridgePaper``                                                                          |
    +------------------+------------------------------------------------------------------------------------+---------------------------------------------------------------------+------------------------------------------------------------------------------------------------------------------+
    | AKMC / NEB host  | ``eOn``                                                                            | C11 ABI 0.2.0 / Python + ``eon.capnp``                              | ``eonLegacyIni``, ``eonServerYaml``                                                                              |
    +------------------+------------------------------------------------------------------------------------+---------------------------------------------------------------------+------------------------------------------------------------------------------------------------------------------+
    | Descriptor crate | ``rgdesc``                                                                         | Rust ``capnp-wire`` (``rgdesc-conf``)                               | ``descriptor.capnp`` (``RgDescConfig``)                                                                          |
    +------------------+------------------------------------------------------------------------------------+---------------------------------------------------------------------+------------------------------------------------------------------------------------------------------------------+
    | Rust solvers     | ``rgmin``, ``rgsaddle``, ``rgflux``, ``amsel``, ``spectral-instanton``, ``anneal`` | Feature ``conf`` (``rgconf`` 0.6.0 ``capnp-wire`` / text overlay)   | ``optimizer.capnp``, ``band.capnp``, ``minmode.capnp``, ``rate.capnp``, ``dynamics.capnp``, ``descriptor.capnp`` |
    +------------------+------------------------------------------------------------------------------------+---------------------------------------------------------------------+------------------------------------------------------------------------------------------------------------------+
    | Python tooling   | ``rginstanton``, ``rgpycrumbs``, ``chemparseplot``, ``pychum``                     | Optional Python dependency ``rgconf>=0.6.0``                        | ``eonLegacyIni``, ``gpridgeLegacyToml``                                                                          |
    +------------------+------------------------------------------------------------------------------------+---------------------------------------------------------------------+------------------------------------------------------------------------------------------------------------------+

1. Engine shims via Cargo-free Meson wraps
------------------------------------------

C and C++ potential servers (``rgpot``, ``cpmdc``, ``lammpc``, ``nwchemc``, ``orcac``,
``qmcpackc``) need ``potential.capnp`` and ``common.capnp`` without adding Rust or
Cargo to their build graph.

Point a Meson wrap file at a pinned ``rgconf`` commit or release archive, pass
``schema_only=true``, and consume the ``rgconf-schema`` dependency variables:

.. code:: ini

    # subprojects/rgconf.wrap
    [wrap-file]
    directory = rgconf-0.7.0
    source_url = https://github.com/OmniPotentRPC/rgconf/archive/refs/tags/v0.7.0.tar.gz
    source_filename = rgconf-0.7.0.tar.gz
    source_hash = <sha256-of-release-tarball>

    [provide]
    dependency_names = rgconf-schema, rgconf

.. code:: meson

    rgconf_schema = dependency(
      'rgconf-schema',
      fallback: ['rgconf', 'rgconf_schema_dep'],
      default_options: ['schema_only=true'],
    )

    rgconf_schema_dir = rgconf_schema.get_variable('schemadir')
    potential_schema  = rgconf_schema.get_variable('potential_schema')
    common_schema     = rgconf_schema.get_variable('common_schema')

When ``schema_only=true``, ``rgconf/meson.build`` exports ``rgconf_schema_dep`` and
installs all 15 ``.capnp`` files without searching for ``cargo`` or ``rustc``.
Repositories that vendor a local copy of ``potential.capnp`` and ``common.capnp``
for offline builds verify byte-for-byte identity against the pinned ``rgconf``
subproject in CI.

2. gpridge via C11 ABI 0.2.0 and gpridge.capnp
----------------------------------------------

``gpridge`` resolves all 130 keys of its ``option_surfaces.toml`` surface through
the ``gpridgeLegacyToml`` (and ``gpridgePaper``) profile using
``rgconf_resolve_toml_detailed_json`` or ``rgconf_resolve_toml_with_cli_json``
from ``include/rgconf.h``, plus companion schema ``gpridge.capnp`` (exported via
``rgconf_schema.get_variable('gpridge_schema')``).

Key legacy behaviors encoded directly in ``rgconf`` so ``gpridge`` carries zero
duplicate resolution logic:

- **Dual-home run precedence**: when both ``[run]`` and ``[band]`` set
  ``max_iterations`` or ``force_tol``, ``[run]`` wins under ``gpridgeLegacyToml``.

- **Boolean-to-enum and sentinel transforms**:

  - ``bool_to_geometric_spring``

  - ``bool_to_path_init_idpp`` and ``bool_to_path_init_sidpp`` (``sidpp`` takes
    precedence over ``idpp`` when both appear in the same layer)

  - ``bool_to_torch_determinism``

  - ``negative_as_unset`` (converts negative sentinel integers into explicit
    ``Unset``)

  - ``bool_to_mmf_mode`` (``[band.mmf] use_mmf``, added in v0.6.0)

  - ``auto_as_unset`` (``[band] convergence_force_norm = "auto"``, added in v0.6.0)

- **Legacy TOML enum tokens**: v0.6.0 normalizes legacy enum tokens in ``value.rs``.

- **Exact CODATA 2018 paper tolerance**: ``gpridgePaper`` computes
  ``(HARTREE_IN_EV / BOHR_IN_ANGSTROM) / 1000.0`` from CODATA 2018 constants
  rather than hardcoding a rounded ``0.0514221`` literal.

- **Deprecated keys**: ``ci_stability_count`` and ``use_prune`` still load and emit
  ``ValueStatus::DeprecatedAlias`` instead of breaking archived job files.

3. eOn via eonLegacyIni, eonServerYaml, and eon.capnp
-----------------------------------------------------

``eOn`` migrates off handwritten config tables and ``eon-schema`` by calling
``rgconf_resolve_ini_fields_json``, ``rgconf_resolve_ini_detailed_json``, and
``rgconf_resolve_lineb_ini_fields_json`` (or the Python equivalents) under
``eonLegacyIni`` (client) or ``eonServerYaml`` (server).

- Core physics knobs (``Main``, ``Optimizer``, ``Refine``, ``Nudged Elastic Band``,
  ``Saddle Search``, ``Lineb``, ``Potential``, ``Instanton``, ``Dynamics``) map to
  canonical ``RgConf`` fields via INI aliases.

- Host and server sections (``Paths``, ``Communicator``, ``Distributed Replica``,
  ``AMS``, ``AMS_ENV``, ``AMS_IO``, ``ASE_POT``, ``ASE_NWCHEM``, ``ASE_ORCA``,
  ``SocketNWChemPot``, and ``[RgpotPot] ranks_per_image``) live in the dedicated
  ``eon.capnp`` companion (``RgConf.eonLegacy`` @46) so eOn-specific plumbing
  does not pollute core physics structs.

- ``[Potential] potential = morse_pt`` maps to the ``morse`` arm and ``ext_pot``
  maps to the ``external`` arm on that key only.

4. Rust solvers via feature-gated capnp-wire patch overlays
-----------------------------------------------------------

Rust solver crates (``rgmin``, ``rgsaddle``, ``rgflux``) keep ``rgconf`` behind an
optional Cargo feature so pure-Rust callers without ``capnp`` installed remain
unaffected:

.. code:: toml

    [features]
    conf = ["dep:rgconf", "dep:capnp"]

    [dependencies]
    rgconf = { version = "0.7", features = ["capnp-wire"], optional = true }
    capnp = { version = "0.20", optional = true }

Every solver crate decodes the corresponding ``\*Patch`` struct
(``OptimizerPatch``, ``BandPatch``, ``SaddleSearchPatch``, ``PafiPatch``,
``OhTstPatch``, ``BennettChandlerPatch``, ``HyperplaneTiPatch``) and applies only
arms whose ``Opt*`` union discriminant is ``Value(...)``:

- Unset pointers and ``Opt*::Unset`` arms leave the crate's own default struct
  untouched. For example, ``rgmin`` keeps its crate-local ``Control::default()``
  L-BFGS memory (``10``) unless ``lbfgs.memory`` is explicitly present in the
  patch.

- Enum variants that a solver does not implement return a typed error
  (such as ``ConfError::UnsupportedMethod``) rather than silently falling back.

``rgdesc`` exposes a dedicated ``rgdesc-conf`` bridge crate that consumes
``rgconf::descriptor_capnp::rg_desc_config`` directly for both Rust and C ABI
(``rgdesc_plan_from_capnp``) configuration exchange.
