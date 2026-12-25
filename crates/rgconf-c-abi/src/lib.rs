// Copyright 2023--present rgconf developers

use rgconf::{
    apply_edit, resolve_text, EditOrigin, Error, ParamValue, Profile, Resolution, Resolver,
    TextFormat, View,
};
use std::cell::RefCell;
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int};
use std::panic::{catch_unwind, AssertUnwindSafe};

thread_local! {
    static LAST_ERROR: RefCell<CString> = RefCell::default();
}

const MAX_CLI_ARGS: usize = 4096;

fn set_error(text: &str) {
    let cleaned = text.replace('\0', " ");
    let value = CString::new(cleaned).unwrap_or_else(|_| c"rgconf error".to_owned());
    LAST_ERROR.with(|slot| *slot.borrow_mut() = value);
}

fn clear_error() {
    set_error("");
}

fn c_str<'a>(ptr: *const c_char, what: &str) -> Result<&'a str, Error> {
    if ptr.is_null() {
        return Err(Error::message(format!("{what} is null")));
    }
    unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .map_err(|_| Error::message(format!("{what} is not utf-8")))
}

/// As [`c_str`], with `absent` for a pointer that may be null.
fn c_str_or<'a>(ptr: *const c_char, what: &str, absent: &'a str) -> Result<&'a str, Error> {
    if ptr.is_null() {
        Ok(absent)
    } else {
        c_str(ptr, what)
    }
}

/// The arguments of a command line, as `main` has them.
fn c_args(argc: c_int, argv: *const *const c_char) -> Result<Vec<String>, Error> {
    let count = usize::try_from(argc).map_err(|_| Error::message("argc must be non-negative"))?;
    if count > MAX_CLI_ARGS {
        return Err(Error::message(format!("argc exceeds {MAX_CLI_ARGS}")));
    }
    if count > 0 && argv.is_null() {
        return Err(Error::message("argv is null"));
    }
    (0..count)
        .map(|index| Ok(c_str(unsafe { *argv.add(index) }, "argv[i]")?.to_string()))
        .collect()
}

/// The parameters of a profile, before a file or a flag changes them.
fn defaults(profile: *const c_char) -> Result<Resolution, Error> {
    Resolver::new(Profile::parse(c_str(profile, "profile")?)?).resolve()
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

/// Defines the functions that resolve one text: how it is written, and what the caller
/// gets of the resolution.
macro_rules! resolve_functions {
    ($($name:ident: $format:ident => $view:ident;)+) => {$(
        #[no_mangle]
        #[allow(clippy::not_unsafe_ptr_arg_deref)]
        pub extern "C" fn $name(
            profile: *const c_char,
            text: *const c_char,
            path: *const c_char,
            out_text: *mut *mut c_char,
        ) -> c_int {
            export(out_text, || {
                let profile = c_str(profile, "profile")?;
                let text = c_str(text, "text")?;
                let path = c_str(path, "path")?;
                let found = resolve_text(profile, TextFormat::$format, text, path, &[])?;
                Ok(found.show(View::$view))
            })
        }
    )+};
}

resolve_functions! {
    rgconf_resolve_ini: Ini => Lines;
    rgconf_resolve_ini_fields_json: Ini => Values;
    rgconf_resolve_ini_detailed_json: Ini => Detailed;
    rgconf_resolve_toml: Toml => Lines;
    rgconf_resolve_toml_fields_json: Toml => Values;
    rgconf_resolve_toml_detailed_json: Toml => Detailed;
    rgconf_resolve_json_fields_json: Json => Values;
    rgconf_resolve_lineb_sections_json: LinebSections => LinebValues;
    rgconf_resolve_lineb_ini_fields_json: LinebIni => LinebValues;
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
    export(out_text, || {
        let profile = c_str(profile, "profile")?;
        let text = c_str_or(toml_text, "toml_text", "")?;
        let path = c_str_or(path, "path", "config.toml")?;
        let args = c_args(argc, argv)?;
        let found = resolve_text(profile, TextFormat::Toml, text, path, &args)?;
        Ok(found.show(View::Detailed))
    })
}

#[no_mangle]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn rgconf_catalog_json(out_text: *mut *mut c_char) -> c_int {
    export(out_text, || {
        Ok(rgconf::catalog::catalog()?.to_json().to_string())
    })
}

#[no_mangle]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn rgconf_profile_defaults_json(
    profile: *const c_char,
    out_text: *mut *mut c_char,
) -> c_int {
    export(out_text, || Ok(defaults(profile)?.show(View::Values)))
}

