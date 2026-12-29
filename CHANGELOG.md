# Changelog

<!-- towncrier release notes start -->

## [0.10.0] - 2026-12-29

### Added

- `LennardJonesParams` has a `tailCorrection` field at ordinal 4, off by default,
  so the Lennard-Jones tail correction can travel in the potential schema.
- `PotentialResult.engineMessage` carries what an engine library said with a successful result, one line `<engine>: <message>` per message, so a client on another host can show it. It is empty when the engine said nothing and in a result of an older server.

### Changed

- The Rust build exports one module for each schema passed to the Cap'n Proto compiler. Adding a schema no longer requires a second entry in the library.

### Fixed

- On macOS, `rgconf steer` and `rgconf::steer::Client` say that the run has closed the connection also when the run hangs up at once, for example on a caller too many. Before, they could say `Socket is not connected (os error 57)`.


## [0.9.0] - 2026-12-25

### Added

- The Python package has `apply_edit`, which tries one runtime edit on the defaults of a profile and names the actions that the change needs, and `resolve_lineb_sections`, which reads the LI-NEB sections of a host from JSON.
- `ForceInput.periodic` names the box rows that a system repeats along, one flag per row; empty means all three, as before. `Capabilities.openAxes` says what a server does with an open axis: `unsupported` (it refuses the request), `supported` (no images across the axis), `simulationBox` (the backend solves in the box whatever the flags), or `unknown`, which a server that predates the field decodes as. The potentials schema protocol minor is 9, and no earlier member moves.
- `rgconf::resolve_text` resolves one configuration text below the flags of a command line. `TextFormat` says how the text is written, and `Resolution::show` gives the result as the lines or the JSON that a `View` names. `rgconf::profile_defaults` gives the parameters of a profile before a file changes them, and `rgconf::edit_defaults` tries one edit on them. The program and the bindings for C and Python all use these functions.

### Removed

- The nanobind module in `bind/ext.cpp` with its `CMakeLists.txt`. No package had it, and `rgconf._core` has all its functions.

### Fixed

- A message about a value that is out of bounds names the whole flag, such as `CLI:--max-iterations`, where it named only `CLI`.


## [0.8.0] - 2026-12-23

### Added

- `ProvenanceLog::shared` opens a log as one of several writers, in one process or in many, and `SharedAppend::append_shared` appends to it. A writer has the log for one change at a time, waits for it no longer than it was told, and goes behind what the others have written. `ProvenanceLog::seal` and `ProvenanceLog::checkpoint` then cover the records of every writer. On Windows and Solaris a shared log in files is an error.

### Changed

- **Breaking:** rgconf builds with `rfc9162`, `rfc9162-log` and `rfc9162-tiles` 0.15.0. A program that gives `ProvenanceLog` a store, or signs a checkpoint, needs the same version of these crates. The bytes of the leaves and the roots of the logs stay the same. A log that lost its tree state is refused, where a new one was started in its place.

### Removed

- **Breaking:** `Error::UpstreamPatch`, which no call returns any more. `UPSTREAM_PATCHES` lists only the C and Python bindings of the log now.


## [0.7.0] - 2026-12-23

### Added

- The INI reader knows 84 more keys of eOn: 17 of `[Basin Hopping]`, 15 of `[Saddle Search]`, 10 of `[Prefactor]`, 7 of `[Replica Exchange]`, 6 of `[Nudged Elastic Band]`, 5 each of `[Hyperdynamics]`, `[Debug]` and `[Serve]`, 4 of `[Parallel Replica]`, 3 each of `[TAD]` and `[Hessian]`, 2 of `[Davidson]`, and 1 each of `[ARTn]` and `[Dynamics]`. `energy_weighted` and `onsager_machlup` of `[Nudged Elastic Band]` select the kind of the spring, and `phva_atoms = All` of `[Hessian]` means every atom.
- `GprParams.model` (`@6`, `GprModelParams`) selects a fixed Gaussian-process model for the `gpr` arm of the potential: a trained state (`modelPath`) or one fit to a file of energies and gradients (`trainingPath`). Its 20 fields carry the defaults of `gpr_model_config_defaults()` in gpridge 1.5, with units, bounds and mutability. `GprParams.enginePath` (`@5`) names the engine library of the learning surrogate. The potentials protocol minor is 8.
- `ProvenanceLog::on` opens a provenance log on a tile store, such as a directory or a pack file, and continues the log that is there. `ProvenanceLog::open` still makes an empty log in memory. `ProvenanceLog::seal` sorts the keys of new records into a run, and `ProvenanceLog::store` gives access to lookups and proofs.
- `ProvenanceLog` takes records of any length. One that is longer than an entry (65,535 bytes) is stored under `blob/<sha256>`, and a leaf with its hash, its length, its kind and its key stands for it. `ProvenanceLog::record` gives the record back and checks it against the leaf.
- `RgConfPatch.assignments` sets any parameter by its canonical key, also in a section without a patch struct. `RuntimeControl.getSnapshot` tells whether the run is paused and lists the parameters that have no place in `RgConf`, `pauseAtNextStep` gives the inner step too, and `checkpointNow` gives the reason when it fails. `StateTransitionAction` has `clearForceCache`, and `EditOrigin` has `userLibraryCall`.
- `rgconf archive verify DIR` checks the archive of a run against its signed log and shows the files and the changes of parameters in it, and `rgconf archive hydrate DIR` completes the archive of a run that stopped. `rgconf steer SOCKET` shows how far a running program is and what its parameters are, changes them, pauses the run, lets it go on, and has a checkpoint written. The commands are the features `archive` and `steer` of `rgconf-cli`, because both need the Cap'n Proto compiler for the build. `rgconf::input::parse_pair` reads `KEY=VALUE` as it stands on a command line.
- `rgconf resolve`, `rgconf validate` and `rgconf explain` read standard input when the path is `-`. The file of `--provenance-out` has the root of the log.
- `rgconf::apply_change` changes several parameters together while a program runs, or none of them. It returns every parameter that has another value afterwards, also those that follow from the changed ones by a formula, with what the program has to do before its next step. `rgconf::input::assign_key` makes an assignment with the checks and messages of a value in a file.
  `ResolvedField.layers` lists every value that a parameter has had with the layer that gave it.
