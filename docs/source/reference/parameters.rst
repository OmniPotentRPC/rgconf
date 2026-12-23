=====================================
Parameters, profiles, units, and APIs
=====================================


This reference summarizes the compatibility profiles, derived value rules,
CODATA 2018 unit system, CLI subcommands, Rust crate exports, C11 ABI 0.2.0
functions, and Python module API in ``rgconf`` v0.6.0.

Compatibility profiles
----------------------

.. table::

    +-----------------------+-------------------------+----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | Profile name          | CLI / parser aliases    | Key default policy                                                                                                                                                                                                                           |
    +=======================+=========================+==============================================================================================================================================================================================================================================+
    | ``rgconfCanonical``   | ``canonical``           | System-size-independent ``maxAtomL2`` across optimizer, band, and saddle search.                                                                                                                                                             |
    +-----------------------+-------------------------+----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``eonLegacyIni``      | ``eon-legacy-ini``      | Optimizer uses ``l2Euclidean`` (``0.01 eV/Angstrom``); band and saddle use ``maxAtomL2``; unset band force inherits optimizer force; LI-NEB tolerances default to ``0.001 sqrt(eV)``.                                                        |
    +-----------------------+-------------------------+----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``eonServerYaml``     | ``eon-server-yaml``     | Selects ``akmcProcessSearch`` job and ``external`` potential matching ``eon/config.yaml``.                                                                                                                                                   |
    +-----------------------+-------------------------+----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``gpridgePaper``      | ``gpridge-paper``       | ``modelProfile = gprdZbl``, 10 total images (``nimages + 2``), band force tolerance computed from CODATA 2018 ``(HARTREE_IN_EV / BOHR_IN_ANGSTROM) / 1000.0`` (not rounded ``0.0514221``).                                                   |
    +-----------------------+-------------------------+----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``gpridgeLegacyToml`` | ``gpridge-legacy-toml`` | ``modelProfile = extended``, 10 total images, band force tolerance ``0.05 eV/Angstrom``, ``maxIterations = 200``, ``[run]`` wins over ``[band]`` for shared keys, legacy TOML boolean transforms and v0.6.0 enum-token normalization active. |
    +-----------------------+-------------------------+----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``aseDropin``         | ``ase-dropin``          | ASE ``fmax`` (``maxAtomL2`` at ``0.05 eV/Angstrom``) and ``maxstep = 0.2 Angstrom``.                                                                                                                                                         |
    +-----------------------+-------------------------+----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+

Derived value formulas
----------------------

When the caller leaves a derived parameter unset, the resolver evaluates its
formula instead of copying the raw Cap'n Proto literal default:

.. table::

    +---------------------------------------------------------------------+----------------+----------------------------------------------------------------------------------------------------------------------+
    | Canonical key                                                       | Schema literal | Runtime formula when unset                                                                                           |
    +=====================================================================+================+======================================================================================================================+
    | ``band.zoom.triggerForceEvPerAngstrom``                             | ``0.5``        | ``band.convergence.forceToleranceEvPerAngstrom * band.zoom.triggerForceMultiplier`` (multiplier defaults to ``10``). |
    +---------------------------------------------------------------------+----------------+----------------------------------------------------------------------------------------------------------------------+
    | ``band.spring.ewKMinEvPerAngstrom2``                                | ``0.972``      | ``0.1 * band.spring.constantEvPerAngstrom2``.                                                                        |
    +---------------------------------------------------------------------+----------------+----------------------------------------------------------------------------------------------------------------------+
    | ``band.convergence.forceToleranceEvPerAngstrom`` (``eonLegacyIni``) | ``0.01``       | Copies resolved ``optimizer.convergence.forceToleranceEvPerAngstrom`` when band tolerance is unset.                  |
    +---------------------------------------------------------------------+----------------+----------------------------------------------------------------------------------------------------------------------+

CODATA 2018 units and physical dimensions
-----------------------------------------

