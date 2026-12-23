// Copyright 2023--present rgconf developers

//! Parameters in a message, by their canonical keys.
//!
//! A canonical key is a path through the fields of a message, such as
//! `potential.gpr.model.kernel`. A union on the way has a key of its own, `arm`,
//! whose value is the name of the selected member. The fields are found by
//! reflection, so a parameter that the schema gains needs no code here.

use crate::value::{parse_loose_number, ParamValue};
use capnp::introspect::{Type, TypeVariant};
use capnp::schema::{EnumSchema, Field};
use capnp::schema_capnp::field::NO_DISCRIMINANT;
use capnp::{dynamic_list, dynamic_struct, dynamic_value, Error, Result};

/// The last name in the key of a union.
pub(super) const ARM: &str = "arm";

/// The union member of an optional value that is not set.
pub(super) const UNSET: &str = "unset";

/// What a message has at a key.
#[derive(Debug, PartialEq)]
pub(super) enum Found {
    /// The schema has no such field, or the field is not one parameter.
    Nowhere,
    /// The field lies in a union member that is not the selected one.
    NotSelected,
    Value(ParamValue),
}

/// The value at the end of a path.
pub(super) fn find(at: dynamic_struct::Reader<'_>, path: &str) -> Result<Found> {
    let (name, rest) = split(path);
    let Some(field) = at.get_schema().find_field_by_name(name)? else {
        let member = if path == ARM { selected(at)? } else { None };
        return Ok(match member {
            Some(member) => Found::Value(ParamValue::Text(name_of(member)?.to_string())),
            None => Found::Nowhere,
        });
    };
    if !reachable(at, field)? {
        return Ok(Found::NotSelected);
    }
    Ok(match (at.get(field)?, rest) {
        (dynamic_value::Reader::Struct(inner), Some(rest)) => find(inner, rest)?,
        (value, None) => leaf(value)?.map_or(Found::Nowhere, Found::Value),
        _ => Found::Nowhere,
    })
}

/// Writes the value at the end of a path. `false` when it has no place there: the
/// schema has no such field, the field lies in a union member that is not the
/// selected one, or the value does not fit the type of the field.
pub(super) fn place(
    at: dynamic_struct::Builder<'_>,
    path: &str,
    value: &ParamValue,
) -> Result<bool> {
    let (name, rest) = split(path);
    let Some(field) = at.get_schema().find_field_by_name(name)? else {
        return if path == ARM {
            select(at, value)
        } else {
            Ok(false)
        };
    };
    if !reachable(at.reborrow_as_reader(), field)? {
        return Ok(false);
    }
    let Some(rest) = rest else {
        return put(at, field, value);
    };
    match at.get(field)? {
        dynamic_value::Builder::Struct(inner) => place(inner, rest, value),
        _ => Ok(false),
    }
}

/// The selected member of the union of a struct, when it has a union.
pub(super) fn selected(at: dynamic_struct::Reader<'_>) -> Result<Option<Field>> {
    let member = at.which()?;
    if member.is_none() && !at.get_schema().get_union_fields()?.is_empty() {
        return Err(Error::failed(
            "a union has a member selected that this schema does not have".into(),
        ));
    }
    Ok(member)
}

/// The value of a field, when the field is one parameter.
pub(super) fn leaf(value: dynamic_value::Reader<'_>) -> Result<Option<ParamValue>> {
    use dynamic_value::Reader;
    Ok(Some(match value {
        Reader::Bool(value) => ParamValue::Bool(value),
        Reader::Int8(value) => ParamValue::Int(value.into()),
        Reader::Int16(value) => ParamValue::Int(value.into()),
        Reader::Int32(value) => ParamValue::Int(value.into()),
        Reader::Int64(value) => ParamValue::Int(value),
        Reader::UInt8(value) => ParamValue::Uint(value.into()),
        Reader::UInt16(value) => ParamValue::Uint(value.into()),
        Reader::UInt32(value) => ParamValue::Uint(value.into()),
        Reader::UInt64(value) => ParamValue::Uint(value),
        Reader::Float32(value) => ParamValue::Float(value.into()),
        Reader::Float64(value) => ParamValue::Float(value),
        Reader::Enum(value) => ParamValue::Text(word(value)?),
        Reader::Text(value) => ParamValue::Text(value.to_string()?),
        Reader::List(items) => return list(items),
        Reader::Struct(at) => return chosen(at),
        Reader::Void | Reader::Data(_) | Reader::AnyPointer(_) | Reader::Capability(_) => {
            return Ok(None)
        }
    }))
}

