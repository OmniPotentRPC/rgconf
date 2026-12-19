// Copyright 2023--present rgconf developers

const SECRET_SEGMENTS: &[&str] = &["TOKEN", "SECRET", "PASSWORD"];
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
            "redacted".to_string()
        } else {
            value.as_ref().to_string()
        };
        out.push((key.to_string(), stored));
    }
    out
}

/// A credential name, matched on whole segments so `SECRETARY` and `MONKEY`
/// are not secrets, while `api_key`, `db.password`, and `TOKEN_FILE` are.
/// A bare trailing `key` is a secret for underscore names (`RGCONF_KEY`) and
/// not for dotted parameters (`nwchem.set.key`).
pub fn is_secret_key(key: &str) -> bool {
    let folded = key.to_ascii_uppercase();
    if folded == "MLFLOW_TRACKING_TOKEN" {
        return true;
    }
    let segments: Vec<&str> = folded
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|segment| !segment.is_empty())
        .collect();
    if segments
        .iter()
        .any(|segment| SECRET_SEGMENTS.contains(segment))
    {
        return true;
    }
    let underscore_name = !key.is_empty()
        && !key.contains(['.', '/', '-'])
        && key
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_');
    segments.iter().enumerate().any(|(index, segment)| {
        if *segment != "KEY" {
            return false;
        }
        let qualified =
            |neighbor: Option<&&str>| neighbor.is_some_and(|word| KEY_QUALIFIERS.contains(word));
        if qualified(index.checked_sub(1).and_then(|at| segments.get(at)))
            || qualified(segments.get(index + 1))
        {
            return true;
        }
        index + 1 == segments.len() && (underscore_name || segments.len() == 1)
    })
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
            out.push_str("redacted");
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
    use super::redact_env;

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
}
