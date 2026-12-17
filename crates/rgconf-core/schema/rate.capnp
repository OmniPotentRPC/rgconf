# Copyright 2023--present rgconf developers
@0xd782940f9a21b30c;

# Rate-method configs for the methods that live in rgflux: PAFI
# (PafiConfig), Bennett-Chandler (BennettChandlerConfig), OH-TST
# (OhTstConfig) and hyperplane thermodynamic integration
# (HyperplaneTiConfig), each with its patch struct. The layout went
# through two independent reviews before it was wired into RgConf. The
# ordinals, ids and defaults below are the wire contract: fields are only
# appended.
#
# Layout rules, which every struct below follows.
#
# - A method selects its variant with one named union whose lowest member
#   is `unset @0 :Void`. A zeroed buffer or an omitted member is therefore
#   not a run. The resolver rejects `unset` on a resolved config.
# - Each union member is a named struct with its own ordinal space, even
#   when it has no fields yet, so a member can gain settings by appending.
# - Every scalar carries the default of the Rust entry point that reads it.
#   A field whose default depends on another field or on the consumer is a
#   `Common.Opt*` with `defaultKind = resolverDerived`, never a literal.
# - Counts of retained records are `samples`; discarded integrator steps
#   are `burnInSteps`; steps between records are `stride`; raw step counts
#   that are not records end in `Steps` or are named `steps`.
# - Lengths, times, masses and frictions of a PointSurface variant are in
#   the surface's own coordinates (`dimension = dimensionless, unit =
#   none`, as `LinebConfig.timeStep`). Engine variants use femtoseconds and
#   angstroms, and the resolver converts to the engine's units.
# - Temperature is a `ThermalSpec`: inherited from
#   `DynamicsConfig.thermostat.temperatureK` by default, or an explicit
#   kelvin value, or a thermal energy kT in the surface's energy unit.
#   Kelvin is converted with `DynamicsConfig.boltzmannConstantEvPerK`.
#   Engine variants read no temperature of their own; they read
#   `thermostatOverride` and then `DynamicsConfig.thermostat`.
#
# Patch rules. A patch struct mirrors its config field for field, in the
# same order. A patch union gains `unset` as its lowest member, so a patch
# keeps its config's ordinals up to its first inner union and is one
# higher after it. A plain field patches as a `Common.Opt*`, where `unset`
# leaves the resolved value alone. A field whose config type already has a
# meaningful unset state (an optional stage, an optional tolerance, the
# translation-invariance mask) patches through a three-state union,
# `unchanged | clear | set`. For a selector union:
#
# 1. `unset` on the patch leaves the resolved member and its fields alone.
# 2. The same member as the resolved config merges the patch's fields.
# 3. A different member discards the resolved payload, takes the defaults
#    of the new member under the active CompatibilityProfile, and applies
#    the patch's fields to them. No field is carried across members.
# 4. Patches compose by the same rules, so (base + p1) + p2 equals
#    base + (p1 + p2).
#
# The C surface of rgflux takes these structs as encoded bytes. Its
# decoders reject an unknown union member with a typed error.

using Common = import "common.capnp";
using Dyn = import "dynamics.capnp";
using Opt = import "optimizer.capnp";

# ---------------------------------------------------------------------------
# Shared pieces

struct ThermalSpec @0xe1edf7a5a2bb4cfe {
  union {
    # DynamicsConfig.thermostat.temperatureK, through boltzmannConstantEvPerK.
    inherit @0 :Void;
    temperatureK @1 :Float64 $Common.meta(
      dimension = temperature, unit = kelvin,
      bounds = (hasMinExclusive = true, minExclusive = 0.0)
    );
    # kT in the energy unit of the surface, for a surface without a unit
    # system or for a caller that already holds kT.
    thermalEnergy @2 :Float64 $Common.meta(
      dimension = dimensionless, unit = none,
      bounds = (hasMinExclusive = true, minExclusive = 0.0),
      doc = "kT in the energy unit of the sampled surface."
    );
  }
}

struct ThermalSpecPatch @0xf419e22856337d49 {
  union {
    unchanged @0 :Void;
    inherit @1 :Void;
    temperatureK @2 :Float64;
    thermalEnergy @3 :Float64;
  }
}

# Clearable optional scalar for a patch: `clear` writes the unset state.
struct PatchOptFloat64 @0xc4b772875d3e983b {
  union {
    unchanged @0 :Void;
    clear @1 :Void;
    set @2 :Float64;
  }
}

struct PatchOptUInt32 @0x8ee30277194894a6 {
  union {
    unchanged @0 :Void;
    clear @1 :Void;
    set @2 :UInt32;
  }
}

# Batch-means statistics, rgflux::stats::StatsConfig.
struct StatsConfig @0xf3369aa0546f9234 {
  minBatches @0 :UInt32 = 16 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 2.0)
  );
  # Unset: max(ceil(2 tau_int), floor(sqrt(n))).
  batchSize @1 :Common.OptUInt32 $Common.mutability(mutableLive) $Common.meta(
    defaultKind = resolverDerived,
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
  stationarityFirstFraction @2 :Float64 = 0.25 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinExclusive = true, minExclusive = 0.0, hasMaxExclusive = true, maxExclusive = 1.0)
  );
  stationarityLastFraction @3 :Float64 = 0.5 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinExclusive = true, minExclusive = 0.0, hasMaxExclusive = true, maxExclusive = 1.0)
  );
  maxZScore @4 :Float64 = 3.0 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinExclusive = true, minExclusive = 0.0)
  );
}

struct StatsPatch @0x9d21ab22ac1e0b71 {
  minBatches @0 :Common.OptUInt32;
  batchSize @1 :PatchOptUInt32;
  stationarityFirstFraction @2 :Common.OptFloat64;
  stationarityLastFraction @3 :Common.OptFloat64;
  maxZScore @4 :Common.OptFloat64;
}

