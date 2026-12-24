//! Builders for the JSON schemas sent to a provider. Properties are listed in the order they are
//! written: the gateway emits fields in schema order, and `serde_json`'s `preserve_order` keeps
//! it (see `schemas_keep_their_written_property_order`).

use serde_json::{json, Value};

pub(crate) fn string() -> Value {
    json!({ "type": "string" })
}

pub(crate) fn integer() -> Value {
    json!({ "type": "integer" })
}

pub(crate) fn array(items: Value) -> Value {
    json!({ "type": "array", "items": items })
}

pub(crate) fn b() -> Value {
    json!({ "type": "boolean" })
}

/// A string with a length cap. The gateway enforces `maxLength`/`maxItems` while decoding, which
/// is what stops gemma's repetition runaways inside long strings (a real-model run lost about
/// half its blocks to an answer repeating one sentence until max_tokens).
pub(crate) fn s_max(max: usize) -> Value {
    json!({ "type": "string", "maxLength": max })
}

/// Every string (but a choice from a list) has a `maxLength` and every array a `maxItems`,
/// down through `properties` and `items`; `anyOf` is not entered. `name` starts the paths.
#[cfg(test)]
pub(crate) fn assert_capped(schema: &Value, name: &str) {
    fn walk(v: &Value, path: &str, problems: &mut Vec<String>) {
        match v.get("type").and_then(Value::as_str) {
            Some("string") if v.get("enum").is_none() && v.get("maxLength").is_none() => {
                problems.push(format!("{path}: string without maxLength"))
            }
            Some("array") if v.get("maxItems").is_none() => {
                problems.push(format!("{path}: array without maxItems"))
            }
            Some("object") if v.get("properties").is_none() => {
                problems.push(format!("{path}: object without properties"))
            }
            _ => {}
        }
        if let Some(props) = v.get("properties").and_then(Value::as_object) {
            for (k, p) in props {
                walk(p, &format!("{path}.{k}"), problems);
            }
        }
        if let Some(items) = v.get("items") {
            walk(items, &format!("{path}[]"), problems);
        }
    }
    let mut problems = Vec::new();
    walk(schema, name, &mut problems);
    assert!(problems.is_empty(), "{problems:#?}");
}

pub(crate) fn strings_max(items: usize, chars: usize) -> Value {
    json!({ "type": "array", "items": s_max(chars), "maxItems": items })
}

pub(crate) fn enum_of(labels: &[&str]) -> Value {
    json!({ "type": "string", "enum": labels })
}

pub(crate) fn enum_array(labels: &[&str]) -> Value {
    json!({ "type": "array", "items": enum_of(labels) })
}

/// An array of plain strings.
pub(crate) fn strings() -> Value {
    json!({ "type": "array", "items": { "type": "string" } })
}

/// The schema, or null.
pub(crate) fn nullable(v: Value) -> Value {
    json!({ "anyOf": [v, { "type": "null" }] })
}

/// An object whose properties are required, in the order written (the gateway emits fields in
/// schema order; alphabetical order made gemma run away in whitespace).
pub(crate) fn obj(props: Vec<(&str, Value)>) -> Value {
    let required: Vec<&str> = props.iter().map(|(k, _)| *k).collect();
    let mut map = serde_json::Map::new();
    for (k, v) in props {
        map.insert(k.to_string(), v);
    }
    json!({
        "type": "object",
        "properties": Value::Object(map),
        "required": required,
        "additionalProperties": false
    })
}
