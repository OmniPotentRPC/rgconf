# Copyright 2023--present rgconf developers
@0xd782940f9a21b30a;

using Common = import "common.capnp";
using Conv = import "convergence.capnp";
using Opt = import "optimizer.capnp";
using Refine = import "refine.capnp";
using Band = import "band.capnp";
using MinMode = import "minmode.capnp";
using Surrogate = import "surrogate.capnp";
using Pot = import "potential.capnp";
using Dyn = import "dynamics.capnp";
using Rate = import "rate.capnp";
using Prov = import "provenance.capnp";
using Eon = import "eon.capnp";

# Root rgconf resolved configuration (`RgConf`) and presence-aware input patch
# (`RgConfPatch`).
#
# Single-authority invariants enforced in RgConf:
#   1. No top-level `RgConf.refine`: minimization handoff lives in `optimizer.handoff`,
#      band refinement lives in `band.refine`, and saddle refinement lives in `saddleSearch.refine`.
#   2. No top-level `RgConf.thermostat`: molecular dynamics thermostatting lives in
#      `dynamics.thermostat`, and flux methods (`ffs` and the engine variants of `ohTst`, `pafi`,
#      `bennettChandler`) hold `ThermostatPatch`
#      overrides that inherit from `dynamics.thermostat` when unset.
#   3. No redundant `potential.kind`: the active union discriminant on `Pot.PotentialConfig`
#      is the sole authority for the potential backend.

enum JobKind {
  minimization @0;
  saddleSearch @1;
  nudgedElasticBand @2;
  pointEvaluation @3;
  hessianFrequencies @4;
  prefactorHtst @5;
  molecularDynamics @6;
  parallelReplica @7;
  temperatureAcceleratedDynamics @8;
  replicaExchange @9;
  hyperdynamics @10;
  basinHopping @11;
  globalOptimization @12;
  monteCarlo @13;
  akmcProcessSearch @14;
  bgsd @15;
  instanton @16;
  ohTstFlux @17;
  pafiFreeEnergy @18;
  forwardFluxSampling @19;
  bennettChandler @20;
  intrinsicReactionCoordinate @21;
  rpcPotentialServer @22;
  # Fixed-energy line-integral NEB (eOn job = lineb / [Lineb]).
  lineb @23;
  # Additional eOn job kinds (appended; prior ordinals stay put).
  processSearch @24;
  displacementSampling @25;
  escapeRate @26;
  finiteDifference @27;
  gpSurrogate @28;
  safeHyperdynamics @29;
  structureComparison @30;
  unbiasedParallelReplica @31;
}

struct OptJobKind {
  union {
    unset @0 :Void;
    value @1 :JobKind;
  }
}

struct RuntimeConfig {
  job @0 :JobKind = minimization $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Main", key = "job")],
    cliFlags = ["--job"],
    defaultKind = profileDependent,
    resolverFunction = "resolve_job_kind_from_profile"
  );
  temperatureK @1 :Float64 = 300.0 $Common.mutability(betweenStepsWithHook) $Common.meta(
    dimension = temperature,
    unit = kelvin,
    bounds = (hasMinInclusive = true, minInclusive = 0.0),
    aliases = [(format = "ini", section = "Main", key = "temperature")],
    cliFlags = ["--temperature"]
  );
  randomSeed @2 :UInt64 = 42 $Common.mutability(restartOnly) $Common.meta(
    aliases = [
      (format = "ini", section = "Main", key = "random_seed"),
      (format = "toml", section = "run", key = "seed")
    ],
    cliFlags = ["--seed"]
  );
  checkpoint @3 :Bool = false $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Main", key = "checkpoint")]
  );
  quiet @4 :Bool = false $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Main", key = "quiet")]
  );
  writeLog @5 :Bool = true $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Main", key = "write_log")]
  );
  maxForceCalls @6 :UInt64 = 0 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Main", key = "max_force_calls")],
    cliFlags = ["--max-force-calls"]
  );
  finiteDifference @7 :Common.FiniteDifferenceConfig;
  iniFilename @8 :Text = "config.ini" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Main", key = "ini_filename")]
  );
  conFilename @9 :Text = "pos.con" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Main", key = "con_filename")]
  );
  removeNetForce @10 :Bool = true $Common.mutability(betweenStepsWithHook) $Common.meta(
    aliases = [(format = "ini", section = "Main", key = "remove_net_force")]
  );
  writeConForces @11 :Bool = false $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Main", key = "write_con_forces")]
  );
  parallel @12 :Bool = false $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Main", key = "parallel")]
  );
  inputFormat @13 :Text = "auto" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Main", key = "input_format")]
  );
  defaultVacuum @14 :Float64 = 0.0 $Common.mutability(restartOnly) $Common.meta(
    dimension = length,
    unit = angstrom,
    aliases = [(format = "ini", section = "Main", key = "default_vacuum")]
  );
  singleThreadedClient @15 :Bool = false $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Main", key = "single_threaded_client")]
  );
  cellText @16 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Main", key = "cell")]
  );
  pbc @17 :Bool = true $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Main", key = "pbc")]
  );
}

