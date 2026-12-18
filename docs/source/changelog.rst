=========
Changelog
=========


All notable releases of ``rgconf`` (``rgconf``, ``rgconf-cli``, ``rgconf-c-abi``, and
the Python package ``rgconf``).

0.6.0 (2026-12-18)
------------------

Added
~~~~~

- Appended ``[GPR Dimer]`` INI aliases and fields (``@28``..``@37``: ``rotationOptMethod``, ``translationOptMethod``, ``ratioAtLimit``, ``nogpInitialRotations``, ``hasManyIterations``, ``relaxationConvergedAngleRad``, ``esDistMetric``, ``esThreshold``, ``usePrune``, ``scgLambdaInit``) on ``GprDimerConfig``/``GprDimerPatch`` in ``minmode.capnp`` and ``[GPR Dimer]`` INI aliases on ``GpConfig`` in ``surrogate.capnp``, scoped strictly to ``saddleSearch.gprDimer.gp.*``.

- Appended ``LinebConfig.images`` / ``LinebPatch.images`` (``@25``, INI ``[Lineb] images``) in ``dynamics.capnp`` and added ``[SocketNWChemPot] unix_socket_path`` alias in ``eon.capnp``.

- Added native ``bool_to_mmf_mode`` (``[band.mmf] use_mmf``), ``auto_as_unset`` (``[band] convergence_force_norm = "auto"``), and gpridge legacy TOML enum tokens in ``value.rs`` so ``gpr_optim`` drops its legacy token-rewrite layer.

0.5.0 (2026-12-18)
------------------

Added
~~~~~

- Wired Meerkat runtime citation registries from ``citations.toml`` into Rust (``rgconf::citations``), Python (``rgconf.cite``, ``rgconf.get_citations``, ``rgconf.write_bibtex``), and the CLI (``rgconf cite --bibtex``, ``rgconf cite --list``, ``--no-cite``, and ``RGCONF_NO_CITE`` / ``RG_NO_CITE`` / ``NO_CITE`` opt-outs), recording ``rgconf_software`` and ``rfc9162_ct`` on ``explain`` and ``--provenance-out``.

- Added Meerkat public adoption statistics (``meerkat.toml``, ``docs/orgmode/stats.org``, ``docs/source/_static/stats.json``, weekly ``update_stats.yml`` workflow), Snapper semantic line-break toggle (``sembr.js`` + ``.snapperrc.toml``), Antics error reporting (``data-errors``"true"=), local footer badges, and the 15-site ecosystem navigation menu.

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

Fixed
~~~~~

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
