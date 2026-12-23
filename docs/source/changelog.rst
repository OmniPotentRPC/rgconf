=========
Changelog
=========


All notable releases of ``rgconf`` (``rgconf``, ``rgconf-cli``, ``rgconf-c-abi``, and
the Python package ``rgconf``).

An entry that begins with **Breaking** can need a change in a program or in a
configuration file. ``CHANGELOG.md`` has the full text of each entry.

0.8.0 (2026-12-23)
------------------

Added
~~~~~

- ``ProvenanceLog::shared`` opens a log as one of several writers, in one process
  or in many, and ``SharedAppend::append_shared`` appends to it (see
  :doc:`/tutorials/getting-started-rust`).

Changed
~~~~~~~

- **Breaking:** ``rfc9162`` 0.15.0 instead of 0.14.5. A program that gives
  ``ProvenanceLog`` a store, or signs a checkpoint, needs the same version.

Removed
~~~~~~~

- **Breaking:** ``Error::UpstreamPatch``, which no call returns any more.

0.7.0 (2026-12-23)
------------------

Added
~~~~~

- ``rgconf::steer``, with the feature ``steer``, lets the user of a run look at the
  parameters of the running program, change them, pause it and have a checkpoint
  written, through the Unix socket ``serve.controlUnixSocket`` (see
  :doc:`/howto/steer-a-run`).

- ``rgconf::archive``, with the feature ``capnp-wire``, records the parameters, the
  software, the input files and every change of a run in one signed log, and
  checks such an archive (see :doc:`/howto/archive-a-run`).

- ``rgconf archive verify``, ``rgconf archive hydrate`` and ``rgconf steer``, with the
  features ``archive`` and ``steer`` of ``rgconf-cli``.

- ``rgconf::apply_change`` changes several parameters together, or none of them.

- ``rgconf::wire`` writes a resolution as an ``RgConf`` message, reads such a
  message, and takes an ``RgConfPatch`` apart into assignments.

- ``rgconf::canonical`` gives the canonical form of a Cap'n Proto message, and
  ``ProvenanceLog::append_message`` logs a message in that form.

- ``ProvenanceLog`` takes records of any length, continues a log in a directory or
  a pack file (``ProvenanceLog::on``), and signs it (``ProvenanceLog::checkpoint``).

- ``GprParams.model`` (``@6``) selects a fixed Gaussian-process model for the ``gpr``
  arm of the potential. The potentials protocol minor is 8.

- ``RgConfPatch.assignments`` sets any parameter by its canonical key.

- 84 more keys of the eOn INI file, half of them in ``[Basin Hopping]``,
  ``[Saddle Search]`` and ``[Prefactor]``.

- ``rgconf resolve``, ``rgconf validate`` and ``rgconf explain`` read standard input
  when the path is a hyphen.

Changed
~~~~~~~

- **Breaking:** ``ResolvedField`` has the field ``layers``, ``ParamSpec`` the field
  ``unset_by_default``, and ``EditOrigin`` ten more members and the attribute
  ``non_exhaustive``.

- **Breaking:** ``apply_edit`` and ``rgconf_apply_edit`` check the type and the range
  of a value as the loader of a file does.

- **Breaking:** ``serve.controlPort`` has to stay 0, and ``serve.controlUnixSocket``
  has to be an absolute path.

- **Breaking:** The resolver refuses the ``gpr`` arm of ``[potential]`` without
  ``oracle`` or ``model``, with both of them, and with a field that the chosen form
  does not read.

- **Breaking:** In an INI file an unquoted ``#`` or ``;`` starts a comment behind a
  value too. Sections and keys match without regard to case.

- **Breaking:** An entry of ``ProvenanceLog`` has the frame ``rgconf-leaf/v2``, so the
  same configuration has another root than with 0.6.0.

- **Breaking:** ``rgconf_apply_edit`` takes only 0 or 1 for ``checkpoint``, and a C
  function that fails stores ``NULL`` in ``out_text``.

- **Breaking:** The Python functions raise ``ValueError`` for an input that is
  refused, also without the compiled module.

- ``rfc9162`` 0.14.5 instead of 0.11.0.

Removed
~~~~~~~

- **Breaking:** ``MissingCapnpCanonicalization``, which only returned an error.

Fixed
~~~~~

- The 180 parameters of ``pafi``, ``bennettChandler``, ``ohTst`` and ``hyperplaneTi``
  are in the catalog, so that a configuration file can set them.

- ``Resolver::merge_env`` reads the documented names, such as
  ``RGCONF_BAND_IMAGE_COUNT``.

- An optional parameter that is unset is not held to its bounds.

- A key of the INI section ``[Refine]`` no longer replaces the value of a higher
  layer.

- An edit computes the parameters that follow from the edited one again, and an
  edit that is refused leaves every parameter as it was.

- A string in a TOML or JSON file keeps its text.