``rgconf::units`` defines 16 ``Dimension`` variants and 33 ``Unit`` variants backed
by exact CODATA 2018 conversion constants (``BOHR_IN_ANGSTROM = 0.529177210903``,
``HARTREE_IN_EV = 27.211386245988``, ``EV_IN_KJ_PER_MOL = 96.48533212331002``,
``EV_PER_ANGSTROM3_IN_GPA = 160.2176634``,
``EON_TIME_UNIT_IN_FEMTOSECONDS = 10.1805055``,
``ATOMIC_TIME_UNIT_IN_FEMTOSECONDS = 0.024188843265857``,
``ELECTRON_MASS_IN_AMU = 0.000548579909065``, ``KCAL_IN_KJ = 4.184``):

.. table::

    +-----------------------+----------------------+----------------------------------------------------------------------------------+
    | Dimension             | Canonical unit       | Supported ``Unit`` variants                                                      |
    +=======================+======================+==================================================================================+
    | ``Dimensionless``     | ``none``             | ``none``                                                                         |
    +-----------------------+----------------------+----------------------------------------------------------------------------------+
    | ``Length``            | ``angstrom``         | ``angstrom``, ``bohr``, ``nanometer``                                            |
    +-----------------------+----------------------+----------------------------------------------------------------------------------+
    | ``Energy``            | ``ev``               | ``ev``, ``hartree``, ``rydberg``, ``kjPerMol``, ``kcalPerMol``                   |
    +-----------------------+----------------------+----------------------------------------------------------------------------------+
    | ``Time``              | ``femtosecond``      | ``femtosecond``, ``picosecond``, ``second``, ``eonTimeUnit``, ``atomicTimeUnit`` |
    +-----------------------+----------------------+----------------------------------------------------------------------------------+
    | ``Force``             | ``evPerAngstrom``    | ``evPerAngstrom``, ``hartreePerBohr``                                            |
    +-----------------------+----------------------+----------------------------------------------------------------------------------+
    | ``ForceConstant``     | ``evPerAngstrom2``   | ``evPerAngstrom2``, ``hartreePerBohr2``                                          |
    +-----------------------+----------------------+----------------------------------------------------------------------------------+
    | ``PressureStress``    | ``evPerAngstrom3``   | ``evPerAngstrom3``, ``hartreePerBohr3``, ``gpa``                                 |
    +-----------------------+----------------------+----------------------------------------------------------------------------------+
    | ``Angle``             | ``radian``           | ``radian``, ``degree``                                                           |
    +-----------------------+----------------------+----------------------------------------------------------------------------------+
    | ``Mass``              | ``amu``              | ``amu``, ``electronMass``                                                        |
    +-----------------------+----------------------+----------------------------------------------------------------------------------+
    | ``Temperature``       | ``kelvin``           | ``kelvin``                                                                       |
    +-----------------------+----------------------+----------------------------------------------------------------------------------+
    | ``Charge``            | ``elementaryCharge`` | ``elementaryCharge``                                                             |
    +-----------------------+----------------------+----------------------------------------------------------------------------------+
    | ``Frequency``         | ``invCm``            | ``invCm``                                                                        |
    +-----------------------+----------------------+----------------------------------------------------------------------------------+
    | ``Dipole``            | ``debye``            | ``debye``                                                                        |
    +-----------------------+----------------------+----------------------------------------------------------------------------------+
    | ``Memory``            | ``megabyte``         | ``megabyte``, ``gigabyte``                                                       |
    +-----------------------+----------------------+----------------------------------------------------------------------------------+
    | ``MassWeightedForce`` | ``sqrtEv``           | ``sqrtEv``                                                                       |
    +-----------------------+----------------------+----------------------------------------------------------------------------------+
    | ``InverseRootEnergy`` | ``invSqrtEv``        | ``invSqrtEv``                                                                    |
    +-----------------------+----------------------+----------------------------------------------------------------------------------+

``convert_stress`` additionally converts between
``StressSign::CauchyPositiveTensile`` (ASE / solid-state NEB convention) and
``StressSign::VirialPositiveCompressive`` (i-PI / OpenCPMD convention).

CLI subcommands (rgconf-cli)
----------------------------