# A local minimisation of a PointSurface: the PAFI Cartesian quench and the
# transmission end-state quench. The two readers have different Rust
# defaults, so the tolerances are resolver-derived from the reader.
struct QuenchConfig @0x8566a985477be819 {
  method @0 :Opt.OptimizerMethod = ode12r $Common.mutability(restartOnly);
  # Unset: 1e-3 for PAFI, 1e-4 for the transmission end state.
  forceTolerance @1 :Common.OptFloat64 $Common.mutability(mutableLive) $Common.meta(
    dimension = dimensionless, unit = none, defaultKind = resolverDerived,
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    doc = "Largest force component, in the surface's force unit."
  );
  # Unset: 10000 for PAFI, 5000 for the transmission end state.
  maxSteps @2 :Common.OptUInt32 $Common.mutability(mutableLive) $Common.meta(
    defaultKind = resolverDerived,
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
  maxMove @3 :Float64 = 0.1 $Common.mutability(mutableLive) $Common.meta(
    dimension = dimensionless, unit = none,
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    doc = "Largest per-coordinate move of one step, in the surface's length unit."
  );
  initialStep @4 :Float64 = 0.1 $Common.mutability(restartOnly) $Common.meta(
    dimension = dimensionless, unit = none,
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    doc = "First step of the minimiser, in the surface's time unit."
  );
}

struct QuenchPatch @0xb620b798f964d8df {
  method @0 :Opt.OptOptimizerMethod;
  forceTolerance @1 :Common.OptFloat64;
  maxSteps @2 :Common.OptUInt32;
  maxMove @3 :Common.OptFloat64;
  initialStep @4 :Common.OptFloat64;
}

# Hessian actions by gradient differences at a reference point. The point
# is a run input and is not part of the schema.
struct HarmonicReferenceConfig @0x91bfe17f2be3cde3 {
  hvpStep @0 :Float64 = 1.0e-4 $Common.mutability(restartOnly) $Common.meta(
    dimension = dimensionless, unit = none,
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    doc = "Gradient-difference step, in the sampled surface's length unit."
  );
  tolerance @1 :Float64 = 1.0e-8 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    doc = "Relative residual at which the conjugate-gradient solves stop."
  );
}

struct HarmonicReferencePatch @0xdd849154ab5e998a {
  hvpStep @0 :Common.OptFloat64;
  tolerance @1 :Common.OptFloat64;
}

struct OptHarmonicReferenceConfig @0xa0ca7ee2b39d3d3f {
  union {
    unset @0 :Void;
    value @1 :HarmonicReferenceConfig;
  }
}

struct OptHarmonicReferencePatch @0x8d1f0acc4ad3bc2d {
  union {
    unchanged @0 :Void;
    clear @1 :Void;
    set @2 :HarmonicReferencePatch;
  }
}

# ---------------------------------------------------------------------------
# PAFI: rgflux::pafi::Estimator

enum PafiIntegrator @0xc734934ca9279a0e {
  leimkuhlerMatthews @0;
  eulerMaruyama @1;
}

struct OptPafiIntegrator @0xe0393bd3cf00ed1a { union { unset @0 :Void; value @1 :PafiIntegrator; } }

enum PafiMeanForce @0xe7793ccf48c7b952 {
  referenceCode @0;
  publishedEquation8 @1;
}

struct OptPafiMeanForce @0x885906dcf579a5ec { union { unset @0 :Void; value @1 :PafiMeanForce; } }

enum PafiMonitor @0xbc2e5aded06814e2 {
  forceGradient @0;
  pathCurvature @1;
  autocorrelatedVariance @2;
  combined @3;
}

struct OptPafiMonitor @0xd32f8e1411348c44 { union { unset @0 :Void; value @1 :PafiMonitor; } }

struct AxisMask @0xc46a87d8a8f2372f {
  x @0 :Bool;
  y @1 :Bool;
  z @2 :Bool;
}

# Unset: classify the translation invariance from the system. A set mask,
# including all false, is used as given.
struct OptAxes @0x93611588c20fb873 {
  union {
    unset @0 :Void;
    value @1 :AxisMask;
  }
}

struct AxesPatch @0xfe78328a4a0fb7b5 {
  union {
    unchanged @0 :Void;
    clear @1 :Void;
    set @2 :AxisMask;
  }
}

struct PafiConfig @0xcfdd35b9d8a69138 {
  # Target standard error of the barrier, in the energy unit of the surface
  # or engine. Unset runs one round.
  targetError @0 :Common.OptFloat64 $Common.mutability(mutableLive) $Common.meta(
    dimension = dimensionless, unit = none,
    bounds = (hasMinInclusive = true, minInclusive = 0.0),
    doc = "Barrier standard error to stop at, in the energy unit of the sampled system."
  );
  # Sampling rounds; rounds after the first run only toward targetError.
  maxRounds @1 :UInt16 = 4 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
  seed @2 :UInt64 = 1 $Common.mutability(restartOnly);
  estimator :union {
    unset @3 :Void;
    # rgflux::pafi::cartesian::pafi_profile: Cartesian metric over a
    # PointSurface, overdamped walk, projected gradient, trapezoid rule.
    cartesianProjectedGradient @4 :PafiCartesianConfig $Common.mutability(restartOnly);
    # rgflux::pafi::pafi_profile and pafi_profile_adaptive: mass-weighted
    # metric over a DynamicsEngine, Lagrange-multiplier mean force.
    massWeightedMultiplier @5 :PafiMassWeightedConfig $Common.mutability(restartOnly);
  }
}

struct PafiCartesianConfig @0xc4aab0654c3b37fc {
  thermal @0 :ThermalSpec $Common.mutability(restartOnly);
  mobility @1 :Float64 = 1.0 $Common.mutability(restartOnly) $Common.meta(
    dimension = dimensionless, unit = none,
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    doc = "mu in dx = -mu grad E dt + sqrt(2 mu kT dt) xi, in surface units."
  );
  timeStep @2 :Float64 = 1.0e-3 $Common.mutability(restartOnly) $Common.meta(
    dimension = dimensionless, unit = none,
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    doc = "Overdamped step in the surface's time unit."
  );
  burnInSteps @3 :UInt32 = 200 $Common.mutability(mutableLive);
  stride @4 :UInt32 = 5 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
  samples @5 :UInt32 = 200 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 2.0)
  );
  # Equal blocks for the block standard error.
  blocks @6 :UInt32 = 5 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 2.0)
  );
  trajectories @7 :UInt32 = 1 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
  integrator @8 :PafiIntegrator = leimkuhlerMatthews $Common.mutability(restartOnly);
  meanForce @9 :PafiMeanForce = referenceCode $Common.mutability(restartOnly);
  fixCom @10 :Bool = true $Common.mutability(restartOnly);
  # Configurations kept per plane, evenly spaced; zero keeps none.
  retain @11 :UInt32 = 16 $Common.mutability(mutableLive);
  # Largest jump between consecutive records before a plane is flagged.
  # Unset: no check.
  maxJump @12 :Common.OptFloat64 = (value = 0.4) $Common.mutability(mutableLive) $Common.meta(
    dimension = dimensionless, unit = none,
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    doc = "In the surface's length unit (MaxJumpThresh of the reference code)."
  );
  quench @13 :QuenchConfig;
}