- ``RgConf::from_resolution`` refuses a number that it cannot store as it is.

- A comment behind a field in a schema file is the text of that field.

- The reader of CycloneDX files takes nested components.

- The Meson build works on Windows and macOS, and ``rgconf.pc`` serves a static
  link.

Security
~~~~~~~~

- The value of a secret is ``redacted`` in the entries of the provenance log, in
  the output of ``rgconf resolve`` and ``rgconf explain``, and in error messages.
  These places had it in plain text.

- A name in camel case, such as ``ext.acme.apiKey``, names a secret too.

0.6.0 (2026-12-18)
------------------

Added
~~~~~

- Appended ``[GPR Dimer]`` INI aliases and fields (``@28..@37``: ``rotationOptMethod``, ``translationOptMethod``, ``ratioAtLimit``, ``nogpInitialRotations``, ``hasManyIterations``, ``relaxationConvergedAngleRad``, ``esDistMetric``, ``esThreshold``, ``usePrune``, ``scgLambdaInit``) on ``GprDimerConfig=/=GprDimerPatch`` in ``minmode.capnp`` and ``[GPR Dimer]`` INI aliases on ``GpConfig`` in ``surrogate.capnp``, scoped strictly to ``saddleSearch.gprDimer.gp.*``.

- Appended ``LinebConfig.images`` / ``LinebPatch.images`` (``@25``, INI ``[Lineb] images``) in ``dynamics.capnp`` and added ``[SocketNWChemPot] unix_socket_path`` alias in ``eon.capnp``.

- Added native ``bool_to_mmf_mode`` (``[band.mmf] use_mmf``), ``auto_as_unset`` (``[band] convergence_force_norm = "auto"``), and gpridge legacy TOML enum tokens in ``value.rs`` so ``gpr_optim`` drops its legacy token-rewrite layer.

0.5.0 (2026-12-18)
------------------

Added
~~~~~

- Wired Meerkat runtime citation registries from ``citations.toml`` into Rust (``rgconf::citations``), Python (``rgconf.cite``, ``rgconf.get_citations``, ``rgconf.write_bibtex``), and the CLI (``rgconf cite --bibtex``, ``rgconf cite --list``, ``--no-cite``, and ``RGCONF_NO_CITE`` / ``RG_NO_CITE`` / ``NO_CITE`` opt-outs), recording ``rgconf_software`` and ``rfc9162_ct`` on ``explain`` and ``--provenance-out``.

- Added Meerkat public adoption statistics (``meerkat.toml``, ``docs/orgmode/stats.org``, ``docs/source/_static/stats.json``, weekly ``update_stats.yml`` workflow), Snapper semantic line-break toggle (``sembr.js`` + ``.snapperrc.toml``), Antics error reporting (``data-errors="true"``), local footer badges, and the 15-site ecosystem navigation menu.

0.4.1 (2026-12-17)
------------------

Fixed
~~~~~

- Preserved literal INI text tokens for string fields so numeric-looking paths or identifiers such as ``0005`` and text values such as ``yes`` are not coerced before storage.

- Defaulted ``potential.plugin.pluginName`` to ``nwchemc`` when an eOn legacy INI selects the plugin potential arm without naming an engine; explicit plugin names still take precedence.

0.4.0 (2026-12-17)
------------------

Added
~~~~~

- Added ``crates/rgconf-core/schema/eon.capnp`` companion schema
  (``EonLegacyConfig``: ``Paths``, ``Communicator``, ``DistributedReplica``, ``AMS``,
  ``ASE``, ``SocketNWChemPot``, ``MpiLayout``) wired into ``RgConf.eonLegacy`` (@46)
  and ``capnp-wire``.

- Wired ``gpridge.capnp`` into ``capnp-wire``, Meson install, and ``rgconf-schema``
  dependency variables, with additive fields for ``VibrationalStencil``,
  ``GpridgeRunConfig.gpInit``, ``LbfgsConfig.newtonAgreement``, ``GpConfig``
  SCG/Adam/prior controls, ``UncertaintyConfig.stablePosteriorVariance``,
  ``LinearAlgebraConfig.cutlassPluginPath``, ``PluginPotentialParams.paramsPath``,
  ``EamTableParams`` (``eamTable`` @33), ``PathInitConfig`` geodesic fields,
  ``FfsConfig`` Rust fields, and ``LammpcMdPatch`` (potentials protocol minor 7).

- Added complete TOML, INI, and CLI alias coverage for all 130 ``gpridge``
  ``option_surfaces.toml`` keys and eOn L0/server sections, with
  ``gpridgeLegacyToml`` and ``eonLegacyIni`` transforms
  (``bool_to_geometric_spring``, ``bool_to_path_init_idpp``,
  ``bool_to_path_init_sidpp``, ``bool_to_torch_determinism``,
  ``negative_as_unset``, ``[run]`` dual-home override semantics).