- `rgconf::archive`, with the feature `capnp-wire`, writes the archive of a run and reads it back. `RunArchive` records the parameters at the start, the software, the input files and every change of a parameter in one signed log while the run goes on, and writes a checkpoint that another run can start from. `RunRecord` checks every part of an archive against the signed log and gives the values, the changes and the files. `hydrate` completes the archive of a run that stopped. `ParamEdit` has `derivedFrom`, which says where a value comes from that nobody assigned.
  `ProvenanceLog::checkpoint` seals a log and signs it, and `rgconf::redact::redact_args` shows a command line without the values of its secrets.
- `rgconf::canonical` gives the canonical form of a Cap'n Proto message, as the encoding specification defines it and as `capnp convert binary:canonical` writes it.
  `ProvenanceLog::append_message` logs a message in that form as an `rgconf-leaf/v3` leaf with its type id, so the leaf does not depend on how the message was built or sent.
- `rgconf::steer`, with the feature `steer`, makes a program steerable while it runs. The program implements the trait `Host` and calls `Steering::boundary` between two steps. `Client` then looks at its parameters, changes them, pauses the run and has a checkpoint written, through the Unix socket `serve.controlUnixSocket`, which serves `RuntimeControl` of `provenance.capnp` to the user who started the run and to nobody else. A change that is not valid is refused with the message that the same value gets in a configuration file; one that is accepted is in the signed log of the run before the caller has the answer. A run serves at most 64 callers, 64 waiting requests and 64 patches for a later iteration, and a patch has at most 1 MiB with its name and its reason. The example `steered_minimization` is such a program.
- `rgconf::wire`, with the feature `capnp-wire`, writes a resolution as an `RgConf` message (`config_message`) and reads the parameters of such a message by their canonical keys (`config_values`). `patch_assignments` takes an `RgConfPatch` apart into assignments, which are refused with the messages that the same values get in a file, and `patch_message` writes a patch from keys and values.

### Changed

- **Breaking:** An entry that `ProvenanceLog` makes of fields has the frame `rgconf-leaf/v2`, in which every part stands with its length. In the frame `rgconf-leaf/v1` a line break in a value could make the entries of two different records equal. The same configuration therefore has another root than with 0.6.0, and a root that 0.6.0 wrote cannot be compared with one of 0.7.0.
- **Breaking:** In an INI file an unquoted `#` or `;` starts a comment behind a value too, and not only at the start of a line. A value that contains one of them has to stand in quotes. Sections and keys match without regard to case, a key without a value keeps the default, and only a matching pair of quotes is taken off a value.
- **Breaking:** The resolver refuses `arm = gpr` of `[potential]` without `potential.gpr.oracle` or `potential.gpr.model`, with both of them, and with a field that the chosen form does not read and that differs from its default. `sigmaLoFactor` and `sigmaHiFactor` are positive and in order.
- **Breaking:** Without the compiled module `rgconf._core` the Python functions raise `ValueError` for an input that is refused, as they do with it, and no longer `RuntimeError`. An argument that is not a `str` is a `TypeError`, and one with a NUL byte a `ValueError`.
- **Breaking:** `ResolvedField` has the new field `layers` and `ParamSpec` the new field `unset_by_default`, so a struct literal of either needs them. `EditOrigin` has every origin of the schema enumeration, ten more than before, and is `#[non_exhaustive]`, so a `match` on it needs a `_` arm. With the feature `capnp-wire`, the generated enums `StateTransitionAction` and `EditOrigin` have the new members `ClearForceCache` and `UserLibraryCall`.
- **Breaking:** `apply_edit` and `rgconf_apply_edit` check the type and the range of a value as the loader of a file does, and store it with the type of the parameter. A text such as `fast` for a number is an error now.
- **Breaking:** `rgconf_apply_edit` takes only 0 or 1 for `checkpoint`, and `rgconf_resolve_toml_with_cli_json` at most 4096 arguments. Every C function with `out_text` stores `NULL` there when it fails. The version of the C interface stays 0.2.0.
- **Breaking:** `serve.controlPort` has to stay 0. A run is steered through the Unix socket `serve.controlUnixSocket`, where the user of a caller is known.
- **Breaking:** `serve.controlUnixSocket` has to be an absolute path, because a run is steered from another directory than its own. An empty path still means that the run cannot be steered.
- rgconf builds with `rfc9162`, `rfc9162-log` and `rfc9162-tiles` 0.14.5 instead of 0.11.0. The upgrade alone changes no root: a log of the same entries has the same one. `capnp` 0.20.6 is a dependency of every build, and the Cap'n Proto compiler is still needed only for the features `capnp-wire` and `steer`.

