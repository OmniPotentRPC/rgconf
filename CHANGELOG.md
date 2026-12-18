# Changelog

<!-- towncrier release notes start -->

## [0.6.0] - 2026-12-18

### Added

- Appended `[GPR Dimer]` INI aliases and fields (`@28`..`@37`: `rotationOptMethod`, `translationOptMethod`, `ratioAtLimit`, `nogpInitialRotations`, `hasManyIterations`, `relaxationConvergedAngleRad`, `esDistMetric`, `esThreshold`, `usePrune`, `scgLambdaInit`) on `GprDimerConfig`/`GprDimerPatch` in `minmode.capnp` and shared `GpConfig` `[GPR Dimer]` INI aliases (`gpr_variance`, `prior_mean`, `prior_variance`, `prior_degrees_of_freedom`, `scg_lambda_limit`, `hyperparameter_opt_method`) in `surrogate.capnp`, scoped strictly to `saddleSearch.gprDimer.gp.*`.
- Appended `LinebConfig.images` / `LinebPatch.images` (`@25`, INI `[Lineb] images`) in `dynamics.capnp` and added `[SocketNWChemPot] unix_socket_path` alias on `EonSocketNwchemConfig.unixSocket` in `eon.capnp`.
- Added native `bool_to_mmf_mode` (`[band.mmf] use_mmf`) and `auto_as_unset` (`[band] convergence_force_norm = "auto"`) transforms in `refine.capnp`, `convergence.capnp`, and `input.rs`, plus gpridge legacy TOML enum tokens in `value.rs` (`l2`/`l2_norm`/`l2norm`, `linf`/`linf_norm`/`linfnorm`, `max_force_on_atom`/`maxforceonatom`, `lbfgs`/`bb`/`map_lbfgs`, `loocv`/`loo_cv`, `local_loo`/`block_loo`, `ei`, `thompson`, `psis`, `delta`, `scg_opt`) so `gpr_optim` drops its in-house token-rewrite layer.

## [0.5.0] - 2026-12-18

### Added

- Meerkat runtime citation registries generated from `citations.toml` in Rust (`rgconf::citations`), Python (`rgconf.cite`, `rgconf.get_citations`, `rgconf.write_bibtex`), and the CLI (`rgconf cite --bibtex`, `rgconf cite --list`, `--no-cite`, and `RGCONF_NO_CITE` / `RG_NO_CITE` / `NO_CITE` opt-outs), citing `rgconf_software` on every command and `rfc9162_ct` on `explain` and `--provenance-out`.
- Meerkat public adoption statistics (`meerkat.toml`, `docs/orgmode/stats.org`, `docs/source/_static/stats.json`, `.github/workflows/update_stats.yml`), Snapper semantic line-break reader toggle (`sembr.js` and `.snapperrc.toml`), Antics client error reporting (`data-errors="true"`), local footer badges, and the 15-site ecosystem navigation menu.

## [0.4.1] - 2026-12-17

### Fixed

- INI values for text fields keep their literal token. A path or identifier such as `0005` is no longer parsed as a number, and `yes` is no longer parsed as a bool, before it is stored.
- An eOn legacy INI that selects the plugin potential arm and does not name an engine resolves `potential.plugin.pluginName` to `nwchemc`. An explicit plugin name still wins.

## [0.4.0] - 2026-12-17

### Added

- `crates/rgconf-core/schema/eon.capnp` companion schema (`EonLegacyConfig`: `Paths`, `Communicator`, `DistributedReplica`, `AMS`, `ASE`, `SocketNWChemPot`) wired into `RgConf.eonLegacy` (@46) and `capnp-wire`.
- `gpridge.capnp` wired into `capnp-wire`, Meson install, and `rgconf-schema` dependency variables, with additive fields for `VibrationalStencil`, `GpridgeRunConfig.gpInit`, `LbfgsConfig.newtonAgreement`, `GpConfig` SCG/Adam/prior controls, `UncertaintyConfig.stablePosteriorVariance`, `LinearAlgebraConfig.cutlassPluginPath`, `PluginPotentialParams.paramsPath`, `EamTableParams` (`eamTable` @33), `PathInitConfig` geodesic fields, `FfsConfig` Rust fields, and `LammpcMdPatch` (potentials protocol minor 7).
- Complete TOML, INI, and CLI alias coverage for all 130 `gpridge` `option_surfaces.toml` keys and eOn L0/server sections, with `gpridgeLegacyToml` and `eonLegacyIni` profile resolvers and transforms (`bool_to_geometric_spring`, `bool_to_path_init_idpp`, `bool_to_path_init_sidpp`, `bool_to_torch_determinism`, `negative_as_unset`, `[run]` dual-home override semantics).
- C ABI minor 0.2.0 (`include/rgconf.h`) and Python bindings (`rgconf._core` + ctypes fallback) adding `rgconf_resolve_ini_detailed_json`, `rgconf_resolve_toml`, `rgconf_resolve_toml_fields_json`, `rgconf_resolve_toml_detailed_json`, `rgconf_resolve_toml_with_cli_json`, `rgconf_resolve_json_fields_json`, `rgconf_catalog_json`, and `rgconf_profile_defaults_json`.
- Meson `schema_only` option (`meson.options`) and `rgconf-schema` / `rgconf` dependency overrides so C/C++/Fortran consumers can wrap `rgconf` schemas without invoking Cargo.