/// The name of a field.
pub(super) fn name_of(field: Field) -> Result<&'static str> {
    Ok(field.get_proto().get_name()?.to_str()?)
}

/// The number of an enumerant by its name.
pub(super) fn enumerant(schema: EnumSchema, name: &str) -> Result<Option<u16>> {
    for item in schema.get_enumerants()? {
        if item.get_proto().get_name()?.to_str()? == name {
            return Ok(Some(item.get_ordinal()));
        }
    }
    Ok(None)
}

fn split(path: &str) -> (&str, Option<&str>) {
    match path.split_once('.') {
        Some((name, rest)) => (name, Some(rest)),
        None => (path, None),
    }
}

/// Whether a field lies outside of the union of its struct or is the selected
/// member. The storage of another member holds something else.
fn reachable(at: dynamic_struct::Reader<'_>, field: Field) -> Result<bool> {
    if field.get_proto().get_discriminant_value() == NO_DISCRIMINANT {
        return Ok(true);
    }
    Ok(selected(at)?.is_some_and(|member| member.get_index() == field.get_index()))
}

/// The name of an enumerant.
pub(super) fn word(value: dynamic_value::Enum) -> Result<String> {
    let Some(item) = value.get_enumerant()? else {
        return Err(Error::failed(format!(
            "an enumeration has the value {}, which this schema does not have",
            value.get_value()
        )));
    };
    Ok(item.get_proto().get_name()?.to_string()?)
}

fn list(items: dynamic_list::Reader<'_>) -> Result<Option<ParamValue>> {
    Ok(match items.element_type().which() {
        TypeVariant::Int8
        | TypeVariant::Int16
        | TypeVariant::Int32
        | TypeVariant::Int64
        | TypeVariant::UInt8
        | TypeVariant::UInt16
        | TypeVariant::UInt32
        | TypeVariant::UInt64 => Some(ParamValue::IntList(gather(items, |item| match item {
            ParamValue::Int(number) => Some(number),
            ParamValue::Uint(number) => i64::try_from(number).ok(),
            _ => None,
        })?)),
        TypeVariant::Float32 | TypeVariant::Float64 => {
            Some(ParamValue::FloatList(gather(items, |item| match item {
                ParamValue::Float(number) => Some(number),
                _ => None,
            })?))
        }
        TypeVariant::Text => Some(ParamValue::TextList(gather(items, |item| match item {
            ParamValue::Text(text) => Some(text),
            _ => None,
        })?)),
        _ => None,
    })
}

fn gather<T>(
    items: dynamic_list::Reader<'_>,
    take: impl Fn(ParamValue) -> Option<T>,
) -> Result<Vec<T>> {
    items
        .iter()
        .map(|item| {
            leaf(item?)?.and_then(&take).ok_or_else(|| {
                Error::failed("a list has an element that no parameter can hold".into())
            })
        })
        .collect()
}

/// The value of a small union that stands for one parameter. There are two kinds:
/// an optional value (`unset` or `value`), and a number that can also be a word
/// (`conditionDriven` or `limited`), which is text in the catalog.
fn chosen(at: dynamic_struct::Reader<'_>) -> Result<Option<ParamValue>> {
    let Some(member) = selected(at)? else {
        return Ok(None);
    };
    let value = at.get(member)?;
    if matches!(value, dynamic_value::Reader::Void) {
        return Ok(Some(match name_of(member)? {
            UNSET => ParamValue::Unset,
            name => ParamValue::Text(name.to_string()),
        }));
    }
    let optional = at.get_schema().find_field_by_name(UNSET)?.is_some();
    Ok(leaf(value)?.map(|value| {
        if optional {
            value
        } else {
            ParamValue::Text(value.to_string())
        }
    }))
}

/// Selects the union member with the name `value`.
fn select(mut at: dynamic_struct::Builder<'_>, value: &ParamValue) -> Result<bool> {
    let ParamValue::Text(name) = value else {
        return Ok(false);
    };
    let Some(member) = at.get_schema().find_field_by_name(name)? else {
        return Ok(false);
    };
    if member.get_proto().get_discriminant_value() == NO_DISCRIMINANT {
        return Ok(false);
    }
    let now = selected(at.reborrow_as_reader())?;
    if now.is_none_or(|now| now.get_index() != member.get_index()) {
        at.clear(member)?;
    }
    Ok(true)
}

