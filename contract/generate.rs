//! Writes `src/courier/contract.rs` from `contract/courier`: every type, enum, error code,
//! webhook object and client method of the Courier API, with the contract's own words as
//! comments. A schema shape this file does not know is an error, never a guess.
//!
//! ```text
//! cargo run --manifest-path contract/Cargo.toml                                  # write contract.rs
//! cargo run --manifest-path contract/Cargo.toml -- ../waysdrop-api-spec <ref>    # copy it first
//! ```
//!
//! `tests/courier_contract.rs` runs [`generate`] again and compares. It is a crate of its own,
//! with no dependencies, so it runs even when the SDK does not compile.

#[path = "yaml.rs"]
pub mod yaml;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use yaml::Yaml;

const EVENT_SCHEMAS: &str = "schemas/webhooks/v2";
const EVENT_FIXTURES: &str = "fixtures/webhooks/v2";
const OPENAPI: &str = "openapi/courier-api.yaml";

/// Where a schema without its own name gets one: `Schema.field`, `[]` for an array's items.
/// The name of a component here means "the values are a part of that enum".
const NAMES: &[(&str, &str)] = &[
    ("CourierAccount.company", "Company"),
    ("CourierAccount.key", "KeyInfo"),
    ("CourierAccount.key.mode", "KeyMode"),
    ("CourierAccount.liveAccess", "LiveAccess"),
    ("CourierAccount.limits", "Limits"),
    ("PickupTiming.urgency", "Urgency"),
    ("Goods.handling[]", "Handling"),
    ("Job.appOnly", "AppOnly"),
    ("Job.customerDetails", "CustomerDetails"),
    ("PracticeHelp.standHere", "PracticePoint"),
    ("PracticeHelp.standTooFar", "PracticePoint"),
    ("AcceptJobResult.status", "AcceptStatus"),
    ("PickupCode.confirmBy", "ConfirmBy"),
    ("UploadProofRequest.kind", "ProofKind"),
    ("Proof.kind", "ProofKind"),
    ("Rider.role", "RiderRole"),
    ("InvitedRider.role", "RiderRole"),
    ("RiderLocationsResult.results[]", "RiderLocationResult"),
    ("RiderLocationsResult.results[].reason", "LocationNotSaved"),
    ("VehiclePaper.paper", "PaperKind"),
    ("Vehicle.type", "VehicleType"),
    ("listJobs.state", "JobState"),
    ("listRiders.status", "RiderStatusFilter"),
    ("job.requested.status", "JobStatus"),
    ("job.requested.offers[]", "RequestedOffer"),
    ("job.request_closed.closeReason", "CloseReason"),
    ("job.assigned.status", "JobStatus"),
    ("job.unassigned.reason", "UnassignedReason"),
    ("job.changed.status", "JobStatus"),
    ("job.changed.changes[]", "JobChange"),
    ("job.changed.stops[]", "EventStop"),
    ("job.completed.stops[]", "EventStop"),
    ("EventStop.kind", "StopKind"),
    ("EventStop.status", "StopStatus"),
    ("job.cancelled.status", "JobStatus"),
    ("job.completed.status", "JobStatus"),
    ("rider.updated.status", "RiderStatus"),
    ("vehicle.updated.status", "VehicleStatus"),
    ("vehicle.updated.approval", "VehicleApproval"),
];

/// Schemas the SDK writes by hand: the envelopes it opens itself, and the two that need code.
const BY_HAND: &[&str] = &[
    "ApiSuccessResponse",
    "ApiErrorResponse",
    "CourierErrorCode",
    "JobOrRequest",
];

/// The codes the SDK makes itself, with what they mean.
const CLIENT_CODES: &[(&str, &str)] = &[
    (
        "CONNECTION_FAILED",
        "Made by the SDK: Waysdrop could not be reached.",
    ),
    (
        "REQUEST_TIMED_OUT",
        "Made by the SDK: no answer within the time limit.",
    ),
    (
        "UNEXPECTED_RESPONSE",
        "Made by the SDK: the answer is not the courier API's.",
    ),
];

/// Where the copy of the contract is, from the SDK's folder.
pub fn contract_dir(sdk: &Path) -> PathBuf {
    sdk.join("contract/courier")
}

