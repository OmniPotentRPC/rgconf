// Copyright 2023--present rgconf developers

use rgconf::{apply_edit, ConfigLayer, EditOrigin, ParamValue, Profile, Resolver};
use std::cell::RefCell;
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int};
use std::panic::{catch_unwind, AssertUnwindSafe};

thread_local! {
    static LAST_ERROR: RefCell<CString> = RefCell::new(match CString::new("") {
        Ok(value) => value,
        Err(_) => unreachable_empty(),
    });
}

fn unreachable_empty() -> CString {
    CString::new("").expect("empty C string")
}

const MAX_CLI_ARGS: usize = 4096;

fn set_error(text: &str) {
    let cleaned = text.replace('\0', " ");
    let value = match CString::new(cleaned) {
        Ok(value) => value,
        Err(_) => CString::new("rgconf error").expect("ascii error"),
    };
    LAST_ERROR.with(|slot| *slot.borrow_mut() = value);
}

fn clear_error() {
    set_error("");
}

fn c_str<'a>(ptr: *const c_char, what: &str) -> Result<&'a str, String> {
    if ptr.is_null() {
        return Err(format!("{what} is null"));
    }
    unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .map_err(|_| format!("{what} is not utf-8"))
}

fn export_text(text: String) -> *mut c_char {
    match CString::new(text) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

#[cfg(test)]
fn pack_abi(major: u32, minor: u32, patch: u32) -> u32 {
    (major << 16) | (minor << 8) | patch
}

#[no_mangle]
pub extern "C" fn rgconf_abi_version() -> u32 {
    rgconf::ABI_VERSION
}

#[no_mangle]
pub extern "C" fn rgconf_last_error() -> *const c_char {
    let caught = catch_unwind(AssertUnwindSafe(|| {
        LAST_ERROR.with(|slot| slot.borrow().as_ptr())
    }));
    match caught {
        Ok(ptr) => ptr,
        Err(_) => std::ptr::null(),
    }
}

#[no_mangle]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn rgconf_free(ptr: *mut c_char) {
    if ptr.is_null() {
        return;
    }
    unsafe {
        drop(CString::from_raw(ptr));
    }
}

#[no_mangle]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn rgconf_resolve_ini(
    profile: *const c_char,
    text: *const c_char,
    path: *const c_char,
    out_text: *mut *mut c_char,
) -> c_int {
    resolve_ini_output(profile, text, path, out_text, ResolutionFormat::Ini)
}

#[no_mangle]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn rgconf_resolve_ini_fields_json(
    profile: *const c_char,
    text: *const c_char,
    path: *const c_char,
    out_text: *mut *mut c_char,
) -> c_int {
    resolve_ini_output(profile, text, path, out_text, ResolutionFormat::IniFields)
}

#[no_mangle]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn rgconf_resolve_ini_detailed_json(
    profile: *const c_char,
    text: *const c_char,
    path: *const c_char,
    out_text: *mut *mut c_char,
) -> c_int {
    resolve_ini_output(profile, text, path, out_text, ResolutionFormat::IniDetailed)
}

#[no_mangle]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn rgconf_resolve_toml(
    profile: *const c_char,
    text: *const c_char,
    path: *const c_char,
    out_text: *mut *mut c_char,
) -> c_int {
    resolve_ini_output(profile, text, path, out_text, ResolutionFormat::Toml)
}

#[no_mangle]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn rgconf_resolve_toml_fields_json(
    profile: *const c_char,
    text: *const c_char,
    path: *const c_char,
    out_text: *mut *mut c_char,
) -> c_int {
    resolve_ini_output(profile, text, path, out_text, ResolutionFormat::TomlFields)
}

#[no_mangle]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn rgconf_resolve_toml_detailed_json(
    profile: *const c_char,
    text: *const c_char,
    path: *const c_char,
    out_text: *mut *mut c_char,
) -> c_int {
    resolve_ini_output(
        profile,
        text,
        path,
        out_text,
        ResolutionFormat::TomlDetailed,
    )
}

#[no_mangle]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn rgconf_resolve_json_fields_json(
    profile: *const c_char,
    text: *const c_char,
    path: *const c_char,
    out_text: *mut *mut c_char,
) -> c_int {
    resolve_ini_output(profile, text, path, out_text, ResolutionFormat::JsonFields)
}

