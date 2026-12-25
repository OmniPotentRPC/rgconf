// Copyright 2023--present rgconf developers

use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use rgconf::{resolve_text, Profile, Resolver, TextFormat, View};

/// The exception for an input that rgconf refuses.
fn refused(err: rgconf::Error) -> PyErr {
    PyValueError::new_err(err.to_string())
}

fn no_nul(what: &str, value: &str) -> PyResult<()> {
    if value.as_bytes().contains(&0) {
        return Err(PyValueError::new_err(format!(
            "{what} contains an interior NUL byte"
        )));
    }
    Ok(())
}

fn resolved(
    profile: &str,
    format: TextFormat,
    text: &str,
    path: &str,
    argv: &[String],
    view: View,
) -> PyResult<String> {
    for (what, value) in [("profile", profile), ("text", text), ("path", path)] {
        no_nul(what, value)?;
    }
    for arg in argv {
        no_nul("argv", arg)?;
    }
    let found = resolve_text(profile, format, text, path, argv).map_err(refused)?;
    Ok(found.show(view))
}

#[pyfunction]
fn abi_version() -> u32 {
    rgconf::ABI_VERSION
}

#[pyfunction]
fn resolve_toml_with_cli_json(
    profile: &str,
    text: &str,
    argv: Vec<String>,
    path: &str,
) -> PyResult<String> {
    resolved(profile, TextFormat::Toml, text, path, &argv, View::Detailed)
}

#[pyfunction]
fn catalog_json() -> PyResult<String> {
    let cat = rgconf::catalog::catalog().map_err(refused)?;
    Ok(cat.to_json().to_string())
}

#[pyfunction]
fn profile_defaults_json(profile: &str) -> PyResult<String> {
    no_nul("profile", profile)?;
    let found = Profile::parse(profile)
        .and_then(|profile| Resolver::new(profile).resolve())
        .map_err(refused)?;
    Ok(found.show(View::Values))
}

/// Defines the module with the functions that resolve one text: how it is written, and
/// what the caller gets of the resolution. The functions named last are above.
macro_rules! module {
    ($($name:ident: $format:ident => $view:ident;)+ $($other:ident),+) => {
        $(
            #[pyfunction]
            fn $name(profile: &str, text: &str, path: &str) -> PyResult<String> {
                resolved(profile, TextFormat::$format, text, path, &[], View::$view)
            }
        )+

        #[pymodule]
        fn _core(module: &Bound<'_, PyModule>) -> PyResult<()> {
            $(module.add_function(wrap_pyfunction!($name, module)?)?;)+
            $(module.add_function(wrap_pyfunction!($other, module)?)?;)+
            Ok(())
        }
    };
}

module! {
    resolve_ini: Ini => Lines;
    resolve_ini_fields_json: Ini => Values;
    resolve_ini_detailed_json: Ini => Detailed;
    resolve_toml: Toml => Lines;
    resolve_toml_fields_json: Toml => Values;
    resolve_toml_detailed_json: Toml => Detailed;
    resolve_json_fields_json: Json => Values;
    resolve_lineb_ini_fields_json: LinebIni => LinebValues;
    abi_version, resolve_toml_with_cli_json, catalog_json, profile_defaults_json
}