/// The file [`generate`] makes, from the SDK's folder.
pub fn output_file(sdk: &Path) -> PathBuf {
    sdk.join("src/courier/contract.rs")
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn read_contract(sdk: &Path) -> Result<Yaml, String> {
    yaml::parse(&read(&contract_dir(sdk).join(OPENAPI))?)
}

/// Fields that let somebody finish a stop: `Debug` shows them as `***`.
const HIDDEN: &[&str] = &["code", "qrText", "dropoffCode"];

fn has_hidden(def: &StructDef) -> bool {
    def.fields.iter().any(|f| HIDDEN.contains(&f.wire.as_str()))
}

/// `$defs.Object` of one event's schema.
fn event_object(sdk: &Path, event: &str) -> Result<Yaml, String> {
    let path = contract_dir(sdk)
        .join(EVENT_SCHEMAS)
        .join(format!("{event}.v1.json"));
    let schema = yaml::parse_json(&read(&path)?)?;
    schema
        .at("$defs/Object")
        .cloned()
        .ok_or_else(|| format!("{event}: no $defs.Object"))
}

// ------------------------------------------------------------------- names

pub fn snake(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// `jobs:read`, `PACKAGE_ASSIGNED`, `job.requested` and `three_drops` as `PascalCase`.
fn pascal(value: &str) -> String {
    value
        .split(|c: char| !c.is_ascii_alphanumeric())
        .map(|word| {
            let all_caps = word.chars().all(|c| !c.is_ascii_lowercase());
            let mut chars = word.chars();
            let Some(first) = chars.next() else {
                return String::new();
            };
            let rest: String = chars.collect();
            let rest = if all_caps {
                rest.to_ascii_lowercase()
            } else {
                rest
            };
            format!("{}{rest}", first.to_ascii_uppercase())
        })
        .collect()
}

fn field_name(wire: &str) -> String {
    match wire {
        // A keyword, and only a vehicle has it.
        "type" => "vehicle_type".to_owned(),
        _ => snake(wire),
    }
}

// -------------------------------------------------------------------- text

/// The contract's words as a doc comment. Operation names get their Rust spelling, and a
/// code fence is marked as text so that rustdoc does not compile it.
struct Docs {
    operations: Vec<(String, String)>,
}

impl Docs {
    fn comment(&self, text: &str, pad: &str) -> String {
        let mut text = text.trim().to_owned();
        for (wire, rust) in &self.operations {
            text = text.replace(&format!("`{wire}`"), &format!("`{rust}`"));
        }
        let mut out = String::new();
        let mut fenced = false;
        for line in text.lines() {
            let mut line = line.trim_end().to_owned();
            if line.trim_start().starts_with("```") {
                if !fenced && line.trim() == "```" {
                    line.push_str("text");
                }
                fenced = !fenced;
            }
            let _ = writeln!(out, "{}", format!("{pad}/// {line}").trim_end());
        }
        out
    }

    fn of(&self, node: &Yaml, pad: &str) -> String {
        match node.get("description").and_then(Yaml::str) {
            Some(text) => self.comment(text, pad),
            None => String::new(),
        }
    }
}

/// `value -> what it means`, from lines like ``- `VALUE`: text``.
fn value_docs(description: &str) -> BTreeMap<String, String> {
    description
        .lines()
        .filter_map(|line| {
            let (value, rest) = line.trim().strip_prefix("- `")?.split_once('`')?;
            let text = rest.strip_prefix(": ")?;
            Some((value.to_owned(), text.to_owned()))
        })
        .collect()
}

// ----------------------------------------------------------------- the file

#[derive(Debug, Clone, Copy, Default)]
struct Direction {
    sent: bool,
    received: bool,
}

struct EnumDef {
    docs: String,
    values: Vec<String>,
    value_docs: BTreeMap<String, String>,
    direction: Direction,
}

struct Field {
    wire: String,
    docs: String,
    /// The type without `Option`.
    ty: String,
    required: bool,
    nullable: bool,
}

struct StructDef {
    docs: String,
    fields: Vec<Field>,
    direction: Direction,
}

struct Generator<'a> {
    sdk: &'a Path,
    contract: &'a Yaml,
    docs: Docs,
    /// In the order they were first seen.
    order: Vec<String>,
    enums: BTreeMap<String, EnumDef>,
    structs: BTreeMap<String, StructDef>,
    seen: BTreeSet<(String, bool)>,
}

fn name_for(path: &str) -> Result<&'static str, String> {
    NAMES
        .iter()
        .find(|(p, _)| *p == path)
        .map(|(_, name)| *name)
        .ok_or_else(|| format!("give `{path}` a name in NAMES"))
}

/// The first field that has this name in [`NAMES`].
fn name_path(name: &str) -> &str {
    NAMES
        .iter()
        .find(|(_, n)| *n == name)
        .map_or(name, |(path, _)| path)
}

fn ref_name(reference: &str) -> Result<String, String> {
    if reference.ends_with("/envelope.json") {
        return Ok("CourierEvent".to_owned());
    }
    reference
        .strip_prefix("#/components/schemas/")
        .map(str::to_owned)
        .ok_or_else(|| format!("unknown $ref {reference}"))
}

fn strings(node: Option<&Yaml>) -> Vec<String> {
    node.map(|n| {
        n.items()
            .iter()
            .filter_map(|v| v.str().map(str::to_owned))
            .collect()
    })
    .unwrap_or_default()
}

