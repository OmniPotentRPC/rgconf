// Copyright 2023--present rgconf developers

//! Rules for `serve`, as `rgconf.capnp` states them on `ServeConfig`.

use super::located;
use crate::error::Error;
use crate::resolve::{is_user, ResolvedField};
use crate::value::ParamValue;
use std::collections::BTreeMap;

pub(super) fn check(fields: &BTreeMap<String, ResolvedField>) -> Result<(), Error> {
    let given = |key: &str| fields.get(key).filter(|field| is_user(field.status));
    if let Some(port) = given("serve.controlPort") {
        if port.value != ParamValue::Uint(0) {
            return Err(located(
                port,
                "a run is steered over a Unix socket only; set serve.controlUnixSocket",
            ));
        }
    }
    if let Some(socket) = given("serve.controlUnixSocket") {
        let path = socket.value.to_string();
        // Whoever steers a run does so from another directory.
        if !path.is_empty() && !path.starts_with('/') {
            return Err(located(socket, format!("`{path}` is not an absolute path")));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::input::ConfigLayer;
    use crate::resolve::{Profile, Resolver};

    fn resolve(text: &str) -> Result<String, String> {
        let mut resolver = Resolver::new(Profile::RgconfCanonical);
        resolver
            .merge_toml(ConfigLayer::JobConfigFile, text, "job.toml")
            .map_err(|err| err.to_string())?;
        let resolution = resolver.resolve().map_err(|err| err.to_string())?;
        let socket = resolution.require("serve.controlUnixSocket");
        Ok(socket.map_err(|err| err.to_string())?.value.to_string())
    }

    #[test]
    fn a_control_port_is_refused_and_a_socket_is_not() {
        assert_eq!(
            resolve("[serve]\ncontrolPort = 5000\n").expect_err("a port"),
            "job.toml:2:1: serve.controlPort: a run is steered over a Unix socket only; \
             set serve.controlUnixSocket"
        );
        let socket = "[serve]\ncontrolPort = 0\ncontrolUnixSocket = \"/run/user/1000/run.sock\"\n";
        assert_eq!(
            resolve(socket).expect("a socket"),
            "/run/user/1000/run.sock"
        );
        assert_eq!(
            resolve("[serve]\ncontrolUnixSocket = \"\"\n").expect("no socket"),
            ""
        );
    }

    #[test]
    fn a_socket_has_an_absolute_path() {
        assert_eq!(
            resolve("[serve]\ncontrolUnixSocket = \"run.sock\"\n").expect_err("a relative path"),
            "job.toml:2:1: serve.controlUnixSocket: `run.sock` is not an absolute path"
        );
    }
}
