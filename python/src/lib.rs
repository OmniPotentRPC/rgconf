// Copyright 2023--present rgconf developers

use pyo3::prelude::*;
use rgconf::{ConfigLayer, Profile, Resolver};

#[pyfunction]
fn abi_version() -> u32 {
    rgconf::ABI_VERSION
}

fn no_nul<'a>(what: &str, value: &'a str) -> PyResult<&'a str> {
    if value.as_bytes().contains(&0) {
        Err(pyo3::exceptions::PyValueError::new_err(format!(
            "{what} contains an interior NUL byte"
        )))
    } else {
        Ok(value)
    }
}

fn resolution(profile: &str, text: &str, path: &str) -> PyResult<rgconf::Resolution> {
    let profile = no_nul("profile", profile)?;
    let text = no_nul("text", text)?;
    let path = no_nul("path", path)?;
    let profile = Profile::parse(profile)
        .map_err(|err| pyo3::exceptions::PyValueError::new_err(err.to_string()))?;
    let mut resolver = Resolver::new(profile);
    if !text.is_empty() {
        resolver
            .merge_ini(ConfigLayer::JobConfigFile, text, path)
            .map_err(|err| pyo3::exceptions::PyValueError::new_err(err.to_string()))?;
    }
    let resolution = resolver
        .resolve()
        .map_err(|err| pyo3::exceptions::PyValueError::new_err(err.to_string()))?;
    Ok(resolution)
}

fn resolution_toml(profile: &str, text: &str, path: &str) -> PyResult<rgconf::Resolution> {
    let profile = no_nul("profile", profile)?;
    let text = no_nul("text", text)?;
    let path = no_nul("path", path)?;
    let profile = Profile::parse(profile)
        .map_err(|err| pyo3::exceptions::PyValueError::new_err(err.to_string()))?;
    let mut resolver = Resolver::new(profile);
    if !text.is_empty() {
        resolver
            .merge_toml(ConfigLayer::JobConfigFile, text, path)
            .map_err(|err| pyo3::exceptions::PyValueError::new_err(err.to_string()))?;
    }
    resolver
        .resolve()
        .map_err(|err| pyo3::exceptions::PyValueError::new_err(err.to_string()))
}

#[pyfunction]
fn resolve_ini(profile: &str, text: &str, path: &str) -> PyResult<String> {
    Ok(resolution(profile, text, path)?.to_string())
}

#[pyfunction]
fn resolve_ini_fields_json(profile: &str, text: &str, path: &str) -> PyResult<String> {
    Ok(resolution(profile, text, path)?.values_json().to_string())
}

#[pyfunction]
fn resolve_ini_detailed_json(profile: &str, text: &str, path: &str) -> PyResult<String> {
    Ok(resolution(profile, text, path)?.detailed_json().to_string())
}

#[pyfunction]
fn resolve_toml(profile: &str, text: &str, path: &str) -> PyResult<String> {
    Ok(resolution_toml(profile, text, path)?.to_string())
}

#[pyfunction]
fn resolve_toml_fields_json(profile: &str, text: &str, path: &str) -> PyResult<String> {
    Ok(resolution_toml(profile, text, path)?
        .values_json()
        .to_string())
}

#[pyfunction]
fn resolve_toml_detailed_json(profile: &str, text: &str, path: &str) -> PyResult<String> {
    Ok(resolution_toml(profile, text, path)?
        .detailed_json()
        .to_string())
}

#[pyfunction]
fn resolve_toml_with_cli_json(
    profile: &str,
    text: &str,
    argv: Vec<String>,
    path: &str,
) -> PyResult<String> {
    let profile = no_nul("profile", profile)?;
    let text = no_nul("text", text)?;
    let path = no_nul("path", path)?;
    for arg in &argv {
        no_nul("argv", arg)?;
    }
    let profile = Profile::parse(profile)
        .map_err(|err| pyo3::exceptions::PyValueError::new_err(err.to_string()))?;
    let mut resolver = Resolver::new(profile);
    if !text.is_empty() {
        resolver
            .merge_toml(ConfigLayer::JobConfigFile, text, path)
            .map_err(|err| pyo3::exceptions::PyValueError::new_err(err.to_string()))?;
    }
    if !argv.is_empty() {
        resolver
            .merge_args(&argv)
            .map_err(|err| pyo3::exceptions::PyValueError::new_err(err.to_string()))?;
    }
    let res = resolver
        .resolve()
        .map_err(|err| pyo3::exceptions::PyValueError::new_err(err.to_string()))?;
    Ok(res.detailed_json().to_string())
}