## [0.3.0] - 2026-12-14

### Added

- `crates/rgconf-core/schema/descriptor.capnp` companion schema (`RgDescConfig`, `DescriptorConfig`, `SoapParams`, `AceParams`, `PairParams`, `SteinhardtParams`, `PullbackParams`, and patch structs) with INI/TOML aliases for eOn `[SOAP NEB]`, `amsel`, `anneal`, and `gpridge`, leaving `RgConf` ordinals untouched.
- `BandMetricConfig` and `BandMetricPatch` appended at ordinal 16 on `BandConfig` and `BandPatch` in `band.capnp` for descriptor-space Riemannian NEB (`kind`, `tikhonovLambda`, `projectTangentToManifold`, `geodesicDescriptorInit`, `maxMoveAngstrom`).
- Optional `capnp-wire` Cargo feature on `rgconf` (`capnp` 0.20 + `capnpc` 0.20 via `build.rs`) compiling all 13 bundled `.capnp` schemas into typed Rust wire modules (`rgconf::descriptor_capnp`, `rgconf::band_capnp`, `rgconf::rgconf_capnp`, etc.).
- Meson install now installs all `.capnp` schemas to `${datadir}/rgconf/schema` and exports `schemadir` in `rgconf.pc`.
- `Capabilities.periodic` (`PeriodicSupport` at ordinal 21, default `unknown`) in `potential.capnp` (protocol minor 6).


## [0.2.1] - 2026-12-04

### Fixed

- The eOn INI reader resolves `[Potential] potential` to the potential union
  arm, mapping `morse_pt` to `morse` and `ext_pot` to `external`. The mapping
  applies to that key only, so other enums still reject eOn potential names.


## [0.2.0] - 2026-12-03

### Added

