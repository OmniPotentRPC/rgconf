// Copyright 2023--present rgconf developers

use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use rgconf::{edit_defaults, profile_defaults, resolve_text, EditOrigin, TextFormat, View};

/// The exception for an input that rgconf refuses.
fn refused(err: rgconf::Error) -> PyErr {
    PyValueError::new_err(err.to_string())
}

fn no_nul(words: &[(&str, &str)]) -> PyResult<()> {
    match words.iter().find(|(_, word)| word.contains('\0')) {
        Some((what, _)) => Err(PyValueError::new_err(format!(
            "{what} contains an interior NUL byte"
        ))),
        None => Ok(()),
    }
}

fn resolved(
    profile: &str,
    format: TextFormat,
    text: &str,
    path: &str,
    argv: &[String],
    view: View,
) -> PyResult<String> {
    no_nul(&[("profile", profile), ("text", text), ("path", path)])?;
    for arg in argv {
        no_nul(&[("argv", arg)])?;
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
    no_nul(&[("profile", profile)])?;
    let found = profile_defaults(profile).map_err(refused)?;
    Ok(found.show(View::Values))
}

#[pyfunction]
fn apply_edit(profile: &str, key: &str, value: &str, checkpoint: bool) -> PyResult<String> {
    no_nul(&[("profile", profile), ("key", key), ("value", value)])?;
    let origin = if checkpoint {
        EditOrigin::CheckpointRestart
    } else {
        EditOrigin::LiveCall
    };
    edit_defaults(profile, key, value, origin).map_err(refused)
}

/// Defines the module: the functions above, and those that resolve one text, with how it
/// is written and what the caller gets of the resolution.
macro_rules! module {
    ([$($other:ident),+] $($name:ident: $format:ident => $view:ident;)+) => {
        $(
            #[pyfunction]
            fn $name(profile: &str, text: &str, path: &str) -> PyResult<String> {
                resolved(profile, TextFormat::$format, text, path, &[], View::$view)
            }
        )+

        #[pymodule]
        fn _core(module: &Bound<'_, PyModule>) -> PyResult<()> {
            $(module.add_function(wrap_pyfunction!($other, module)?)?;)+
            $(module.add_function(wrap_pyfunction!($name, module)?)?;)+
            Ok(())
        }
    };
}

module! {
    [abi_version, resolve_toml_with_cli_json, catalog_json, profile_defaults_json, apply_edit]
    resolve_ini: Ini => Lines;
    resolve_ini_fields_json: Ini => Values;
    resolve_ini_detailed_json: Ini => Detailed;
    resolve_toml: Toml => Lines;
    resolve_toml_fields_json: Toml => Values;
    resolve_toml_detailed_json: Toml => Detailed;
    resolve_json_fields_json: Json => Values;
    resolve_lineb_ini_fields_json: LinebIni => LinebValues;
    resolve_lineb_sections_json: LinebSections => LinebValues;
}