#[pyfunction]
fn resolve_json_fields_json(profile: &str, text: &str, path: &str) -> PyResult<String> {
    let profile = no_nul("profile", profile)?;
    let text = no_nul("text", text)?;
    let path = no_nul("path", path)?;
    let profile = Profile::parse(profile)
        .map_err(|err| pyo3::exceptions::PyValueError::new_err(err.to_string()))?;
    let mut resolver = Resolver::new(profile);
    if !text.is_empty() {
        resolver
            .merge_json(ConfigLayer::JobConfigFile, text, path)
            .map_err(|err| pyo3::exceptions::PyValueError::new_err(err.to_string()))?;
    }
    let res = resolver
        .resolve()
        .map_err(|err| pyo3::exceptions::PyValueError::new_err(err.to_string()))?;
    Ok(res.values_json().to_string())
}

#[pyfunction]
fn catalog_json() -> PyResult<String> {
    let cat = rgconf::catalog::catalog()
        .map_err(|err| pyo3::exceptions::PyValueError::new_err(err.to_string()))?;
    Ok(cat.to_json().to_string())
}

#[pyfunction]
fn profile_defaults_json(profile: &str) -> PyResult<String> {
    let profile = no_nul("profile", profile)?;
    let profile = Profile::parse(profile)
        .map_err(|err| pyo3::exceptions::PyValueError::new_err(err.to_string()))?;
    let res = Resolver::new(profile)
        .resolve()
        .map_err(|err| pyo3::exceptions::PyValueError::new_err(err.to_string()))?;
    Ok(res.values_json().to_string())
}

#[pyfunction]
fn resolve_lineb_ini_fields_json(profile: &str, text: &str, path: &str) -> PyResult<String> {
    let profile = no_nul("profile", profile)?;
    let text = no_nul("text", text)?;
    let path = no_nul("path", path)?;
    let resolve = || -> Result<rgconf::Resolution, rgconf::Error> {
        let mut resolver = Resolver::new(Profile::parse(profile)?);
        resolver.merge_assignments(
            ConfigLayer::JobConfigFile,
            rgconf::input::parse_lineb_ini(text, path)?,
        )?;
        resolver.resolve()
    };
    Ok(resolve()
        .map_err(|err| pyo3::exceptions::PyValueError::new_err(err.to_string()))?
        .lineb_values_json()
        .to_string())
}

#[pymodule]
fn _core(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(abi_version, module)?)?;
    module.add_function(wrap_pyfunction!(resolve_ini, module)?)?;
    module.add_function(wrap_pyfunction!(resolve_ini_fields_json, module)?)?;
    module.add_function(wrap_pyfunction!(resolve_ini_detailed_json, module)?)?;
    module.add_function(wrap_pyfunction!(resolve_toml, module)?)?;
    module.add_function(wrap_pyfunction!(resolve_toml_fields_json, module)?)?;
    module.add_function(wrap_pyfunction!(resolve_toml_detailed_json, module)?)?;
    module.add_function(wrap_pyfunction!(resolve_toml_with_cli_json, module)?)?;
    module.add_function(wrap_pyfunction!(resolve_json_fields_json, module)?)?;
    module.add_function(wrap_pyfunction!(catalog_json, module)?)?;
    module.add_function(wrap_pyfunction!(profile_defaults_json, module)?)?;
    module.add_function(wrap_pyfunction!(resolve_lineb_ini_fields_json, module)?)?;
    Ok(())
}