struct PafiMassWeightedConfig @0xd3dca9cdfc04e503 {
  burnInSteps @0 :UInt32 = 500 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
  # Raw production steps per plane and round, not records.
  sampleSteps @1 :UInt32 = 4000 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 2.0)
  );
  # Unset: the Rust default, 0.002 in the engine's time unit.
  timeStepFs @2 :Common.OptFloat64 $Common.mutability(restartOnly) $Common.meta(
    dimension = time, unit = femtosecond, defaultKind = resolverDerived,
    bounds = (hasMinExclusive = true, minExclusive = 0.0)
  );
  # Relative (or, below one energy unit, absolute) tolerance of the
  # zero-temperature path-force check. Unset: 2 (pi^2/12) / (planes - 1)^2.
  zeroTemperatureRelTol @3 :Common.OptFloat64 $Common.mutability(mutableLive) $Common.meta(
    dimension = dimensionless, unit = none, defaultKind = resolverDerived,
    bounds = (hasMinInclusive = true, minInclusive = 0.0)
  );
  stats @4 :StatsConfig;
  translationInvariance @5 :OptAxes $Common.mutability(restartOnly);
  thermostatOverride @6 :Dyn.ThermostatPatch;
  placement :union {
    # pafi_profile: planes at equal spacing.
    fixed @7 :PafiFixedPlacementConfig $Common.mutability(restartOnly);
    # pafi_profile_adaptive: planes placed by a monitor.
    adaptive @8 :PafiAdaptivePlacementConfig $Common.mutability(restartOnly);
  }
}

struct PafiFixedPlacementConfig @0x8fad78e12ec91d85 {
  planes @0 :UInt16 = 9 $Common.mutability(restartOnly) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 2.0)
  );
}

struct PafiAdaptivePlacementConfig @0xb0b1c02631f7c71c {
  initialPlanes @0 :UInt16 = 5 $Common.mutability(restartOnly) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 2.0)
  );
  maxPlanes @1 :UInt16 = 33 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 2.0)
  );
  maxRefinements @2 :UInt16 = 6 $Common.mutability(mutableLive);
  monitor @3 :PafiMonitor = combined $Common.mutability(restartOnly);
}

struct PafiPatch @0xdc8e13cf33bacf18 {
  targetError @0 :PatchOptFloat64;
  maxRounds @1 :Common.OptUInt16;
  seed @2 :Common.OptUInt64;
  estimator :union {
    unset @3 :Void;
    cartesianProjectedGradient @4 :PafiCartesianPatch;
    massWeightedMultiplier @5 :PafiMassWeightedPatch;
  }
}

struct PafiCartesianPatch @0x8c4718cb026c2012 {
  thermal @0 :ThermalSpecPatch;
  mobility @1 :Common.OptFloat64;
  timeStep @2 :Common.OptFloat64;
  burnInSteps @3 :Common.OptUInt32;
  stride @4 :Common.OptUInt32;
  samples @5 :Common.OptUInt32;
  blocks @6 :Common.OptUInt32;
  trajectories @7 :Common.OptUInt32;
  integrator @8 :OptPafiIntegrator;
  meanForce @9 :OptPafiMeanForce;
  fixCom @10 :Common.OptBool;
  retain @11 :Common.OptUInt32;
  maxJump @12 :PatchOptFloat64;
  quench @13 :QuenchPatch;
}

struct PafiMassWeightedPatch @0xabb77bc426bb9411 {
  burnInSteps @0 :Common.OptUInt32;
  sampleSteps @1 :Common.OptUInt32;
  timeStepFs @2 :PatchOptFloat64;
  zeroTemperatureRelTol @3 :PatchOptFloat64;
  stats @4 :StatsPatch;
  translationInvariance @5 :AxesPatch;
  thermostatOverride @6 :Dyn.ThermostatPatch;
  placement :union {
    unset @7 :Void;
    fixed @8 :PafiFixedPlacementPatch;
    adaptive @9 :PafiAdaptivePlacementPatch;
  }
}

struct PafiFixedPlacementPatch @0xb0ca9bd2f88c60dc {
  planes @0 :Common.OptUInt16;
}

struct PafiAdaptivePlacementPatch @0xc372ac67a72dd8bd {
  initialPlanes @0 :Common.OptUInt16;
  maxPlanes @1 :Common.OptUInt16;
  maxRefinements @2 :Common.OptUInt16;
  monitor @3 :OptPafiMonitor;
}

# ---------------------------------------------------------------------------
# Bennett-Chandler: rgflux::kappa::Driver

struct BennettChandlerConfig @0xb9c73a3f9b3f9d26 {
  driver :union {
    unset @0 :Void;
    # kappa::surface::bennett_chandler: uniform-mass Langevin velocity
    # Verlet on a PointSurface, one plateau record, block error.
    surface @1 :BennettChandlerSurfaceConfig $Common.mutability(restartOnly);
    # kappa::shoot_bennett_chandler: antithetic shooting through a
    # DynamicsEngine.
    engine @2 :BennettChandlerEngineConfig $Common.mutability(restartOnly);
    # kappa::estimate_bennett_chandler: side histories recorded elsewhere.
    recorded @3 :BennettChandlerRecordedConfig $Common.mutability(restartOnly);
  }
}

