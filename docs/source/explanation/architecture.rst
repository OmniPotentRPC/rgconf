=======================================
Architecture and single source of truth
=======================================


``rgconf`` consolidates configuration schemas, legacy format resolution, unit
conversion, and cryptographic run provenance across the 13-repository
OmniPotentRPC and TheochemUI ecosystem into one versioned Cap'n Proto and Rust
artifact.

.. figure:: /_static/rgconf-layer-architecture.svg
   :class: rgconf-figure
   :alt: rgconf v0.7.0 architecture showing 15 bundled Cap'n Proto schemas, 8-layer precedence stack, deterministic Rust resolver with RFC 9162 transparency log, and 4 polyglot bindings across the ecosystem.

   End-to-end architecture of ``rgconf`` v0.7.0: 15 bundled Cap'n Proto schemas feed an 8-layer precedence fold, a single deterministic Rust resolver with CODATA 2018 units and mutability hooks, an RFC 9162 Merkle transparency log, and four polyglot binding surfaces serving the OmniPotentRPC, TheochemUI, and LODE ecosystem.

.. _why-ssot:

Why one Cap'n Proto schema instead of per-repo configs
------------------------------------------------------

Atomistic simulation workflows chain multiple binaries in one run: a host
driver (``eOn`` or ``gpridge``), structural descriptors (``rgdesc``), local and
saddle optimizers (``rgmin``, ``rgsaddle``), flux/rate calculators (``rgflux``), and
an out-of-process potential server (``rgpot`` plus C/C++ shims ``cpmdc``,
``lammpc``, ``nwchemc``, ``orcac``, ``qmcpackc``).

When each repository defines its own INI/TOML parser and copy of the schema,
three classes of bugs appear silently:

1. **Default drift**: one component defaults to ``maxAtomL2`` while another uses
   ``l2Euclidean``, or one rounds ``0.001 Ha/Bohr`` to ``0.0514221 eV/Angstrom``
   while another computes from CODATA 2018 constants.

2. **Duplicate ownership**: multiple structs declare independent copies of
   ``refine``, ``thermostat``, or ``potential.kind``, creating contradictory states.

3. **Unverifiable provenance**: a scientific artifact cannot prove which layer
   supplied a tolerance or whether a parameter changed mid-run.

