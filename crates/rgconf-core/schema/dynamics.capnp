# Copyright 2023--present rgconf developers
@0xd782940f9a21b308;

using Common = import "common.capnp";
using Conv = import "convergence.capnp";
using Opt = import "optimizer.capnp";

# Unified dynamics, thermostat, vibrational Hessian/prefactor, instanton,
# forward flux sampling, and long-timescale state-to-state kinetics schema.
# OH-TST, PAFI and Bennett-Chandler live in rate.capnp, which imports this
# file; this file does not import rate.capnp.
# DynamicsConfig.thermostat is the single primary authority for MD thermostatting
# (there is no duplicate top-level RgConf.thermostat field); FfsConfig and the
# engine variants of rate.capnp inherit from DynamicsConfig.thermostat via
# ThermostatPatch when unset.

enum ThermostatKind {
  none @0;
  andersen @1;
  noseHooverChain @2;
  langevin @3;
  bussiCsvr @4;
  gleColoredNoise @5;
  berendsen @6;
  pile @7;
  piglet @8;
}

struct OptThermostatKind {
  union {
    unset @0 :Void;
    value @1 :ThermostatKind;
  }
}

struct ThermostatConfig {
  kind @0 :ThermostatKind = none $Common.mutability(betweenStepsWithHook) $Common.meta(
    aliases = [
      (format = "ini", section = "Thermostat", key = "thermostat"),
      (format = "ini", section = "Dynamics", key = "thermostat")
    ]
  );
  temperatureK @1 :Float64 = 300.0 $Common.mutability(mutableLive) $Common.meta(
    dimension = temperature,
    unit = kelvin,
    bounds = (hasMinInclusive = true, minInclusive = 0.0),
    aliases = [(format = "ini", section = "Main", key = "temperature")]
  );
  andersenCollisionFreqPerFs @2 :Float64 = 1.0 $Common.mutability(mutableLive) $Common.meta(dimension = frictionRate, unit = invFemtosecond);
  andersenAlpha @3 :Float64 = 1.0 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Dynamics", key = "andersen_alpha")]
  );
  noseMass @4 :Float64 = 1.0 $Common.mutability(betweenStepsWithHook) $Common.meta(
    aliases = [(format = "ini", section = "Dynamics", key = "nose_mass")]
  );
  nhcChainLength @5 :UInt16 = 3 $Common.mutability(restartOnly);
  langevinFrictionPerFs @6 :Float64 = 0.01 $Common.mutability(mutableLive) $Common.meta(
    dimension = frictionRate,
    unit = invFemtosecond,
    aliases = [(format = "ini", section = "Dynamics", key = "langevin_friction")]
  );
  langevinTauFs @7 :Float64 = 100.0 $Common.mutability(mutableLive) $Common.meta(dimension = time, unit = femtosecond);
  bussiTauFs @8 :Float64 = 100.0 $Common.mutability(mutableLive) $Common.meta(dimension = time, unit = femtosecond);
  gleMatrixAPath @9 :Text = "" $Common.mutability(betweenStepsWithHook);
  gleMatrixCPath @10 :Text = "" $Common.mutability(betweenStepsWithHook);
  gleTimeUnit @11 :Common.CanonicalUnit = femtosecond $Common.mutability(restartOnly);
  pathBeads @12 :UInt32 = 8 $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Dynamics", key = "path_beads")]
  );
  pathSprings @13 :Text = "trotter" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Dynamics", key = "path_springs")]
  );
  pathPileTauFs @14 :Float64 = 100.0 $Common.mutability(mutableLive) $Common.meta(
    dimension = time,
    unit = femtosecond,
    aliases = [(format = "ini", section = "Dynamics", key = "path_pile_tau")]
  );
  pathSeed @15 :Int64 = -1 $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Dynamics", key = "path_seed")]
  );
}

struct ThermostatPatch {
  kind @0 :OptThermostatKind;
  temperatureK @1 :Common.OptFloat64;
  andersenCollisionFreqPerFs @2 :Common.OptFloat64;
  andersenAlpha @3 :Common.OptFloat64;
  noseMass @4 :Common.OptFloat64;
  nhcChainLength @5 :Common.OptUInt16;
  langevinFrictionPerFs @6 :Common.OptFloat64;
  langevinTauFs @7 :Common.OptFloat64;
  bussiTauFs @8 :Common.OptFloat64;
  gleMatrixAPath @9 :Common.OptText;
  gleMatrixCPath @10 :Common.OptText;
  hasGleTimeUnit @11 :Bool = false;
  gleTimeUnit @12 :Common.CanonicalUnit = femtosecond;
  pathBeads @13 :Common.OptUInt32;
  pathSprings @14 :Common.OptText;
  pathPileTauFs @15 :Common.OptFloat64;
  pathSeed @16 :Common.OptInt64;
}

