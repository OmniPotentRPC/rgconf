// Copyright 2023--present rgconf developers

#![cfg_attr(not(feature = "capnp-wire"), forbid(unsafe_code))]
#![allow(clippy::manual_unwrap_or, clippy::manual_unwrap_or_default)]

#[cfg(feature = "capnp-wire")]
#[allow(dead_code, unused_imports, unused_parens, clippy::all)]
pub mod common_capnp {
    include!(concat!(env!("OUT_DIR"), "/common_capnp.rs"));
}

#[cfg(feature = "capnp-wire")]
#[allow(dead_code, unused_imports, unused_parens, clippy::all)]
pub mod convergence_capnp {
    include!(concat!(env!("OUT_DIR"), "/convergence_capnp.rs"));
}

#[cfg(feature = "capnp-wire")]
#[allow(dead_code, unused_imports, unused_parens, clippy::all)]
pub mod optimizer_capnp {
    include!(concat!(env!("OUT_DIR"), "/optimizer_capnp.rs"));
}

#[cfg(feature = "capnp-wire")]
#[allow(dead_code, unused_imports, unused_parens, clippy::all)]
pub mod refine_capnp {
    include!(concat!(env!("OUT_DIR"), "/refine_capnp.rs"));
}

#[cfg(feature = "capnp-wire")]
#[allow(dead_code, unused_imports, unused_parens, clippy::all)]
pub mod band_capnp {
    include!(concat!(env!("OUT_DIR"), "/band_capnp.rs"));
}

#[cfg(feature = "capnp-wire")]
#[allow(dead_code, unused_imports, unused_parens, clippy::all)]
pub mod minmode_capnp {
    include!(concat!(env!("OUT_DIR"), "/minmode_capnp.rs"));
}

#[cfg(feature = "capnp-wire")]
#[allow(dead_code, unused_imports, unused_parens, clippy::all)]
pub mod surrogate_capnp {
    include!(concat!(env!("OUT_DIR"), "/surrogate_capnp.rs"));
}

#[cfg(feature = "capnp-wire")]
#[allow(dead_code, unused_imports, unused_parens, clippy::all)]
pub mod potential_capnp {
    include!(concat!(env!("OUT_DIR"), "/potential_capnp.rs"));
}

#[cfg(feature = "capnp-wire")]
#[allow(dead_code, unused_imports, unused_parens, clippy::all)]
pub mod dynamics_capnp {
    include!(concat!(env!("OUT_DIR"), "/dynamics_capnp.rs"));
}

#[cfg(feature = "capnp-wire")]
#[allow(dead_code, unused_imports, unused_parens, clippy::all)]
pub mod rate_capnp {
    include!(concat!(env!("OUT_DIR"), "/rate_capnp.rs"));
}

#[cfg(feature = "capnp-wire")]
#[allow(dead_code, unused_imports, unused_parens, clippy::all)]
pub mod provenance_capnp {
    include!(concat!(env!("OUT_DIR"), "/provenance_capnp.rs"));
}

#[cfg(feature = "capnp-wire")]
#[allow(dead_code, unused_imports, unused_parens, clippy::all)]
pub mod eon_capnp {
    include!(concat!(env!("OUT_DIR"), "/eon_capnp.rs"));
}

#[cfg(feature = "capnp-wire")]
#[allow(dead_code, unused_imports, unused_parens, clippy::all)]
pub mod rgconf_capnp {
    include!(concat!(env!("OUT_DIR"), "/rgconf_capnp.rs"));
}

#[cfg(feature = "capnp-wire")]
#[allow(dead_code, unused_imports, unused_parens, clippy::all)]
pub mod gpridge_capnp {
    include!(concat!(env!("OUT_DIR"), "/gpridge_capnp.rs"));
}

#[cfg(feature = "capnp-wire")]
#[allow(dead_code, unused_imports, unused_parens, clippy::all)]
pub mod descriptor_capnp {
    include!(concat!(env!("OUT_DIR"), "/descriptor_capnp.rs"));
}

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
pub use edit::{apply_edit, EditAction, EditOrigin, ParamEdit};
pub use error::{Error, Located};
pub use input::ConfigLayer;
pub use provenance::{ProvenanceLog, UPSTREAM_PATCHES};
pub use resolve::{Profile, Resolution, Resolver, ValueStatus};
pub use units::{convert, convert_stress, StressSign, Unit};
pub use value::ParamValue;