impl<'a> Generator<'a> {
    fn component(&self, name: &str) -> Result<&'a Yaml, String> {
        self.contract
            .at("components/schemas")
            .and_then(|s| s.get(name))
            .ok_or_else(|| format!("no component {name}"))
    }

    /// The Rust type of `node`, and whether it may be `null`. `path` names a schema that has
    /// no name of its own; `sent` says which way the value travels.
    fn ty(&mut self, node: &Yaml, path: &str, sent: bool) -> Result<(String, bool), String> {
        if let Some(reference) = node.get("$ref").and_then(Yaml::str) {
            let name = ref_name(reference)?;
            if name != "CourierEvent" {
                self.visit_component(&name, sent)?;
            }
            return Ok((name, false));
        }
        if let Some(value) = node.get("const") {
            return match value {
                Yaml::Bool(_) => Ok(("bool".to_owned(), false)),
                _ => match NAMES.iter().find(|(p, _)| *p == path) {
                    Some((_, name)) => {
                        self.visit_component(name, sent)?;
                        Ok(((*name).to_owned(), false))
                    }
                    None => Ok(("String".to_owned(), false)),
                },
            };
        }
        if let Some(values) = node.get("enum") {
            let nullable = values.items().contains(&Yaml::Null);
            let name = name_for(path)?;
            self.inline_enum(name, node, strings(Some(values)), sent)?;
            return Ok((name.to_owned(), nullable));
        }
        if let Some(choice) = node.get("anyOf") {
            let mut rest = choice
                .items()
                .iter()
                .filter(|c| c.get("type").and_then(Yaml::str) != Some("null"));
            return match (rest.next(), rest.next(), choice.items().len()) {
                (Some(only), None, 2) => Ok((self.ty(only, path, sent)?.0, true)),
                _ => Err(format!("unknown anyOf at {path}")),
            };
        }
        if node.get("contentMediaType").is_some() {
            return Ok(("CourierFile".to_owned(), false));
        }
        let mut types: Vec<&str> = match node.get("type") {
            Some(Yaml::Str(one)) => vec![one],
            Some(many) => many.items().iter().filter_map(Yaml::str).collect(),
            None => return Err(format!("no type at {path}")),
        };
        let nullable = types.contains(&"null");
        types.retain(|t| *t != "null");
        let ty = match types.as_slice() {
            ["string"] => "String".to_owned(),
            ["integer"] => "i64".to_owned(),
            ["number"] => "f64".to_owned(),
            ["boolean"] => "bool".to_owned(),
            ["array"] => {
                let items = node
                    .get("items")
                    .ok_or_else(|| format!("no items at {path}"))?;
                format!("Vec<{}>", self.ty(items, &format!("{path}[]"), sent)?.0)
            }
            ["object"] if node.get("properties").is_some() => {
                let name = name_for(path)?;
                if self
                    .contract
                    .at("components/schemas")
                    .and_then(|s| s.get(name))
                    .is_some()
                {
                    self.same_as_component(name, node)?;
                    self.visit_component(name, sent)?;
                } else {
                    // Fields of a shared shape are named after the shape, not the first user.
                    let inner = if name == "EventStop" { name } else { path };
                    self.object(name, inner, node, sent)?;
                }
                name.to_owned()
            }
            ["object"] => "serde_json::Map<String, serde_json::Value>".to_owned(),
            _ => return Err(format!("unknown schema at {path}")),
        };
        Ok((ty, nullable))
    }

    fn same_as_component(&self, name: &str, node: &Yaml) -> Result<(), String> {
        let keys = |n: &Yaml| -> Vec<String> {
            n.get("properties")
                .map(|p| p.entries().iter().map(|(k, _)| k.clone()).collect())
                .unwrap_or_default()
        };
        if keys(self.component(name)?) == keys(node) {
            Ok(())
        } else {
            Err(format!("an inline object is not the component {name}"))
        }
    }

    fn inline_enum(
        &mut self,
        name: &str,
        node: &Yaml,
        values: Vec<String>,
        sent: bool,
    ) -> Result<(), String> {
        if let Some(schema) = self
            .contract
            .at("components/schemas")
            .and_then(|s| s.get(name))
        {
            let known = strings(schema.get("enum"));
            if let Some(missing) = values.iter().find(|v| !known.contains(v)) {
                return Err(format!("{missing} is not a value of {name}"));
            }
            return self.visit_component(name, sent);
        }
        let docs = match self.docs.of(node, "") {
            docs if docs.is_empty() => format!("/// The values of `{}`.\n", name_path(name)),
            docs => docs,
        };
        let notes = node
            .get("description")
            .and_then(Yaml::str)
            .map(value_docs)
            .unwrap_or_default();
        self.add_enum(name, docs, values, notes, sent)
    }

    fn add_enum(
        &mut self,
        name: &str,
        docs: String,
        values: Vec<String>,
        notes: BTreeMap<String, String>,
        sent: bool,
    ) -> Result<(), String> {
        if !self.enums.contains_key(name) {
            self.order.push(name.to_owned());
        }
        let def = self
            .enums
            .entry(name.to_owned())
            .or_insert_with(|| EnumDef {
                docs,
                values: values.clone(),
                value_docs: notes,
                direction: Direction::default(),
            });
        if def.values != values {
            return Err(format!("two different enums are both called {name}"));
        }
        def.direction.sent |= sent;
        def.direction.received |= !sent;
        Ok(())
    }

    fn visit_component(&mut self, name: &str, sent: bool) -> Result<(), String> {
        if BY_HAND.contains(&name) {
            if name == "JobOrRequest" {
                self.visit_component("JobRequest", sent)?;
                self.visit_component("Job", sent)?;
            }
            return Ok(());
        }
        if !self.seen.insert((name.to_owned(), sent)) {
            return Ok(());
        }
        let schema = self.component(name)?;
        if let Some(values) = schema.get("enum") {
            let docs = self.docs.of(schema, "");
            let notes = schema
                .get("description")
                .and_then(Yaml::str)
                .map(value_docs)
                .unwrap_or_default();
            return self.add_enum(name, docs, strings(Some(values)), notes, sent);
        }
        self.object(name, name, schema, sent)
    }

    fn object(&mut self, name: &str, path: &str, schema: &Yaml, sent: bool) -> Result<(), String> {
        let required = strings(schema.get("required"));
        let mut fields = Vec::new();
        for (wire, property) in schema
            .get("properties")
            .map(Yaml::entries)
            .unwrap_or_default()
        {
            let (ty, nullable) = self.ty(property, &format!("{path}.{wire}"), sent)?;
            let docs = match property.get("description") {
                Some(_) => self.docs.of(property, "    "),
                // The contract says nothing: say which field of the API it is.
                None => format!("    /// `{wire}`.\n"),
            };
            fields.push(Field {
                wire: wire.clone(),
                docs,
                ty,
                required: required.contains(wire),
                nullable,
            });
        }
        let docs = match self.docs.of(schema, "") {
            docs if docs.is_empty() => format!("/// What `{path}` holds.\n"),
            docs => docs,
        };
        match self.structs.get_mut(name) {
            Some(def) => {
                let shape = |fields: &[Field]| -> Vec<(String, String, bool, bool)> {
                    fields
                        .iter()
                        .map(|f| (f.wire.clone(), f.ty.clone(), f.required, f.nullable))
                        .collect()
                };
                if shape(&def.fields) != shape(&fields) {
                    return Err(format!("two different objects are both called {name}"));
                }
                def.direction.sent |= sent;
                def.direction.received |= !sent;
            }
            None => {
                self.order.push(name.to_owned());
                let direction = Direction {
                    sent,
                    received: !sent,
                };
                self.structs.insert(
                    name.to_owned(),
                    StructDef {
                        docs,
                        fields,
                        direction,
                    },
                );
            }
        }
        Ok(())
    }

    fn write_enum(&self, out: &mut String, name: &str, def: &EnumDef) {
        let closed = def.direction.sent && !def.direction.received;
        let kind = if closed { "closed_enum" } else { "open_enum" };
        let _ = writeln!(out, "{kind}! {{");
        for line in def.docs.lines() {
            let _ = writeln!(out, "    {line}");
        }
        let _ = writeln!(out, "    {name} {{");
        for value in &def.values {
            if let Some(note) = def.value_docs.get(value) {
                out.push_str(&self.docs.comment(note, "        "));
            } else {
                let _ = writeln!(out, "        /// `{value}`.");
            }
            let _ = writeln!(out, "        {} = {value:?},", pascal(value));
        }
        let _ = writeln!(out, "    }}\n}}\n");
    }

    /// A `Debug` that shows the [`HIDDEN`] fields of a struct as `***`.
    fn write_debug(&self, out: &mut String, name: &str, def: &StructDef) {
        let _ = writeln!(out, "impl std::fmt::Debug for {name} {{");
        let _ = writeln!(
            out,
            "    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {{"
        );
        let _ = writeln!(out, "        f.debug_struct({name:?})");
        for field in &def.fields {
            let rust = field_name(&field.wire);
            let value = if !HIDDEN.contains(&field.wire.as_str()) {
                format!("&self.{rust}")
            } else if field.nullable || !field.required {
                format!("&self.{rust}.as_ref().map(|_| super::Hidden)")
            } else {
                "&super::Hidden".to_owned()
            };
            let _ = writeln!(out, "            .field({rust:?}, {value})");
        }
        let _ = writeln!(out, "            .finish()\n    }}\n}}\n");
    }

    fn write_struct(&self, out: &mut String, name: &str, def: &StructDef) -> Result<(), String> {
        match (def.direction.sent, def.direction.received) {
            (true, true) => Err(format!("{name} is both sent and received")),
            (true, false) => {
                self.write_request(out, name, def);
                Ok(())
            }
            _ => {
                out.push_str(&def.docs);
                let debug = if has_hidden(def) { "" } else { "Debug, " };
                let _ = writeln!(
                    out,
                    "#[derive({debug}Clone, PartialEq, Serialize, Deserialize)]"
                );
                let _ = writeln!(out, "#[non_exhaustive]\npub struct {name} {{");
                for field in &def.fields {
                    out.push_str(&field.docs);
                    let rust = field_name(&field.wire);
                    let mut attributes = Vec::new();
                    if rust != field.wire {
                        attributes.push(format!("rename = {:?}", field.wire));
                    }
                    if !field.required {
                        attributes
                            .push("default, skip_serializing_if = \"Option::is_none\"".to_owned());
                    }
                    if !attributes.is_empty() {
                        let _ = writeln!(out, "    #[serde({})]", attributes.join(", "));
                    }
                    let ty = if field.nullable || !field.required {
                        format!("Option<{}>", field.ty)
                    } else {
                        field.ty.clone()
                    };
                    let _ = writeln!(out, "    pub {rust}: {ty},");
                }
                let _ = writeln!(out, "}}\n");
                if has_hidden(def) {
                    self.write_debug(out, name, def);
                }
                Ok(())
            }
        }
    }

    /// A request body: `new` takes what is required, a method sets each thing that is not, so
    /// that a new optional field breaks no caller.
    fn write_request(&self, out: &mut String, name: &str, def: &StructDef) {
        let has_file = def.fields.iter().any(|f| f.ty == "CourierFile");
        let derives = match (has_file, has_hidden(def)) {
            (true, false) => "Debug",
            (true, true) => "",
            (false, false) => "Debug, Clone, PartialEq, Serialize",
            (false, true) => "Clone, PartialEq, Serialize",
        };
        out.push_str(&def.docs);
        let _ = writeln!(
            out,
            "#[derive({derives})]\n#[non_exhaustive]\npub struct {name} {{"
        );
        for field in &def.fields {
            out.push_str(&field.docs);
            let rust = field_name(&field.wire);
            if !has_file {
                let mut attributes = Vec::new();
                if rust != field.wire {
                    attributes.push(format!("rename = {:?}", field.wire));
                }
                if !field.required {
                    attributes.push("skip_serializing_if = \"Option::is_none\"".to_owned());
                }
                if !attributes.is_empty() {
                    let _ = writeln!(out, "    #[serde({})]", attributes.join(", "));
                }
            }
            let ty = match (field.required, field.nullable) {
                (true, false) => field.ty.clone(),
                (false, true) => format!("Option<Option<{}>>", field.ty),
                _ => format!("Option<{}>", field.ty),
            };
            let _ = writeln!(out, "    pub {rust}: {ty},");
        }
        let _ = writeln!(out, "}}\n");
        if has_hidden(def) {
            self.write_debug(out, name, def);
        }
        let _ = writeln!(out, "impl {name} {{");

        let argument = |field: &Field| -> (String, String) {
            let rust = field_name(&field.wire);
            match field.ty.as_str() {
                "String" => (
                    format!("{rust}: impl Into<String>"),
                    format!("{rust}.into()"),
                ),
                "Vec<String>" => (
                    format!("{rust}: impl IntoIterator<Item = impl Into<String>>"),
                    format!("{rust}.into_iter().map(Into::into).collect()"),
                ),
                ty => match ty.strip_prefix("Vec<").and_then(|t| t.strip_suffix('>')) {
                    Some(item) => (
                        format!("{rust}: impl IntoIterator<Item = {item}>"),
                        format!("{rust}.into_iter().collect()"),
                    ),
                    None => (format!("{rust}: {ty}"), rust),
                },
            }
        };

        let required: Vec<&Field> = def.fields.iter().filter(|f| f.required).collect();
        let arguments: Vec<String> = required.iter().map(|f| argument(f).0).collect();
        let _ = writeln!(
            out,
            "    /// With everything the API requires; the rest is set by the other methods."
        );
        if required.is_empty() {
            let _ = writeln!(out, "    #[allow(clippy::new_without_default)]");
        }
        let _ = writeln!(
            out,
            "    pub fn new({}) -> Self {{\n        Self {{",
            arguments.join(", ")
        );
        for field in &def.fields {
            let rust = field_name(&field.wire);
            if !field.required {
                let _ = writeln!(out, "            {rust}: None,");
            } else {
                let value = argument(field).1;
                let value = if field.nullable {
                    format!("Some({value})")
                } else {
                    value
                };
                if value == rust {
                    let _ = writeln!(out, "            {rust},");
                } else {
                    let _ = writeln!(out, "            {rust}: {value},");
                }
            }
        }
        let _ = writeln!(out, "        }}\n    }}");
        for field in def.fields.iter().filter(|f| !f.required) {
            let rust = field_name(&field.wire);
            let (parameter, value) = argument(field);
            let value = if field.nullable {
                format!("Some(Some({value}))")
            } else {
                format!("Some({value})")
            };
            let _ = writeln!(out, "\n    /// Sets `{}`.", field.wire);
            let _ = writeln!(out, "    pub fn {rust}(mut self, {parameter}) -> Self {{");
            let _ = writeln!(out, "        self.{rust} = {value};\n        self\n    }}");
            if field.nullable {
                let _ = writeln!(
                    out,
                    "\n    /// Sends `{}: null`, which empties it.",
                    field.wire
                );
                let _ = writeln!(out, "    pub fn clear_{rust}(mut self) -> Self {{");
                let _ = writeln!(
                    out,
                    "        self.{rust} = Some(None);\n        self\n    }}"
                );
            }
        }
        let _ = writeln!(out, "}}\n");
    }
}