fn put(mut at: dynamic_struct::Builder<'_>, field: Field, value: &ParamValue) -> Result<bool> {
    let kind = field.get_type();
    match kind.which() {
        TypeVariant::Struct(_) => match at.get(field)? {
            dynamic_value::Builder::Struct(inner) => choose(inner, value),
            _ => Ok(false),
        },
        TypeVariant::List(element) => put_list(at, field, element, value),
        _ => match scalar(kind, value)? {
            Some(value) => {
                at.set(field, value)?;
                Ok(true)
            }
            None => Ok(false),
        },
    }
}

/// The counterpart of [`chosen`].
fn choose(mut at: dynamic_struct::Builder<'_>, value: &ParamValue) -> Result<bool> {
    let mut payload = None;
    for member in at.get_schema().get_union_fields()? {
        if !matches!(member.get_type().which(), TypeVariant::Void) {
            payload = Some(member);
            continue;
        }
        let name = name_of(member)?;
        let meant = match value {
            ParamValue::Unset => name == UNSET,
            // An optional text can be the word `unset`.
            ParamValue::Text(text) => name != UNSET && name == text,
            _ => false,
        };
        if meant {
            at.clear(member)?;
            return Ok(true);
        }
    }
    let Some(payload) = payload else {
        return Ok(false);
    };
    match (payload.get_type().which(), value) {
        (TypeVariant::Text | TypeVariant::Enum(_), _) => put(at, payload, value),
        (_, ParamValue::Text(text)) => match parse_loose_number(text) {
            Ok(number) => put(at, payload, &number),
            Err(_) => Ok(false),
        },
        _ => put(at, payload, value),
    }
}

fn put_list(
    at: dynamic_struct::Builder<'_>,
    field: Field,
    element: Type,
    value: &ParamValue,
) -> Result<bool> {
    let items: Vec<ParamValue> = match value {
        ParamValue::IntList(items) => items.iter().copied().map(ParamValue::Int).collect(),
        ParamValue::FloatList(items) => items.iter().copied().map(ParamValue::Float).collect(),
        ParamValue::TextList(items) => items.iter().cloned().map(ParamValue::Text).collect(),
        _ => return Ok(false),
    };
    let mut values = Vec::with_capacity(items.len());
    for item in &items {
        match scalar(element, item)? {
            Some(value) => values.push(value),
            None => return Ok(false),
        }
    }
    let Ok(length) = u32::try_from(values.len()) else {
        return Ok(false);
    };
    let dynamic_value::Builder::List(mut list) = at.initn(field, length)? else {
        return Ok(false);
    };
    for (index, value) in (0..length).zip(values) {
        list.set(index, value)?;
    }
    Ok(true)
}

/// A value in the exact type of a field, when it fits.
fn scalar(kind: Type, value: &ParamValue) -> Result<Option<dynamic_value::Reader<'_>>> {
    use dynamic_value::Reader;
    Ok(match (kind.which(), value) {
        (TypeVariant::Bool, ParamValue::Bool(value)) => Some(Reader::Bool(*value)),
        (TypeVariant::Float64, ParamValue::Float(value)) => Some(Reader::Float64(*value)),
        (TypeVariant::Float64, ParamValue::Int(value)) => Some(Reader::Float64(*value as f64)),
        (TypeVariant::Float64, ParamValue::Uint(value)) => Some(Reader::Float64(*value as f64)),
        (TypeVariant::Text, ParamValue::Text(value)) => Some(Reader::Text(value.as_str().into())),
        (TypeVariant::Enum(raw), ParamValue::Text(name)) => {
            let schema: EnumSchema = raw.into();
            enumerant(schema, name)?
                .map(|number| Reader::Enum(dynamic_value::Enum::new(number, schema)))
        }
        (kind, ParamValue::Int(value)) => integer(kind, (*value).into()),
        (kind, ParamValue::Uint(value)) => integer(kind, (*value).into()),
        _ => None,
    })
}

fn integer(kind: TypeVariant, value: i128) -> Option<dynamic_value::Reader<'static>> {
    use dynamic_value::Reader;
    match kind {
        TypeVariant::Int8 => value.try_into().ok().map(Reader::Int8),
        TypeVariant::Int16 => value.try_into().ok().map(Reader::Int16),
        TypeVariant::Int32 => value.try_into().ok().map(Reader::Int32),
        TypeVariant::Int64 => value.try_into().ok().map(Reader::Int64),
        TypeVariant::UInt8 => value.try_into().ok().map(Reader::UInt8),
        TypeVariant::UInt16 => value.try_into().ok().map(Reader::UInt16),
        TypeVariant::UInt32 => value.try_into().ok().map(Reader::UInt32),
        TypeVariant::UInt64 => value.try_into().ok().map(Reader::UInt64),
        _ => None,
    }
}