- The band spring config has `ewEnergyReference` (TOML `band.energy_reference`, CLI `--energy-reference`): `higherEndpoint` (default) or `lowerEndpoint`, the endpoint energy the energy-weighted spring rule measures from.
- The fixed-energy LI-NEB profile accepts the interpolated force clock, path-image Hessians with a configurable displacement, and adjacent-image alignment for molecular paths.
- `Capabilities.Operation.neighbors` is ordinal 11, after `hessianVector`. The potentials schema protocol minor is 3. `Potential.neighbours` (13), `calculateHvp` (14), `NeighborRequest`, `NeighborSystem`, and `NeighborList` keep their ordinals.
- `NeighborRequest` gains `shell` (`NeighborShell`: `half` or `full`), `binEdge`, `origin` and `excludeSelfImages` at ordinals 12 to 15, after `systems`. The fields before them keep their ordinals and wire types. The values of the `UInt8` fields `format` and `cut` are named by the constants `neighborFormatPairs`, `neighborFormatCluster4`, `neighborCutStrict` and `neighborCutLoose`, with the meanings of `rgpot_nlist_request.shape` and `.cut`; `mode` is documented as reserved, with 0 refused. The potentials schema protocol minor is 4.
- `PathInitMethod` gains `geodesic`, the whole-path geodesic of Zhu, Thompson and Martinez. `PathInitConfig` gains `sidppGrowth` (`alternating` or `forceGated`), `sidppFrontierTolerance` and `sidppReparameterize`, so the two growth rules of the sequential IDPP are one method with a named variant.
- `PotentialConfig.orca` (31) and `PotentialSpec.orca` (7) with `ORCAParams` (executable, method, basis, keywords, charge, multiplicity, nprocs, maxcoreMb, restart, scratchDir, keepFiles, timeoutS) configure the `orcac` ORCA engine shim.
- `PotentialResult` gains `energyUncertainty` (33, one standard error of `energy` in its unit), `energySamples` (34, the effective independent samples behind it) and `forcesValid` (35, default `true`; `false` when the backend returns no forces and `forces` is empty). `Capabilities.energyStochastic` (20) marks a backend whose energy is a statistical estimate. `PotentialConfig.qmcpack` (32) with `QmcpackParams` (command, systemTemplatePath, sectionTemplatePath, method, walkers, timeStep, targetEnergyUncertainty, maxBlocks, blocksPerSection, stepsPerBlock, equilibrationBlocks, energyUnit, workDir, orbitalFileTemplate) configures the `qmcpackc` engine shim, which builds the system of a geometry once and runs sampling sections whose blocks it pools, so repeated requests for one geometry tighten the error bar; `ForceInput.orbitalKey` selects the prepared orbital file. The members before them keep their ordinals and wire types. The potentials schema protocol minor is 5.
- `rate.capnp` holds the rate methods that run in rgflux: `PafiConfig` (Cartesian projected-gradient and mass-weighted multiplier estimators, fixed or adaptive placement), `BennettChandlerConfig` (surface, engine and recorded drivers), `OhTstConfig` (sampling budget, analytic Langevin or LAMMPS plane sampler, and the optimizer, basin, reversible-work, transmission and anharmonic stages) and `HyperplaneTiConfig`, with a patch struct for each. Every method selects its variant with a union whose lowest member is `unset`, every field carries the default of the Rust entry point that reads it, and temperatures are a `ThermalSpec` that inherits `dynamics.thermostat` unless set. `RgConf` and `RgConfPatch` carry them at new ordinals with `rateSchema`, and the catalog reads the file. The layout was reviewed before release; later changes only append fields.

### Changed

- `potential.capnp` is now the single potentials schema: it carries rgpot's `composite`, `d2`, `d2cpmd` and `mullerBrown` arms, `ForceInput.hasOrbitalKey` and `orbitalKey`, `D4Params.periodic` and the potentials-schema `hasCharge` flags at their existing ordinals, and rgpot vendors it instead of its own copy. **Wire change:** rgconf's own `PotentialConfig` arms move from 18-21 to 27-30 (`gpr` 27, `potlib` 28, `external` 29, `plugin` 30) and `ForceInput.hessianDisplacement`, `wantStress` and `wantHessianVector` from 10-12 to 12-14. Names, aliases and resolved keys are unchanged; a binary message encoded against the 0.1.0 file must be encoded again.

### Removed

- The fixed-normal `OhTstConfig`, the flat `PafiConfig` and `BennettChandlerConfig`, and their patches are removed from `dynamics.capnp`. Their `RgConf` and `RgConfPatch` ordinals are retired as `Void` fields, so bytes written with them are never read as the `rate.capnp` types.


## [0.1.0] - 2026-11-20

### Added

- The Python package builds with maturin, so `rgconf._core` is installed beside the Python sources and the tests exercise the native extension.
- The eOn `lineb` job accepts a fixed tunneling energy and mass-weighted force tolerances in the `[Lineb]` section. Optional controls select a straight initial path, a constant endpoint restraint, separate endpoint and interior convergence tests, and projected velocity Verlet.
- The first rgconf resolver, Cap'n Proto parameter schema, C ABI, and Python bindings.
- The parameter map lists the rgmin Riemannian L-BFGS fields and the rgsaddle ARTn and growing string fields. Each names the rgconf schema field and the eOn option it corresponds to, or marks that there is none.

### Changed

- Prepare the Rust crates, Python package, bundled schemas, README, and documentation site for the 0.1.0 release.
- The parameter map records the upstream commit each citation was checked against in `generated/sources.tsv`. `tools/fetch_sources.py` fetches those commits, and CI regenerates the map from them and compares it with the committed copy.

### Fixed

- Build the Python extension on CPython 3.14.
- Nested struct and enum declarations are included in the parameter catalog, so each leaf parameter has a spec. A type name shared by a struct and an enum resolves to the declaration named by the reference scope or path. The cautious slope annotation states that rgmin defaults to 1e-4 while the schema and eOn default to 1e-6.
- Resolve dotted schema references in their enclosing scope before considering import-alias tails, and preserve fields whose names match declaration keywords.
- Source line citations in the parameter map point at the declarations they name, and a test resolves every citation against the upstream trees at their pinned commits.