// ------------------------------------------------------------- operations

struct Parameter<'a> {
    name: &'a str,
    place: &'a str,
    required: bool,
    node: &'a Yaml,
}

struct Operation<'a> {
    wire: &'a str,
    verb: String,
    path: &'a str,
    node: &'a Yaml,
    parameters: Vec<Parameter<'a>>,
}

fn operations(contract: &Yaml) -> Result<Vec<Operation<'_>>, String> {
    let mut out = Vec::new();
    for (path, methods) in contract.get("paths").map(Yaml::entries).unwrap_or_default() {
        for (verb, node) in methods.entries() {
            let wire = node
                .get("operationId")
                .and_then(Yaml::str)
                .ok_or("no operationId")?;
            let mut parameters = Vec::new();
            for p in node.get("parameters").map(Yaml::items).unwrap_or_default() {
                let p = match p.get("$ref").and_then(Yaml::str) {
                    Some(r) => contract
                        .at(r.trim_start_matches("#/"))
                        .ok_or_else(|| format!("no {r}"))?,
                    None => p,
                };
                parameters.push(Parameter {
                    name: p
                        .get("name")
                        .and_then(Yaml::str)
                        .ok_or("a parameter has no name")?,
                    place: p
                        .get("in")
                        .and_then(Yaml::str)
                        .ok_or("a parameter has no `in`")?,
                    required: p.get("required") == Some(&Yaml::Bool(true)),
                    node: p,
                });
            }
            out.push(Operation {
                wire,
                verb: verb.to_uppercase(),
                path,
                node,
                parameters,
            });
        }
    }
    Ok(out)
}

