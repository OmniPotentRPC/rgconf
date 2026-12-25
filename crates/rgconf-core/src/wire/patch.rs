// Copyright 2023--present rgconf developers

//! `RgConfPatch` messages.
//!
//! A patch has two forms, which one message can mix: typed sections with a member
//! for each parameter that says whether it is set, and a list of canonical keys
//! with values. Both become assignments here, and from there on a patch is checked
//! like a file.

use super::tree::{self, name_of, ARM, UNSET};
use super::{check_rate_schema, fields, finished, put_value, take_value, text};
use crate::canonical;
use crate::catalog::{catalog, Catalog};
use crate::error::Error;
use crate::input::{assign_key, Assignment};
use crate::provenance_capnp::ConfigLayer;
use crate::resolve::{is_user, Resolution};
use crate::rgconf_capnp::rg_conf_patch;
use crate::value::{ParamValue, ScalarKind};
use capnp::introspect::TypeVariant;
use capnp::message::Builder;
use capnp::schema::{Field, StructSchema};
use capnp::{dynamic_struct, dynamic_value};
use std::collections::BTreeSet;

/// Where the values of a patch come from when it does not say so itself.
const UNNAMED: &str = "patch";

/// The members of the unions in a patch that leave a parameter as it is.
const LEAVE: [&str; 2] = [UNSET, "unchanged"];

/// The union member that takes an optional parameter back to no value.
const CLEAR: &str = "clear";

/// The union member with the new value of an optional parameter. The optional
/// itself calls it `value`.
const SET: &str = "set";
const VALUE: &str = "value";

/// The members of `EonLegacyPatch`, which has them side by side, and the parameters
/// that they are for, which lie in groups.
const EON_LEGACY: [(&str, &str); 4] = [
    ("pathsMainDirectory", "eonLegacy.paths.mainDirectory"),
    ("communicatorKind", "eonLegacy.communicator.kind"),
    (
        "communicatorClientPath",
        "eonLegacy.communicator.clientPath",
    ),
    ("ranksPerImage", "eonLegacy.mpiLayout.ranksPerImage"),
];

/// A patch that assigns values to canonical keys. [`ParamValue::Unset`] takes a
/// parameter back to its default or derived value. `source` says where the values
/// come from; a refusal names it like the path of a file.
pub fn patch_message(source: &str, changes: &[(String, ParamValue)]) -> Result<Vec<u8>, Error> {
    let mut message = Builder::new_default();
    let mut root: rg_conf_patch::Builder<'_> = message.init_root();
    root.set_source_layer(ConfigLayer::LiveRuntimeEdit);
    root.set_source_origin(source);
    let mut list = root.init_assignments(changes.len() as u32);
    for (index, (key, value)) in (0..).zip(changes) {
        let mut item = list.reborrow().get(index);
        item.set_canonical_key(key);
        put_value(item.init_value(), value)?;
    }
    finished(&message)
}

/// The assignments of an `RgConfPatch`, with the checks and the messages that the
/// same values get in a file. The place in such a message is the source of the patch
/// and the number of the assignment.
///
/// A union member that a patch selects starts from its defaults. A section that a
/// patch gives as a whole (`PotentialPatch.backendConfig`) becomes an assignment for
/// every parameter that has another value in `resolution`; what the patch says about
/// one of these parameters by itself comes before what the section has.
pub fn patch_assignments(
    message: &[u8],
    resolution: &Resolution,
) -> Result<Vec<Assignment>, Error> {
    let reader = canonical::read(message)?;
    let root: rg_conf_patch::Reader<'_> = reader.get_root()?;
    let source = match text(root.get_source_origin())? {
        "" => UNNAMED,
        source => source,
    };
    let mut walk = Walk {
        cat: catalog()?,
        resolution,
        source,
        out: Vec::new(),
        count: 0,
        tentative: BTreeSet::new(),
    };
    walk.root(root)?;
    Ok(walk.out)
}

struct Walk<'a> {
    cat: &'a Catalog,
    resolution: &'a Resolution,
    source: &'a str,
    out: Vec<Assignment>,
    /// The number of the last assignment.
    count: u32,
    /// Keys whose assignment in `out` gives way to a later one of the patch: they lie
    /// in a union member that the patch selects and go back to their defaults, or in
    /// a section that the patch gives as a whole.
    tentative: BTreeSet<String>,
}