.. table::

    +---------------------------------------------------------------------------------------------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | Command                                                                                     | Behavior                                                                                                                                                                                                                                                                           |
    +=============================================================================================+====================================================================================================================================================================================================================================================================================+
    | ``rgconf resolve [--profile NAME] [--ini PATH] [--toml PATH] [--lineb-* ...]``              | Resolves layered inputs and prints every field whose status is not ``defaultValue``.                                                                                                                                                                                               |
    +---------------------------------------------------------------------------------------------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``rgconf explain [--profile NAME] [--ini PATH] [--toml PATH] [--lineb-* ...]``              | Prints all 1,803 resolved fields, appends them to an RFC 9162 log, and verifies ``inclusion_ok(0)``.                                                                                                                                                                               |
    +---------------------------------------------------------------------------------------------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``rgconf validate [--profile NAME] [--ini PATH] [--toml PATH] [--lineb-* ...]``             | Runs full resolution and bounds validation, exiting non-zero on any error.                                                                                                                                                                                                         |
    +---------------------------------------------------------------------------------------------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``rgconf describe <canonical-key>``                                                         | Prints the catalog entry (type, documentation, unit, bounds, CLI flags) for one key.                                                                                                                                                                                               |
    +---------------------------------------------------------------------------------------------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``rgconf cite``, ``rgconf cite --list``, ``rgconf cite --bibtex``                           | Prints Meerkat citation entries (``--list`` and the bare subcommand) or BibTeX (``--bibtex``). Global ``--no-cite`` and ``RGCONF_NO_CITE`` / ``RG_NO_CITE`` / ``NO_CITE`` suppress emission. ``explain``, ``archive`` and ``steer`` record ``rgconf_software`` and ``rfc9162_ct``. |
    +---------------------------------------------------------------------------------------------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``rgconf archive verify DIR [--key LINE]...``                                               | Checks the archive of a run against its signed log, and prints its files, its changes and its key. Feature ``archive``.                                                                                                                                                            |
    +---------------------------------------------------------------------------------------------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``rgconf archive hydrate DIR``                                                              | Completes the archive of a run that stopped. Feature ``archive``.                                                                                                                                                                                                                  |
    +---------------------------------------------------------------------------------------------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``rgconf steer SOCKET snapshot [KEY]...``                                                   | Prints how far a running program is and the parameters that differ from the schema, or those that are named. Feature ``steer``.                                                                                                                                                    |
    +---------------------------------------------------------------------------------------------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``rgconf steer SOCKET set KEY=VALUE... [--reason TEXT] [--at ITERATION]``, ``unset KEY...`` | Changes parameters of a running program at its next step boundary. Feature ``steer``.                                                                                                                                                                                              |
    +---------------------------------------------------------------------------------------------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+
    | ``rgconf steer SOCKET pause``, ``resume``, ``checkpoint DIR``                               | Pauses a running program, lets it go on, or has the archive of the run so far written to ``DIR``. Feature ``steer``.                                                                                                                                                               |
    +---------------------------------------------------------------------------------------------+------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------+

``archive`` and ``steer`` are features of ``rgconf-cli`` that need the Cap'n Proto
compiler ``capnp`` for the build; ``steer`` includes ``archive`` and works on Unix
only. Every ``steer`` command also takes ``--wait SECONDS`` and ``--key LINE``. See
:doc:`/howto/archive-a-run` and :doc:`/howto/steer-a-run`.

Public Rust crate exports (rgconf)
----------------------------------

- Core resolver: ``Resolver``, ``Resolution``, ``ResolvedField``, ``Profile``,
  ``ConfigLayer``, ``ValueStatus``, ``ParamValue``, ``Error``, ``Located``.

- Runtime edits and provenance: ``apply_change``, ``Edit``, ``apply_edit``,
  ``ParamEdit``, ``EditOrigin``, ``EditAction``, ``ProvenanceLog``,
  ``UPSTREAM_PATCHES``, and ``canonical`` for the canonical form of a Cap'n Proto
  message.

- Units: ``Unit``, ``StressSign``, ``convert``, ``convert_stress``.