/// The schema of `data` in the success answer.
fn answer<'a>(operation: &Operation<'a>) -> Result<&'a Yaml, String> {
    let (_, response) = operation
        .node
        .get("responses")
        .and_then(|r| {
            r.entries()
                .iter()
                .find(|(status, _)| status.starts_with('2'))
        })
        .ok_or("no success response")?;
    response
        .get("content")
        .and_then(|c| c.get("application/json"))
        .and_then(|m| m.at("schema/allOf"))
        .and_then(|all| all.items().get(1))
        .and_then(|s| s.at("properties/data"))
        .ok_or_else(|| format!("{}: unknown answer", operation.wire))
}

fn body<'a>(operation: &Operation<'a>) -> Result<Option<(&'a str, String)>, String> {
    let Some(content) = operation.node.at("requestBody/content") else {
        return Ok(None);
    };
    let (media, node) = content.entries().first().ok_or("an empty request body")?;
    let reference = node
        .at("schema/$ref")
        .and_then(Yaml::str)
        .ok_or("a body without $ref")?;
    Ok(Some((media, ref_name(reference)?)))
}

impl Generator<'_> {
    /// The method, and the query struct when it has filters.
    fn operation(
        &mut self,
        operation: &Operation<'_>,
        queries: &mut String,
    ) -> Result<String, String> {
        let name = snake(operation.wire);
        let mut signature = vec!["&self".to_owned()];
        let mut ids = Vec::new();
        for p in operation.parameters.iter().filter(|p| p.place == "path") {
            signature.push(format!("{}: &str", snake(p.name)));
            ids.push(snake(p.name));
        }
        let body = body(operation)?;
        if let Some((_, schema)) = &body {
            self.visit_component(schema, true)?;
            signature.push(format!("body: {schema}"));
        }

        // The answer, and whether it is a page of a list.
        let data = answer(operation)?;
        let data_name = data
            .get("$ref")
            .and_then(Yaml::str)
            .map(ref_name)
            .transpose()?;
        let data_name =
            data_name.ok_or_else(|| format!("{}: the answer has no name", operation.wire))?;
        let properties = self
            .contract
            .at("components/schemas")
            .and_then(|s| s.get(&data_name));
        let properties = properties.and_then(|s| s.get("properties"));
        let item = match properties {
            Some(p) if p.get("page").is_some() => {
                self.visit_component("PageInfo", false)?;
                let items = p.at("items/items").ok_or("a page without items")?;
                Some(self.ty(items, operation.wire, false)?.0)
            }
            _ => {
                self.visit_component(&data_name, false)?;
                None
            }
        };

        let query: Vec<&Parameter<'_>> = operation
            .parameters
            .iter()
            .filter(|p| p.place == "query")
            .collect();
        let mut pairs = "Vec::new()".to_owned();
        if !query.is_empty() {
            let query_name = format!("{}Query", pascal_first(operation.wire));
            self.write_query(operation, &query_name, &query, queries)?;
            if query.iter().any(|p| p.required) {
                signature.push(format!("query: {query_name}"));
                pairs = "query.pairs()".to_owned();
            } else {
                signature.push(format!("query: impl Into<Option<{query_name}>>"));
                pairs = format!("query.into().map({query_name}::pairs).unwrap_or_default()");
            }
        }

        let keyed = operation
            .parameters
            .iter()
            .any(|p| p.name == "Idempotency-Key");
        let path = operation
            .path
            .strip_prefix("/api/courier")
            .ok_or("a path outside /api/courier")?;
        let mut template = path.to_owned();
        for p in operation.parameters.iter().filter(|p| p.place == "path") {
            template = template.replace(&format!("{{{}}}", p.name), "{}");
        }
        let route = format!("route({template:?}, &[{}])", ids.join(", "));
        let body_argument = match &body {
            None => "Body::Empty".to_owned(),
            Some((media, schema)) if *media == "multipart/form-data" => {
                let def = &self.structs[schema.as_str()];
                let fields: Vec<String> = def
                    .fields
                    .iter()
                    .filter(|f| f.ty != "CourierFile")
                    .map(|f| format!("({:?}, body.{}.to_string())", f.wire, field_name(&f.wire)))
                    .collect();
                format!("Body::form(vec![{}], body.file)", fields.join(", "))
            }
            Some(_) => "Body::json(&body)".to_owned(),
        };

        let (result, call) = match (&item, keyed) {
            (Some(item), _) => (
                format!("CourierList<{item}>"),
                format!("self.list({name:?}, {route}, {pairs})"),
            ),
            (None, true) => (
                format!("CourierWrite<{data_name}>"),
                format!(
                    "self.write({name:?}, Method::{}, {route}, {body_argument})",
                    operation.verb
                ),
            ),
            (None, false) => (
                format!("CourierCall<{data_name}>"),
                format!(
                    "self.call({name:?}, Method::{}, {route}, {pairs}, {body_argument})",
                    operation.verb
                ),
            ),
        };
        if item.is_some() && (keyed || operation.verb != "GET" || body.is_some()) {
            return Err(format!(
                "{}: a list that is not a plain GET",
                operation.wire
            ));
        }
        if keyed && !query.is_empty() {
            return Err(format!("{}: a write with a query", operation.wire));
        }

        let summary = operation
            .node
            .get("summary")
            .and_then(Yaml::str)
            .unwrap_or_default();
        let description = operation
            .node
            .get("description")
            .and_then(Yaml::str)
            .unwrap_or_default();
        let mut about = description;
        for mark in ["\n\n**Errors to handle**", "\n\nAny call can also"] {
            about = about.split(mark).next().unwrap_or_default();
        }
        let mut text = format!("{summary}.\n\n{about}");
        let codes: Vec<String> = strings(operation.node.get("x-error-codes"))
            .into_iter()
            .filter(|c| !c.starts_with("API_KEY_") && !c.starts_with("IDEMPOTENCY_"))
            .map(|c| format!("`{c}`"))
            .collect();
        if !codes.is_empty() {
            let _ = write!(text, "\n\n**Errors to handle:** {}.", codes.join(", "));
        }
        let mut out = self.docs.comment(&text, "    ");
        let _ = writeln!(
            out,
            "    pub fn {name}({}) -> {result} {{",
            signature.join(", ")
        );
        let _ = writeln!(out, "        {call}\n    }}");
        Ok(out)
    }

    fn write_query(
        &mut self,
        operation: &Operation<'_>,
        name: &str,
        query: &[&Parameter<'_>],
        out: &mut String,
    ) -> Result<(), String> {
        let mut fields = Vec::new();
        for p in query {
            let schema = p.node.get("schema").ok_or("a parameter without schema")?;
            let (ty, _) = self.ty(schema, &format!("{}.{}", operation.wire, p.name), true)?;
            let docs = self.docs.of(p.node, "    ");
            fields.push((p.name, field_name(p.name), ty, p.required, docs));
        }
        let required: Vec<_> = fields.iter().filter(|f| f.3).collect();
        let derives = if required.is_empty() {
            "Debug, Clone, Default, PartialEq"
        } else {
            "Debug, Clone, PartialEq"
        };
        let _ = writeln!(
            out,
            "/// The filters of [`CourierClient::{}`].",
            snake(operation.wire)
        );
        let _ = writeln!(
            out,
            "#[derive({derives})]\n#[non_exhaustive]\npub struct {name} {{"
        );
        for (_, rust, ty, is_required, docs) in &fields {
            out.push_str(docs);
            let ty = if *is_required {
                ty.clone()
            } else {
                format!("Option<{ty}>")
            };
            let _ = writeln!(out, "    pub {rust}: {ty},");
        }
        let _ = writeln!(out, "}}\n\nimpl {name} {{");
        let into = |rust: &str, ty: &str| {
            if ty == "String" {
                (
                    format!("{rust}: impl Into<String>"),
                    format!("{rust}.into()"),
                )
            } else {
                (format!("{rust}: {ty}"), rust.to_owned())
            }
        };
        let arguments: Vec<String> = required.iter().map(|f| into(&f.1, &f.2).0).collect();
        let _ = writeln!(
            out,
            "    /// With what the call requires; the rest is set by the other methods."
        );
        let _ = writeln!(
            out,
            "    pub fn new({}) -> Self {{\n        Self {{",
            arguments.join(", ")
        );
        for (_, rust, ty, is_required, _) in &fields {
            if *is_required {
                let _ = writeln!(out, "            {rust}: {},", into(rust, ty).1);
            } else {
                let _ = writeln!(out, "            {rust}: None,");
            }
        }
        let _ = writeln!(out, "        }}\n    }}");
        for (wire, rust, ty, is_required, _) in &fields {
            if !is_required {
                let (parameter, value) = into(rust, ty);
                let _ = writeln!(out, "\n    /// Sets `{wire}`.");
                let _ = writeln!(out, "    pub fn {rust}(mut self, {parameter}) -> Self {{");
                let _ = writeln!(
                    out,
                    "        self.{rust} = Some({value});\n        self\n    }}"
                );
            }
        }
        let _ = writeln!(
            out,
            "\n    fn pairs(self) -> Vec<(&'static str, String)> {{"
        );
        let first: Vec<String> = fields
            .iter()
            .filter(|f| f.3)
            .map(|(wire, rust, ..)| format!("({wire:?}, self.{rust}.to_string())"))
            .collect();
        let optional: Vec<_> = fields.iter().filter(|f| !f.3).collect();
        let kind = if optional.is_empty() {
            "let"
        } else {
            "let mut"
        };
        let _ = writeln!(out, "        {kind} pairs = vec![{}];", first.join(", "));
        for (wire, rust, ..) in optional {
            let _ = writeln!(out, "        if let Some(value) = self.{rust} {{");
            let _ = writeln!(
                out,
                "            pairs.push(({wire:?}, value.to_string()));\n        }}"
            );
        }
        let _ = writeln!(out, "        pairs\n    }}\n}}\n");
        Ok(())
    }

    fn error_codes(&self) -> Result<String, String> {
        let schema = self.component("CourierErrorCode")?;
        let description = schema
            .get("description")
            .and_then(Yaml::str)
            .unwrap_or_default();
        let mut rows = BTreeMap::new();
        for line in description.lines() {
            let cells: Vec<&str> = line
                .trim()
                .trim_matches('|')
                .split(" | ")
                .map(str::trim)
                .collect();
            if let [code, status, meaning, todo] = cells.as_slice() {
                if let (Some(code), Ok(status)) = (code.strip_prefix('`'), status.parse::<u16>()) {
                    rows.insert(
                        code.trim_end_matches('`').to_owned(),
                        (status, *meaning, *todo),
                    );
                }
            }
        }
        let codes = strings(schema.get("enum"));
        let mut table = String::new();
        let mut variants = String::new();
        for code in &codes {
            let (status, meaning, todo) = rows
                .get(code)
                .ok_or_else(|| format!("{code} is not in the table"))?;
            variants.push_str(
                &self
                    .docs
                    .comment(&format!("{status}. {meaning}\n\n{todo}"), "        "),
            );
            let _ = writeln!(variants, "        {} = {code:?},", pascal(code));
            let _ = writeln!(
                table,
                "    CourierErrorInfo {{ code: CourierErrorCode::{}, status: {status}, meaning: {meaning:?}, what_to_do: {todo:?} }},",
                pascal(code)
            );
        }
        for (code, meaning) in CLIENT_CODES {
            let _ = writeln!(
                variants,
                "        /// {meaning}\n        {} = {code:?},",
                pascal(code)
            );
        }
        Ok(format!(
            "open_enum! {{\n    /// The stable name of a problem (`details.code`). New codes can appear: they arrive as\n    /// `Unknown`, and then `status_code` says what kind of problem it is.\n    CourierErrorCode {{\n{variants}    }}\n}}\n\n/// Every error code of the Courier API, with its HTTP status, what it means and what to do.\npub const COURIER_ERRORS: &[CourierErrorInfo] = &[\n{table}];\n"
        ))
    }

    fn events(&mut self) -> Result<String, String> {
        let webhooks = self
            .contract
            .get("webhooks")
            .map(Yaml::entries)
            .unwrap_or_default();
        let mut variants = String::new();
        let mut arms = String::new();
        let mut names = String::new();
        let mut ids = String::new();
        for (event, node) in webhooks {
            let variant = pascal(event);
            let object = format!("{variant}Object");
            let mut schema = event_object(self.sdk, event)?;
            let post = node.get("post").ok_or("a webhook without post")?;
            let summary = post.get("summary").and_then(Yaml::str).unwrap_or_default();
            let description = post
                .get("description")
                .and_then(Yaml::str)
                .unwrap_or_default();
            let about = format!("`data.object` of `{event}`: {summary}\n\n{description}");
            if let Yaml::Map(entries) = &mut schema {
                entries.retain(|(k, _)| k != "description");
                entries.push(("description".to_owned(), Yaml::Str(about)));
            }
            self.object(&object, event, &schema, false)?;
            variants.push_str(&self.docs.comment(&format!("`{event}`: {summary}"), "    "));
            let _ = writeln!(variants, "    {variant}({object}),");
            let _ = writeln!(
                arms,
                "            {event:?} => Self::{variant}(serde_json::from_value(object)?),"
            );
            let _ = writeln!(names, "    {event:?},");
            let _ = writeln!(ids, "            Self::{variant}(object) => &object.id,");
        }
        Ok(format!(
            r#"/// `data.object` of a webhook. Which variant it is follows the event's `type`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
#[non_exhaustive]
pub enum CourierEventObject {{
{variants}    /// An event this version does not know, such as one of a newer API: its object as sent.
    /// Answer 2xx and do nothing with it.
    Unknown(serde_json::Map<String, serde_json::Value>),
}}

impl CourierEventObject {{
    pub(crate) fn parse(event_type: &str, object: serde_json::Value) -> Result<Self, serde_json::Error> {{
        Ok(match event_type {{
{arms}            _ => Self::Unknown(match object {{
                serde_json::Value::Object(map) => map,
                _ => serde_json::Map::new(),
            }}),
        }})
    }}

    /// The id of the job, rider or vehicle the event is about; empty when it has none.
    pub fn id(&self) -> &str {{
        match self {{
{ids}            Self::Unknown(object) => object.get("id").and_then(serde_json::Value::as_str).unwrap_or_default(),
        }}
    }}
}}

/// The ten event types Waysdrop sends a courier company, `ping` included.
pub const COURIER_EVENT_TYPES: [&str; {count}] = [
{names}];
"#,
            count = webhooks.len()
        ))
    }
}