struct BennettChandlerSurfaceConfig @0xc34428a308a7bdf8 {
  thermal @0 :ThermalSpec $Common.mutability(restartOnly);
  mass @1 :Float64 = 1.0 $Common.mutability(restartOnly) $Common.meta(
    dimension = dimensionless, unit = none,
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    doc = "Uniform mass, in the surface's mass unit."
  );
  # Zero is Newtonian.
  friction @2 :Float64 = 0.0 $Common.mutability(restartOnly) $Common.meta(
    dimension = dimensionless, unit = none,
    bounds = (hasMinInclusive = true, minInclusive = 0.0),
    doc = "Langevin friction, per unit of the surface's time."
  );
  timeStep @3 :Float64 = 1.0e-3 $Common.mutability(restartOnly) $Common.meta(
    dimension = dimensionless, unit = none,
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    doc = "Velocity Verlet step, in the surface's time unit."
  );
  steps @4 :UInt32 = 200 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
  stride @5 :UInt32 = 10 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
  shots @6 :UInt32 = 64 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
  blocks @7 :UInt32 = 4 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 2.0)
  );
  seed @8 :UInt64 = 1 $Common.mutability(restartOnly);
  # Index of the stored record taken as the plateau; zero is the first
  # record, at stride * timeStep. Below ceil(steps / stride).
  plateauRecordIndex @9 :UInt32 = 0 $Common.mutability(mutableLive);
}

struct BennettChandlerEngineConfig @0xf1b44a7e1953a811 {
  steps @0 :UInt32 = 200 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
  # Unset: the Rust default, 0.01 in the engine's time unit.
  timeStepFs @1 :Common.OptFloat64 $Common.mutability(restartOnly) $Common.meta(
    dimension = time, unit = femtosecond, defaultKind = resolverDerived,
    bounds = (hasMinExclusive = true, minExclusive = 0.0)
  );
  antithetic @2 :Bool = true $Common.mutability(restartOnly);
  seed @3 :UInt64 = 1 $Common.mutability(restartOnly);
  estimator @4 :BennettChandlerEstimatorConfig;
  commitment @5 :KappaCommitmentConfig;
  thermostatOverride @6 :Dyn.ThermostatPatch;
}

struct BennettChandlerEstimatorConfig @0xb017f4662869e066 {
  plateauStartFraction @0 :Float64 = 0.5 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 0.0, hasMaxExclusive = true, maxExclusive = 1.0)
  );
  plateauEndFraction @1 :Float64 = 1.0 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinExclusive = true, minExclusive = 0.0, hasMaxInclusive = true, maxInclusive = 1.0)
  );
  stats @2 :StatsConfig;
}

struct BennettChandlerRecordedConfig @0xdca76bf01ac8a45e {
  estimator @0 :BennettChandlerEstimatorConfig;
}

# Early commitment of a shooting trajectory. Unset commitCheckpoints runs
# every trajectory to its last step and leaves the distance unread.
struct KappaCommitmentConfig @0xb09cc551fa79957e {
  commitCheckpoints @0 :Common.OptUInt32 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
  # Basin-specific; no default is safe, so a set commitCheckpoints needs it.
  commitmentDistanceAngstrom @1 :Common.OptFloat64 $Common.mutability(mutableLive) $Common.meta(
    dimension = length, unit = angstrom,
    bounds = (hasMinExclusive = true, minExclusive = 0.0)
  );
}

struct BennettChandlerPatch @0x94ae7bf7401cac50 {
  driver :union {
    unset @0 :Void;
    surface @1 :BennettChandlerSurfacePatch;
    engine @2 :BennettChandlerEnginePatch;
    recorded @3 :BennettChandlerRecordedPatch;
  }
}

struct BennettChandlerSurfacePatch @0xcf972485c34e9429 {
  thermal @0 :ThermalSpecPatch;
  mass @1 :Common.OptFloat64;
  friction @2 :Common.OptFloat64;
  timeStep @3 :Common.OptFloat64;
  steps @4 :Common.OptUInt32;
  stride @5 :Common.OptUInt32;
  shots @6 :Common.OptUInt32;
  blocks @7 :Common.OptUInt32;
  seed @8 :Common.OptUInt64;
  plateauRecordIndex @9 :Common.OptUInt32;
}

struct BennettChandlerEnginePatch @0xaf2c69b1c1a91b36 {
  steps @0 :Common.OptUInt32;
  timeStepFs @1 :PatchOptFloat64;
  antithetic @2 :Common.OptBool;
  seed @3 :Common.OptUInt64;
  estimator @4 :BennettChandlerEstimatorPatch;
  commitment @5 :KappaCommitmentPatch;
  thermostatOverride @6 :Dyn.ThermostatPatch;
}

struct BennettChandlerEstimatorPatch @0xde69037217ee2b02 {
  plateauStartFraction @0 :Common.OptFloat64;
  plateauEndFraction @1 :Common.OptFloat64;
  stats @2 :StatsPatch;
}

struct BennettChandlerRecordedPatch @0xe4422306c0737a5e {
  estimator @0 :BennettChandlerEstimatorPatch;
}

struct KappaCommitmentPatch @0xd9f15b1ca42051fb {
  commitCheckpoints @0 :PatchOptUInt32;
  commitmentDistanceAngstrom @1 :PatchOptFloat64;
}

# ---------------------------------------------------------------------------
# OH-TST: one method with stages, a union over the plane sampler backend

enum PlaneIntegrator @0xd93e02dfaa353c91 {
  baoab @0;
  ghmc @1;
}

struct OptPlaneIntegrator @0xf85f5be15b162ec2 { union { unset @0 :Void; value @1 :PlaneIntegrator; } }

enum LammpsPlaneThermostat @0xcc699b942142d1c0 {
  baoabLangevin @0;
}

struct OptLammpsPlaneThermostat @0xd31ea36606e4e6d5 { union { unset @0 :Void; value @1 :LammpsPlaneThermostat; } }

enum WorkEstimate @0x88647ba63f8e9a79 {
  integration @0;
  bar @1;
  mbar @2;
}

struct OptWorkEstimate @0xf6cc70f96fccc785 { union { unset @0 :Void; value @1 :WorkEstimate; } }

enum TransmissionCounting @0xbba53228db5f5ca3 {
  # Effective positive flux: one when the backward half reaches the
  # reactant and the forward half the product.
  firstCrossing @0;
  # Bennett-Chandler: the product indicator at the end of the forward half.
  finalState @1;
}

struct OptTransmissionCounting @0xea07e2f57b2005ea { union { unset @0 :Void; value @1 :TransmissionCounting; } }