/// Runs `body` for a C function: 0 with the text of `body` in `out_text`, or 1 with
/// NULL there and the reason in `rgconf_last_error`.
fn export(out_text: *mut *mut c_char, body: impl FnOnce() -> Result<String, Error>) -> c_int {
    let result = catch_unwind(AssertUnwindSafe(|| {
        if out_text.is_null() {
            return Err("out_text is null".to_string());
        }
        unsafe {
            *out_text = std::ptr::null_mut();
        }
        body().map_err(|err| err.to_string())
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
    export(out_text, || {
        let mut resolution = defaults(profile)?;
        let key = c_str(key, "key")?;
        let value = ParamValue::Text(c_str(value, "value")?.to_string());
        let origin = match checkpoint {
            0 => EditOrigin::LiveCall,
            1 => EditOrigin::CheckpointRestart,
            _ => return Err(Error::message("checkpoint must be 0 or 1")),
        };
        let edit = apply_edit(&mut resolution, key, value, origin)?;
        let actions: Vec<&str> = edit.actions.iter().map(|action| action.name()).collect();
        Ok(format!("{} {} {}", edit.key, edit.next, actions.join(",")))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;
    use std::ptr::{null, null_mut, without_provenance_mut};

    fn c(text: &str) -> CString {
        CString::new(text).expect("ascii")
    }

    fn read(ptr: *const c_char) -> String {
        unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned()
    }

    fn last_error() -> String {
        read(rgconf_last_error())
    }

    /// The text of a call that succeeds.
    fn exported(call: impl FnOnce(*mut *mut c_char) -> c_int) -> String {
        let mut out = null_mut();
        let code = call(&mut out);
        assert_eq!(code, 0, "{}", last_error());
        assert!(!out.is_null());
        assert_eq!(last_error(), "");
        let body = read(out);
        rgconf_free(out);
        body
    }

    /// The reason of a call that fails. It leaves no text, whatever `out` was before.
    fn refused(call: impl FnOnce(*mut *mut c_char) -> c_int) -> String {
        let mut out = without_provenance_mut(1);
        assert_eq!(call(&mut out), 1);
        assert!(out.is_null());
        last_error()
    }

    fn json(call: impl FnOnce(*mut *mut c_char) -> c_int) -> serde_json::Value {
        serde_json::from_str(&exported(call)).unwrap()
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
        let body =
            exported(|out| rgconf_resolve_ini(profile.as_ptr(), text.as_ptr(), path.as_ptr(), out));
        assert!(body.contains("optimizer.convergence.forceToleranceEvPerAngstrom=0.03"));
    }

    #[test]
    fn live_edit_of_a_restart_only_field_fails() {
        let profile = c("rgconfCanonical");
        let key = c("runtime.job");
        let value = c("saddleSearch");
        let err = refused(|out| {
            rgconf_apply_edit(profile.as_ptr(), key.as_ptr(), value.as_ptr(), 0, out)
        });
        assert!(err.contains("restartOnly"), "{err}");
    }

    #[test]
    fn resolve_toml_with_cli_and_catalog_json_work() {
        let profile = c("gpridgeLegacyToml");
        let toml = c("[run]\nmax_iterations = 25\n[oracle]\npotential = \"lj\"\n");
        let path = c("gpr.toml");
        let args = [c("--max-iterations"), c("77")];
        let argv = args.each_ref().map(|arg| arg.as_ptr());
        let parsed = json(|out| {
            rgconf_resolve_toml_with_cli_json(
                profile.as_ptr(),
                toml.as_ptr(),
                path.as_ptr(),
                argv.len() as c_int,
                argv.as_ptr(),
                out,
            )
        });
        assert_eq!(parsed["profile"], "gpridgeLegacyToml");
        let field = &parsed["fields"]["band.convergence.maxIterations"];
        assert_eq!(field["value"], 77);
        assert_eq!(field["layer"], "cliFlag");

        // A function of the C ABI is no `FnOnce`, so it needs the closure around it.
        let catalog = json(|out: *mut *mut c_char| rgconf_catalog_json(out));
        assert!(catalog["paramCount"].as_u64().unwrap() > 100);

        let defaults = json(|out| rgconf_profile_defaults_json(profile.as_ptr(), out));
        assert_eq!(defaults["band.convergence.maxIterations"], 200);
    }

    #[test]
    fn failure_nulls_out_and_success_clears_last_error() {
        let text = c("[Optimizer]\nconverged_force = 0.03\n");
        let path = c("client.ini");
        let err = refused(|out| rgconf_resolve_ini(null(), text.as_ptr(), path.as_ptr(), out));
        assert!(err.contains("null"), "{err}");

        // `exported` checks that the call clears the error.
        let profile = c("eonLegacyIni");
        exported(|out| rgconf_resolve_ini(profile.as_ptr(), text.as_ptr(), path.as_ptr(), out));
        rgconf_free(null_mut());
        assert_eq!(last_error(), "");
    }

    #[test]
    fn cli_argc_is_bounded_and_null_argv_is_rejected() {
        let profile = c("gpridgeLegacyToml");
        let toml = c("");
        let path = c("gpr.toml");
        let resolve = |argc, out| {
            let (profile, toml, path) = (profile.as_ptr(), toml.as_ptr(), path.as_ptr());
            rgconf_resolve_toml_with_cli_json(profile, toml, path, argc, null(), out)
        };
        for (argc, reason) in [
            (-1, "non-negative"),
            (1, "argv is null"),
            (MAX_CLI_ARGS as c_int + 1, "4096"),
        ] {
            let err = refused(|out| resolve(argc, out));
            assert!(err.contains(reason), "{argc}: {err}");
        }
        exported(|out| resolve(0, out));
    }

    #[test]
    fn checkpoint_is_only_zero_or_one_and_text_tokens_stay_literal() {
        let profile = c("rgconfCanonical");
        let edit = |key: &str, value: &str, checkpoint, out| {
            let (key, value) = (c(key), c(value));
            rgconf_apply_edit(
                profile.as_ptr(),
                key.as_ptr(),
                value.as_ptr(),
                checkpoint,
                out,
            )
        };
        let err = refused(|out| edit("runtime.job", "saddleSearch", 2, out));
        assert!(err.contains("checkpoint"), "{err}");
        let body = exported(|out| edit("runtime.job", "saddleSearch", 1, out));
        assert!(body.contains("runtime.job saddleSearch"), "{body}");
        let body = exported(|out| edit("runtime.cellText", "0005", 1, out));
        assert!(body.contains("runtime.cellText 0005 "), "{body}");
    }

    #[test]
    fn export_failure_is_not_success() {
        let err = refused(|out| export_result(Ok(Ok("has\0nul".to_string())), out));
        assert!(err.contains("export failed"), "{err}");
    }
}