#[no_mangle]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn rgconf_resolve_toml_with_cli_json(
    profile: *const c_char,
    toml_text: *const c_char,
    path: *const c_char,
    argc: c_int,
    argv: *const *const c_char,
    out_text: *mut *mut c_char,
) -> c_int {
    let result = catch_unwind(AssertUnwindSafe(|| {
        if out_text.is_null() {
            return Err("out_text is null".to_string());
        }
        unsafe {
            *out_text = std::ptr::null_mut();
        }
        let profile = Profile::parse(c_str(profile, "profile")?).map_err(|err| err.to_string())?;
        let text = if toml_text.is_null() {
            ""
        } else {
            c_str(toml_text, "toml_text")?
        };
        let path = if path.is_null() {
            "config.toml"
        } else {
            c_str(path, "path")?
        };
        if argc < 0 {
            return Err("argc must be non-negative".to_string());
        }
        let count = argc as usize;
        if count > MAX_CLI_ARGS {
            return Err(format!("argc exceeds {MAX_CLI_ARGS}"));
        }
        if count > 0 && argv.is_null() {
            return Err("argv is null".to_string());
        }
        let mut args = Vec::with_capacity(count);
        for i in 0..count {
            let ptr = unsafe { *argv.add(i) };
            args.push(c_str(ptr, "argv[i]")?.to_string());
        }
        let mut resolver = Resolver::new(profile);
        if !text.is_empty() {
            resolver
                .merge_toml(ConfigLayer::JobConfigFile, text, path)
                .map_err(|err| err.to_string())?;
        }
        if !args.is_empty() {
            resolver.merge_args(&args).map_err(|err| err.to_string())?;
        }
        let resolution = resolver.resolve().map_err(|err| err.to_string())?;
        Ok(resolution.detailed_json().to_string())
    }));
    export_result(result, out_text)
}

#[no_mangle]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn rgconf_catalog_json(out_text: *mut *mut c_char) -> c_int {
    let result = catch_unwind(AssertUnwindSafe(|| {
        if out_text.is_null() {
            return Err("out_text is null".to_string());
        }
        unsafe {
            *out_text = std::ptr::null_mut();
        }
        let cat = rgconf::catalog::catalog().map_err(|err| err.to_string())?;
        Ok(cat.to_json().to_string())
    }));
    export_result(result, out_text)
}

#[no_mangle]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn rgconf_profile_defaults_json(
    profile: *const c_char,
    out_text: *mut *mut c_char,
) -> c_int {
    let result = catch_unwind(AssertUnwindSafe(|| {
        if out_text.is_null() {
            return Err("out_text is null".to_string());
        }
        unsafe {
            *out_text = std::ptr::null_mut();
        }
        let profile = Profile::parse(c_str(profile, "profile")?).map_err(|err| err.to_string())?;
        let resolution = Resolver::new(profile)
            .resolve()
            .map_err(|err| err.to_string())?;
        Ok(resolution.values_json().to_string())
    }));
    export_result(result, out_text)
}

enum ResolutionFormat {
    Ini,
    IniFields,
    IniDetailed,
    Toml,
    TomlFields,
    TomlDetailed,
    JsonFields,
    LinebSections,
    LinebIni,
}

#[no_mangle]
pub extern "C" fn rgconf_resolve_lineb_sections_json(
    profile: *const c_char,
    text: *const c_char,
    path: *const c_char,
    out_text: *mut *mut c_char,
) -> c_int {
    resolve_ini_output(
        profile,
        text,
        path,
        out_text,
        ResolutionFormat::LinebSections,
    )
}

#[no_mangle]
pub extern "C" fn rgconf_resolve_lineb_ini_fields_json(
    profile: *const c_char,
    text: *const c_char,
    path: *const c_char,
    out_text: *mut *mut c_char,
) -> c_int {
    resolve_ini_output(profile, text, path, out_text, ResolutionFormat::LinebIni)
}