struct DynamicsConfig {
  steps @0 :UInt64 = 1000 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Dynamics", key = "steps")]
  );
  timeStepFs @1 :Float64 = 1.0 $Common.mutability(mutableLive) $Common.meta(
    dimension = time,
    unit = femtosecond,
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    aliases = [(format = "ini", section = "Dynamics", key = "time_step")]
  );
  temperatureK @2 :Float64 = 300.0 $Common.mutability(mutableLive) $Common.meta(dimension = temperature, unit = kelvin);
  boltzmannConstantEvPerK @3 :Float64 = 8.617333262145177e-5 $Common.mutability(restartOnly) $Common.meta(dimension = entropyHeatCapacity, unit = evPerKelvin);
  pimdBeads @4 :UInt16 = 1 $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Dynamics", key = "beads")]
  );
  pimdVirialEstimator @5 :Bool = true $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Dynamics", key = "virial")]
  );
  # Single authority for molecular dynamics thermostatting.
  thermostat @6 :ThermostatConfig;
}

struct DynamicsPatch {
  steps @0 :Common.OptUInt64;
  timeStepFs @1 :Common.OptFloat64;
  temperatureK @2 :Common.OptFloat64;
  boltzmannConstantEvPerK @3 :Common.OptFloat64;
  pimdBeads @4 :Common.OptUInt16;
  pimdVirialEstimator @5 :Common.OptBool;
  thermostat @6 :ThermostatPatch;
}

struct HessianConfig {
  finiteDifference @0 :Common.FiniteDifferenceConfig;
  atomList @1 :List(Int32) $Common.mutability(restartOnly) $Common.meta(
    aliases = [
      (format = "ini", section = "Hessian", key = "atom_list", transform = "all_as_empty_int_list"),
      (format = "ini", section = "Hessian", key = "phva_atoms", transform = "all_as_empty_int_list")
    ]
  );
  zeroFreqValue @2 :Float64 = 1e-6 $Common.mutability(mutableLive) $Common.meta(
    dimension = frequencyWavenumber,
    unit = invCm,
    aliases = [(format = "ini", section = "Hessian", key = "zero_freq_value")]
  );
  removeTranslationRotation @3 :Bool = true $Common.mutability(mutableLive);
}

struct HessianPatch {
  finiteDifference @0 :Common.FiniteDifferencePatch;
  atomList @1 :Common.OptInt32List;
  zeroFreqValue @2 :Common.OptFloat64;
  removeTranslationRotation @3 :Common.OptBool;
}

enum PrefactorRateKind {
  htst @0;
  qqHtst @1;
}

enum PrefactorFilterScheme {
  cutoff @0;
  fraction @1;
}

struct PrefactorConfig {
  defaultValuePerSecond @0 :Float64 = 0.0 $Common.mutability(mutableLive) $Common.meta(
    dimension = frictionRate,
    unit = invSecond,
    aliases = [(format = "ini", section = "Prefactor", key = "default_value")]
  );
  maxValuePerSecond @1 :Float64 = 1e16 $Common.mutability(mutableLive) $Common.meta(
    dimension = frictionRate,
    unit = invSecond,
    aliases = [(format = "ini", section = "Prefactor", key = "max_value")]
  );
  minValuePerSecond @2 :Float64 = 1e9 $Common.mutability(mutableLive) $Common.meta(
    dimension = frictionRate,
    unit = invSecond,
    aliases = [(format = "ini", section = "Prefactor", key = "min_value")]
  );
  withinRadiusAngstrom @3 :Float64 = 3.0 $Common.mutability(mutableLive) $Common.meta(
    dimension = length,
    unit = angstrom,
    aliases = [(format = "ini", section = "Prefactor", key = "within_radius")]
  );
  minDisplacementAngstrom @4 :Float64 = 0.25 $Common.mutability(mutableLive) $Common.meta(
    dimension = length,
    unit = angstrom,
    aliases = [(format = "ini", section = "Prefactor", key = "min_displacement")]
  );
  rateKind @5 :PrefactorRateKind = htst $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Prefactor", key = "rate_estimation")]
  );
  configurationKind @6 :Text = "reactant" $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Prefactor", key = "configuration")]
  );
  allFreeAtoms @7 :Bool = false $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Prefactor", key = "all_free_atoms")]
  );
  smoothCutoff @8 :Bool = false $Common.mutability(mutableLive);
  filterScheme @9 :PrefactorFilterScheme = fraction $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Prefactor", key = "filter_scheme")]
  );
  filterFraction @10 :Float64 = 0.9 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Prefactor", key = "filter_fraction")]
  );
  eigenvalueSolver @11 :Text = "lapack" $Common.mutability(mutableLive);
}

struct PrefactorPatch {
  defaultValuePerSecond @0 :Common.OptFloat64;
  maxValuePerSecond @1 :Common.OptFloat64;
  minValuePerSecond @2 :Common.OptFloat64;
  withinRadiusAngstrom @3 :Common.OptFloat64;
  minDisplacementAngstrom @4 :Common.OptFloat64;
  allFreeAtoms @5 :Common.OptBool;
  smoothCutoff @6 :Common.OptBool;
  filterFraction @7 :Common.OptFloat64;
}

