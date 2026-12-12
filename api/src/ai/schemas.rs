//! Structured-output types and the JSON schemas sent to the model.
//!
//! Schemas follow the structured-output rules: every object has `additionalProperties: false`
//! and lists all properties in `required`; no numeric/string constraints (minLength etc.).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CoreAssistOutput {
    pub level: u8,
    pub text: String,
}

pub const CORE_ASSIST_SCHEMA_NAME: &str = "core_assist";

pub fn core_assist_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "level": { "type": "integer", "enum": [1, 2, 3] },
            "text": { "type": "string" }
        },
        "required": ["level", "text"],
        "additionalProperties": false
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::legacy_flows::{material_focuses_schema, plan_suggest_schema};

    /// Every object node must close its properties and require all of them.
    fn assert_strict(v: &Value, path: &str) {
        match v {
            Value::Object(m) => {
                if m.get("type") == Some(&json!("object")) {
                    assert_eq!(m.get("additionalProperties"), Some(&json!(false)), "{path}");
                    let props: Vec<&String> = m["properties"].as_object().unwrap().keys().collect();
                    let req: Vec<&str> = m["required"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|r| r.as_str().unwrap())
                        .collect();
                    for p in props {
                        assert!(req.contains(&p.as_str()), "{path}.{p} not required");
                    }
                }
                for forbidden in ["minLength", "maxLength", "minimum", "maximum", "minItems"] {
                    assert!(!m.contains_key(forbidden), "{path} uses {forbidden}");
                }
                for (k, child) in m {
                    assert_strict(child, &format!("{path}.{k}"));
                }
            }
            Value::Array(a) => a.iter().for_each(|c| assert_strict(c, path)),
            _ => {}
        }
    }

    #[test]
    fn schemas_are_strict() {
        assert_strict(&core_assist_schema(), "core");
        assert_strict(&plan_suggest_schema(), "plan");
        assert_strict(&material_focuses_schema(), "material");
    }
}