#[allow(clippy::not_unsafe_ptr_arg_deref)]
fn resolve_ini_output(
    profile: *const c_char,
    text: *const c_char,
    path: *const c_char,
    out_text: *mut *mut c_char,
    format: ResolutionFormat,
) -> c_int {
    let result = catch_unwind(AssertUnwindSafe(|| {
        if out_text.is_null() {
            return Err("out_text is null".to_string());
        }
        unsafe {
            *out_text = std::ptr::null_mut();
        }
        let profile = Profile::parse(c_str(profile, "profile")?).map_err(|err| err.to_string())?;
        let text = c_str(text, "text")?;
        let path = c_str(path, "path")?;
        let mut resolver = Resolver::new(profile);
        if matches!(
            format,
            ResolutionFormat::LinebIni | ResolutionFormat::LinebSections
        ) {
            let parse = match format {
                ResolutionFormat::LinebIni => rgconf::input::parse_lineb_ini,
                _ => rgconf::input::parse_lineb_sections,
            };
            let hits = parse(text, path).map_err(|err| err.to_string())?;
            resolver
                .merge_assignments(ConfigLayer::JobConfigFile, hits)
                .map_err(|err| err.to_string())?;
        } else if matches!(
            format,
            ResolutionFormat::Toml | ResolutionFormat::TomlFields | ResolutionFormat::TomlDetailed
        ) {
            if !text.is_empty() {
                resolver
                    .merge_toml(ConfigLayer::JobConfigFile, text, path)
                    .map_err(|err| err.to_string())?;
            }
        } else if matches!(format, ResolutionFormat::JsonFields) {
            if !text.is_empty() {
                resolver
                    .merge_json(ConfigLayer::JobConfigFile, text, path)
                    .map_err(|err| err.to_string())?;
            }
        } else if !text.is_empty() {
            resolver
                .merge_ini(ConfigLayer::JobConfigFile, text, path)
                .map_err(|err| err.to_string())?;
        }
        let resolution = resolver.resolve().map_err(|err| err.to_string())?;
        Ok(match format {
            ResolutionFormat::Ini | ResolutionFormat::Toml => resolution.to_string(),
            ResolutionFormat::IniFields
            | ResolutionFormat::TomlFields
            | ResolutionFormat::JsonFields => resolution.values_json().to_string(),
            ResolutionFormat::IniDetailed | ResolutionFormat::TomlDetailed => {
                resolution.detailed_json().to_string()
            }
            ResolutionFormat::LinebIni | ResolutionFormat::LinebSections => {
                resolution.lineb_values_json().to_string()
            }
        })
    }));
    export_result(result, out_text)
}

fn fail_export(out_text: *mut *mut c_char, message: &str) -> c_int {
    if !out_text.is_null() {
        unsafe {
            *out_text = std::ptr::null_mut();
        }
    }
    set_error(message);
    1
}

fn export_result(
    result: Result<Result<String, String>, Box<dyn std::any::Any + Send>>,
    out_text: *mut *mut c_char,
) -> c_int {
    match result {
        Ok(Ok(body)) => {
            if out_text.is_null() {
                return fail_export(out_text, "out_text is null");
            }
            clear_error();
            let exported = export_text(body);
            if exported.is_null() {
                return fail_export(out_text, "export failed");
            }
            unsafe {
                *out_text = exported;
            }
            0
        }
        Ok(Err(err)) => fail_export(out_text, &err),
        Err(_) => fail_export(out_text, "rgconf panicked"),
    }
}