struct InstantonConfig {
  numBeads @0 :UInt32 = 16 $Common.mutability(restartOnly);
  springScale @1 :Float64 = 1.0 $Common.mutability(betweenStepsWithHook);
  temperatureK @2 :Float64 = 200.0 $Common.mutability(betweenStepsWithHook) $Common.meta(
    dimension = temperature,
    unit = kelvin,
    aliases = [(format = "ini", section = "Instanton", key = "temperature")]
  );
  optimizer @3 :Opt.OptimizerConfig;
  springs @4 :Text = "trotter" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Instanton", key = "springs")]
  );
}

struct InstantonPatch {
  numBeads @0 :Common.OptUInt32;
  springScale @1 :Common.OptFloat64;
  temperatureK @2 :Common.OptFloat64;
  optimizer @3 :Opt.OptimizerPatch;
  springs @4 :Common.OptText;
}

# Fixed-energy line-integral NEB. Energy and both tolerances retain presence
# across configuration overlays. The physical constants use eV, amu, Å and K.
enum LinebSearchModel {
  direct @0;
  gpridge @1;
}

struct OptLinebSearchModel {
  union {
    unset @0 :Void;
    value @1 :LinebSearchModel;
  }
}

struct LinebConfig {
  initialPath @0 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Lineb", key = "initial_path")],
    cliFlags = ["--lineb-initial-path"],
    doc = "Multi-frame seed band (neb.con). Interior images must start at or above energy plus the turning width."
  );
  energyEv @1 :Common.OptFloat64 $Common.mutability(betweenStepsWithHook) $Common.meta(
    dimension = energy,
    unit = ev,
    aliases = [(format = "ini", section = "Lineb", key = "energy")],
    cliFlags = ["--lineb-energy"],
    doc = "Presence-aware tunneling energy E in eV (eOn default 0.0 when unset)."
  );
  optTolSqrtEv @2 :Common.OptFloat64 $Common.mutability(mutableLive) $Common.meta(
    dimension = massWeightedForce,
    unit = sqrtEv,
    bounds = (hasMinInclusive = true, minInclusive = 0.0),
    aliases = [(format = "ini", section = "Lineb", key = "opt_tol")],
    cliFlags = ["--lineb-opt-tol"],
    defaultKind = resolverDerived,
    resolverFunction = "resolve_lineb_opt_tol_eon_default",
    doc = "Presence-aware mass-weighted nudged-force stop in √eV. Unset resolves to eOn 1e-3."
  );
  perpTolSqrtEv @3 :Common.OptFloat64 $Common.mutability(mutableLive) $Common.meta(
    dimension = massWeightedForce,
    unit = sqrtEv,
    bounds = (hasMinInclusive = true, minInclusive = 0.0),
    aliases = [(format = "ini", section = "Lineb", key = "perp_tol")],
    cliFlags = ["--lineb-perp-tol"],
    defaultKind = resolverDerived,
    resolverFunction = "resolve_lineb_perp_tol_eon_default",
    doc = "Presence-aware mass-weighted perpendicular action-gradient stop in √eV. Unset resolves to eOn 1e-3."
  );
  spring @4 :Float64 = 0.1 $Common.mutability(betweenStepsWithHook) $Common.meta(
    dimension = dimensionless,
    unit = none,
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    aliases = [(format = "ini", section = "Lineb", key = "spring")],
    cliFlags = ["--lineb-spring"]
  );
  endpointScale @5 :Float64 = 0.2 $Common.mutability(betweenStepsWithHook) $Common.meta(
    dimension = dimensionless,
    unit = none,
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    aliases = [(format = "ini", section = "Lineb", key = "endpoint_scale")],
    cliFlags = ["--lineb-endpoint-scale"]
  );
  timeStep @6 :Float64 = 0.1 $Common.mutability(mutableLive) $Common.meta(
    dimension = dimensionless,
    unit = none,
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    aliases = [(format = "ini", section = "Lineb", key = "time_step")],
    cliFlags = ["--lineb-time-step"]
  );
  maxMove @7 :Float64 = 0.2 $Common.mutability(mutableLive) $Common.meta(
    dimension = dimensionless,
    unit = none,
    bounds = (hasMinInclusive = true, minInclusive = 0.0),
    aliases = [(format = "ini", section = "Lineb", key = "max_move")],
    cliFlags = ["--lineb-max-move"],
    doc = "Step cap; per atom when molecular, else whole-band Euclidean length. 0 uncapped."
  );
  turningWidth @8 :Float64 = 1e-3 $Common.mutability(mutableLive) $Common.meta(
    dimension = dimensionless,
    unit = none,
    bounds = (hasMinExclusive = true, minExclusive = 0.0, hasMaxExclusive = true, maxExclusive = 1.0),
    aliases = [(format = "ini", section = "Lineb", key = "turning_width")],
    cliFlags = ["--lineb-turning-width"]
  );
  hbar @9 :Float64 = 0.06465415129579072 $Common.mutability(restartOnly) $Common.meta(
    dimension = dimensionless,
    unit = none,
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    aliases = [(format = "ini", section = "Lineb", key = "hbar")],
    cliFlags = ["--lineb-hbar"],
    doc = "ℏ in eV^0.5 amu^0.5 Angstrom (eOn tunneling::kHbar). Temperature is ℏ/(k_B τ)."
  );
  boltzmann @10 :Float64 = 8.617333262145177e-5 $Common.mutability(restartOnly) $Common.meta(
    dimension = dimensionless,
    unit = none,
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    aliases = [(format = "ini", section = "Lineb", key = "boltzmann")],
    cliFlags = ["--lineb-boltzmann"],
    doc = "Boltzmann constant in eV/K (eOn tunneling::kBoltzmann)."
  );
  quadraturePairs @11 :UInt32 = 4 $Common.mutability(restartOnly) $Common.meta(
    dimension = dimensionless,
    unit = none,
    bounds = (hasMinInclusive = true, minInclusive = 1),
    aliases = [(format = "ini", section = "Lineb", key = "quadrature_pairs")],
    cliFlags = ["--lineb-quadrature-pairs"]
  );
  maxSteps @12 :UInt32 = 1000 $Common.mutability(mutableLive) $Common.meta(
    dimension = dimensionless,
    unit = none,
    bounds = (hasMinInclusive = true, minInclusive = 1),
    aliases = [(format = "ini", section = "Lineb", key = "max_steps")],
    cliFlags = ["--lineb-max-steps"]
  );
  beads @13 :UInt32 = 0 $Common.mutability(restartOnly) $Common.meta(
    dimension = dimensionless,
    unit = none,
    aliases = [(format = "ini", section = "Lineb", key = "beads")],
    cliFlags = ["--lineb-beads"],
    doc = "Use 0 for the path only or at least 2 replicas for harmonic quantum TST."
  );
  molecular @14 :Bool = false $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Lineb", key = "molecular")],
    cliFlags = ["--lineb-molecular"],
    doc = "false expands atom masses to coordinates; true uses molecule alignment (all atoms free)."
  );
  endpointKappa @15 :Float64 = 0.0 $Common.mutability(betweenStepsWithHook) $Common.meta(
    dimension = inverseRootEnergy,
    unit = invSqrtEv,
    bounds = (hasMinInclusive = true, minInclusive = 0.0),
    aliases = [(format = "ini", section = "Lineb", key = "endpoint_kappa")],
    cliFlags = ["--lineb-endpoint-kappa"],
    doc = "Fixed endpoint force per eV of energy error. Zero selects the gradient-normalized endpoint scale."
  );
  linearSeed @16 :Bool = false $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Lineb", key = "linear_seed")],
    cliFlags = ["--lineb-linear-seed"],
    doc = "Interpolate along a straight line between the initial MEP energy crossings."
  );
  endpointConvergence @17 :Bool = false $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Lineb", key = "endpoint_convergence")],
    cliFlags = ["--lineb-endpoint-convergence"],
    doc = "Apply the nudged-force tolerance to endpoints and the perpendicular tolerance to interior images."
  );
  projectedVerlet @18 :Bool = false $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Lineb", key = "projected_verlet")],
    cliFlags = ["--lineb-projected-verlet"],
    doc = "Optimize the band with velocity-projected velocity Verlet."
  );
  resultCache @19 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Lineb", key = "result_cache")],
    cliFlags = ["--lineb-result-cache"],
    doc = "Path to the rgpot geometry result cache. An empty path disables persistent result caching."
  );
  interpolatedForceClock @20 :Bool = false $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Lineb", key = "interpolated_force_clock")],
    cliFlags = ["--lineb-interpolated-force-clock"],
    doc = "Propagate imaginary time with velocity Verlet on the interpolated tangential image force."
  );
  interpolatedHessian @21 :Bool = false $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Lineb", key = "interpolated_hessian")],
    cliFlags = ["--lineb-interpolated-hessian"],
    doc = "Interpolate path-image Hessians to the rate beads."
  );
  imageHessianStep @22 :Float64 = 0.0 $Common.mutability(restartOnly) $Common.meta(
    dimension = length, unit = angstrom,
    bounds = (hasMinInclusive = true, minInclusive = 0.0),
    aliases = [(format = "ini", section = "Lineb", key = "image_hessian_step")],
    cliFlags = ["--lineb-image-hessian-step"],
    doc = "Cartesian finite-difference displacement for image Hessians. Zero selects the solver default."
  );
  adjacentAlignment @23 :Bool = false $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Lineb", key = "adjacent_alignment")],
    cliFlags = ["--lineb-adjacent-alignment"],
    doc = "Align each molecular image to its predecessor. Requires molecular alignment."
  );
  searchModel @24 :LinebSearchModel = direct $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Lineb", key = "search_model")],
    cliFlags = ["--lineb-search-model"],
    doc = "Select direct potential evaluation or gpridge-assisted image search. The physical potential verifies the final band."
  );
  images @25 :Common.OptUInt32 $Common.mutability(restartOnly) $Common.meta(
    dimension = dimensionless,
    unit = none,
    aliases = [(format = "ini", section = "Lineb", key = "images")],
    doc = "Number of images in the LI-NEB band."
  );
}