struct OhTstConfig @0xb2b74eda7da59ada {
  # The sampling budget that every stage hands to the sampler.
  sampling @0 :PlaneSamplingConfig;
  sampler :union {
    unset @1 :Void;
    # ohtst::AnalyticSurfaceSampler over a PointSurface.
    analyticLangevin @2 :PlaneLangevinConfig $Common.mutability(restartOnly);
    # rgsaddle's LammpsHyperplaneSampler. In the schema on every build; a
    # library without the lammps feature rejects it when resolving.
    lammps @3 :LammpsPlaneSamplerConfig $Common.mutability(restartOnly);
  }
  optimizer @4 :PlaneOptimizerConfig;
  work @5 :ReversibleWorkConfig;
  # The stages below need a PointSurface: they are rejected with the lammps
  # sampler when present.
  basin @6 :OptBasinConfig = (value = ()) $Common.meta(applicability = "ohTst.sampler == analyticLangevin");
  transmission @7 :OptTransmissionConfig $Common.meta(applicability = "ohTst.sampler == analyticLangevin");
  anharmonic @8 :OptAnharmonicConfig $Common.meta(applicability = "ohTst.sampler == analyticLangevin");
  adaptiveMaxIterations @9 :UInt32 = 64 $Common.mutability(mutableLive);
  adaptiveMaxPlanes @10 :UInt32 = 257 $Common.mutability(mutableLive);
}

# rgsaddle_hyperplane_budget_t plus the block count of the statistics.
struct PlaneSamplingConfig @0xb46e753db8470447 {
  thermal @0 :ThermalSpec $Common.mutability(restartOnly);
  burnInSteps @1 :UInt32 = 500 $Common.mutability(mutableLive);
  stride @2 :UInt32 = 5 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
  samples @3 :UInt32 = 2000 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 2.0)
  );
  blocks @4 :UInt32 = 20 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 2.0)
  );
  # Stage i of a run takes seed + i.
  seed @5 :UInt64 = 1 $Common.mutability(restartOnly);
  # Configurations kept per plane, evenly spaced over the records.
  retain @6 :UInt32 = 16 $Common.mutability(mutableLive);
}

struct PlaneLangevinConfig @0xfaf40df80eb5ecf7 {
  timeStep @0 :Float64 = 0.05 $Common.mutability(restartOnly) $Common.meta(
    dimension = dimensionless, unit = none,
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    doc = "Step in the time unit of the mass-weighted surface (10.18 fs for eV, angstrom and amu)."
  );
  friction @1 :Float64 = 1.0 $Common.mutability(restartOnly) $Common.meta(
    dimension = dimensionless, unit = none,
    bounds = (hasMinInclusive = true, minInclusive = 0.0),
    doc = "Langevin friction, per unit of the surface's time."
  );
  integrator @2 :PlaneIntegrator = baoab $Common.mutability(restartOnly);
  # Stein control variates from the Hessian at the run's reference point.
  # Unset: none.
  control @3 :OptHarmonicReferenceConfig $Common.mutability(restartOnly);
  # No velocity and no noise along the surface's excluded directions.
  holdExcluded @4 :Bool = true $Common.mutability(restartOnly);
}

struct LammpsPlaneSamplerConfig @0xd52e0e3e1bdedd1a {
  # Unset: the liblammpc lookup of rgsaddle.
  libraryPath @0 :Common.OptText $Common.mutability(restartOnly);
  timeStepFs @1 :Float64 = 1.0 $Common.mutability(restartOnly) $Common.meta(
    dimension = time, unit = femtosecond,
    bounds = (hasMinExclusive = true, minExclusive = 0.0)
  );
  frictionPerFs @2 :Float64 = 0.001 $Common.mutability(restartOnly) $Common.meta(
    dimension = frictionRate, unit = invFemtosecond,
    bounds = (hasMinInclusive = true, minInclusive = 0.0)
  );
  thermostat @3 :LammpsPlaneThermostat = baoabLangevin $Common.mutability(restartOnly);
  # Modes held by the plane construction besides the normal.
  excludedModes @4 :UInt32 = 0 $Common.mutability(restartOnly);
}

struct PlaneOptimizerConfig @0x93966df6ec76e870 {
  maxRecords @0 :UInt32 = 16000 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
  # theta of the norm test; zero keeps the sample size fixed.
  normTest @1 :Float64 = 0.5 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 0.0)
  );
  maxTranslation @2 :Float64 = 0.1 $Common.mutability(mutableLive) $Common.meta(
    dimension = dimensionless, unit = none,
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    doc = "Largest trust radius, a mass-weighted length in the sampler's coordinates."
  );
  maxRotationRad @3 :Float64 = 0.05 $Common.mutability(mutableLive) $Common.meta(
    dimension = angle, unit = radian,
    bounds = (hasMinExclusive = true, minExclusive = 0.0)
  );
  metric :union {
    blocks @4 :PlaneMetricBlocksConfig $Common.mutability(restartOnly);
    harmonic @5 :PlaneMetricHarmonicConfig $Common.mutability(restartOnly);
  }
  translate @6 :Bool = true $Common.mutability(restartOnly);
  rotate @7 :Bool = true $Common.mutability(restartOnly);
  recenter @8 :Bool = true $Common.mutability(restartOnly);
  # k: a step is converged below k propagated standard errors.
  confidence @9 :Float64 = 2.0 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinExclusive = true, minExclusive = 0.0)
  );
  # Accepted-step length below which a block is converged; zero leaves
  # convergence to the confidence test.
  stepTolerance @10 :Float64 = 0.0 $Common.mutability(mutableLive) $Common.meta(
    dimension = dimensionless, unit = none,
    bounds = (hasMinInclusive = true, minInclusive = 0.0),
    doc = "A mass-weighted length in the sampler's coordinates."
  );
  patience @11 :UInt32 = 3 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
  maxIterations @12 :UInt32 = 100 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
  maxEvaluations @13 :UInt64 = 10000000 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
}

# Weight l^2 on the turn of the normal, counted in blocks.
struct PlaneMetricBlocksConfig @0xffa25c727d09c11c {}

# The in-plane harmonic Hessian at the reference point, usually the saddle.
struct PlaneMetricHarmonicConfig @0xe2498495735e7833 {
  reference @0 :HarmonicReferenceConfig;
  # Lanczos steps of the in-plane Hessian, one Hessian action each.
  rank @1 :UInt32 = 32 $Common.mutability(restartOnly) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
}