fn pascal_first(name: &str) -> String {
    let mut chars = name.chars();
    chars
        .next()
        .map(|c| format!("{}{}", c.to_ascii_uppercase(), chars.as_str()))
        .unwrap_or_default()
}

/// The whole of `src/courier/contract.rs`.
pub fn generate(sdk: &Path) -> Result<String, String> {
    let contract = read_contract(sdk)?;
    let operations = operations(&contract)?;
    let docs = Docs {
        operations: operations
            .iter()
            .map(|o| (o.wire.to_owned(), snake(o.wire)))
            .collect(),
    };
    let mut generator = Generator {
        sdk,
        contract: &contract,
        docs,
        order: Vec::new(),
        enums: BTreeMap::new(),
        structs: BTreeMap::new(),
        seen: BTreeSet::new(),
    };

    // Only error answers have these two, so no operation reaches them.
    generator.visit_component("FieldError", false)?;
    generator.visit_component("StopFailRefusal", false)?;
    generator.visit_component("RiderIneligibleReason", false)?;

    let mut queries = String::new();
    let mut methods = Vec::new();
    for operation in &operations {
        methods.push(generator.operation(operation, &mut queries)?);
    }
    let events = generator.events()?;

    // A component nothing reaches would be silently missing from the SDK.
    for (name, schema) in contract
        .at("components/schemas")
        .map(Yaml::entries)
        .unwrap_or_default()
    {
        let is_page = schema.at("properties/page").is_some();
        let known = generator.enums.contains_key(name) || generator.structs.contains_key(name);
        if !known && !is_page && !BY_HAND.contains(&name.as_str()) {
            return Err(format!("nothing reaches the component {name}"));
        }
    }

    let mut out = String::from(
        "// Made by contract/generate.rs from the API contract. Do not edit:\n// run `cargo run --manifest-path contract/Cargo.toml`.\n\nuse reqwest::Method;\nuse serde::{Deserialize, Serialize};\n\nuse super::http::{route, Body, CourierCall, CourierWrite};\nuse super::{CourierClient, CourierErrorInfo, CourierEvent, CourierFile, CourierList, JobOrRequest};\n\n",
    );
    out.push_str(&generator.error_codes()?);
    out.push('\n');
    for name in &generator.order {
        if let Some(def) = generator.enums.get(name) {
            generator.write_enum(&mut out, name, def);
        } else if let Some(def) = generator.structs.get(name) {
            generator.write_struct(&mut out, name, def)?;
        }
    }
    out.push_str(&events);
    out.push('\n');
    out.push_str(&queries);
    out.push_str("impl CourierClient {\n");
    out.push_str(&methods.join("\n"));
    out.push_str("}\n");
    Ok(out)
}

