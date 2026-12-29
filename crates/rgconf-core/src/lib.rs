// Copyright 2023--present rgconf developers

#![cfg_attr(not(feature = "capnp-wire"), forbid(unsafe_code))]
#![allow(clippy::manual_unwrap_or, clippy::manual_unwrap_or_default)]

// Export exactly the modules compiled from schema/ by the build script.
#[cfg(feature = "capnp-wire")]
include!(concat!(env!("OUT_DIR"), "/schema_modules.rs"));

/// Packed C ABI version, with the major, minor, and patch bytes in descending order.
pub const ABI_VERSION: u32 = 0x00_02_00;

#[cfg(feature = "capnp-wire")]
pub mod archive;
pub mod canonical;
pub mod catalog;
pub mod change;
// A generated file.
#[rustfmt::skip]
pub mod citations;
pub mod config;
pub mod edit;
pub mod error;
pub mod input;
pub mod provenance;
pub mod redact;
pub mod resolve;
pub mod sbom;
#[cfg(all(feature = "steer", unix))]
pub mod steer;
pub mod units;
pub mod validate;
pub mod value;
#[cfg(feature = "capnp-wire")]
pub mod wire;

pub use change::{apply_change, Edit};
pub use config::{
    BandConfig, ClimbingImageConfig, ConvergenceConfig, FireConfig, HandoffConfig, LbfgsConfig,
    OptimizerConfig, RgConf, RuntimeConfig, SpringConfig, UnitSystem,
};
pub use edit::{apply_edit, edit_defaults, EditAction, EditOrigin, ParamEdit};
pub use error::{Error, Located};
pub use input::{ConfigLayer, TextFormat};
pub use provenance::{ProvenanceLog, UPSTREAM_PATCHES};
pub use resolve::{
    profile_defaults, resolve_text, Profile, Resolution, Resolver, ValueStatus, View,
};
pub use units::{convert, convert_stress, StressSign, Unit};
pub use value::ParamValue;