#[no_mangle]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn rgconf_apply_edit(
    profile: *const c_char,
    key: *const c_char,
    value: *const c_char,
    checkpoint: c_int,
    out_text: *mut *mut c_char,
) -> c_int {
    let result = catch_unwind(AssertUnwindSafe(|| {
        if out_text.is_null() {
            return Err("out_text is null".to_string());
        }
        unsafe {
            *out_text = std::ptr::null_mut();
        }
        let profile = Profile::parse(c_str(profile, "profile")?).map_err(|err| err.to_string())?;
        let key = c_str(key, "key")?;
        let value = c_str(value, "value")?;
        let origin = match checkpoint {
            0 => EditOrigin::LiveCall,
            1 => EditOrigin::CheckpointRestart,
            _ => return Err("checkpoint must be 0 or 1".to_string()),
        };
        let mut resolution = Resolver::new(profile)
            .resolve()
            .map_err(|err| err.to_string())?;
        let edit = apply_edit(
            &mut resolution,
            key,
            ParamValue::Text(value.to_string()),
            origin,
        )
        .map_err(|err| err.to_string())?;
        let actions = edit
            .actions
            .iter()
            .map(|action| action.name())
            .collect::<Vec<_>>()
            .join(",");
        Ok(format!("{} {} {}", edit.key, edit.next, actions))
    }));
    export_result(result, out_text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    fn c(text: &str) -> CString {
        CString::new(text).expect("ascii")
    }

    #[test]
    fn abi_version_matches_the_header_contract() {
        assert_eq!(rgconf_abi_version(), pack_abi(0, 2, 0));
    }

    #[test]
    fn resolve_ini_round_trip() {
        let profile = c("eonLegacyIni");
        let text = c("[Optimizer]\nconverged_force = 0.03\n");
        let path = c("client.ini");
        let mut out = std::ptr::null_mut();
        let code = rgconf_resolve_ini(profile.as_ptr(), text.as_ptr(), path.as_ptr(), &mut out);
        assert_eq!(
            code,
            0,
            "{}",
            unsafe { CStr::from_ptr(rgconf_last_error()) }.to_string_lossy()
        );
        let body = unsafe { CStr::from_ptr(out) }
            .to_string_lossy()
            .into_owned();
        assert!(body.contains("optimizer.convergence.forceToleranceEvPerAngstrom=0.03"));
        rgconf_free(out);
    }

    #[test]
    fn live_edit_of_a_restart_only_field_fails() {
        let profile = c("rgconfCanonical");
        let key = c("runtime.job");
        let value = c("saddleSearch");
        let mut out = std::ptr::null_mut();
        let code = rgconf_apply_edit(profile.as_ptr(), key.as_ptr(), value.as_ptr(), 0, &mut out);
        assert_eq!(code, 1);
        let err = unsafe { CStr::from_ptr(rgconf_last_error()) }
            .to_string_lossy()
            .into_owned();
        assert!(err.contains("restartOnly"), "{err}");
    }

    #[test]
    fn resolve_toml_with_cli_and_catalog_json_work() {
        let profile = c("gpridgeLegacyToml");
        let toml = c("[run]\nmax_iterations = 25\n[oracle]\npotential = \"lj\"\n");
        let path = c("gpr.toml");
        let arg0 = c("--max-iterations");
        let arg1 = c("77");
        let argv = [arg0.as_ptr(), arg1.as_ptr()];
        let mut out = std::ptr::null_mut();
        let code = rgconf_resolve_toml_with_cli_json(
            profile.as_ptr(),
            toml.as_ptr(),
            path.as_ptr(),
            argv.len() as c_int,
            argv.as_ptr(),
            &mut out,
        );
        assert_eq!(
            code,
            0,
            "{}",
            unsafe { CStr::from_ptr(rgconf_last_error()) }.to_string_lossy()
        );
        let body = unsafe { CStr::from_ptr(out) }
            .to_string_lossy()
            .into_owned();
        rgconf_free(out);
        let parsed: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(parsed["profile"], "gpridgeLegacyToml");
        assert_eq!(
            parsed["fields"]["band.convergence.maxIterations"]["value"],
            77
        );
        assert_eq!(
            parsed["fields"]["band.convergence.maxIterations"]["layer"],
            "cliFlag"
        );

        let mut cat_out = std::ptr::null_mut();
        assert_eq!(rgconf_catalog_json(&mut cat_out), 0);
        let cat_body = unsafe { CStr::from_ptr(cat_out) }
            .to_string_lossy()
            .into_owned();
        rgconf_free(cat_out);
        let cat_json: serde_json::Value = serde_json::from_str(&cat_body).unwrap();
        assert!(cat_json["paramCount"].as_u64().unwrap() > 100);

        let mut def_out = std::ptr::null_mut();
        assert_eq!(
            rgconf_profile_defaults_json(profile.as_ptr(), &mut def_out),
            0
        );
        let def_body = unsafe { CStr::from_ptr(def_out) }
            .to_string_lossy()
            .into_owned();
        rgconf_free(def_out);
        let def_json: serde_json::Value = serde_json::from_str(&def_body).unwrap();
        assert_eq!(def_json["band.convergence.maxIterations"], 200);
    }

    fn last_error() -> String {
        unsafe { CStr::from_ptr(rgconf_last_error()) }
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn failure_nulls_out_and_success_clears_last_error() {
        let text = c("[Optimizer]\nconverged_force = 0.03\n");
        let path = c("client.ini");
        let mut out: *mut c_char = std::ptr::without_provenance_mut(1);
        let code = rgconf_resolve_ini(std::ptr::null(), text.as_ptr(), path.as_ptr(), &mut out);
        assert_eq!(code, 1);
        assert!(out.is_null());
        assert!(last_error().contains("null"), "{}", last_error());

        let profile = c("eonLegacyIni");
        let code = rgconf_resolve_ini(profile.as_ptr(), text.as_ptr(), path.as_ptr(), &mut out);
        assert_eq!(code, 0, "{}", last_error());
        assert!(!out.is_null());
        assert_eq!(last_error(), "");
        rgconf_free(out);
        rgconf_free(std::ptr::null_mut());
        assert_eq!(last_error(), "");
    }

    #[test]
    fn cli_argc_is_bounded_and_null_argv_is_rejected() {
        let profile = c("gpridgeLegacyToml");
        let toml = c("");
        let path = c("gpr.toml");
        let mut out: *mut c_char = std::ptr::without_provenance_mut(1);
        let code = rgconf_resolve_toml_with_cli_json(
            profile.as_ptr(),
            toml.as_ptr(),
            path.as_ptr(),
            -1,
            std::ptr::null(),
            &mut out,
        );
        assert_eq!(code, 1);
        assert!(out.is_null());
        assert!(last_error().contains("non-negative"), "{}", last_error());

        let mut out: *mut c_char = std::ptr::without_provenance_mut(1);
        let code = rgconf_resolve_toml_with_cli_json(
            profile.as_ptr(),
            toml.as_ptr(),
            path.as_ptr(),
            1,
            std::ptr::null(),
            &mut out,
        );
        assert_eq!(code, 1);
        assert!(out.is_null());
        assert!(last_error().contains("argv is null"), "{}", last_error());

        let mut out: *mut c_char = std::ptr::without_provenance_mut(1);
        let code = rgconf_resolve_toml_with_cli_json(
            profile.as_ptr(),
            toml.as_ptr(),
            path.as_ptr(),
            (MAX_CLI_ARGS as c_int) + 1,
            std::ptr::null(),
            &mut out,
        );
        assert_eq!(code, 1);
        assert!(out.is_null());
        assert!(last_error().contains("4096"), "{}", last_error());

        let code = rgconf_resolve_toml_with_cli_json(
            profile.as_ptr(),
            toml.as_ptr(),
            path.as_ptr(),
            0,
            std::ptr::null(),
            &mut out,
        );
        assert_eq!(code, 0, "{}", last_error());
        assert_eq!(last_error(), "");
        rgconf_free(out);
    }

    #[test]
    fn checkpoint_is_only_zero_or_one_and_text_tokens_stay_literal() {
        let profile = c("rgconfCanonical");
        let job = c("runtime.job");
        let saddle = c("saddleSearch");
        let mut out: *mut c_char = std::ptr::without_provenance_mut(1);
        let code = rgconf_apply_edit(profile.as_ptr(), job.as_ptr(), saddle.as_ptr(), 2, &mut out);
        assert_eq!(code, 1);
        assert!(out.is_null());
        assert!(last_error().contains("checkpoint"), "{}", last_error());

        let code = rgconf_apply_edit(profile.as_ptr(), job.as_ptr(), saddle.as_ptr(), 1, &mut out);
        assert_eq!(code, 0, "{}", last_error());
        let body = unsafe { CStr::from_ptr(out) }
            .to_string_lossy()
            .into_owned();
        assert!(body.contains("runtime.job saddleSearch"), "{body}");
        rgconf_free(out);
        assert_eq!(last_error(), "");

        let key = c("runtime.cellText");
        let value = c("0005");
        let code = rgconf_apply_edit(profile.as_ptr(), key.as_ptr(), value.as_ptr(), 1, &mut out);
        assert_eq!(code, 0, "{}", last_error());
        let body = unsafe { CStr::from_ptr(out) }
            .to_string_lossy()
            .into_owned();
        assert!(body.contains("runtime.cellText 0005 "), "{body}");
        rgconf_free(out);
    }

    #[test]
    fn export_failure_is_not_success() {
        let mut out: *mut c_char = std::ptr::without_provenance_mut(1);
        let code = export_result(Ok(Ok("has\0nul".to_string())), &mut out);
        assert_eq!(code, 1);
        assert!(out.is_null());
        assert!(last_error().contains("export failed"), "{}", last_error());
    }
}
