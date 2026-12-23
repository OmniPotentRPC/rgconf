// Copyright 2023--present rgconf developers

//! The software of a run, as an archive has it.

use crate::canonical::{self, canonicalize};
use crate::error::Error;
use crate::provenance_capnp::{component_sbom_record, sbom_manifest, PackageEcosystem};
use crate::sbom::{cyclonedx_components, cyclonedx_document, json_text};
use crate::wire::{finished, text};
use capnp::message::Builder;
use capnp::serialize::write_message_to_words;
use rfc9162_tiles::{Hash, MAX_BODY_LEN};
use serde_json::Value;

/// Writes a CycloneDX document in JSON as an `SbomManifest` message, which
/// [`super::RunInputs::with_sbom`] takes. The message has every component with a
/// name, whether or not it has a purl, and the document itself.
pub fn cyclonedx_manifest(document: &str) -> Result<Vec<u8>, Error> {
    let parsed = cyclonedx_document(document)?;
    let mut components = cyclonedx_components(&parsed);
    components.retain(|component| !json_text(component.get("name")).is_empty());
    let mut message = Builder::new_default();
    let mut to: sbom_manifest::Builder<'_> = message.init_root();
    let version = json_text(parsed.get("specVersion"));
    if !version.is_empty() {
        to.set_cyclonedx_spec_version(version);
    }
    to.set_bom_serial_number_urn(json_text(parsed.get("serialNumber")));
    to.set_timestamp_iso8601(json_text(parsed.pointer("/metadata/timestamp")));
    to.set_cyclonedx_json(document);
    let mut list = to.init_components(components.len() as u32);
    for (index, component) in (0..).zip(components) {
        put_component(list.reborrow().get(index), component);
    }
    finished(&message)
}

fn put_component(mut to: component_sbom_record::Builder<'_>, component: &Value) {
    let purl = json_text(component.get("purl"));
    to.set_name(json_text(component.get("name")));
    to.set_version(json_text(component.get("version")));
    to.set_ecosystem(ecosystem(&purl));
    to.set_purl(purl);
    to.set_bom_ref(json_text(component.get("bom-ref")));
    let list = |name: &str| component.get(name).and_then(Value::as_array);
    let mut references = list("externalReferences").into_iter().flatten();
    let repository = references.find(|item| json_text(item.get("type")) == "vcs");
    to.set_vcs_url(json_text(repository.and_then(|item| item.get("url"))));
    to.set_git_commit_sha(json_text(component.pointer("/pedigree/commits/0/uid")));
    let hashes: Vec<&Value> = list("hashes").into_iter().flatten().collect();
    let mut digests = to.init_hashes(hashes.len() as u32);
    for (index, hash) in (0..).zip(hashes) {
        let mut digest = digests.reborrow().get(index);
        digest.set_algorithm(json_text(hash.get("alg")));
        digest.set_hex_digest(json_text(hash.get("content")));
    }
}

/// Where a package comes from, by the type of its purl.
fn ecosystem(purl: &str) -> PackageEcosystem {
    let kind = purl
        .strip_prefix("pkg:")
        .and_then(|rest| rest.split_once('/'))
        .map(|(kind, _)| kind);
    match kind {
        Some("pypi") => PackageEcosystem::Pypi,
        Some("cargo") => PackageEcosystem::Cargo,
        Some("conda") => PackageEcosystem::CondaPixi,
        Some("deb" | "rpm" | "apk" | "alpm") => PackageEcosystem::SystemLibrary,
        _ => PackageEcosystem::GenericNative,
    }
}

/// The software of a run on its way into the log.
pub(super) struct Software {
    /// The `SbomManifest` in canonical form.
    pub(super) canonical: Vec<u8>,
    /// The length from which on an artifact is a file of its own.
    pub(super) threshold: u64,
    /// The hashes of the bytes that the manifest names without having them.
    pub(super) named: Vec<Hash>,
}

/// Takes the manifest of a host and adds what it leaves open about this machine.
pub(super) fn software(given: Option<&[u8]>) -> Result<Software, Error> {
    let mut message = Builder::new_default();
    if let Some(given) = given {
        let given = canonical::read(given)?;
        let manifest: sbom_manifest::Reader<'_> = given.get_root()?;
        if manifest.has_artifacts() || manifest.has_inclusion_proof() {
            return Err(Error::message(
                "run archive: the archive itself adds the artifacts and the proof to the SBOM",
            ));
        }
        message.set_root(manifest)?;
    }
    let mut to: sbom_manifest::Builder<'_> = message.get_root()?;
    let facts = to.reborrow_as_reader();
    let missing = [
        facts.has_host_kernel(),
        facts.has_host_cpu_arch(),
        facts.has_cpu_model_name(),
    ]
    .map(|has| !has);
    if missing[0] {
        to.set_host_kernel(first_line("/proc/sys/kernel/osrelease"));
    }
    if missing[1] {
        to.set_host_cpu_arch(std::env::consts::ARCH);
    }
    if missing[2] {
        to.set_cpu_model_name(cpu_model());
    }
    let manifest = to.into_reader();
    let threshold = manifest.get_inline_artifact_threshold_bytes();
    if threshold > MAX_BODY_LEN as u64 {
        return Err(Error::message(format!(
            "run archive: an artifact inside of the pack has at most {MAX_BODY_LEN} bytes, and \
             `inlineArtifactThresholdBytes` is {threshold}"
        )));
    }
    let named = named_blobs(manifest)?;
    Ok(Software {
        canonical: canonicalize(&write_message_to_words(&message))?,
        threshold,
        named,
    })
}

/// The hashes of what a manifest names but does not have in itself: the changes of
/// a source tree, and lock files without their text.
pub(super) fn named_blobs(manifest: sbom_manifest::Reader<'_>) -> Result<Vec<Hash>, Error> {
    let mut named = Vec::new();
    let mut add = |hex: &str| {
        if !hex.is_empty() {
            named.push(sha256(hex)?);
        }
        Ok::<(), Error>(())
    };
    for component in manifest.get_components()? {
        add(text(component.get_git_diff_blob_hex())?)?;
    }
    for lock in manifest.get_lock_inputs()? {
        if text(lock.get_raw_content())?.is_empty() {
            add(text(lock.get_blob_hex())?)?;
        }
    }
    Ok(named)
}

pub(super) fn sha256(hex: &str) -> Result<Hash, Error> {
    rfc9162::from_hex(hex).ok_or_else(|| {
        Error::message(format!(
            "run archive: `{hex}` is not a SHA-256 in lower-case hex"
        ))
    })
}

/// The first line of a file of the kernel, and nothing on a system without it.
fn first_line(path: &str) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines().next().unwrap_or_default().to_string()
}

fn cpu_model() -> String {
    let text = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let model = text.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        (name.trim() == "model name").then(|| value.trim())
    });
    model.unwrap_or_default().to_string()
}
