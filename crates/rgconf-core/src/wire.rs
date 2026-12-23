// Copyright 2023--present rgconf developers

//! Parameters as Cap'n Proto messages.
//!
//! [`config_message`] writes a resolution as an `RgConf` message, which every
//! program that is built with the schema can read, and [`config_values`] reads the
//! parameters of such a message by their canonical keys. A change goes the other
//! way: [`patch_assignments`] takes an `RgConfPatch` apart into the assignments
//! that [`crate::apply_change`] applies, and [`patch_message`] writes a patch from
//! keys and values.
//!
//! Messages are in the standard stream framing. Those that this module writes have
//! one segment, in canonical form.

mod patch;
pub(crate) mod records;
mod tree;

#[cfg(test)]
mod tests;

pub use patch::{patch_assignments, patch_message};

use crate::canonical::{self, canonicalize, framed};
use crate::catalog::{catalog, Catalog};
use crate::error::Error;
use crate::input::is_extension_key;
use crate::provenance_capnp::param_value;
use crate::redact::is_secret_key;
use crate::resolve::{Resolution, ResolvedField, ValueStatus};
use crate::rgconf_capnp::rg_conf;
use crate::value::ParamValue;
use capnp::introspect::{Introspect, TypeVariant};
use capnp::message::{Allocator, Builder};
use capnp::{dynamic_struct, dynamic_value, serialize};
use std::collections::BTreeMap;
use tree::Found;

/// The key of the profile. A resolution has its profile next to its parameters.
const ACTIVE_PROFILE: &str = "activeProfile";

/// The version of the layout of `rate.capnp` in this schema. A writer notes it in
/// a message that has a section of `rate.capnp`.
const RATE_SCHEMA: u16 = 1;

/// A resolution as an `RgConf` message.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ConfigMessage {
    pub bytes: Vec<u8>,
    /// The parameters that are not at their schema default and that the message
    /// does not have: those of the companion schemas, the fields of union members
    /// that are not selected, and secrets.
    pub unplaced: Vec<String>,
}

/// Writes the parameters of a resolution as an `RgConf` message. A parameter at its
/// schema default is not written, because the schema gives it to every reader.
pub fn config_message(resolution: &Resolution) -> Result<ConfigMessage, Error> {
    let mut message = Builder::new_default();
    let unplaced = write_config(resolution, message.init_root())?;
    Ok(ConfigMessage {
        bytes: finished(&message)?,
        unplaced,
    })
}

/// Reads the parameters of an `RgConf` message: every one that the schema has a
/// place for, except those of union members that are not selected, and the
/// third-party ones. An optional parameter without a value is
/// [`ParamValue::Unset`].
///
/// What the message has beyond the parameters has no key and is not among them: the
/// lists `bondConstraints` and `cell.periodic`, and the overlays `commonPatch`,
/// `thermostatOverride` and `secondaryOptimizerPatch`.
pub fn config_values(message: &[u8]) -> Result<BTreeMap<String, ParamValue>, Error> {
    let reader = canonical::read(message)?;
    read_config(catalog()?, reader.get_root()?)
}

/// Writes a value into the union of the schema.
pub fn put_value(mut to: param_value::Builder<'_>, value: &ParamValue) -> capnp::Result<()> {
    match value {
        ParamValue::Unset => to.set_unset(()),
        ParamValue::Bool(value) => to.set_bool_val(*value),
        ParamValue::Int(value) => to.set_int64_val(*value),
        ParamValue::Uint(value) => to.set_uint64_val(*value),
        ParamValue::Float(value) => to.set_float64_val(*value),
        ParamValue::Text(value) => to.set_text_val(value),
        ParamValue::IntList(items) => to.set_int_list(items.as_slice())?,
        ParamValue::FloatList(items) => to.set_float_list(items.as_slice())?,
        ParamValue::TextList(items) => to.set_text_list(items.as_slice())?,
    }
    Ok(())
}

/// Reads a value from the union of the schema.
pub fn take_value(from: param_value::Reader<'_>) -> capnp::Result<ParamValue> {
    use param_value::Which;
    Ok(match from.which()? {
        Which::Unset(()) => ParamValue::Unset,
        Which::BoolVal(value) => ParamValue::Bool(value),
        Which::Int64Val(value) => ParamValue::Int(value),
        Which::Uint64Val(value) => ParamValue::Uint(value),
        Which::Float64Val(value) => ParamValue::Float(value),
        Which::TextVal(value) => ParamValue::Text(text(value)?.to_string()),
        Which::IntList(items) => ParamValue::IntList(items?.iter().collect()),
        Which::FloatList(items) => ParamValue::FloatList(items?.iter().collect()),
        Which::TextList(items) => {
            let items = items?.iter().map(|item| Ok(text(item)?.to_string()));
            ParamValue::TextList(items.collect::<capnp::Result<_>>()?)
        }
    })
}

