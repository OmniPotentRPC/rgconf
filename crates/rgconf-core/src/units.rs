// Copyright 2023--present rgconf developers

use crate::error::Error;
use std::f64::consts::PI;

/// CODATA 2018 Bohr radius, in angstroms.
pub const BOHR_IN_ANGSTROM: f64 = 0.529177210903;
/// CODATA 2018 hartree, in electronvolts.
pub const HARTREE_IN_EV: f64 = 27.211386245988;
/// Thermochemical calorie, exact, in kilojoules.
pub const KCAL_IN_KJ: f64 = 4.184;
/// CODATA 2018 electronvolt, in kJ/mol.
pub const EV_IN_KJ_PER_MOL: f64 = 96.48533212331002;
/// One electronvolt per cubic angstrom, in gigapascals.
pub const EV_PER_ANGSTROM3_IN_GPA: f64 = 160.2176634;
/// One eOn time unit, in femtoseconds.
pub const EON_TIME_UNIT_IN_FEMTOSECONDS: f64 = 10.1805055;
/// CODATA 2018 atomic unit of time, in femtoseconds.
pub const ATOMIC_TIME_UNIT_IN_FEMTOSECONDS: f64 = 0.024188843265857;
/// CODATA 2018 electron mass, in atomic mass units.
pub const ELECTRON_MASS_IN_AMU: f64 = 0.000548579909065;
/// Nanometres in one angstrom's reciprocal: 1 nm = 10 angstrom.
pub const ANGSTROM_PER_NANOMETER: f64 = 10.0;
/// Femtoseconds in one picosecond.
pub const FEMTOSECONDS_PER_PICOSECOND: f64 = 1000.0;
/// Femtoseconds in one second.
pub const FEMTOSECONDS_PER_SECOND: f64 = 1_000_000_000_000_000.0;
/// How far a length, energy, or force may drift across a unit round trip.
pub const UNIT_ROUNDTRIP_ABS_TOLERANCE: f64 = 0.000_000_000_001;
/// Paper gpridge force: one thousandth of a hartree per bohr, expressed in eV/angstrom.
pub const GPRIDGE_PAPER_FORCE_DENOMINATOR: f64 = 1000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dimension {
    Dimensionless,
    Length,
    Energy,
    Time,
    Force,
    ForceConstant,
    Angle,
    Mass,
    Temperature,
    Charge,
    PressureStress,
    Frequency,
    Dipole,
    Memory,
    /// Norm of a force in mass-weighted coordinates (√eV).
    MassWeightedForce,
    InverseRootEnergy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StressSign {
    CauchyPositiveTensile,
    VirialPositiveCompressive,
}

/// Defines [`Unit`] from one row for each unit: its name in a schema and its dimension.
macro_rules! units {
    ($($(#[$doc:meta])* $unit:ident = $name:literal: $dimension:ident,)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Unit {
            $($(#[$doc])* $unit,)+
        }

        impl Unit {
            pub fn parse(name: &str) -> Option<Self> {
                match name.trim() {
                    $($name => Some(Self::$unit),)+
                    _ => None,
                }
            }

            pub fn dimension(self) -> Dimension {
                match self {
                    $(Self::$unit => Dimension::$dimension,)+
                }
            }

            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$unit => $name,)+
                }
            }
        }
    };
}

units! {
    None = "none": Dimensionless,
    Angstrom = "angstrom": Length,
    Bohr = "bohr": Length,
    Nanometer = "nanometer": Length,
    Ev = "ev": Energy,
    Hartree = "hartree": Energy,
    Rydberg = "rydberg": Energy,
    KjPerMol = "kjPerMol": Energy,
    KcalPerMol = "kcalPerMol": Energy,
    Femtosecond = "femtosecond": Time,
    Picosecond = "picosecond": Time,
    Second = "second": Time,
    EonTimeUnit = "eonTimeUnit": Time,
    AtomicTimeUnit = "atomicTimeUnit": Time,
    EvPerAngstrom = "evPerAngstrom": Force,
    HartreePerBohr = "hartreePerBohr": Force,
    EvPerAngstrom2 = "evPerAngstrom2": ForceConstant,
    HartreePerBohr2 = "hartreePerBohr2": ForceConstant,
    EvPerAngstrom3 = "evPerAngstrom3": PressureStress,
    HartreePerBohr3 = "hartreePerBohr3": PressureStress,
    Gpa = "gpa": PressureStress,
    Radian = "radian": Angle,
    Degree = "degree": Angle,
    Amu = "amu": Mass,
    ElectronMass = "electronMass": Mass,
    Kelvin = "kelvin": Temperature,
    ElementaryCharge = "elementaryCharge": Charge,
    InvCm = "invCm": Frequency,
    Debye = "debye": Dipole,
    Megabyte = "megabyte": Memory,
    Gigabyte = "gigabyte": Memory,
    /// Mass-weighted force unit √eV (LI-NEB opt/perp tolerances).
    SqrtEv = "sqrtEv": MassWeightedForce,
    InvSqrtEv = "invSqrtEv": InverseRootEnergy,
}

/// Convert `value` from `from` into `to`. Both units must share a dimension.
pub fn convert(value: f64, from: Unit, to: Unit) -> Result<f64, Error> {
    if !value.is_finite() {
        return Err(Error::message(format!(
            "refusing to convert a non finite quantity `{value}`"
        )));
    }
    if from == to {
        return Ok(value);
    }
    if from.dimension() != to.dimension() || from.dimension() == Dimension::Dimensionless {
        return Err(Error::message(format!(
            "cannot convert {} ({:?}) into {} ({:?})",
            from.name(),
            from.dimension(),
            to.name(),
            to.dimension()
        )));
    }
    let (up, down) = canonical_ratio(from)?;
    let canonical = value * up / down;
    let (up, down) = canonical_ratio(to)?;
    Ok(canonical * down / up)
}

pub fn convert_stress(
    value: f64,
    from: Unit,
    from_sign: StressSign,
    to: Unit,
    to_sign: StressSign,
) -> Result<f64, Error> {
    let converted = convert(value, from, to)?;
    if from_sign == to_sign {
        Ok(converted)
    } else {
        Ok(-converted)
    }
}

/// `1/1000` hartree per bohr, in eV per angstrom. The design text rounds this
/// to 0.0514221. The resolver uses this quotient so the factor stays exact.
pub fn gpridge_paper_force_ev_per_angstrom() -> f64 {
    (HARTREE_IN_EV / BOHR_IN_ANGSTROM) / GPRIDGE_PAPER_FORCE_DENOMINATOR
}

/// One of `unit` in the canonical unit of its dimension, as a numerator and a
/// denominator. A value is multiplied by one of them before it is divided by the other,
/// so it is rounded in the same places in both directions.
fn canonical_ratio(unit: Unit) -> Result<(f64, f64), Error> {
    Ok(match unit {
        Unit::Angstrom
        | Unit::Ev
        | Unit::Femtosecond
        | Unit::EvPerAngstrom
        | Unit::EvPerAngstrom2
        | Unit::EvPerAngstrom3
        | Unit::Radian
        | Unit::Amu
        | Unit::Kelvin
        | Unit::ElementaryCharge
        | Unit::Megabyte
        | Unit::SqrtEv
        | Unit::InvSqrtEv => (1.0, 1.0),
        Unit::Bohr => (BOHR_IN_ANGSTROM, 1.0),
        Unit::Nanometer => (ANGSTROM_PER_NANOMETER, 1.0),
        Unit::Hartree => (HARTREE_IN_EV, 1.0),
        Unit::Rydberg => (HARTREE_IN_EV / 2.0, 1.0),
        Unit::KjPerMol => (1.0, EV_IN_KJ_PER_MOL),
        Unit::KcalPerMol => (KCAL_IN_KJ, EV_IN_KJ_PER_MOL),
        Unit::Picosecond => (FEMTOSECONDS_PER_PICOSECOND, 1.0),
        Unit::Second => (FEMTOSECONDS_PER_SECOND, 1.0),
        Unit::EonTimeUnit => (EON_TIME_UNIT_IN_FEMTOSECONDS, 1.0),
        Unit::AtomicTimeUnit => (ATOMIC_TIME_UNIT_IN_FEMTOSECONDS, 1.0),
        Unit::HartreePerBohr => (HARTREE_IN_EV, BOHR_IN_ANGSTROM),
        Unit::HartreePerBohr2 => (HARTREE_IN_EV, BOHR_IN_ANGSTROM * BOHR_IN_ANGSTROM),
        Unit::HartreePerBohr3 => (
            HARTREE_IN_EV,
            BOHR_IN_ANGSTROM * BOHR_IN_ANGSTROM * BOHR_IN_ANGSTROM,
        ),
        Unit::Gpa => (1.0, EV_PER_ANGSTROM3_IN_GPA),
        Unit::Degree => (PI, 180.0),
        Unit::ElectronMass => (ELECTRON_MASS_IN_AMU, 1.0),
        Unit::Gigabyte => (1024.0, 1.0),
        other => {
            return Err(Error::message(format!(
                "unit {} has no canonical conversion",
                other.name()
            )));
        }
    })
}
