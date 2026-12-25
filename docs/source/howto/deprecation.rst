==============================
Deprecation and migration plan
==============================


``eon-schema``, ``OmniPotentRPC/potentials-schema``, and handwritten solver
parameter tables are inputs to ``rgconf``. They are retired as parallel sources
of truth while existing job files keep loading through versioned aliases and
compatibility profiles.

Alias deprecation lifecycle
---------------------------

A removed or unconsumed key stays registered as a deprecated ``SourceAlias``
(``deprecated = true``, ``deprecationNote = "..."``). The resolver still accepts
it so historical job files do not fail immediately, and tags the resolved
field with ``ValueStatus::DeprecatedAlias``.

Current deprecated aliases in v0.8.0 (``gpridge.capnp`` ``GpridgeDeprecated``):

.. table::

    +------------------------+----------------------------------------+---------------------+-----------------------------------------------+
    | Legacy key             | Sections / CLI                         | Status              | Note                                          |
    +========================+========================================+=====================+===============================================+
    | ``ci_stability_count`` | ``[band]``, ``[band.mmf]``             | ``deprecatedAlias`` | Ignored by the solver; remove from job files. |
    +------------------------+----------------------------------------+---------------------+-----------------------------------------------+
    | ``use_prune``          | ``[band]``, ``[run]``, ``--use-prune`` | ``deprecatedAlias`` | Ignored by the solver; remove from job files. |
    +------------------------+----------------------------------------+---------------------+-----------------------------------------------+

The removal sequence for any legacy alias is:

1. Ship ``rgconf`` resolution in every client that reads those legacy sections.

2. Retain the alias for at least one minor release while jobs log the
   canonical key beside the deprecated spelling.

3. Delete the alias metadata only after that deprecation release, without
   shifting or reusing any Cap'n Proto field ordinal underneath.

Retiring eon-schema
-------------------

The eOn INI sections (``Main``, ``Optimizer``, ``Refine``, ``Nudged Elastic Band``,
``Saddle Search``, ``Lineb``, ``Potential``, ``Instanton``, ``AKMC``, ``Coarse Graining``,
``amsel``, plus host sections in ``eon.capnp``) resolve directly through
``SourceAlias`` annotations on ``RgConf`` and ``EonLegacyConfig`` (``RgConf.eonLegacy``
@46).

``rgconf`` does not import ``eon-schema``; the catalog alias table and
``eonLegacyIni`` / ``eonServerYaml`` profiles are the complete migration layer.

Consolidating potentials-schema onto potential.capnp
----------------------------------------------------

``potential.capnp`` (file ID ``@0xbd1f89fa17369103``) is the single authoritative
potentials schema, replacing ``OmniPotentRPC/potentials-schema`` and its
per-repo diffs. ``rgpot``, ``cpmdc``, ``lammpc``, ``nwchemc``, ``orcac``, and ``qmcpackc``
consume ``potential.capnp`` and ``common.capnp`` via the ``rgconf-schema`` Meson
subproject (``schema_only=true``).

The active union arm on ``PotentialConfig`` selects the backend; there is no
parallel ``kind`` field. New backends append a new union arm at the next free
ordinal.

Protocol minor evolution (minors 3 through 9)
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~

.. table::

    +----------------+------------+----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | Protocol minor |    Release | Additive wire changes                                                                                                                                                                                    |
    +================+============+==========================================================================================================================================================================================================+
    | Minor 3        |      0.2.0 | ``Capabilities.Operation.neighbors`` (@11); ``Potential.neighbours`` (@13), ``calculateHvp`` (@14).                                                                                                      |
    +----------------+------------+----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | Minor 4        |      0.2.0 | ``NeighborRequest`` gains ``shell`` (``NeighborShell``), ``binEdge``, ``origin``, ``excludeSelfImages`` (@12--@15); format/cut constants.                                                                |
    +----------------+------------+----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | Minor 5        |      0.2.0 | ``PotentialConfig.orca`` (@31), ``PotentialConfig.qmcpack`` (@32); ``PotentialResult.energyUncertainty`` (@33), ``energySamples`` (@34), ``forcesValid`` (@35); ``Capabilities.energyStochastic`` (@20). |
    +----------------+------------+----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | Minor 6        |      0.3.0 | ``Capabilities.periodic`` (@21, ``PeriodicSupport``, default ``unknown``). Missing field and explicit ``unknown`` decode identically.                                                                    |
    +----------------+------------+----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | Minor 7        |      0.4.0 | ``PotentialConfig.eamTable`` (@33, ``EamTableParams``), ``PluginPotentialParams.paramsPath``, and ``LammpcMdPatch``.                                                                                     |
    +----------------+------------+----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | Minor 8        |      0.7.0 | ``GprParams.enginePath`` (@5) and ``GprParams.model`` (@6, ``GprModelParams``); ``GprParams.oracle`` may stay unset when ``model`` is set.                                                               |
    +----------------+------------+----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | Minor 9        | unreleased | ``ForceInput.periodic`` (@15), one flag per box row, empty for a system that repeats along all three; ``Capabilities.openAxes`` (@22, ``OpenAxisSupport``, default ``unknown``).                         |
    +----------------+------------+----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+

One-time 0.1.0 -> 0.2.0 ordinal alignment
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~

When ``potential.capnp`` absorbed ``potentials-schema`` at 0.2.0, it kept the
existing ordinals for ``composite`` (18), ``d2`` (19), ``d2cpmd`` (20),
``mullerBrown`` (21), ``ForceInput.hasOrbitalKey`` (10), ``orbitalKey`` (11),
``D4Params.periodic``, and ``hasCharge`` flags. Seven ``rgconf`` 0.1.0 members
moved to open ordinals:

.. table::

    +------------------------------------+---------------+-----------------+
    | Member                             | 0.1.0 ordinal | Current ordinal |
    +====================================+===============+=================+
    | ``PotentialConfig.gpr``            |            18 |              27 |
    +------------------------------------+---------------+-----------------+
    | ``PotentialConfig.potlib``         |            19 |              28 |
    +------------------------------------+---------------+-----------------+
    | ``PotentialConfig.external``       |            20 |              29 |
    +------------------------------------+---------------+-----------------+
    | ``PotentialConfig.plugin``         |            21 |              30 |
    +------------------------------------+---------------+-----------------+
    | ``ForceInput.hessianDisplacement`` |            10 |              12 |
    +------------------------------------+---------------+-----------------+
    | ``ForceInput.wantStress``          |            11 |              13 |
    +------------------------------------+---------------+-----------------+
    | ``ForceInput.wantHessianVector``   |            12 |              14 |
    +------------------------------------+---------------+-----------------+

Canonical keys, INI/TOML aliases, and resolved ``potential.arm`` strings did
not change. Any binary Cap'n Proto message encoded against the 0.1.0 schema
must be re-encoded from its text or resolved representation.

Upstream defaults must agree
----------------------------

Fields that still exist only as comments or C++ header structs stay tracked
in ``generated/parameter_map.tsv`` (rendered at
:doc:`/reference/source-parameter-map`) until a released schema field
replaces them. Source defaults are verified against pinned upstream commits:
for example, Lennard-Jones and Morse ``switchWidth`` literals are ``0.0``,
matching ``LJConfig.switch_width``, ``LJClusterConfig.switch_width``,
``MorseConfig.switch_width``, and the long-range dispersion switch in ``rgpot``.