struct LinebPatch {
  initialPath @0 :Common.OptText;
  energyEv @1 :Common.OptFloat64;
  optTolSqrtEv @2 :Common.OptFloat64;
  perpTolSqrtEv @3 :Common.OptFloat64;
  spring @4 :Common.OptFloat64;
  endpointScale @5 :Common.OptFloat64;
  timeStep @6 :Common.OptFloat64;
  maxMove @7 :Common.OptFloat64;
  turningWidth @8 :Common.OptFloat64;
  hbar @9 :Common.OptFloat64;
  boltzmann @10 :Common.OptFloat64;
  quadraturePairs @11 :Common.OptUInt32;
  maxSteps @12 :Common.OptUInt32;
  beads @13 :Common.OptUInt32;
  molecular @14 :Common.OptBool;
  endpointKappa @15 :Common.OptFloat64;
  linearSeed @16 :Common.OptBool;
  endpointConvergence @17 :Common.OptBool;
  projectedVerlet @18 :Common.OptBool;
  resultCache @19 :Common.OptText;
  interpolatedForceClock @20 :Common.OptBool;
  interpolatedHessian @21 :Common.OptBool;
  imageHessianStep @22 :Common.OptFloat64;
  adjacentAlignment @23 :Common.OptBool;
  searchModel @24 :OptLinebSearchModel;
  images @25 :Common.OptUInt32;
}

