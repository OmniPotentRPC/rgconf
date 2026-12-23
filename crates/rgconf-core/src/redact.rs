// Copyright 2023--present rgconf developers

/// What stands for the value of a secret wherever a value is shown or stored.
pub(crate) const REDACTED: &str = "redacted";

const SECRET_SEGMENTS: &[&str] = &[
    "TOKEN",
    "SECRET",
    "PASSWORD",
    "PASSWD",
    "PASSPHRASE",
    "CREDENTIAL",
    "APIKEY",
];
const KEY_QUALIFIERS: &[&str] = &[
    "API",
    "ACCESS",
    "SECRET",
    "PRIVATE",
    "AUTH",
    "CREDENTIAL",
    "PASSWD",
    "TOKEN",
    "AWS",
    "SSH",
];
const KEEP_PREFIXES: &[&str] = &[
    "RGCONF_",
    "RGPKGS_",
    "RGPOT_",
    "OMP_",
    "MKL_",
    "OPENBLAS_",
    "CUDA_",
    "SLURM_",
];

/// Keep stack and scheduler variables. Replace secret values with `redacted`.
pub fn redact_env<I, K, V>(pairs: I) -> Vec<(String, String)>
where
    I: IntoIterator<Item = (K, V)>,
    K: AsRef<str>,
    V: AsRef<str>,
{
    let mut out = Vec::new();
    for (key, value) in pairs {
        let key = key.as_ref();
        if !kept(key) {
            continue;
        }
        let stored = if is_secret_key(key) {
            REDACTED.to_string()
        } else {
            value.as_ref().to_string()
        };
        out.push((key.to_string(), stored));
    }
    out
}

/// A command line with the values of secrets as `redacted`. A value is taken for a
/// secret by the name that it belongs to: in `NAME=VALUE`, `--name=VALUE`,
/// `--set NAME=VALUE` and `--name VALUE`.
pub fn redact_args<I>(args: I) -> Vec<String>
where
    I: IntoIterator,
    I::Item: AsRef<str>,
{
    let mut out = Vec::new();
    let mut value_is_secret = false;
    for arg in args {
        let arg = arg.as_ref();
        if value_is_secret && !arg.starts_with("--") {
            value_is_secret = false;
            out.push(REDACTED.to_string());
            continue;
        }
        value_is_secret = arg.starts_with('-') && !arg.contains('=') && is_secret_key(arg);
        out.push(redact_assignment(arg));
    }
    out
}

/// `NAME=VALUE` without the value of a secret. The value can be an assignment too,
/// as in `--set=NAME=VALUE`.
fn redact_assignment(arg: &str) -> String {
    match arg.split_once('=') {
        Some((name, _)) if is_secret_key(name) => format!("{name}={REDACTED}"),
        Some((name, value)) => format!("{name}={}", redact_assignment(value)),
        None => arg.to_string(),
    }
}

/// A credential name, matched on whole words so `SECRETARY` and `MONKEY` are
/// not secrets, while `api_key`, `db.password`, `authToken`, and `TOKEN_FILE`
/// are. A bare trailing `key` is a secret for underscore names (`RGCONF_KEY`)
/// and not for dotted parameters (`nwchem.set.key`) or in camel case
/// (`orbitalKey`).
pub fn is_secret_key(key: &str) -> bool {
    let segments: Vec<&str> = key
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|segment| !segment.is_empty())
        .collect();
    let words: Vec<String> = segments
        .iter()
        .flat_map(|segment| camel_words(segment))
        .map(str::to_ascii_uppercase)
        .collect();
    if words
        .iter()
        .any(|word| SECRET_SEGMENTS.contains(&word.as_str()))
    {
        return true;
    }
    let qualified = |at: Option<usize>| {
        at.and_then(|at| words.get(at))
            .is_some_and(|word| KEY_QUALIFIERS.contains(&word.as_str()))
    };
    let names_a_key = words.iter().enumerate().any(|(index, word)| {
        word == "KEY" && (qualified(index.checked_sub(1)) || qualified(Some(index + 1)))
    });
    let underscore_name = key
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_');
    names_a_key
        || (underscore_name || segments.len() == 1)
            && segments
                .last()
                .is_some_and(|segment| segment.eq_ignore_ascii_case("KEY"))
}

/// The words of a camel-case name: `apiKey` has `api` and `Key`, and `HTTPToken`
/// has `HTTP` and `Token`. The name has ASCII letters and digits only.
fn camel_words(name: &str) -> Vec<&str> {
    let bytes = name.as_bytes();
    let mut out = Vec::new();
    let mut start = 0;
    for at in 1..bytes.len() {
        let ends_a_word = !bytes[at - 1].is_ascii_uppercase();
        let starts_a_word = bytes.get(at + 1).is_some_and(u8::is_ascii_lowercase);
        if bytes[at].is_ascii_uppercase() && (ends_a_word || starts_a_word) {
            out.push(&name[start..at]);
            start = at;
        }
    }
    out.push(&name[start..]);
    out
}

/// True when a backtick-delimited span is itself a secret key. Callers use
/// this to drop neighboring values without hiding the key name.
pub fn text_names_secret(text: &str) -> bool {
    let mut parts = text.split('`');
    let _outside = parts.next();
    while let Some(inside) = parts.next() {
        if is_secret_key(inside) {
            return true;
        }
        let _outside = parts.next();
    }
    false
}