struct RuntimePatch {
  job @0 :OptJobKind;
  temperatureK @1 :Common.OptFloat64;
  randomSeed @2 :Common.OptUInt64;
  checkpoint @3 :Common.OptBool;
  quiet @4 :Common.OptBool;
  writeLog @5 :Common.OptBool;
  maxForceCalls @6 :Common.OptUInt64;
  finiteDifference @7 :Common.FiniteDifferencePatch;
  iniFilename @8 :Common.OptText;
  conFilename @9 :Common.OptText;
  removeNetForce @10 :Common.OptBool;
  writeConForces @11 :Common.OptBool;
  parallel @12 :Common.OptBool;
  inputFormat @13 :Common.OptText;
  defaultVacuum @14 :Common.OptFloat64;
  singleThreadedClient @15 :Common.OptBool;
  cellText @16 :Common.OptText;
  pbc @17 :Common.OptBool;
}

struct StructureComparisonConfig {
  distanceDifferenceAngstrom @0 :Float64 = 0.1 $Common.mutability(mutableLive) $Common.meta(
    dimension = length,
    unit = angstrom,
    aliases = [(format = "ini", section = "Structure Comparison", key = "distance_difference")]
  );
  neighborCutoffAngstrom @1 :Float64 = 3.3 $Common.mutability(betweenStepsWithHook) $Common.meta(
    dimension = length,
    unit = angstrom,
    aliases = [(format = "ini", section = "Structure Comparison", key = "neighbor_cutoff")]
  );
  checkRotation @2 :Bool = false $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Structure Comparison", key = "check_rotation")]
  );
  indistinguishableAtoms @3 :Bool = true $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Structure Comparison", key = "indistinguishable_atoms")]
  );
  energyDifferenceEv @4 :Float64 = 0.01 $Common.mutability(mutableLive) $Common.meta(
    dimension = energy,
    unit = ev,
    aliases = [(format = "ini", section = "Structure Comparison", key = "energy_difference")]
  );
  removeTranslation @5 :Bool = true $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Structure Comparison", key = "remove_translation")]
  );
  useCovalent @6 :Bool = false $Common.mutability(betweenStepsWithHook) $Common.meta(
    aliases = [(format = "ini", section = "Structure Comparison", key = "use_covalent")]
  );
  covalentScale @7 :Float64 = 1.3 $Common.mutability(betweenStepsWithHook) $Common.meta(
    aliases = [(format = "ini", section = "Structure Comparison", key = "covalent_scale")]
  );
  bruteNeighbors @8 :Bool = false $Common.mutability(betweenStepsWithHook) $Common.meta(
    aliases = [(format = "ini", section = "Structure Comparison", key = "brute_neighbors")]
  );
}

struct StructureComparisonPatch {
  distanceDifferenceAngstrom @0 :Common.OptFloat64;
  neighborCutoffAngstrom @1 :Common.OptFloat64;
  checkRotation @2 :Common.OptBool;
  indistinguishableAtoms @3 :Common.OptBool;
  energyDifferenceEv @4 :Common.OptFloat64;
  removeTranslation @5 :Common.OptBool;
  useCovalent @6 :Common.OptBool;
  covalentScale @7 :Common.OptFloat64;
  bruteNeighbors @8 :Common.OptBool;
}

struct ServeInstanceSpec {
  potentialConfig @0 :Pot.PotentialConfig;
  host @1 :Text = "localhost";
  port @2 :UInt16 = 12345;
  configSectionOverride @3 :Text = "";
}

struct ServeConfig {
  mode @0 :Text = "single" $Common.mutability(restartOnly);
  host @1 :Text = "localhost" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Serve", key = "host")]
  );
  port @2 :UInt16 = 12345 $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Serve", key = "port")]
  );
  # Has to be 0: Prov.RuntimeControl is served on controlUnixSocket, where the user of a caller is known.
  controlPort @3 :UInt16 = 0 $Common.mutability(restartOnly);
  # Absolute path of the Unix socket for Prov.RuntimeControl; empty means that the run cannot be steered.
  controlUnixSocket @4 :Text = "" $Common.mutability(restartOnly);
  endpointsSpec @5 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Serve", key = "endpoints")]
  );
  gatewayPort @6 :UInt16 = 0 $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Serve", key = "gateway_port")]
  );
  replicas @7 :UInt16 = 1 $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Serve", key = "replicas")]
  );
  instances @8 :List(ServeInstanceSpec);
}