### Removed

- **Breaking:** `MissingCapnpCanonicalization`, which only returned an error. `ProvenanceLog` implements `CanonicalLeaf` and `BlobAppend`, and `UPSTREAM_PATCHES` no longer lists these two.

### Fixed

- A comment behind a field in a schema file is the text of that field in the catalog, in `rgconf describe` and in the bindings.
  It was given to the field after it, so the texts of `potential.*` parameters stood one field off.
  A comment above a structure is no longer the text of its first field, and a comment between a field and its annotations no longer hides them.
- A key of the INI section `[Refine]` no longer replaces the value that a higher layer, such as the command line, gives to the same parameter.
- A string in a TOML or JSON file keeps its text. A path such as `"0005"` or `"yes"` was read as a number or a boolean before it was stored.
- An edit computes the parameters that follow from the edited one by a formula again, and an edit that is refused leaves every parameter as it was.
- An optional parameter that is unset, or a default below a union member that is not selected, is not held to its bounds. The catalog JSON marks an optional parameter without a default with `unsetByDefault`, because its `default` is only the zero of its kind. A change of such a parameter is recorded as a change from or to `unset`, not from or to that zero.
- The 180 parameters of `pafi`, `bennettChandler`, `ohTst` and `hyperplaneTi` are in the catalog, so that a configuration file can set them. The reader of the schema text passed over declarations with an explicit type id, over named unions together with the field behind each, and over the default of a structure-valued field; a type that no schema declares is an error now.
- The Meson build finds the library under its name on Windows and macOS and follows `CARGO_BUILD_TARGET`. `rgconf.pc` lists the system libraries of a static link, and its `schemadir` is right for an absolute `datadir`.
- The reader of CycloneDX files takes nested components, the component that the file is about, and a version that stands as a number.
- `Resolver::merge_env` reads the documented names, such as `RGCONF_BAND_IMAGE_COUNT`. It looked for `RGCONFBAND_IMAGE_COUNT` and passed over the documented name without a message.
- `RgConf::from_resolution` refuses a number that is not finite, an integer above 2^53 for a floating-point field and a count above 32 bits, instead of storing another value. The number 2^63 for an integer parameter is an error and no longer becomes 2^63 - 1.

### Security

- The lock file, from which the wheels are built, has `serde_json` 1.0.157, without the defects RUSTSEC-2026-0649, RUSTSEC-2026-0650 and RUSTSEC-2026-0659.
- The value of a secret named in camel case, such as `ext.acme.apiKey` or `ext.acme.authToken`, is redacted like that of `api_key`. The words `passwd`, `passphrase`, `credential` and `apikey` name a secret too.
- The value of a secret, such as `ext.acme.api_key`, is `redacted` in the entries of the provenance log, in the output of `rgconf resolve` and `rgconf explain`, and in error messages. These places had it in plain text.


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

### Changed

- `AkmcConfig`, `CoarseGrainingConfig` and `AmselConfig` hold the keys of the eOn `[AKMC]`, `[Coarse Graining]` and `[amsel]` sections with the defaults that `eon/config.py` reads from `eon/config.yaml`, and each key has an INI alias. `akmc.confidenceScheme` defaults to `old` (was `new`) and `akmc.maxKmcSteps` to 0 (was 100). `akmc.thermallyAccessibleWindowEv` is now `akmc.thermallyAccessibleWindow`, a multiple of kT and not an energy. New keys: `akmc.thermallyAccessibleBuffer`, `akmc.maxRatePerSecond`, `akmc.eqRatePerSecond`, the 14 keys of `coarseGraining` and the 12 keys of `amsel`.

### Removed

- `akmc.maxEnersEv`, the six 0.1.0 keys of `coarseGraining` (`useMilestones`, `rateMethod`, `absorbingRadius`, `projectNotTransient`, `energyWindowEv`, `useAmsel`) and the four 0.1.0 keys of `amsel` (`rateErrorTolerance`, `probabilityFluxShare`, `equilibriumCheckSteps`, `equilibriumTolerance`) are removed. No eOn key corresponds to any of them. Their ordinals stay as `Void` members.

### Fixed

- The default of `dynamics.boltzmannConstantEvPerK` is 8.617333262145177e-5 eV/K, the double nearest k_B/e from the exact SI values, and the same literal as `lineb.boltzmann`. It was 8.617333262e-5, which is 1.685e-11 relative below that value.
- The Meson build sets the SONAME and the `install_name` of `librgconf_c_abi`.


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