struct FfsConfig {
  temperatureK @0 :Float64 = 300.0 $Common.mutability(betweenStepsWithHook) $Common.meta(dimension = temperature, unit = kelvin);
  lambdaInterfaces @1 :List(Float64) $Common.mutability(restartOnly);
  trialsPerInterface @2 :UInt32 = 100 $Common.mutability(mutableLive);
  basinEscapeSteps @3 :UInt32 = 5000 $Common.mutability(mutableLive);
  timeStepFs @4 :Float64 = 1.0 $Common.mutability(mutableLive) $Common.meta(dimension = time, unit = femtosecond);
  thermostatOverride @5 :ThermostatPatch;
  # Appended for rgflux FfsConfig parity (ordinals @0..@5 stay put).
  pointsPerInterface @6 :UInt32 = 128 $Common.mutability(restartOnly);
  maxTrialSteps @7 :UInt64 = 10000 $Common.mutability(mutableLive);
  fluxSteps @8 :UInt64 = 200000 $Common.mutability(mutableLive);
  burnInSteps @9 :UInt64 = 0 $Common.mutability(restartOnly);
  seed @10 :UInt64 = 1 $Common.mutability(restartOnly);
}

struct FfsPatch {
  temperatureK @0 :Common.OptFloat64;
  lambdaInterfaces @1 :Common.OptFloat64List;
  trialsPerInterface @2 :Common.OptUInt32;
  basinEscapeSteps @3 :Common.OptUInt32;
  timeStepFs @4 :Common.OptFloat64;
  thermostatOverride @5 :ThermostatPatch;
  pointsPerInterface @6 :Common.OptUInt32;
  maxTrialSteps @7 :Common.OptUInt64;
  fluxSteps @8 :Common.OptUInt64;
  burnInSteps @9 :Common.OptUInt64;
  seed @10 :Common.OptUInt64;
}

struct ProcessSearchConfig {
  minimizationOffsetAngstrom @0 :Float64 = 0.2 $Common.mutability(mutableLive) $Common.meta(
    dimension = length,
    unit = angstrom,
    aliases = [(format = "ini", section = "Process Search", key = "minimization_offset")],
    defaultKind = resolverDerived,
    resolverFunction = "resolve_minimization_offset_from_max_move"
  );
  defaultPrefactorPerSecond @1 :Float64 = 0.0 $Common.mutability(mutableLive) $Common.meta(dimension = frictionRate, unit = invSecond);
  minimizeFirst @2 :Bool = true $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Process Search", key = "minimize_first")]
  );
  knownSaddles @3 :Text = "" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Process Search", key = "known_saddles")]
  );
}

struct ProcessSearchPatch {
  minimizationOffsetAngstrom @0 :Common.OptFloat64;
  defaultPrefactorPerSecond @1 :Common.OptFloat64;
  minimizeFirst @2 :Common.OptBool;
  knownSaddles @3 :Common.OptText;
}