- Typed config structs (all ``#[non_exhaustive]``, implementing ``Default`` and
  ``with_*`` setters): ``RuntimeConfig``, ``ConvergenceConfig``, ``OptimizerConfig``,
  ``LbfgsConfig``, ``FireConfig``, ``HandoffConfig``, ``BandConfig``, ``SpringConfig``,
  ``ClimbingImageConfig``, ``UnitSystem``, ``RgConf``.

- Feature-gated ``capnp-wire``: all 15 generated ``\*_capnp`` modules (see
  :doc:`/reference/schemas`), ``wire`` (parameters and patches as messages)
  and ``archive`` (``RunArchive``, ``RunRecord``, ``hydrate``).

- Feature-gated ``steer`` (includes ``capnp-wire``; Unix only): ``steer`` (``Host``,
  ``Steering``, ``Client``).

C11 ABI 0.2.0 (include/rgconf.h)
--------------------------------

Compile-time contract: ``RGCONF_ABI_VERSION_MAJOR=0``,
``RGCONF_ABI_VERSION_MINOR=2``, ``RGCONF_ABI_VERSION_PATCH=0``, packed
``RGCONF_ABI_VERSION=0x000200``. All 16 exported functions:

.. table::

    +----------------------------------------------------------------------------------+-----------------------------------------------------------------------------+
    | Function                                                                         | Purpose                                                                     |
    +==================================================================================+=============================================================================+
    | ``rgconf_abi_version(void)``                                                     | Returns packed ABI version (``0x000200``).                                  |
    +----------------------------------------------------------------------------------+-----------------------------------------------------------------------------+
    | ``rgconf_last_error(void)``                                                      | Returns thread-local error string from the last failing call.               |
    +----------------------------------------------------------------------------------+-----------------------------------------------------------------------------+
    | ``rgconf_free(char *ptr)``                                                       | Frees any heap string returned via ``\*out_text`` (``NULL`` safe).          |
    +----------------------------------------------------------------------------------+-----------------------------------------------------------------------------+
    | ``rgconf_resolve_ini(profile, text, path, out_text)``                            | Resolves INI into ``key=value`` text lines.                                 |
    +----------------------------------------------------------------------------------+-----------------------------------------------------------------------------+
    | ``rgconf_resolve_ini_fields_json(profile, text, path, out_text)``                | Resolves INI into a flat canonical JSON object.                             |
    +----------------------------------------------------------------------------------+-----------------------------------------------------------------------------+
    | ``rgconf_resolve_ini_detailed_json(profile, text, path, out_text)``              | Resolves INI into a detailed JSON envelope with provenance per field.       |
    +----------------------------------------------------------------------------------+-----------------------------------------------------------------------------+
    | ``rgconf_resolve_toml(profile, text, path, out_text)``                           | Resolves TOML into ``key=value`` text lines.                                |
    +----------------------------------------------------------------------------------+-----------------------------------------------------------------------------+
    | ``rgconf_resolve_toml_fields_json(profile, text, path, out_text)``               | Resolves TOML into a flat canonical JSON object.                            |
    +----------------------------------------------------------------------------------+-----------------------------------------------------------------------------+
    | ``rgconf_resolve_toml_detailed_json(profile, text, path, out_text)``             | Resolves TOML into a detailed JSON envelope with provenance.                |
    +----------------------------------------------------------------------------------+-----------------------------------------------------------------------------+
    | ``rgconf_resolve_toml_with_cli_json(profile, toml, path, argc, argv, out_text)`` | Layers CLI flag overrides on top of TOML into a detailed JSON envelope.     |
    +----------------------------------------------------------------------------------+-----------------------------------------------------------------------------+
    | ``rgconf_resolve_json_fields_json(profile, text, path, out_text)``               | Resolves JSON into a flat canonical JSON object.                            |
    +----------------------------------------------------------------------------------+-----------------------------------------------------------------------------+
    | ``rgconf_catalog_json(out_text)``                                                | Exports the schema-derived 1,803-parameter catalog as JSON.                 |
    +----------------------------------------------------------------------------------+-----------------------------------------------------------------------------+
    | ``rgconf_profile_defaults_json(profile, out_text)``                              | Exports resolved defaults for a named compatibility profile as JSON.        |
    +----------------------------------------------------------------------------------+-----------------------------------------------------------------------------+
    | ``rgconf_resolve_lineb_sections_json(profile, text, path, out_text)``            | Resolves sectioned eOn JSON for LI-NEB, ignoring unrelated host fields.     |
    +----------------------------------------------------------------------------------+-----------------------------------------------------------------------------+
    | ``rgconf_resolve_lineb_ini_fields_json(profile, text, path, out_text)``          | Resolves scoped LI-NEB fields from a host INI file.                         |
    +----------------------------------------------------------------------------------+-----------------------------------------------------------------------------+
    | ``rgconf_apply_edit(profile, key, value, checkpoint, out_text)``                 | Applies one runtime edit (``checkpoint=0`` live, ``1`` checkpoint restart). |
    +----------------------------------------------------------------------------------+-----------------------------------------------------------------------------+

