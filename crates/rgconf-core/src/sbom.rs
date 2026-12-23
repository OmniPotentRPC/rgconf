// Copyright 2023--present rgconf developers

use crate::error::Error;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Component {
    pub name: String,
    pub version: String,
    pub purl: String,
}

/// Read a CycloneDX JSON document. Every component with a purl is kept,
/// including cargo and generic purls, the metadata root, and nested components.
pub fn parse_cyclonedx(text: &str) -> Result<Vec<Component>, Error> {
    let document = cyclonedx_document(text)?;
    let mut out = Vec::new();
    for component in cyclonedx_components(&document) {
        let Some(purl) = component.get("purl").and_then(Value::as_str) else {
            continue;
        };
        if purl.is_empty() {
            continue;
        }
        out.push(Component {
            name: json_text(component.get("name")),
            version: json_text(component.get("version")),
            purl: purl.to_string(),
        });
    }
    Ok(out)
}

pub(crate) fn cyclonedx_document(text: &str) -> Result<Value, Error> {
    serde_json::from_str(text).map_err(|err| Error::message(format!("cyclonedx: {err}")))
}

/// The components of a CycloneDX document: the one that the document is about, then
/// the others, each in front of those that are nested in it.
pub(crate) fn cyclonedx_components(document: &Value) -> Vec<&Value> {
    let mut stack: Vec<&Value> = Vec::new();
    if let Some(components) = document.get("components").and_then(Value::as_array) {
        stack.extend(components.iter().rev());
    }
    if let Some(component) = document.pointer("/metadata/component") {
        stack.push(component);
    }
    let mut out = Vec::new();
    while let Some(component) = stack.pop() {
        if let Some(children) = component.get("components").and_then(Value::as_array) {
            stack.extend(children.iter().rev());
        }
        out.push(component);
    }
    out
}

/// The text of a JSON value; empty for one that has no text form.
pub(crate) fn json_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::parse_cyclonedx;

    #[test]
    fn nested_metadata_and_numeric_versions_are_kept() {
        let text = r#"{
            "metadata": {"component": {
                "name": "app",
                "version": 1,
                "purl": "pkg:generic/app@1",
                "components": [
                    {"name": "inner", "version": "2", "purl": "pkg:cargo/inner@2"}
                ]
            }},
            "components": [
                {"name": "top", "version": "3", "purl": "pkg:pypi/top@3"},
                {"name": "skip", "version": "9"}
            ]
        }"#;
        let got = parse_cyclonedx(text).expect("cyclonedx");
        let purls: Vec<_> = got.iter().map(|item| item.purl.as_str()).collect();
        assert_eq!(
            purls,
            vec!["pkg:generic/app@1", "pkg:cargo/inner@2", "pkg:pypi/top@3"]
        );
        assert_eq!(got[0].version, "1");
        assert_eq!(got[0].name, "app");
    }
}
