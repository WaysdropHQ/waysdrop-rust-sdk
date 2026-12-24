//! The copy of the contract in `contract/courier`, for the courier tests.

#![allow(dead_code)]

#[path = "../../contract/generate.rs"]
pub mod generate;

use std::path::Path;

use generate::yaml::Yaml;
use serde_json::{json, Value};

pub fn sdk() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

pub fn to_json(node: &Yaml) -> Value {
    match node {
        Yaml::Null => Value::Null,
        Yaml::Bool(b) => json!(b),
        Yaml::Int(i) => json!(i),
        Yaml::Float(f) => json!(f),
        Yaml::Str(s) => json!(s),
        Yaml::Seq(items) => Value::Array(items.iter().map(to_json).collect()),
        Yaml::Map(entries) => Value::Object(
            entries
                .iter()
                .map(|(k, v)| (k.clone(), to_json(v)))
                .collect(),
        ),
    }
}

/// `data` of the success example of one operation.
pub fn example_data(contract: &Yaml, operation_id: &str) -> Value {
    let operation = contract
        .get("paths")
        .unwrap()
        .entries()
        .iter()
        .flat_map(|(_, methods)| methods.entries())
        .find(|(_, o)| o.get("operationId").and_then(Yaml::str) == Some(operation_id))
        .map(|(_, o)| o)
        .expect("an operation of the contract");
    let (_, response) = operation
        .get("responses")
        .unwrap()
        .entries()
        .iter()
        .find(|(status, _)| status.starts_with('2'))
        .unwrap();
    let media = response
        .get("content")
        .and_then(|c| c.get("application/json"))
        .unwrap();
    to_json(media.get("example").unwrap())["data"].clone()
}