Python module API (rgconf)
--------------------------

``python/rgconf/__init__.py`` prefers the compiled PyO3 extension
(``rgconf._core``) and falls back transparently to ``librgconf_c_abi`` via
``ctypes``. ``__all__`` exports 15 names. Detailed and catalog helpers parse
JSON from ``rgconf._core`` (or the matching C ABI entry point):

- ``resolve_ini_detailed`` -> ``resolve_ini_detailed_json`` / ``rgconf_resolve_ini_detailed_json``

- ``resolve_toml_detailed`` -> ``resolve_toml_detailed_json`` / ``rgconf_resolve_toml_detailed_json``

- ``resolve_toml_with_cli`` -> ``resolve_toml_with_cli_json(profile, text, argv, path)`` / ``rgconf_resolve_toml_with_cli_json(profile, toml, path, argc, argv, out_text)`` (Python takes ``argv`` before ``path``)

- ``resolve_lineb_ini_fields`` -> ``resolve_lineb_ini_fields_json`` / ``rgconf_resolve_lineb_ini_fields_json``

- ``catalog`` -> ``catalog_json`` / ``rgconf_catalog_json``

``rgconf_resolve_lineb_sections_json`` and ``rgconf_apply_edit`` stay on the C ABI.

- ``abi_version() -> int``

- ``resolve_ini(profile, text, path="stdin.ini") -> str``

- ``resolve_ini_fields(profile, text, path="stdin.ini") -> dict``

- ``resolve_ini_detailed(profile, text, path="stdin.ini") -> dict``

- ``resolve_toml(profile, text, path="stdin.toml") -> str``

- ``resolve_toml_fields(profile, text, path="stdin.toml") -> dict``

- ``resolve_toml_detailed(profile, text, path="stdin.toml") -> dict``

- ``resolve_toml_with_cli(profile, text, argv, path="stdin.toml") -> dict``

- ``resolve_json_fields(profile, text, path="stdin.json") -> dict``

- ``resolve_lineb_ini_fields(profile, text, path="stdin.ini") -> dict``

- ``catalog() -> dict``

- ``profile_defaults(profile) -> dict``

- ``cite(key) -> None``

- ``get_citations(include_always=True) -> list``

- ``write_bibtex(path, include_always=True) -> Path``

Domain-specific notes
---------------------

Fixed-energy LI-NEB
~~~~~~~~~~~~~~~~~~~

The ``lineb`` job reads ``lineb.*`` parameters from ``[Lineb]``. Energies use eV,
force tolerances (``opt_tol``, ``perp_tol``) use ``sqrt(eV)`` (default ``0.001``), and
``endpoint_kappa`` uses ``1 / sqrt(eV)`` (``0`` selects gradient-normalized
``endpoint_scale``). Booleans (``endpoint_convergence``, ``linear_seed``,
``projected_verlet``, ``interpolated_force_clock``, ``interpolated_hessian``,
``molecular``, ``adjacent_alignment``) all default to ``false``. v0.6.0 adds
``LinebConfig.images`` / ``LinebPatch.images`` (@25), read from INI ``[Lineb] images``.

