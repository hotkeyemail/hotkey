use serde_json::Value;

pub fn validates(schema: &Value, value: &Value) -> bool {
    if let Some(allowed) = schema.get("enum").and_then(Value::as_array)
        && !allowed.contains(value)
    {
        return false;
    }
    match schema.get("type").and_then(Value::as_str) {
        Some("object") => validates_object(schema, value),
        Some("array") => validates_array(schema, value),
        Some("string") => value.is_string(),
        Some("integer") => value.is_i64() || value.is_u64(),
        Some("number") => value.is_number(),
        Some("boolean") => value.is_boolean(),
        Some("null") => value.is_null(),
        _ => true,
    }
}

fn validates_object(schema: &Value, value: &Value) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };
    let properties = schema.get("properties").and_then(Value::as_object);
    let required_present =
        schema
            .get("required")
            .and_then(Value::as_array)
            .is_none_or(|required| {
                required
                    .iter()
                    .filter_map(Value::as_str)
                    .all(|name| object.contains_key(name))
            });
    let closed = schema.get("additionalProperties") == Some(&Value::Bool(false));
    required_present
        && object.iter().all(
            |(name, member)| match properties.and_then(|known| known.get(name)) {
                Some(member_schema) => validates(member_schema, member),
                None => !closed,
            },
        )
}

fn validates_array(schema: &Value, value: &Value) -> bool {
    let Some(items) = value.as_array() else {
        return false;
    };
    schema
        .get("items")
        .is_none_or(|item_schema| items.iter().all(|item| validates(item_schema, item)))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn intent_schema() -> Value {
        json!({
            "type": "object",
            "properties": {
                "intent": {"type": "string", "enum": ["none", "open_link"]},
                "phrase": {"type": "string"},
            },
            "required": ["intent"],
            "additionalProperties": false,
        })
    }

    #[test]
    fn accepts_a_matching_object() {
        assert!(validates(&intent_schema(), &json!({"intent": "open_link"})));
    }

    #[test]
    fn rejects_missing_required_members() {
        assert!(!validates(&intent_schema(), &json!({"phrase": "x"})));
    }

    #[test]
    fn rejects_values_outside_the_enum() {
        assert!(!validates(&intent_schema(), &json!({"intent": "delete"})));
    }

    #[test]
    fn rejects_unknown_members_when_closed() {
        assert!(!validates(
            &intent_schema(),
            &json!({"intent": "none", "extra": 1})
        ));
    }

    #[test]
    fn checks_array_items_and_scalar_types() {
        let schema = json!({"type": "array", "items": {"type": "integer"}});
        assert!(validates(&schema, &json!([1, 2])));
        assert!(!validates(&schema, &json!([1, "2"])));
        assert!(!validates(&schema, &json!("1")));
    }
}