impl Walk<'_> {
    fn assign(&mut self, key: &str, value: ParamValue) -> Result<(), Error> {
        if self.tentative.remove(key) {
            self.out.retain(|hit| hit.key != key);
        }
        self.count += 1;
        self.out
            .push(assign_key(key, value, self.source, self.count)?);
        Ok(())
    }

    fn assign_tentative(&mut self, key: &str, value: ParamValue) -> Result<(), Error> {
        self.assign(key, value)?;
        self.tentative.insert(key.to_string());
        Ok(())
    }

    fn root(&mut self, root: rg_conf_patch::Reader<'_>) -> Result<(), Error> {
        let sections = fields(root);
        let rate = root.has_oh_tst()
            || root.has_pafi()
            || root.has_bennett_chandler()
            || root.has_hyperplane_ti();
        let layout = match tree::leaf(sections.get_named("rateSchema")?)? {
            Some(ParamValue::Uint(layout)) => layout,
            _ => 0,
        };
        check_rate_schema(rate, layout)?;
        for section in sections.get_schema().get_non_union_fields()? {
            match name_of(section)? {
                "sourceLayer" | "sourceOrigin" | "rateSchema" | "extensions" | "assignments" => {}
                "potential" => self.potential(sections.get(section)?.downcast())?,
                "eonLegacy" => self.eon_legacy(sections.get(section)?.downcast())?,
                _ => self.member(sections, section, "")?,
            }
        }
        for item in root.get_extensions()? {
            let (space, name) = (text(item.get_namespace())?, text(item.get_name())?);
            let value = take_value(item.get_value()?)?;
            self.assign(&format!("ext.{space}.{name}"), value)?;
        }
        for item in root.get_assignments()? {
            let key = text(item.get_canonical_key())?;
            self.assign(key, take_value(item.get_value()?)?)?;
        }
        Ok(())
    }

    /// `PotentialPatch` has two members that are not named like the parameters.
    fn potential(&mut self, at: dynamic_struct::Reader<'_>) -> Result<(), Error> {
        const PATH: &str = "potential";
        for part in at.get_schema().get_non_union_fields()? {
            match name_of(part)? {
                "hasBackendOverride" => {
                    if at.get(part)?.downcast() {
                        self.whole(at.get_named("backendConfig")?.downcast(), PATH)?;
                    }
                }
                "backendConfig" => {}
                "commonPatch" => self.common(at.get(part)?.downcast())?,
                _ => self.member(at, part, PATH)?,
            }
        }
        Ok(())
    }

    /// The method that all engines share. Its patch gives the kind of smearing as a
    /// number, and does not say apart that there is a charge.
    fn common(&mut self, at: dynamic_struct::Reader<'_>) -> Result<(), Error> {
        const PATH: &str = "potential.common";
        for part in at.get_schema().get_non_union_fields()? {
            match (name_of(part)?, tree::leaf(at.get(part)?)?) {
                (_, Some(ParamValue::Unset)) => {}
                ("smearingKind", Some(number)) => {
                    let key = "potential.common.smearing.kind";
                    self.assign(key, enumerant_name(self.cat, key, number))?;
                }
                ("smearingWidthEv", Some(width)) => {
                    self.assign("potential.common.smearing.widthEv", width)?;
                }
                ("charge", Some(charge)) => {
                    self.assign("potential.common.charge", charge)?;
                    self.assign("potential.common.hasCharge", ParamValue::Bool(true))?;
                }
                _ => self.member(at, part, PATH)?,
            }
        }
        Ok(())
    }

    fn eon_legacy(&mut self, at: dynamic_struct::Reader<'_>) -> Result<(), Error> {
        for part in at.get_schema().get_non_union_fields()? {
            let name = name_of(part)?;
            match EON_LEGACY.iter().find(|(member, _)| *member == name) {
                Some((_, key)) => self.given(at.get(part)?, key)?,
                None => self.member(at, part, "eonLegacy")?,
            }
        }
        Ok(())
    }

    /// The members of a patch that are set. `path` is where its parameters lie.
    fn members(&mut self, at: dynamic_struct::Reader<'_>, path: &str) -> Result<(), Error> {
        for member in at.get_schema().get_non_union_fields()? {
            self.member(at, member, path)?;
        }
        Ok(())
    }

    /// One member of a patch, when it is set.
    fn member(
        &mut self,
        at: dynamic_struct::Reader<'_>,
        member: Field,
        path: &str,
    ) -> Result<(), Error> {
        let (schema, name) = (at.get_schema(), name_of(member)?);
        if matches!(member.get_type().which(), TypeVariant::Void) || is_flag(schema, name)? {
            return Ok(());
        }
        let set = match flag_of(schema, name)? {
            Some(flag) => at.get(flag)?.downcast(),
            None => at.has(member)?,
        };
        if set {
            self.given(at.get(member)?, &join(path, name))?;
        }
        Ok(())
    }

    /// A value for the parameter at `path`, or a patch for the parameters below it.
    fn given(&mut self, value: dynamic_value::Reader<'_>, path: &str) -> Result<(), Error> {
        let dynamic_value::Reader::Struct(at) = value else {
            return self.leaf(value, path);
        };
        if let Some(chosen) = tree::selected(at)? {
            let name = name_of(chosen)?;
            if !LEAVE.contains(&name) {
                self.chosen(value, name, at.get(chosen)?, path)?;
            }
        }
        self.members(at, path)
    }

    /// The union member `name` of `value`, which says something about `path`.
    fn chosen(
        &mut self,
        value: dynamic_value::Reader<'_>,
        name: &str,
        payload: dynamic_value::Reader<'_>,
        path: &str,
    ) -> Result<(), Error> {
        let parameter = self.cat.get(path).is_some();
        let union = self.cat.get(&join(path, ARM)).is_some();
        match name {
            CLEAR if union => self.assign(&join(path, ARM), ParamValue::Text(UNSET.into())),
            CLEAR => self.assign(path, ParamValue::Unset),
            SET | VALUE if parameter => self.leaf(payload, path),
            _ if parameter || !union => self.leaf(value, path),
            _ => {
                let name = if name == SET { VALUE } else { name };
                self.select(path, name)?;
                match payload {
                    dynamic_value::Reader::Void => Ok(()),
                    payload => self.given(payload, &join(path, name)),
                }
            }
        }
    }

    /// Assigns one value. What is no parameter gets the refusal of an unknown key.
    fn leaf(&mut self, value: dynamic_value::Reader<'_>, path: &str) -> Result<(), Error> {
        match tree::leaf(value)? {
            Some(value) => self.assign(path, value),
            None => self.assign(path, ParamValue::Unset),
        }
    }

    /// Selects a union member. What the resolution has below it was set while another
    /// member was selected, and goes back to the defaults.
    fn select(&mut self, path: &str, member: &str) -> Result<(), Error> {
        if !self.arm(path, member)? {
            return Ok(());
        }
        let below = format!("{path}.{member}.");
        let resolution = self.resolution;
        for (key, field) in resolution.fields.range(below.clone()..) {
            if !key.starts_with(&below) {
                break;
            }
            if is_user(field.status) {
                self.assign_tentative(key, ParamValue::Unset)?;
            }
        }
        Ok(())
    }

    /// Assigns the selected member of a union, unless it is the present one.
    fn arm(&mut self, path: &str, member: &str) -> Result<bool, Error> {
        let key = join(path, ARM);
        let now = self.resolution.fields.get(&key);
        let present = now.is_some_and(|now| now.value.to_string() == member);
        if present && !self.tentative.contains(&key) {
            return Ok(false);
        }
        self.assign(&key, ParamValue::Text(member.into()))?;
        Ok(true)
    }

    /// A complete section: what it has takes the place of what the run has.
    fn whole(&mut self, at: dynamic_struct::Reader<'_>, path: &str) -> Result<(), Error> {
        if let Some(chosen) = tree::selected(at)? {
            let name = name_of(chosen)?;
            self.arm(path, name)?;
            self.part(at, chosen, &join(path, name))?;
        }
        for field in at.get_schema().get_non_union_fields()? {
            match name_of(field)? {
                // An overlay for the values in `common`.
                "commonPatch" => self.common(at.get(field)?.downcast())?,
                name => self.part(at, field, &join(path, name))?,
            }
        }
        Ok(())
    }

    fn part(
        &mut self,
        at: dynamic_struct::Reader<'_>,
        field: Field,
        path: &str,
    ) -> Result<(), Error> {
        let value = at.get(field)?;
        if self.cat.get(path).is_some() {
            return match tree::leaf(value)? {
                Some(value) if !self.has(path, &value) => self.assign_tentative(path, value),
                _ => Ok(()),
            };
        }
        match value {
            dynamic_value::Reader::Struct(inner) => self.whole(inner, path),
            dynamic_value::Reader::Void => Ok(()),
            // Bytes or a list of structs, which no key reaches.
            value if at.has(field)? => self.leaf(value, path),
            _ => Ok(()),
        }
    }

    /// Whether the run has this value for a parameter.
    fn has(&self, key: &str, value: &ParamValue) -> bool {
        self.resolution
            .fields
            .get(key)
            .is_some_and(|field| match value {
                ParamValue::Unset => !is_user(field.status),
                value => field.value == *value,
            })
    }
}