struct BasinConfig @0xf4518c90b7840a02 {
  spacing @0 :Float64 = 1.0 $Common.mutability(restartOnly) $Common.meta(
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    doc = "Spacing of the first planes, in harmonic standard deviations."
  );
  width @1 :Float64 = 8.0 $Common.mutability(restartOnly) $Common.meta(
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    doc = "Farthest plane on either side, in harmonic standard deviations."
  );
  capKt @2 :Float64 = 10.0 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    doc = "Rise of the plane free energy, in kT, past which a side takes no more planes."
  );
  # Planes are added while the interpolation error of ln rho exceeds this
  # many statistical errors.
  refineErrors @3 :Float64 = 0.5 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinExclusive = true, minExclusive = 0.0)
  );
  # Nor once that interpolation error is below this floor.
  resolution @4 :Float64 = 1.0e-4 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 0.0)
  );
  # Most planes added after the first pass; zero turns refinement off.
  refinements @5 :UInt32 = 8 $Common.mutability(mutableLive);
  # Stein control variates from the Hessian at the minimum. Unset: none.
  control @6 :OptHarmonicReferenceConfig = (value = (tolerance = 1.0e-10)) $Common.mutability(restartOnly);
}

struct OptBasinConfig @0xa4656a9351ca86a4 { union { unset @0 :Void; value @1 :BasinConfig; } }

struct ReversibleWorkConfig @0xc75c6f14af9fcd7f {
  # Burn-in of a node that starts from the previous node's last state.
  warmBurnInSteps @0 :UInt32 = 100 $Common.mutability(mutableLive);
  nodes @1 :UInt32 = 9 $Common.mutability(restartOnly) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 2.0)
  );
  transport @2 :WorkTransportConfig;
  # Every estimator below that is switched on is computed; `estimate`
  # names the one reported. The resolver rejects estimate = bar with
  # barSamples = 0, and estimate = mbar with mbar = false.
  estimate @3 :WorkEstimate = integration $Common.mutability(restartOnly);
  # Composite Simpson weights for the integration; needs an odd node count.
  simpson @4 :Bool = true $Common.mutability(restartOnly);
  # Configurations each node keeps for BAR and MBAR; zero turns both off.
  barSamples @5 :UInt32 = 128 $Common.mutability(restartOnly);
  mbar @6 :Bool = false $Common.mutability(restartOnly);
  minOverlap @7 :Float64 = 0.03 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 0.0, hasMaxInclusive = true, maxInclusive = 1.0)
  );
}

struct WorkTransportConfig @0xbeb4c9a1c99ceb1a {
  union {
    rigid @0 :RigidTransportConfig;
    gaussian @1 :GaussianTransportConfig;
  }
}

struct RigidTransportConfig @0x8fec2341509840f2 {}

struct GaussianTransportConfig @0xb45b487267794321 {
  rank @0 :UInt32 = 4 $Common.mutability(restartOnly) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
  shrinkage @1 :Float64 = 0.0 $Common.mutability(restartOnly) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 0.0, hasMaxInclusive = true, maxInclusive = 1.0)
  );
  shrinkToRigid @2 :Bool = true $Common.mutability(restartOnly);
}

struct TransmissionConfig @0xd54d66271786bf33 {
  dynamics :union {
    surface @0 :TransmissionSurfaceDynamicsConfig $Common.mutability(restartOnly);
    # Rejected when resolving until an engine implements HyperplaneDynamics.
    engine @1 :TransmissionEngineDynamicsConfig $Common.mutability(restartOnly);
  }
  steps @2 :UInt32 = 400 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
  checkEvery @3 :UInt32 = 40 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
  # A half ends once this many checkpoints in a row agree on a state.
  # Unset: every half runs to its last step.
  commitCheckpoints @4 :Common.OptUInt32 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
  shots @5 :UInt32 = 256 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
  blocks @6 :UInt32 = 16 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 2.0)
  );
  seed @7 :UInt64 = 1 $Common.mutability(restartOnly);
  counting @8 :TransmissionCounting = firstCrossing $Common.mutability(restartOnly);
  endState :union {
    # The side of the plane.
    side @9 :TransmissionSideEndConfig $Common.mutability(restartOnly);
    # The basin a quench reaches; the minima are run inputs.
    quench @10 :TransmissionQuenchEndConfig $Common.mutability(restartOnly);
  }
  holdExcluded @11 :Bool = true $Common.mutability(restartOnly);
}

struct TransmissionSurfaceDynamicsConfig @0xb7ed9f35ae27b78c {
  friction @0 :Float64 = 0.0 $Common.mutability(restartOnly) $Common.meta(
    dimension = dimensionless, unit = none,
    bounds = (hasMinInclusive = true, minInclusive = 0.0),
    doc = "Langevin friction, per unit of the surface's time; zero is Newtonian."
  );
  timeStep @1 :Float64 = 0.05 $Common.mutability(restartOnly) $Common.meta(
    dimension = dimensionless, unit = none,
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    doc = "Step in the surface's time unit."
  );
}

struct TransmissionEngineDynamicsConfig @0xf2581874e98decd4 {
  timeStepFs @0 :Common.OptFloat64 $Common.mutability(restartOnly) $Common.meta(
    dimension = time, unit = femtosecond, defaultKind = resolverDerived,
    bounds = (hasMinExclusive = true, minExclusive = 0.0)
  );
  thermostatOverride @1 :Dyn.ThermostatPatch;
}

struct TransmissionSideEndConfig @0xf6998a62e010f3c1 {}

struct TransmissionQuenchEndConfig @0xb29d3c58fe39ce78 {
  distance :union {
    euclidean @0 :Void;
    # Minimum over permutations of like species; species, cell and masses
    # come with the system.
    permutation @1 :Void;
  }
  # Fraction of the smallest reactant-product distance within which a
  # quenched configuration takes its nearest minimum's state.
  tolerance @2 :Float64 = 0.25 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinExclusive = true, minExclusive = 0.0, hasMaxExclusive = true, maxExclusive = 0.5)
  );
  # An absolute acceptance distance in place of the fraction.
  threshold @3 :Common.OptFloat64 $Common.mutability(mutableLive) $Common.meta(
    dimension = dimensionless, unit = none,
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    doc = "In the surface's length unit."
  );
  quench @4 :QuenchConfig;
}

struct OptTransmissionConfig @0xc268427b87225c5b { union { unset @0 :Void; value @1 :TransmissionConfig; } }