- Bumped C ABI to minor ``0.2.0`` (``include/rgconf.h``) and updated Python
  bindings (``rgconf._core`` + ``ctypes`` fallback) with
  ``rgconf_resolve_ini_detailed_json``, ``rgconf_resolve_toml``,
  ``rgconf_resolve_toml_fields_json``, ``rgconf_resolve_toml_detailed_json``,
  ``rgconf_resolve_toml_with_cli_json``, ``rgconf_resolve_json_fields_json``,
  ``rgconf_catalog_json``, and ``rgconf_profile_defaults_json``.

- Added Meson ``schema_only`` option (``meson.options``) and ``rgconf-schema`` /
  ``rgconf`` dependency overrides so C/C++/Fortran consumers wrap ``rgconf``
  schemas without invoking Cargo.

Changed
~~~~~~~

- ``AkmcConfig``, ``CoarseGrainingConfig`` and ``AmselConfig`` hold the keys of the
  eOn ``[AKMC]``, ``[Coarse Graining]`` and ``[amsel]`` sections with the defaults of
  eOn. ``akmc.confidenceScheme`` defaults to ``old`` (was ``new``) and
  ``akmc.maxKmcSteps`` to 0 (was 100). ``akmc.thermallyAccessibleWindowEv`` is now
  ``akmc.thermallyAccessibleWindow``, a multiple of kT and not an energy.

Removed
~~~~~~~

- ``akmc.maxEnersEv``, the six 0.1.0 keys of ``coarseGraining`` and the four 0.1.0
  keys of ``amsel``, which correspond to no eOn key. Their ordinals stay as ``Void``
  members.

Fixed
~~~~~

- The default of ``dynamics.boltzmannConstantEvPerK`` is 8.617333262145177e-5
  eV/K, from the exact SI values. It was 8.617333262e-5.

- Set SONAME and ``install_name`` on ``librgconf_c_abi`` cdylib outputs in Meson
  builds.

0.3.0 (2026-12-14)
------------------

Added
~~~~~

- Added ``crates/rgconf-core/schema/descriptor.capnp`` companion schema
  (``RgDescConfig``, ``DescriptorConfig``, ``SoapParams``, ``AceParams``,
  ``PairParams``, ``SteinhardtParams``, ``PullbackParams``, and patch structs) with
  INI/TOML aliases for eOn ``[SOAP NEB]``, ``amsel``, ``anneal``, and ``gpridge``.

- Appended ``BandMetricConfig`` and ``BandMetricPatch`` at ordinal 16 on
  ``BandConfig`` and ``BandPatch`` in ``band.capnp`` for descriptor-space Riemannian
  NEB.

- Added optional ``capnp-wire`` Cargo feature compiling bundled schemas into
  typed Rust wire modules.

- Meson install now installs all ``.capnp`` schemas to
  ``${datadir}/rgconf/schema`` and exports ``schemadir`` in ``rgconf.pc``.

- Added ``Capabilities.periodic`` (``PeriodicSupport`` @21, default ``unknown``) in
  ``potential.capnp`` (protocol minor 6).

0.2.1 (2026-12-04)
------------------

Fixed
~~~~~

- Resolved ``[Potential] potential`` aliases ``morse_pt`` -> ``morse`` and
  ``ext_pot`` -> ``external`` in the eOn INI reader on that key only.

0.2.0 (2026-12-03)
------------------

Added
~~~~~

- Added ``ewEnergyReference`` (``higherEndpoint`` / ``lowerEndpoint``) on band
  spring config.

- Extended fixed-energy LI-NEB with interpolated force clock, path-image
  Hessians, and adjacent-image molecular alignment.

- Advanced ``potential.capnp`` through protocol minors 3, 4, and 5: neighbor
  operations and shell/binning metadata, ``PotentialConfig.orca`` (@31),
  ``PotentialConfig.qmcpack`` (@32), and stochastic energy uncertainty fields.

- Added ``PathInitMethod.geodesic`` and sequential IDPP growth rules.

- Added ``rate.capnp`` for ``rgflux`` (``PafiConfig``, ``BennettChandlerConfig``,
  ``OhTstConfig``, ``HyperplaneTiConfig``, and patch structs).

Changed
~~~~~~~

- Consolidated ``potentials-schema`` into ``potential.capnp``, moving 7 ``rgconf``
  0.1.0 ordinals to open slots (see :doc:`/howto/deprecation`).

Removed
~~~~~~~

- Retired flat rate structs from ``dynamics.capnp`` as ``Void`` ordinals on
  ``RgConf`` and ``RgConfPatch``.

0.1.0 (2026-11-20)
------------------

- Initial release of the Rust resolver, Cap'n Proto schemas, C11 ABI 0.1.0,
  PyO3 Python bindings (including CPython 3.14), fixed-energy LI-NEB job
  support, and upstream-pinned source parameter map.