``rgconf`` eliminates all three by making ``crates/rgconf-core/schema/*.capnp``
the sole schema definition and enforcing three structural invariants on
``RgConf``:

- **No top-level refine**: minimization handoff lives in ``optimizer.handoff``,
  band refinement in ``band.refine``, and saddle refinement in
  ``saddleSearch.refine``.

- **No top-level thermostat**: molecular dynamics owns ``dynamics.thermostat``,
  and flux methods (``ffs``, ``ohTst``, ``pafi``, ``bennettChandler``) hold
  ``ThermostatPatch`` overrides that inherit ``dynamics.thermostat`` when unset.

- **No redundant potential kind**: the active union arm on
  ``Pot.PotentialConfig`` is the sole authority for the potential backend.

.. _schema-only-meson:

Cargo-free Meson consumption for C, C++, and Fortran engines
------------------------------------------------------------

Potential engine shims (``rgpot``, ``cpmdc``, ``lammpc``, ``nwchemc``, ``orcac``,
``qmcpackc``) are pure C/C++ Meson projects that compile Cap'n Proto wire types
with ``capnp`` / ``c-capnproto`` and must not pull Rust or Cargo into HPC cluster
builds.

``rgconf/meson.build`` exposes a boolean option ``schema_only`` (``meson.options``).
When a consumer wraps ``rgconf`` with ``default_options: ['schema_only=true']``,
Meson registers ``rgconf-schema`` (exporting ``schemadir``, ``potential_schema``,
``common_schema``, ``gpridge_schema``, and ``eon_schema``) and installs all 15
``.capnp`` files without searching for ``cargo`` or ``rustc``.

Consumers that also want runtime INI/TOML/JSON resolution (``gpridge``, ``eOn``)
leave ``schema_only=false`` and link against ``rgconf`` (``include/rgconf.h`` +
``librgconf_c_abi.so=/``.dylib=, C ABI 0.2.0).

.. _patch-overlay:

Presence-aware Cap'n Proto patch overlays vs full snapshots
-----------------------------------------------------------

A common pitfall when sharing a global schema across Rust solver crates
(``rgmin``, ``rgsaddle``, ``rgflux``) is overwriting crate-local defaults with
unrelated schema defaults.

Every configurable domain in ``rgconf`` therefore provides a paired ``\*Patch``
struct whose fields use Cap'n Proto union wrappers (``OptFloat64``, ``OptUInt32``,
``OptBool``, ``OptText``, and typed enum wrappers):

.. code:: capnp

    struct OptFloat64 {
      union {
        unset @0 :Void;
        value @1 :Float64;
      }
    }

Because ``unset`` and ``value`` are mutually exclusive union arms, the invalid
state "not set, yet carrying a payload" is unrepresentable on the wire.
Downstream Rust crates enable ``rgconf = { version = "0.7", features = ["capnp-wire"] }``
and write a field onto their native config struct only when the patch arm is
``Value(...)`` (gated behind Cargo feature ``conf``).

.. _potentials-schema-migration:

Consolidation of potentials-schema and eon-schema
-------------------------------------------------

Prior to v0.2.0--v0.4.0, ``OmniPotentRPC/potentials-schema`` and ``eon-schema``
existed as separate repositories with manual diffs across consumers:

- ``potential.capnp`` (``@0xbd1f89fa17369103``, protocol minor 8) absorbed
  ``potentials-schema`` completely, keeping all wire ordinals intact while
  adding ORCA, QMCPACK, periodic capability classification, and EAM tables.

- ``eon.capnp`` (``@0x9e0a4c71d28f5b31``, ``RgConf.eonLegacy`` @46) plus catalog
  ``SourceAlias`` annotations absorbed ``eon-schema`` without leaking eOn host
  plumbing into core physics structs.

- ``descriptor.capnp`` (``@0x9c4e7f2a8b1d3051``) and ``gpridge.capnp``
  (``@0xdb9dd5c47d0cf5a1``) remain clean companion schemas beside ``RgConf``.

RFC 9162 transparency log integration
-------------------------------------

``ProvenanceLog`` builds deterministic records, then delegates hashing and
Merkle-tree storage directly to ``rfc9162::leaf_hash`` and ``rfc9162_log::Store``.
``rgconf`` never reimplements cryptographic hashing. An entry of the log has one
of three forms:

.. table::

    +--------------------+---------------------------------------------------------------------------------------------------------------------+
    | Form               | Content                                                                                                             |
    +====================+=====================================================================================================================+
    | ``rgconf-leaf/v2`` | Kind, key, and the fields of a resolved parameter, CycloneDX SBOM purls, an archive digest or a live ``ParamEdit``. |
    +--------------------+---------------------------------------------------------------------------------------------------------------------+
    | ``rgconf-leaf/v3`` | Kind, key, the type of a Cap'n Proto message, and the message in its canonical form.                                |
    +--------------------+---------------------------------------------------------------------------------------------------------------------+
    | ``rgconf-blob/v1`` | Kind and key of a record that is longer than an entry can be, with its SHA-256 and its length.                      |
    +--------------------+---------------------------------------------------------------------------------------------------------------------+

A log has one writer from open to drop (``ProvenanceLog::on``), or several that
have it for one change at a time (``ProvenanceLog::shared``, see
:doc:`/tutorials/getting-started-rust`).

With the feature ``capnp-wire``, ``rgconf::archive`` keeps the log of a whole run
on the disk and signs it (:doc:`/howto/archive-a-run`). With the
feature ``steer``, the user of a program changes its parameters while it runs,
and the log has each change (:doc:`/howto/steer-a-run`).

What ``rgconf`` still needs from ``rfc9162`` is in
:doc:`/explanation/upstream`.