struct AnharmonicConfig @0xdccf49397797190a {
  probes @0 :UInt32 = 2000 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
  # Displacement along a probe for its cubic and quartic differences.
  probeStep @1 :Float64 = 1.0e-2 $Common.mutability(restartOnly) $Common.meta(
    dimension = dimensionless, unit = none,
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    doc = "In the surface's length unit."
  );
  # Displacement of a Hessian action by gradient differences.
  hvpStep @2 :Float64 = 1.0e-4 $Common.mutability(restartOnly) $Common.meta(
    dimension = dimensionless, unit = none,
    bounds = (hasMinExclusive = true, minExclusive = 0.0),
    doc = "In the surface's length unit."
  );
  krylovMaxSteps @3 :UInt32 = 64 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
  krylovTolerance @4 :Float64 = 1.0e-8 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinExclusive = true, minExclusive = 0.0)
  );
  seed @5 :UInt64 = 1 $Common.mutability(restartOnly);
}

struct OptAnharmonicConfig @0x90c9cc86107c968a { union { unset @0 :Void; value @1 :AnharmonicConfig; } }

struct OhTstPatch @0xfba9eca6330afb98 {
  sampling @0 :PlaneSamplingPatch;
  sampler :union {
    unset @1 :Void;
    analyticLangevin @2 :PlaneLangevinPatch;
    lammps @3 :LammpsPlaneSamplerPatch;
  }
  optimizer @4 :PlaneOptimizerPatch;
  work @5 :ReversibleWorkPatch;
  basin @6 :OptBasinPatch;
  transmission @7 :OptTransmissionPatch;
  anharmonic @8 :OptAnharmonicPatch;
  adaptiveMaxIterations @9 :Common.OptUInt32;
  adaptiveMaxPlanes @10 :Common.OptUInt32;
}

struct PlaneSamplingPatch @0xad08498c852cee20 {
  thermal @0 :ThermalSpecPatch;
  burnInSteps @1 :Common.OptUInt32;
  stride @2 :Common.OptUInt32;
  samples @3 :Common.OptUInt32;
  blocks @4 :Common.OptUInt32;
  seed @5 :Common.OptUInt64;
  retain @6 :Common.OptUInt32;
}

struct PlaneLangevinPatch @0xb46fc442812e1ede {
  timeStep @0 :Common.OptFloat64;
  friction @1 :Common.OptFloat64;
  integrator @2 :OptPlaneIntegrator;
  control @3 :OptHarmonicReferencePatch;
  holdExcluded @4 :Common.OptBool;
}

struct LammpsPlaneSamplerPatch @0x9b177fd4b3e4dbf0 {
  libraryPath @0 :Common.OptText;
  timeStepFs @1 :Common.OptFloat64;
  frictionPerFs @2 :Common.OptFloat64;
  thermostat @3 :OptLammpsPlaneThermostat;
  excludedModes @4 :Common.OptUInt32;
}

struct PlaneOptimizerPatch @0xcaeca8b266d55df5 {
  maxRecords @0 :Common.OptUInt32;
  normTest @1 :Common.OptFloat64;
  maxTranslation @2 :Common.OptFloat64;
  maxRotationRad @3 :Common.OptFloat64;
  metric :union {
    unset @4 :Void;
    blocks @5 :PlaneMetricBlocksPatch;
    harmonic @6 :PlaneMetricHarmonicPatch;
  }
  translate @7 :Common.OptBool;
  rotate @8 :Common.OptBool;
  recenter @9 :Common.OptBool;
  confidence @10 :Common.OptFloat64;
  stepTolerance @11 :Common.OptFloat64;
  patience @12 :Common.OptUInt32;
  maxIterations @13 :Common.OptUInt32;
  maxEvaluations @14 :Common.OptUInt64;
}

struct PlaneMetricBlocksPatch @0x9848b4129a7dc1d4 {}

struct PlaneMetricHarmonicPatch @0xc2ce5e9f3cd8d3a1 {
  reference @0 :HarmonicReferencePatch;
  rank @1 :Common.OptUInt32;
}

struct BasinPatch @0x8a4682f05bf2bf8e {
  spacing @0 :Common.OptFloat64;
  width @1 :Common.OptFloat64;
  capKt @2 :Common.OptFloat64;
  refineErrors @3 :Common.OptFloat64;
  resolution @4 :Common.OptFloat64;
  refinements @5 :Common.OptUInt32;
  control @6 :OptHarmonicReferencePatch;
}

struct OptBasinPatch @0xc7537f1ec0527c81 {
  union {
    unchanged @0 :Void;
    clear @1 :Void;
    set @2 :BasinPatch;
  }
}

struct ReversibleWorkPatch @0xad2827dbfa5915a4 {
  warmBurnInSteps @0 :Common.OptUInt32;
  nodes @1 :Common.OptUInt32;
  transport @2 :WorkTransportPatch;
  estimate @3 :OptWorkEstimate;
  simpson @4 :Common.OptBool;
  barSamples @5 :Common.OptUInt32;
  mbar @6 :Common.OptBool;
  minOverlap @7 :Common.OptFloat64;
}

struct WorkTransportPatch @0xed39875dece7d178 {
  union {
    unset @0 :Void;
    rigid @1 :RigidTransportPatch;
    gaussian @2 :GaussianTransportPatch;
  }
}

struct RigidTransportPatch @0x93ec41e0283c4afa {}

struct GaussianTransportPatch @0xec77b2947320a70e {
  rank @0 :Common.OptUInt32;
  shrinkage @1 :Common.OptFloat64;
  shrinkToRigid @2 :Common.OptBool;
}

struct TransmissionPatch @0xa33646809e7a6b7d {
  dynamics :union {
    unset @0 :Void;
    surface @1 :TransmissionSurfaceDynamicsPatch;
    engine @2 :TransmissionEngineDynamicsPatch;
  }
  steps @3 :Common.OptUInt32;
  checkEvery @4 :Common.OptUInt32;
  commitCheckpoints @5 :PatchOptUInt32;
  shots @6 :Common.OptUInt32;
  blocks @7 :Common.OptUInt32;
  seed @8 :Common.OptUInt64;
  counting @9 :OptTransmissionCounting;
  endState :union {
    unset @10 :Void;
    side @11 :TransmissionSideEndPatch;
    quench @12 :TransmissionQuenchEndPatch;
  }
  holdExcluded @13 :Common.OptBool;
}