/// The name of the enumerant with this number, or the number as text when there is
/// none, which the check of the parameter then refuses.
fn enumerant_name(cat: &Catalog, key: &str, number: ParamValue) -> ParamValue {
    let names = cat.get(key).map(|spec| &spec.kind);
    let name = match (names, &number) {
        (Some(ScalarKind::Enum(names)), ParamValue::Uint(at)) => {
            usize::try_from(*at).ok().and_then(|at| names.get(at))
        }
        _ => None,
    };
    ParamValue::Text(name.map_or_else(|| number.to_string(), String::clone))
}

fn join(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.to_string()
    } else {
        format!("{path}.{name}")
    }
}

/// The member `hasName` that says whether the member `name` is set, where the type
/// of `name` has no value for that.
fn flag_of(schema: StructSchema, name: &str) -> capnp::Result<Option<Field>> {
    let Some(first) = name.chars().next() else {
        return Ok(None);
    };
    let rest = &name[first.len_utf8()..];
    schema.find_field_by_name(&format!("has{}{rest}", first.to_ascii_uppercase()))
}

fn is_flag(schema: StructSchema, name: &str) -> capnp::Result<bool> {
    let Some((first, rest)) = name
        .strip_prefix("has")
        .and_then(|name| Some((name.chars().next()?, name.get(1..)?)))
    else {
        return Ok(false);
    };
    let flagged = format!("{}{rest}", first.to_ascii_lowercase());
    Ok(schema.find_field_by_name(&flagged)?.is_some())
}