struct DebugConfig {
  writeMovies @0 :Bool = false $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Debug", key = "write_movies")]
  );
  writeMoviesInterval @1 :UInt32 = 1 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Debug", key = "write_movies_interval")]
  );
  keepAllResultFiles @2 :Bool = false $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Debug", key = "keep_all_result_files")]
  );
  registerExtraResults @3 :Bool = false $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Debug", key = "register_extra_results")]
  );
  useMeanTime @4 :Bool = false $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Debug", key = "use_mean_time")]
  );
  estimateRate @5 :Bool = false $Common.mutability(mutableLive);
}

struct DebugPatch {
  writeMovies @0 :Common.OptBool;
  writeMoviesInterval @1 :Common.OptUInt32;
  keepAllResultFiles @2 :Common.OptBool;
  registerExtraResults @3 :Common.OptBool;
  useMeanTime @4 :Common.OptBool;
  estimateRate @5 :Common.OptBool;
}

enum ConCompressionKind {
  none @0;
  gzip @1;
  bzip2 @2;
  xz @3;
  zstd @4;
}

enum ConWriteMode {
  overwrite @0;
  append @1;
}

struct ConIoConfig {
  reactantPath @0 :Text = "reactant.con" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "toml", section = "run", key = "reactant")],
    cliFlags = ["--reactant"]
  );
  productPath @1 :Text = "product.con" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "toml", section = "run", key = "product")],
    cliFlags = ["--product"]
  );
  conserveHeaderComments @2 :Bool = true $Common.mutability(mutableLive);
  compression @3 :ConCompressionKind = none $Common.mutability(mutableLive);
  writeMode @4 :ConWriteMode = overwrite $Common.mutability(mutableLive);
  sqliteWalMode @5 :Bool = true $Common.mutability(restartOnly);
  sqliteBusyTimeoutMs @6 :UInt32 = 5000 $Common.mutability(mutableLive);
}

struct ConIoPatch {
  reactantPath @0 :Common.OptText;
  productPath @1 :Common.OptText;
  conserveHeaderComments @2 :Common.OptBool;
  sqliteWalMode @3 :Common.OptBool;
  sqliteBusyTimeoutMs @4 :Common.OptUInt32;
}

# Resolved, plain scalar-valued root configuration tree with one authority per domain.
struct RgConf {
  schemaVersion @0 :Common.SchemaVersion;
  activeProfile @1 :Common.CompatibilityProfile = rgconfCanonical;
  units @2 :Common.UnitSystem;
  runtime @3 :RuntimeConfig;
  structureComparison @4 :StructureComparisonConfig;
  potential @5 :Pot.PotentialConfig $Common.meta(
    aliases = [
      (format = "ini", section = "Potential", key = "potential", transform = "eon_potential_selection"),
      (format = "ini", section = "RgpotPot", key = "backend", transform = "eon_potential_selection"),
      (format = "toml", section = "oracle", key = "potential", transform = "eon_potential_selection")
    ],
    cliFlags = ["--potential"]
  );
  optimizer @6 :Opt.OptimizerConfig;
  band @7 :Band.BandConfig;
  saddleSearch @8 :MinMode.SaddleSearchConfig;
  surrogateGp @9 :Surrogate.GpConfig;
  uncertainty @10 :Surrogate.UncertaintyConfig;
  acquisition @11 :Surrogate.AcquisitionConfig;
  trust @12 :Surrogate.TrustConfig;
  linearAlgebra @13 :Surrogate.LinearAlgebraConfig;
  dynamics @14 :Dyn.DynamicsConfig;
  hessian @15 :Dyn.HessianConfig;
  prefactor @16 :Dyn.PrefactorConfig;
  instanton @17 :Dyn.InstantonConfig;
  # Retired: the fixed-normal OH-TST and flat PAFI configs of dynamics.capnp.
  # Their ordinals stay unused so old bytes are never read as rate.capnp types.
  retiredOhTst @18 :Void;
  retiredPafi @19 :Void;
  ffs @20 :Dyn.FfsConfig;
  retiredBennettChandler @21 :Void;
  processSearch @22 :Dyn.ProcessSearchConfig;
  akmc @23 :Dyn.AkmcConfig;
  kdb @24 :Dyn.KdbConfig;
  recycling @25 :Dyn.RecyclingConfig;
  coarseGraining @26 :Dyn.CoarseGrainingConfig;
  amsel @27 :Dyn.AmselConfig;
  basinHopping @28 :Dyn.BasinHoppingConfig;
  parallelReplica @29 :Dyn.ParallelReplicaConfig;
  tad @30 :Dyn.TadConfig;
  replicaExchange @31 :Dyn.ReplicaExchangeConfig;
  hyperdynamics @32 :Dyn.HyperdynamicsConfig;
  bgsd @33 :Dyn.BgsdConfig;
  ira @34 :Dyn.IraConfig;
  serve @35 :ServeConfig;
  debug @36 :DebugConfig;
  conIo @37 :ConIoConfig;
  hydratedArchive @38 :Prov.HydratedRunArchive;
  # Runtime third-party parameters. A compiled companion schema (see
  # gpridge.capnp) is the typed form. This list carries namespaced keys
  # `ext.<namespace>.<name>` that no companion schema declared.
  extensions @39 :List(ThirdPartyExtension);
  # Fixed-energy LI-NEB (eOn [Lineb] / lineb_options_t). Appended; prior ordinals stay put.
  lineb @40 :Dyn.LinebConfig;
  # Rate methods (rate.capnp), at ordinals above every earlier field.
  ohTst @41 :Rate.OhTstConfig;
  pafi @42 :Rate.PafiConfig;
  bennettChandler @43 :Rate.BennettChandlerConfig;
  hyperplaneTi @44 :Rate.HyperplaneTiConfig;
  # Version of the rate.capnp layout. Writers set 1; the loader rejects 0
  # when any rate member is present, so bytes from before the rate layout
  # are refused rather than read.
  rateSchema @45 :UInt16 = 0 $Common.mutability(restartOnly);
  # eOn server/host companion sections (eon.capnp). Appended; prior ordinals stay put.
  eonLegacy @46 :Eon.EonLegacyConfig;
}