/// A finished message with one canonical segment.
pub(crate) fn finished<A: Allocator>(message: &Builder<A>) -> Result<Vec<u8>, Error> {
    framed(&canonicalize(&serialize::write_message_to_words(message))?)
}

pub(crate) fn text(value: capnp::Result<capnp::text::Reader<'_>>) -> capnp::Result<&str> {
    Ok(value?.to_str()?)
}

/// The enumerant with this name. A name of this crate for a profile, a unit or the
/// like is the name in the schema.
pub(crate) fn named<T: Introspect + TryFrom<u16>>(name: &str) -> capnp::Result<T> {
    let number = match T::introspect().which() {
        TypeVariant::Enum(raw) => tree::enumerant(raw.into(), name)?,
        _ => None,
    };
    number
        .and_then(|number| T::try_from(number).ok())
        .ok_or_else(|| capnp::Error::failed(format!("the schema has no enumerant `{name}` here")))
}

/// The name of an enumerant in the schema.
pub(crate) fn name<'a>(of: impl Into<dynamic_value::Reader<'a>>) -> capnp::Result<String> {
    tree::word(of.into().downcast())
}

fn write_config(
    resolution: &Resolution,
    mut to: rg_conf::Builder<'_>,
) -> Result<Vec<String>, Error> {
    to.set_active_profile(named(resolution.profile.name())?);
    let mut given: Vec<&ResolvedField> = resolution
        .fields
        .values()
        .filter(|field| field.status != ValueStatus::DefaultValue && field.key != ACTIVE_PROFILE)
        .collect();
    // A union member has to be selected before something is written into it, and an
    // outer union before one inside its member.
    given.sort_by_key(|field| match union_of(&field.key) {
        Some(path) => (0, path.matches('.').count()),
        None => (1, 0),
    });
    let mut extensions = Vec::new();
    let mut unplaced = Vec::new();
    for field in given {
        if is_secret_key(&field.key) {
            unplaced.push(field.key.clone());
        } else if let Some(names) = extension_names(&field.key) {
            extensions.push((names, field));
        } else if !tree::place(fields_mut(to.reborrow()), &field.key, &field.value)? {
            unplaced.push(field.key.clone());
        }
    }
    if !extensions.is_empty() {
        let mut list = to.reborrow().init_extensions(extensions.len() as u32);
        for (index, ((space, name), field)) in (0..).zip(extensions) {
            let mut item = list.reborrow().get(index);
            item.set_namespace(space);
            item.set_name(name);
            put_value(item.init_value(), &field.value)?;
        }
    }
    if to.has_oh_tst() || to.has_pafi() || to.has_bennett_chandler() || to.has_hyperplane_ti() {
        to.set_rate_schema(RATE_SCHEMA);
    }
    Ok(unplaced)
}

/// The path of the union whose selected member a key names.
fn union_of(key: &str) -> Option<&str> {
    key.strip_suffix(tree::ARM)?.strip_suffix('.')
}

/// The namespace and the name of a third-party key.
fn extension_names(key: &str) -> Option<(&str, &str)> {
    if !is_extension_key(key) {
        return None;
    }
    key.split_once('.')?.1.split_once('.')
}

/// The fields of a struct in a message, for access by name.
pub(crate) fn fields<'a>(of: impl Into<dynamic_value::Reader<'a>>) -> dynamic_struct::Reader<'a> {
    of.into().downcast()
}

/// The fields of a struct that is being written, for access by name.
pub(crate) fn fields_mut<'a>(
    of: impl Into<dynamic_value::Builder<'a>>,
) -> dynamic_struct::Builder<'a> {
    of.into().downcast()
}

fn read_config(
    cat: &Catalog,
    from: rg_conf::Reader<'_>,
) -> Result<BTreeMap<String, ParamValue>, Error> {
    let rate = from.has_oh_tst()
        || from.has_pafi()
        || from.has_bennett_chandler()
        || from.has_hyperplane_ti();
    check_rate_schema(rate, from.get_rate_schema().into())?;
    let mut values = BTreeMap::new();
    for spec in &cat.params {
        if let Found::Value(value) = tree::find(fields(from), &spec.key)? {
            values.insert(spec.key.clone(), value);
        }
    }
    for item in from.get_extensions()? {
        let (space, name) = (text(item.get_namespace())?, text(item.get_name())?);
        values.insert(
            format!("ext.{space}.{name}"),
            take_value(item.get_value()?)?,
        );
    }
    Ok(values)
}

/// Refuses a message whose rate sections have a layout that this schema does not
/// describe. `rate` says whether the message has such a section.
fn check_rate_schema(rate: bool, version: u64) -> Result<(), Error> {
    if rate && version != u64::from(RATE_SCHEMA) {
        return Err(Error::message(format!(
            "Cap'n Proto message: its rate sections have the layout {version}, and this schema \
             has the layout {RATE_SCHEMA}"
        )));
    }
    Ok(())
}