eOn server and host sections
~~~~~~~~~~~~~~~~~~~~~~~~~~~~

``akmc``, ``coarseGraining``, ``amsel``, and ``eonLegacy`` (``eon.capnp``) mirror the
sections of ``eon/config.yaml`` (``[AKMC]``, ``[Coarse Graining]``, ``[amsel]``,
``[Paths]``, ``[Communicator]``, ``[Distributed Replica]``, ``[AMS]``, ``[AMS_ENV]``,
``[AMS_IO]``, ``[ASE_POT]``, ``[ASE_NWCHEM]``, ``[ASE_ORCA]``, ``[SocketNWChemPot]``).
v0.6.0 adds the ``[SocketNWChemPot] unix_socket_path`` alias in ``eon.capnp``.
``akmc.thermallyAccessibleWindow`` and ``akmc.thermallyAccessibleBuffer`` are
multiples of kT (not energies). ``akmc.confidenceScheme`` defaults to ``old`` and
``akmc.maxKmcSteps`` defaults to ``0`` (unbounded). Free-text eOn scheme selectors
(``confidenceScheme``, ``superbasinScheme``, ``amsel.onError``,
``amsel.stateConfidence``, ``amsel.displacement``, ``amsel.activeAtoms``) pass
through for eOn's own validation.

Gaussian-process potential
~~~~~~~~~~~~~~~~~~~~~~~~~~

``arm = gpr`` of ``[potential]`` takes one of two forms:

.. table::

    +--------------------------+--------------------------------------+---------------------------------------------------------------------------------------------------------+
    | Form                     | Set                                  | Fields                                                                                                  |
    +==========================+======================================+=========================================================================================================+
    | Learning surrogate       | ``potential.gpr.oracle.*``           | ``sigmaLoFactor``, ``sigmaHiFactor``, ``certifyBelowForce``, ``refitTrainingRevisions``, ``enginePath`` |
    +--------------------------+--------------------------------------+---------------------------------------------------------------------------------------------------------+
    | Fixed model, restored    | ``potential.gpr.model.modelPath``    | ``libraryPath``, ``posteriorSolver``, ``jitterVariance``, ``answerOutsideSupport``, ``predictVariance`` |
    +--------------------------+--------------------------------------+---------------------------------------------------------------------------------------------------------+
    | Fixed model, fitted once | ``potential.gpr.model.trainingPath`` | the fields of a restored model, and ``process`` to ``useRigidNullDeflation``                            |
    +--------------------------+--------------------------------------+---------------------------------------------------------------------------------------------------------+

.. code:: toml

    [potential]
    arm = "gpr"

    [potential.gpr.model]
    trainingPath = "rows.npz"
    priorMean = "zbl"
    answerOutsideSupport = false

A field of another form is refused when its value differs from the default, so
no setting is dropped in silence. The resolver also refuses an arm without an
oracle or a model, ``sigmaLoFactor`` above ``sigmaHiFactor``, a ``studentT`` process
with random features, rigid-motion deflation or the ``marginalLikelihood``
objective, ``studentTShape`` and ``studentTScale`` for a ``gaussian`` process, and
``rffForceToleranceFraction`` without ``rffFeatures = autoSelect``. The defaults
are those of ``gpr_model_config_defaults()`` in gpridge 1.5.

gpridge TOML transforms
~~~~~~~~~~~~~~~~~~~~~~~

Under ``gpridgeLegacyToml``, ``rgconf`` applies legacy boolean and sentinel
transforms defined on ``SourceAlias.transform``: ``bool_to_geometric_spring``,
``bool_to_path_init_idpp``, ``bool_to_path_init_sidpp``,
``bool_to_torch_determinism``, and ``negative_as_unset``, plus ``[run]`` precedence
over ``[band]`` when both declare shared iteration or force-tolerance keys.
v0.6.0 adds ``bool_to_mmf_mode`` (``[band.mmf] use_mmf``), ``auto_as_unset``
(``[band] convergence_force_norm = "auto"``), and normalization of gpridge
legacy TOML enum tokens.