struct BasinHoppingConfig {
  steps @0 :UInt32 = 1000 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Basin Hopping", key = "steps")]
  );
  initialRandomStructureProbability @1 :Float64 = 0.0 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Basin Hopping", key = "initial_random_structure_probability")]
  );
  pushApartDistanceAngstrom @2 :Float64 = 0.4 $Common.mutability(mutableLive) $Common.meta(
    dimension = length,
    unit = angstrom,
    aliases = [(format = "ini", section = "Basin Hopping", key = "push_apart_distance")]
  );
  displacementAngstrom @3 :Float64 = 0.5 $Common.mutability(mutableLive) $Common.meta(
    dimension = length,
    unit = angstrom,
    aliases = [(format = "ini", section = "Basin Hopping", key = "displacement")]
  );
  initialStatePoolSize @4 :UInt32 = 1 $Common.mutability(restartOnly);
  significantStructure @5 :Bool = true $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Basin Hopping", key = "significant_structure")]
  );
  singleAtomDisplace @6 :Bool = false $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Basin Hopping", key = "single_atom_displace")]
  );
  displacementAlgorithm @7 :Text = "standard" $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Basin Hopping", key = "displacement_algorithm")]
  );
  displacementDistribution @8 :Text = "gaussian" $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Basin Hopping", key = "displacement_distribution")]
  );
  swapProbability @9 :Float64 = 0.0 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Basin Hopping", key = "swap_probability")]
  );
  jumpMax @10 :UInt32 = 10 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Basin Hopping", key = "jump_max")]
  );
  jumpSteps @11 :UInt32 = 0 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Basin Hopping", key = "jump_steps")]
  );
  adjustDisplacement @12 :Bool = true $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Basin Hopping", key = "adjust_displacement")]
  );
  adjustPeriod @13 :UInt32 = 10 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Basin Hopping", key = "adjust_period")]
  );
  adjustFraction @14 :Float64 = 0.05 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Basin Hopping", key = "adjust_fraction")]
  );
  targetAcceptRatio @15 :Float64 = 0.5 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Basin Hopping", key = "target_ratio")]
  );
  writeUnique @16 :Bool = false $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Basin Hopping", key = "write_unique")]
  );
  stopEnergyEv @17 :Float64 = -1e300 $Common.mutability(mutableLive) $Common.meta(
    dimension = energy,
    unit = ev,
    aliases = [(format = "ini", section = "Basin Hopping", key = "stop_energy")]
  );
}

struct ParallelReplicaConfig {
  dephaseLoopStop @0 :Bool = false $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Parallel Replica", key = "dephase_loop_stop")]
  );
  dephaseTimeFs @1 :Float64 = 1000.0 $Common.mutability(mutableLive) $Common.meta(
    dimension = time,
    unit = femtosecond,
    aliases = [(format = "ini", section = "Parallel Replica", key = "dephase_time")]
  );
  stateSaveIntervalSteps @2 :UInt32 = 1000 $Common.mutability(mutableLive);
  refineTransition @3 :Bool = true $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Parallel Replica", key = "refine_transition")]
  );
  corrTimeFs @4 :Float64 = 1000.0 $Common.mutability(mutableLive) $Common.meta(
    dimension = time,
    unit = femtosecond,
    aliases = [(format = "ini", section = "Parallel Replica", key = "post_transition_time")]
  );
}

struct TadConfig {
  lowTemperatureK @0 :Float64 = 300.0 $Common.mutability(mutableLive) $Common.meta(
    dimension = temperature,
    unit = kelvin,
    aliases = [(format = "ini", section = "TAD", key = "low_temperature")]
  );
  minPrefactorPerSecond @1 :Float64 = 1e12 $Common.mutability(mutableLive) $Common.meta(
    dimension = frictionRate,
    unit = invSecond,
    aliases = [(format = "ini", section = "TAD", key = "min_prefactor")]
  );
  deltaConfidence @2 :Float64 = 0.001 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "TAD", key = "confidence")]
  );
}

struct ReplicaExchangeConfig {
  samplingTimeFs @0 :Float64 = 100.0 $Common.mutability(mutableLive) $Common.meta(
    dimension = time,
    unit = femtosecond,
    aliases = [(format = "ini", section = "Replica Exchange", key = "sampling_time")]
  );
  replicas @1 :UInt16 = 1 $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Replica Exchange", key = "replicas")]
  );
  exchangeTrials @2 :UInt32 = 0 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Replica Exchange", key = "exchange_trials")]
  );
  temperatureDistribution @3 :Text = "exponential" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Replica Exchange", key = "temperature_distribution")]
  );
  temperatureLowK @4 :Float64 = 300.0 $Common.mutability(betweenStepsWithHook) $Common.meta(
    dimension = temperature,
    unit = kelvin,
    aliases = [(format = "ini", section = "Replica Exchange", key = "temperature_low")]
  );
  temperatureHighK @5 :Float64 = 600.0 $Common.mutability(betweenStepsWithHook) $Common.meta(
    dimension = temperature,
    unit = kelvin,
    aliases = [(format = "ini", section = "Replica Exchange", key = "temperature_high")]
  );
  exchangePeriodFs @6 :Float64 = 100.0 $Common.mutability(mutableLive) $Common.meta(
    dimension = time,
    unit = femtosecond,
    aliases = [(format = "ini", section = "Replica Exchange", key = "exchange_period")]
  );
}

enum HyperdynamicsBiasKind {
  none @0;
  bondBoost @1;
}

