use serde_json::{Map, Value};

const SCHEMA: &str = include_str!("../../../../schema/contract-v1.schema.json");

pub fn schema() -> Result<Value, String> {
    serde_json::from_str(SCHEMA).map_err(|e| e.to_string())
}

pub fn definition<'a>(root: &'a Value, name: &str) -> Result<&'a Value, String> {
    root.pointer(&format!("/$defs/{name}"))
        .ok_or_else(|| format!("schema has no definition {name}"))
}

fn resolve<'a>(root: &'a Value, node: &'a Value) -> Result<&'a Value, String> {
    match node.get("$ref").and_then(Value::as_str) {
        Some(reference) => {
            let pointer = reference
                .strip_prefix('#')
                .ok_or_else(|| format!("external reference {reference}"))?;
            root.pointer(pointer)
                .ok_or_else(|| format!("dangling reference {reference}"))
        }
        None => Ok(node),
    }
}

fn type_matches(expected: &str, value: &Value) -> bool {
    match expected {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        "integer" => value.is_u64() || value.is_i64(),
        "number" => value.is_number(),
        _ => false,
    }
}

fn check_type(node: &Value, value: &Value, path: &str) -> Result<(), String> {
    let Some(kind) = node.get("type") else {
        return Ok(());
    };
    let allowed: Vec<&str> = match kind {
        Value::String(one) => vec![one.as_str()],
        Value::Array(many) => many.iter().filter_map(Value::as_str).collect(),
        _ => return Err(format!("{path}: malformed type")),
    };
    if allowed.iter().any(|t| type_matches(t, value)) {
        Ok(())
    } else {
        Err(format!("{path}: {value} is not {allowed:?}"))
    }
}

fn check_scalar(node: &Value, value: &Value, path: &str) -> Result<(), String> {
    if let Some(options) = node.get("enum").and_then(Value::as_array)
        && !options.contains(value)
    {
        return Err(format!("{path}: {value} not in {options:?}"));
    }
    if let (Some(min), Some(number)) = (node.get("minimum").and_then(Value::as_f64), value.as_f64())
        && number < min
    {
        return Err(format!("{path}: {number} below {min}"));
    }
    if let (Some(pattern), Some(text)) =
        (node.get("pattern").and_then(Value::as_str), value.as_str())
        && !known_pattern_matches(pattern, text)
    {
        return Err(format!("{path}: {text} does not match {pattern}"));
    }
    Ok(())
}

fn known_pattern_matches(pattern: &str, text: &str) -> bool {
    match pattern {
        "^[0-9a-f]{8}$" => {
            let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
            text.len() == 8 && text.bytes().all(hex)
        }
        "^(auto|window|[1-9][0-9]?:[1-9][0-9]?)$" => {
            let term = |t: &str| {
                t.parse::<u8>()
                    .is_ok_and(|n| (1..=99).contains(&n) && n.to_string() == t)
            };
            matches!(text, "auto" | "window")
                || text
                    .split_once(':')
                    .is_some_and(|(wide, tall)| term(wide) && term(tall))
        }
        "^(ds|stable|unlimited|[1-9][0-9]{1,3})$" => {
            let rate = text.parse::<u16>().ok();
            matches!(text, "ds" | "stable" | "unlimited")
                || rate.is_some_and(|n| (10..=9_999).contains(&n) && n.to_string() == text)
        }
        _ => unreachable!("unsupported pattern {pattern}"),
    }
}

fn check_object(
    root: &Value,
    node: &Value,
    object: &Map<String, Value>,
    path: &str,
) -> Result<(), String> {
    let properties = node.get("properties").and_then(Value::as_object);
    for required in node
        .get("required")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let key = required.as_str().ok_or("malformed required")?;
        if !object.contains_key(key) {
            return Err(format!("{path}: missing {key}"));
        }
    }
    for (key, child) in object {
        match properties.and_then(|p| p.get(key)) {
            Some(child_schema) => validate(root, child_schema, child, &format!("{path}.{key}"))?,
            None if node.get("additionalProperties") == Some(&Value::Bool(false)) => {
                return Err(format!("{path}: unexpected {key}"));
            }
            None => {}
        }
    }
    Ok(())
}