/// Keep secret key names and replace every other backtick span.
pub fn redact_secret_text(text: &str) -> String {
    if !text_names_secret(text) {
        return text.to_string();
    }
    let mut out = String::new();
    let mut parts = text.split('`');
    if let Some(first) = parts.next() {
        out.push_str(first);
    }
    while let Some(inside) = parts.next() {
        out.push('`');
        if is_secret_key(inside) {
            out.push_str(inside);
        } else {
            out.push_str(REDACTED);
        }
        out.push('`');
        if let Some(outside) = parts.next() {
            out.push_str(outside);
        }
    }
    out
}

fn kept(key: &str) -> bool {
    let folded = key.to_ascii_uppercase();
    KEEP_PREFIXES
        .iter()
        .any(|prefix| folded.starts_with(prefix))
        || is_secret_key(key)
}

#[cfg(test)]
mod tests {
    use super::{camel_words, is_secret_key, redact_args, redact_env};

    #[test]
    fn case_nested_and_inner_segments_are_redacted() {
        let kept = redact_env([
            ("PATH", "/usr/bin"),
            ("RGCONF_password", "hunter2"),
            ("RGCONF_API_KEY_ID", "AKIA"),
            ("auth.password", "db-secret"),
            ("RGCONF_SECRETARY", "not-a-secret"),
            ("RGCONF_MONKEY", "animal"),
            ("cuda_secret", "device"),
            ("OMP_NUM_THREADS", "4"),
        ]);
        assert!(kept.iter().all(|(key, _)| key != "PATH"));
        assert!(kept
            .iter()
            .any(|(key, value)| key == "RGCONF_password" && value == "redacted"));
        assert!(kept
            .iter()
            .any(|(key, value)| key == "RGCONF_API_KEY_ID" && value == "redacted"));
        assert!(kept
            .iter()
            .any(|(key, value)| key == "auth.password" && value == "redacted"));
        assert!(kept
            .iter()
            .any(|(key, value)| key == "cuda_secret" && value == "redacted"));
        assert!(kept
            .iter()
            .any(|(key, value)| key == "RGCONF_SECRETARY" && value == "not-a-secret"));
        assert!(kept
            .iter()
            .any(|(key, value)| key == "RGCONF_MONKEY" && value == "animal"));
        assert!(kept
            .iter()
            .any(|(key, value)| key == "OMP_NUM_THREADS" && value == "4"));
        assert!(super::is_secret_key("RGCONF_KEY"));
        assert!(super::is_secret_key("Rgconf_Key"));
        assert!(!super::is_secret_key("potential.nwchem.set.key"));
        assert!(!super::is_secret_key("orbitalKey"));
    }

    #[test]
    fn a_secret_is_known_by_its_words_in_camel_case_too() {
        assert_eq!(camel_words("apiKey"), ["api", "Key"]);
        assert_eq!(camel_words("HTTPToken"), ["HTTP", "Token"]);
        assert_eq!(camel_words("s3Secret"), ["s3", "Secret"]);
        assert_eq!(camel_words("TOKEN"), ["TOKEN"]);
        for name in [
            "ext.acme.apiKey",
            "ext.acme.APIKey",
            "ext.acme.authToken",
            "ext.acme.dbPassword",
            "ext.acme.secretAccessKey",
            "ext.acme.sshKeyFile",
            "ext.acme.apikey",
            "db.passwd",
            "--api-key",
            "key",
            "KEY",
        ] {
            assert!(is_secret_key(name), "{name}");
        }
        for name in [
            "",
            "ext.acme.monkeyBars",
            "ext.acme.secretaryName",
            "ext.acme.tokenizer",
            "ext.acme.sortKey",
            "orbital-key",
        ] {
            assert!(!is_secret_key(name), "{name}");
        }
    }

    #[test]
    fn a_command_line_keeps_everything_but_the_values_of_secrets() {
        let shown = redact_args([
            "eonclient",
            "job.toml",
            "--set",
            "ext.acme.apiKey=hunter2",
            "--set=ext.acme.authToken=hunter2==",
            "--set",
            "optimizer.maxAtomMoveAngstrom=0.1",
            "--password",
            "-hunter2",
            "-v",
            "--token",
            "--api-key=hunter2",
            "--filter=a=b",
            "RGCONF_KEY=hunter2",
            "--secret",
        ]);
        assert_eq!(
            shown,
            [
                "eonclient",
                "job.toml",
                "--set",
                "ext.acme.apiKey=redacted",
                "--set=ext.acme.authToken=redacted",
                "--set",
                "optimizer.maxAtomMoveAngstrom=0.1",
                "--password",
                "redacted",
                "-v",
                "--token",
                "--api-key=redacted",
                "--filter=a=b",
                "RGCONF_KEY=redacted",
                "--secret",
            ]
        );
    }

    #[test]
    fn no_parameter_of_the_catalog_is_taken_for_a_secret() {
        let catalog = crate::catalog::catalog().expect("catalog");
        for spec in &catalog.params {
            assert!(!is_secret_key(&spec.key), "{}", spec.key);
        }
    }
}