struct TransmissionSurfaceDynamicsPatch @0x98bc3925d1cf8987 {
  friction @0 :Common.OptFloat64;
  timeStep @1 :Common.OptFloat64;
}

struct TransmissionEngineDynamicsPatch @0xeafda3b352d205c8 {
  timeStepFs @0 :PatchOptFloat64;
  thermostatOverride @1 :Dyn.ThermostatPatch;
}

struct TransmissionSideEndPatch @0xb73d6ce785616a64 {}

struct TransmissionQuenchEndPatch @0xd8926e69cdc00e8a {
  distance :union {
    unset @0 :Void;
    euclidean @1 :Void;
    permutation @2 :Void;
  }
  tolerance @3 :Common.OptFloat64;
  threshold @4 :PatchOptFloat64;
  quench @5 :QuenchPatch;
}

struct OptTransmissionPatch @0xd0e1b3cc0af945c3 {
  union {
    unchanged @0 :Void;
    clear @1 :Void;
    set @2 :TransmissionPatch;
  }
}

struct AnharmonicPatch @0xf5d8e0595587e054 {
  probes @0 :Common.OptUInt32;
  probeStep @1 :Common.OptFloat64;
  hvpStep @2 :Common.OptFloat64;
  krylovMaxSteps @3 :Common.OptUInt32;
  krylovTolerance @4 :Common.OptFloat64;
  seed @5 :Common.OptUInt64;
}

struct OptAnharmonicPatch @0xa99c036a7718ccdd {
  union {
    unchanged @0 :Void;
    clear @1 :Void;
    set @2 :AnharmonicPatch;
  }
}

# ---------------------------------------------------------------------------
# Hyperplane thermodynamic integration: rgflux::ohtst::lambda_ti
#
# Lambda thermodynamic integration on a fixed plane through a caller's
# sampler. The C entry rgsaddle_hyperplane_thermodynamic_integration and
# the Python hyperplane_thermodynamic_integration select `fixed`; the Rust
# restricted_thermodynamic_integration selects `restricted`. The rgflux
# operation rejects `unset`. Field map from rgsaddle_hyperplane_ti_config_t:
#
#   version   checked by the forwarder, not encoded
#   flags     must be zero, not encoded
#   thermal   thermal.thermalEnergy
#   nodes     nodes            (int64 narrowed to UInt32; larger is rejected)
#   thermalize burnInSteps     (same narrowing)
#   stride    stride           (same narrowing)
#   samples   samples          (same narrowing)
#   blocks    blocks           (same narrowing)
#   seed      seed
#   -         operation = fixed, quadrature = gaussLegendre,
#             observable = builtin thermodynamicDerivative

enum HyperplaneTiQuadrature @0xbf7cf2f20100db5f {
  # Gauss-Legendre nodes on lambda in [0, 1].
  gaussLegendre @0;
}

struct OptHyperplaneTiQuadrature @0xc7dec76f6809f062 { union { unset @0 :Void; value @1 :HyperplaneTiQuadrature; } }

enum HyperplaneTiObservable @0xaa5bb62cfa74752a {
  # "potential.full_minus_harmonic": V_full - V_harmonic.
  thermodynamicDerivative @0;
}

struct OptHyperplaneTiObservable @0xf3bc22ef25916b1b { union { unset @0 :Void; value @1 :HyperplaneTiObservable; } }

struct HyperplaneTiConfig @0xb01d277a646b6b5a {
  operation :union {
    unset @0 :Void;
    # thermodynamic_integration: one ensemble per node from the sampler.
    fixed @1 :HyperplaneTiFixedConfig $Common.mutability(restartOnly);
    # restricted_thermodynamic_integration: a sampler that holds the plane
    # and mixes the two potentials itself (Amsel-style).
    restricted @2 :HyperplaneTiRestrictedConfig $Common.mutability(restartOnly);
  }
  # Inherit: the caller sampler's temperature when it has one, else the
  # thermostat. The C forward always writes thermalEnergy.
  thermal @3 :ThermalSpec $Common.mutability(restartOnly);
  quadrature @4 :HyperplaneTiQuadrature = gaussLegendre $Common.mutability(restartOnly);
  nodes @5 :UInt32 = 8 $Common.mutability(restartOnly) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
  # Minimum warm-up steps at every node; the equilibration test may discard more.
  burnInSteps @6 :UInt32 = 500 $Common.mutability(mutableLive);
  stride @7 :UInt32 = 5 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 1.0)
  );
  samples @8 :UInt32 = 2000 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 2.0)
  );
  # Equal blocks for the standard error at every node.
  blocks @9 :UInt32 = 20 $Common.mutability(mutableLive) $Common.meta(
    bounds = (hasMinInclusive = true, minInclusive = 2.0)
  );
  # Seed of the first node; node k takes seed + k.
  seed @10 :UInt64 = 1 $Common.mutability(restartOnly);
  # The record the sampler reports as dV/dlambda.
  observable :union {
    builtin @11 :HyperplaneTiObservable = thermodynamicDerivative $Common.mutability(restartOnly);
    # Any other name the caller's sampler reports.
    named @12 :Text $Common.mutability(restartOnly);
  }
}

struct HyperplaneTiFixedConfig @0xacdbbcd845fa9777 {}

struct HyperplaneTiRestrictedConfig @0x931e830eacd900b1 {}

struct HyperplaneTiPatch @0xc89027cbf5b08a79 {
  operation :union {
    unset @0 :Void;
    fixed @1 :HyperplaneTiFixedPatch;
    restricted @2 :HyperplaneTiRestrictedPatch;
  }
  thermal @3 :ThermalSpecPatch;
  quadrature @4 :OptHyperplaneTiQuadrature;
  nodes @5 :Common.OptUInt32;
  burnInSteps @6 :Common.OptUInt32;
  stride @7 :Common.OptUInt32;
  samples @8 :Common.OptUInt32;
  blocks @9 :Common.OptUInt32;
  seed @10 :Common.OptUInt64;
  observable :union {
    unset @11 :Void;
    builtin @12 :HyperplaneTiObservable;
    named @13 :Text;
  }
}

struct HyperplaneTiFixedPatch @0xe7a393b5966be136 {}

struct HyperplaneTiRestrictedPatch @0x8a84b3f68c8ab229 {}