struct HyperdynamicsConfig {
  biasPotential @0 :HyperdynamicsBiasKind = none $Common.mutability(betweenStepsWithHook) $Common.meta(
    aliases = [(format = "ini", section = "Hyperdynamics", key = "bias_potential")]
  );
  rmdTimeFs @1 :Float64 = 100.0 $Common.mutability(mutableLive) $Common.meta(
    dimension = time,
    unit = femtosecond,
    aliases = [(format = "ini", section = "Hyperdynamics", key = "bb_rmd_time")]
  );
  boostAtomList @2 :Text = "All" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Hyperdynamics", key = "bb_boost_atomlist")]
  );
  bondBoostBals @3 :Text = "all" $Common.mutability(restartOnly);
  bondBoostDvmaxEv @4 :Float64 = 0.0 $Common.mutability(mutableLive) $Common.meta(
    dimension = energy,
    unit = ev,
    aliases = [(format = "ini", section = "Hyperdynamics", key = "bb_dvmax")]
  );
  bondBoostQcut @5 :Float64 = 0.2 $Common.mutability(mutableLive);
  bondBoostDs @6 :Float64 = 0.0 $Common.mutability(mutableLive);
  bondBoostRcutAngstrom @7 :Float64 = 3.0 $Common.mutability(betweenStepsWithHook) $Common.meta(
    dimension = length,
    unit = angstrom,
    aliases = [(format = "ini", section = "Hyperdynamics", key = "bb_rcut")]
  );
}

# eOn server `[AKMC]` section. Keys and defaults are those of eon/config.yaml,
# which eon/config.py reads at run time.
struct AkmcConfig {
  confidence @0 :Float64 = 0.99 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "AKMC", key = "confidence")]
  );
  # Multiples of kT above the lowest barrier of a state, not an energy in eV.
  # The field was `thermallyAccessibleWindowEv` in 0.1.0.
  thermallyAccessibleWindow @1 :Float64 = 20.0 $Common.mutability(mutableLive) $Common.meta(
    dimension = dimensionless,
    unit = none,
    aliases = [(format = "ini", section = "AKMC", key = "thermally_accessible_window")],
    doc = "Width of the thermally accessible window in multiples of kT."
  );
  # Was `maxEnersEv`, which no eOn key defines.
  retiredMaxEnersEv @2 :Void;
  serverSideProcessSearch @3 :Bool = false $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "AKMC", key = "server_side_process_search")]
  );
  # One of old, new, sampling, dynamics, amsel.
  confidenceScheme @4 :Text = "old" $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "AKMC", key = "confidence_scheme")]
  );
  confidenceCorrection @5 :Bool = false $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "AKMC", key = "confidence_correction")]
  );
  # Zero runs without a step limit.
  maxKmcSteps @6 :UInt64 = 0 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "AKMC", key = "max_kmc_steps")]
  );
  thermallyAccessibleBuffer @7 :Float64 = 0.0 $Common.mutability(mutableLive) $Common.meta(
    dimension = dimensionless,
    unit = none,
    aliases = [(format = "ini", section = "AKMC", key = "thermally_accessible_buffer")],
    doc = "Buffer beyond the thermally accessible window in multiples of kT."
  );
  # Zero leaves rates uncapped.
  maxRatePerSecond @8 :Float64 = 0.0 $Common.mutability(mutableLive) $Common.meta(
    dimension = frictionRate,
    unit = invSecond,
    aliases = [(format = "ini", section = "AKMC", key = "max_rate")]
  );
  # Zero leaves fast forward and reverse pairs as they are.
  eqRatePerSecond @9 :Float64 = 0.0 $Common.mutability(mutableLive) $Common.meta(
    dimension = frictionRate,
    unit = invSecond,
    aliases = [(format = "ini", section = "AKMC", key = "eq_rate")]
  );
}

struct KdbConfig {
  useKdb @0 :Bool = false $Common.mutability(mutableLive);
  onlyKdb @1 :Bool = false $Common.mutability(mutableLive);
  kdbScratchPath @2 :Text = "kdbscratch" $Common.mutability(restartOnly);
  kdbPath @3 :Text = "kdb" $Common.mutability(restartOnly);
  nf @4 :Float64 = 0.2 $Common.mutability(mutableLive);
  dc @5 :Float64 = 0.3 $Common.mutability(mutableLive);
  mac @6 :Float64 = 0.7 $Common.mutability(mutableLive);
}

struct RecyclingConfig {
  useSurrogate @0 :Bool = false $Common.mutability(mutableLive);
  saveAllProcesses @1 :Bool = false $Common.mutability(mutableLive);
  moveDistanceAngstrom @2 :Float64 = 0.2 $Common.mutability(mutableLive) $Common.meta(dimension = length, unit = angstrom);
}