// ------------------------------------------------------------- the copying

fn git(spec: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(spec)
        .args(args)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    String::from_utf8(output.stdout).map_err(|e| e.to_string())
}

/// Copies the contract as `reference` has it, whatever is checked out there.
fn copy_from(sdk: &Path, spec: &str, reference: &str) -> Result<(), String> {
    let commit = git(
        spec,
        &["rev-parse", "--verify", &format!("{reference}^{{commit}}")],
    )?;
    let commit = commit.trim();
    let target = contract_dir(sdk);
    let copy = |path: &str| -> Result<(), String> {
        let text = git(spec, &["show", &format!("{commit}:{path}")])?;
        let to = target.join(path);
        let parent = to.parent().ok_or("no parent folder")?;
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        std::fs::write(to, text).map_err(|e| e.to_string())
    };
    copy(OPENAPI)?;
    copy(&format!("{EVENT_SCHEMAS}/envelope.json"))?;
    copy(&format!("{EVENT_FIXTURES}/signature.json"))?;
    for (event, _) in read_contract(sdk)?
        .get("webhooks")
        .map(Yaml::entries)
        .unwrap_or_default()
    {
        copy(&format!("{EVENT_SCHEMAS}/{event}.v1.json"))?;
        copy(&format!("{EVENT_FIXTURES}/{event}.json"))?;
    }
    let source = format!(
        "{{\n    \"repository\": \"waysdrop-api-spec\",\n    \"commit\": \"{commit}\"\n}}\n"
    );
    std::fs::write(target.join("SOURCE.json"), source).map_err(|e| e.to_string())
}

fn main() -> Result<(), String> {
    let sdk = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("no SDK folder")?;
    let mut arguments = std::env::args().skip(1);
    if let Some(spec) = arguments.next() {
        copy_from(sdk, &spec, arguments.next().as_deref().unwrap_or("HEAD"))?;
    }
    std::fs::write(output_file(sdk), generate(sdk)?).map_err(|e| e.to_string())
}