# Namespaced parameter a third party adds without forking RgConf ordinals.
struct ThirdPartyExtension {
  namespace @0 :Text;
  name @1 :Text;
  doc @2 :Text = "";
  deprecated @3 :Bool = false;
  deprecationNote @4 :Text = "";
  value @5 :Prov.ParamValue;
}

# One parameter by its canonical key.
struct ParamAssignment {
  canonicalKey @0 :Text;
  value @1 :Prov.ParamValue; # `unset` takes the parameter back to its default or derived value
}

# Presence-aware input overlay for each ConfigLayer and for live RuntimeControl.applyPatch calls.
struct RgConfPatch {
  sourceLayer @0 :Prov.ConfigLayer = jobConfigFile;
  sourceOrigin @1 :Text = "";
  runtime @2 :RuntimePatch;
  structureComparison @3 :StructureComparisonPatch;
  potential @4 :Pot.PotentialPatch;
  optimizer @5 :Opt.OptimizerPatch;
  band @6 :Band.BandPatch;
  saddleSearch @7 :MinMode.SaddleSearchPatch;
  surrogateGp @8 :Surrogate.GpPatch;
  uncertainty @9 :Surrogate.UncertaintyPatch;
  acquisition @10 :Surrogate.AcquisitionPatch;
  trust @11 :Surrogate.TrustPatch;
  linearAlgebra @12 :Surrogate.LinearAlgebraPatch;
  dynamics @13 :Dyn.DynamicsPatch;
  hessian @14 :Dyn.HessianPatch;
  prefactor @15 :Dyn.PrefactorPatch;
  instanton @16 :Dyn.InstantonPatch;
  retiredOhTst @17 :Void;
  retiredPafi @18 :Void;
  ffs @19 :Dyn.FfsPatch;
  retiredBennettChandler @20 :Void;
  processSearch @21 :Dyn.ProcessSearchPatch;
  debug @22 :DebugPatch;
  conIo @23 :ConIoPatch;
  extensions @24 :List(ThirdPartyExtension);
  lineb @25 :Dyn.LinebPatch;
  ohTst @26 :Rate.OhTstPatch;
  pafi @27 :Rate.PafiPatch;
  bennettChandler @28 :Rate.BennettChandlerPatch;
  hyperplaneTi @29 :Rate.HyperplaneTiPatch;
  rateSchema @30 :Common.OptUInt16;
  eonLegacy @31 :Eon.EonLegacyPatch;
  # Parameters by canonical key, applied together with the members above. This list reaches every
  # parameter, also those of a section without a patch member. A patch that gives one parameter
  # two different values is refused, as two such lines of a file are.
  assignments @32 :List(ParamAssignment);
}