# eOn server `[Coarse Graining]` section. Keys and defaults are those of
# eon/config.yaml. The six members of 0.1.0 named no eOn key and are retired.
struct CoarseGrainingConfig {
  retiredUseMilestones @0 :Void;
  retiredRateMethod @1 :Void;
  retiredAbsorbingRadius @2 :Void;
  retiredProjectNotTransient @3 :Void;
  retiredEnergyWindowEv @4 :Void;
  retiredUseAmsel @5 :Void;
  useMcamc @6 :Bool = false $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Coarse Graining", key = "use_mcamc")]
  );
  stateFile @7 :Text = "superbasin" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Coarse Graining", key = "state_file")]
  );
  # One of transition_counting, energy_level, rate.
  superbasinScheme @8 :Text = "transition_counting" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Coarse Graining", key = "superbasin_scheme")]
  );
  # Zero leaves the superbasin size unbounded.
  maxSize @9 :UInt32 = 0 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Coarse Graining", key = "max_size")]
  );
  numberOfTransitions @10 :UInt32 = 5 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Coarse Graining", key = "number_of_transitions")]
  );
  energyIncrementEv @11 :Float64 = 0.01 $Common.mutability(mutableLive) $Common.meta(
    dimension = energy,
    unit = ev,
    aliases = [(format = "ini", section = "Coarse Graining", key = "energy_increment")]
  );
  rateThresholdPerSecond @12 :Float64 = 1.0e9 $Common.mutability(mutableLive) $Common.meta(
    dimension = frictionRate,
    unit = invSecond,
    aliases = [(format = "ini", section = "Coarse Graining", key = "rate_threshold")]
  );
  superbasinConfidence @13 :Bool = true $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Coarse Graining", key = "superbasin_confidence")]
  );
  useAskmc @14 :Bool = false $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "Coarse Graining", key = "use_askmc")]
  );
  askmcConfidence @15 :Float64 = 0.9 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Coarse Graining", key = "askmc_confidence")]
  );
  askmcBarrierRaiseParam @16 :Float64 = 1.5 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Coarse Graining", key = "askmc_barrier_raise_param")]
  );
  askmcHighBarrierDef @17 :Float64 = 2.0 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Coarse Graining", key = "askmc_high_barrier_def")]
  );
  askmcBarrierTestOn @18 :Bool = true $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Coarse Graining", key = "askmc_barrier_test_on")]
  );
  askmcConnectionsTestOn @19 :Bool = false $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "Coarse Graining", key = "askmc_connections_test_on")]
  );
}

# eOn server `[amsel]` section. Keys and defaults are those of eon/config.yaml.
# The four members of 0.1.0 named no eOn key and are retired.
struct AmselConfig {
  retiredRateErrorTolerance @0 :Void;
  retiredProbabilityFluxShare @1 :Void;
  retiredEquilibriumCheckSteps @2 :Void;
  retiredEquilibriumTolerance @3 :Void;
  discoverDecide @4 :Bool = false $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "amsel", key = "discover_decide")]
  );
  eMinInitEv @5 :Float64 = 0.5 $Common.mutability(mutableLive) $Common.meta(
    dimension = energy,
    unit = ev,
    aliases = [(format = "ini", section = "amsel", key = "e_min_init")]
  );
  eMinStepEv @6 :Float64 = 0.05 $Common.mutability(mutableLive) $Common.meta(
    dimension = energy,
    unit = ev,
    aliases = [(format = "ini", section = "amsel", key = "e_min_step")]
  );
  eMinFloorEv @7 :Float64 = 0.05 $Common.mutability(mutableLive) $Common.meta(
    dimension = energy,
    unit = ev,
    aliases = [(format = "ini", section = "amsel", key = "e_min_floor")]
  );
  cvThreshold @8 :Float64 = 10.0 $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "amsel", key = "cv_threshold")]
  );
  # One of fallback_single, unavailable_mcamc, raise.
  onError @9 :Text = "fallback_single" $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "amsel", key = "on_error")]
  );
  # One of heuristic, good-turing, reverse-capped, two-sided.
  stateConfidence @10 :Text = "heuristic" $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "amsel", key = "state_confidence")]
  );
  reverseBarrierToleranceEv @11 :Float64 = 0.02 $Common.mutability(mutableLive) $Common.meta(
    dimension = energy,
    unit = ev,
    aliases = [(format = "ini", section = "amsel", key = "reverse_barrier_tolerance")]
  );
  # One of eon, direction_cover.
  displacement @12 :Text = "eon" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "amsel", key = "displacement")]
  );
  # One of decaf_clustering, median_outlier.
  activeAtoms @13 :Text = "decaf_clustering" $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "amsel", key = "active_atoms")]
  );
  directionSeed @14 :UInt64 = 0 $Common.mutability(restartOnly) $Common.meta(
    aliases = [(format = "ini", section = "amsel", key = "direction_seed")]
  );
  discoverWaitForConfidence @15 :Bool = false $Common.mutability(mutableLive) $Common.meta(
    aliases = [(format = "ini", section = "amsel", key = "discover_wait_for_confidence")]
  );
}

struct BgsdConfig {
  alpha @0 :Float64 = 10.0 $Common.mutability(mutableLive);
  beta @1 :Float64 = 0.1 $Common.mutability(mutableLive);
  gradientFiniteDifference @2 :Float64 = 1e-5 $Common.mutability(mutableLive);
  hForceConverged @3 :Float64 = 1e-4 $Common.mutability(mutableLive);
  gradH2Converged @4 :Float64 = 1e-2 $Common.mutability(mutableLive);
}

struct IraConfig {
  distanceThresholdAngstrom @0 :Float64 = 0.8 $Common.mutability(mutableLive) $Common.meta(dimension = length, unit = angstrom);
  symmetryThresholdAngstrom @1 :Float64 = 0.3 $Common.mutability(mutableLive) $Common.meta(dimension = length, unit = angstrom);
}