fn check_array(root: &Value, node: &Value, items: &[Value], path: &str) -> Result<(), String> {
    let len = items.len() as u64;
    if node
        .get("minItems")
        .and_then(Value::as_u64)
        .is_some_and(|min| len < min)
        || node
            .get("maxItems")
            .and_then(Value::as_u64)
            .is_some_and(|max| len > max)
    {
        return Err(format!("{path}: {len} items out of bounds"));
    }
    if let Some(item_schema) = node.get("items") {
        for (i, item) in items.iter().enumerate() {
            validate(root, item_schema, item, &format!("{path}[{i}]"))?;
        }
    }
    Ok(())
}

const CHECKED_KEYWORDS: [&str; 12] = [
    "$ref",
    "type",
    "enum",
    "pattern",
    "minimum",
    "items",
    "minItems",
    "maxItems",
    "properties",
    "required",
    "additionalProperties",
    "oneOf",
];

fn check_keywords(node: &Value, path: &str) -> Result<(), String> {
    let Some(keywords) = node.as_object() else {
        return Err(format!("{path}: a schema node must be an object"));
    };
    for (keyword, value) in keywords {
        if !CHECKED_KEYWORDS.contains(&keyword.as_str()) {
            return Err(format!("{path}: keyword {keyword} is not checked"));
        }
        let children: Vec<(&str, &Value)> = match (keyword.as_str(), value) {
            ("$ref", _) if keywords.len() > 1 => {
                return Err(format!("{path}: keywords beside $ref are not checked"));
            }
            ("additionalProperties", Value::Bool(false)) => Vec::new(),
            ("additionalProperties", _) => {
                return Err(format!("{path}: only closed objects are checked"));
            }
            ("properties", Value::Object(map)) => {
                map.iter().map(|(k, v)| (k.as_str(), v)).collect()
            }
            ("oneOf", Value::Array(all)) => all.iter().map(|v| ("oneOf", v)).collect(),
            ("items", item) => vec![("items", item)],
            _ => Vec::new(),
        };
        for (name, child) in children {
            check_keywords(child, &format!("{path}/{name}"))?;
        }
    }
    Ok(())
}

fn validate(root: &Value, node: &Value, value: &Value, path: &str) -> Result<(), String> {
    let node = resolve(root, node)?;
    if let Some(branches) = node.get("oneOf").and_then(Value::as_array) {
        let matches = branches
            .iter()
            .filter(|branch| validate(root, branch, value, path).is_ok())
            .count();
        return if matches == 1 {
            Ok(())
        } else {
            Err(format!("{path}: {matches} oneOf branches match"))
        };
    }
    check_type(node, value, path)?;
    check_scalar(node, value, path)?;
    match value {
        Value::Object(object) => check_object(root, node, object, path),
        Value::Array(items) => check_array(root, node, items, path),
        _ => Ok(()),
    }
}

pub fn assert_valid(name: &str, json: &str) -> Result<(), String> {
    let root = schema()?;
    let value: Value = serde_json::from_str(json).map_err(|e| format!("{e}: {json}"))?;
    validate(&root, definition(&root, name)?, &value, name)
}

pub fn enum_ids(root: &Value, name: &str) -> Result<Vec<String>, String> {
    let options = definition(root, name)?
        .get("enum")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{name} has no enum"))?;
    Ok(options
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect())
}

#[test]
fn every_schema_keyword_is_enforced_by_these_tests() -> Result<(), String> {
    let root = schema()?;
    let definitions = root.get("$defs").and_then(Value::as_object);
    for (name, node) in definitions.ok_or("schema has no definitions")? {
        check_keywords(node, name)?;
    }
    for unknown in ["{\"maximum\":3}", "{\"items\":{\"format\":\"date\"}}"] {
        let node: Value = serde_json::from_str(unknown).map_err(|e| e.to_string())?;
        assert!(check_keywords(&node, "node").is_err(), "{unknown}");
    }
    Ok(())
}
