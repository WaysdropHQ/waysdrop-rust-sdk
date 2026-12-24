//! Every method of `CourierClient` against `contract/courier/openapi/courier-api.yaml`: each is
//! really called, and what arrives is compared with the contract.

#![cfg(feature = "async")]

#[path = "support/contract.rs"]
mod contract;
mod support;

use std::collections::BTreeSet;

use contract::generate::{self, yaml::Yaml};
use contract::{sdk, to_json};
use serde::Serialize;
use serde_json::{json, Map, Value};
use support::{stub, text, TEST_KEY};
use waysdrop::courier::*;

const IMAGE: &[u8] = b"not a real image";

fn follow<'a>(contract: &'a Yaml, node: &'a Yaml) -> &'a Yaml {
    match node.get("$ref").and_then(Yaml::str) {
        Some(r) => follow(contract, contract.at(r.trim_start_matches("#/")).expect(r)),
        None => node,
    }
}

fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(n) if n.is_i64() => "integer",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// What is wrong with `value` under `schema`; empty when nothing is.
fn problems(contract: &Yaml, schema: &Yaml, value: &Value, at: &str) -> Vec<String> {
    // The webhook schemas are their own files, checked by the webhook tests.
    if schema
        .get("$ref")
        .and_then(Yaml::str)
        .is_some_and(|r| r.ends_with("envelope.json"))
    {
        return Vec::new();
    }
    let schema = follow(contract, schema);
    let mut wrong = Vec::new();
    let mut fail = |why: String| wrong.push(format!("{at}: {why}"));
    if let Some(choices) = schema.get("anyOf").or_else(|| schema.get("oneOf")) {
        if !choices
            .items()
            .iter()
            .any(|c| problems(contract, c, value, at).is_empty())
        {
            fail(format!("fits none of the choices: {value}"));
        }
        return wrong;
    }
    let types: Vec<&str> = match schema.get("type") {
        Some(Yaml::Str(one)) => vec![one],
        Some(many) => many.items().iter().filter_map(Yaml::str).collect(),
        None => Vec::new(),
    };
    let is = kind(value);
    if !types.is_empty() && !types.contains(&is) && !(is == "integer" && types.contains(&"number"))
    {
        fail(format!("is {is}, not {types:?}"));
        return wrong;
    }
    if let Some(constant) = schema.get("const") {
        if to_json(constant) != *value {
            fail(format!("is not {constant:?}"));
        }
    }
    if let Some(values) = schema.get("enum") {
        if !values.items().iter().any(|v| to_json(v) == *value) {
            fail(format!("{value} is not one of the values"));
        }
    }
    let number = |name: &str| match schema.get(name) {
        Some(Yaml::Int(i)) => Some(*i as f64),
        Some(Yaml::Float(f)) => Some(*f),
        _ => None,
    };
    let length = |n: usize, low: &str, high: &str| {
        number(low).is_some_and(|min| (n as f64) < min)
            || number(high).is_some_and(|max| (n as f64) > max)
    };
    match value {
        Value::Number(n) => {
            let n = n.as_f64().unwrap();
            if number("minimum").is_some_and(|min| n < min)
                || number("maximum").is_some_and(|max| n > max)
            {
                fail(format!("{n} is out of range"));
            }
        }
        Value::String(s) => {
            if length(s.chars().count(), "minLength", "maxLength") {
                fail(format!("{s:?} has the wrong length"));
            }
            if let Some(pattern) = schema.get("pattern").and_then(Yaml::str) {
                if !regex::Regex::new(pattern).unwrap().is_match(s) {
                    fail(format!("{s:?} does not match {pattern}"));
                }
            }
        }
        Value::Array(items) => {
            if length(items.len(), "minItems", "maxItems") {
                fail("has the wrong number of items".to_owned());
            }
            if let Some(item) = schema.get("items") {
                for (i, v) in items.iter().enumerate() {
                    wrong.extend(problems(contract, item, v, &format!("{at}[{i}]")));
                }
            }
        }
        Value::Object(map) => {
            let properties = schema.get("properties");
            for name in schema.get("required").map(Yaml::items).unwrap_or_default() {
                if !map.contains_key(name.str().unwrap()) {
                    fail(format!("{} is missing", name.str().unwrap()));
                }
            }
            for (name, v) in map {
                match properties.and_then(|p| p.get(name)) {
                    Some(property) => {
                        wrong.extend(problems(contract, property, v, &format!("{at}.{name}")))
                    }
                    None if schema.get("additionalProperties") == Some(&Yaml::Bool(false)) => {
                        wrong.push(format!("{at}: {name} is not allowed"))
                    }
                    None => {}
                }
            }
        }
        _ => {}
    }
    wrong
}

async fn data<T: Serialize>(
    call: impl std::future::IntoFuture<Output = Result<T, CourierError>>,
) -> Value {
    serde_json::to_value(call.await.expect("the call works")).unwrap()
}

/// Calls the method of `operation` with the ids, filters and body of the contract's examples.
async fn call(
    c: &CourierClient,
    operation: &str,
    ids: &[String],
    q: &Map<String, Value>,
    b: &Value,
) -> Value {
    let id = || ids[0].as_str();
    let text = |v: &Value| v.as_str().unwrap().to_owned();
    let list = |v: &Value| v.as_array().unwrap().iter().map(text).collect::<Vec<_>>();
    let limit = || q["limit"].as_i64().unwrap();
    let rider = || text(&b["riderId"]);
    let location = |v: &Value| {
        let mut l = RiderLocation::new(v["lat"].as_f64().unwrap(), v["lon"].as_f64().unwrap());
        if let Some(a) = v["accuracyM"].as_f64() {
            l = l.accuracy_m(a);
        }
        if let Some(at) = v["capturedAt"].as_str() {
            l = l.captured_at(at);
        }
        if let Some(m) = v["mocked"].as_bool() {
            l = l.mocked(m);
        }
        l
    };
    // A value of a closed enum, by the text the API uses.
    fn pick<T: Copy + std::fmt::Display>(all: &[T], wanted: &Value) -> T {
        *all.iter()
            .find(|v| Some(v.to_string().as_str()) == wanted.as_str())
            .expect("a known value")
    }
    match operation {
        "getCourierAccount" => data(c.get_courier_account()).await,
        "listJobRequests" => {
            let query = ListJobRequestsQuery::default()
                .rider_id(text(&q["riderId"]))
                .limit(limit())
                .cursor(text(&q["cursor"]));
            data(c.list_job_requests(query)).await
        }
        "listJobs" => {
            let query = ListJobsQuery::default()
                .state(pick(&[JobState::Active, JobState::Past], &q["state"]))
                .rider_id(text(&q["riderId"]))
                .limit(limit())
                .cursor(text(&q["cursor"]));
            data(c.list_jobs(query)).await
        }
        "getJob" => data(c.get_job(id())).await,
        "acceptJob" => data(c.accept_job(id(), AcceptJobRequest::new(rider()))).await,
        "declineJob" => {
            let reasons = [
                DeclineReason::PriceTooLow,
                DeclineReason::TooFar,
                DeclineReason::NotAvailable,
                DeclineReason::CantCarry,
                DeclineReason::Other,
            ];
            let mut body =
                DeclineJobRequest::new(list(&b["riderIds"])).reason(pick(&reasons, &b["reason"]));
            if let Some(note) = b["note"].as_str() {
                body = body.note(note);
            }
            data(c.decline_job(id(), body)).await
        }
        "assignJob" => {
            let body = AssignJobRequest::new(rider(), text(&b["expectedRiderId"]));
            data(c.assign_job(id(), body)).await
        }
        "startStop" => data(c.start_stop(id(), StartStopRequest::new(rider()))).await,
        "arriveAtStop" => {
            let body = ArriveAtStopRequest::new(rider(), location(&b["location"]));
            data(c.arrive_at_stop(id(), body)).await
        }
        "getPickupCode" => {
            data(c.get_pickup_code(id(), GetPickupCodeQuery::new(text(&q["riderId"])))).await
        }
        "uploadProof" => {
            let kind = ProofKind::from(b["kind"].as_str().unwrap());
            let body = UploadProofRequest::new(
                rider(),
                text(&b["stopId"]),
                kind,
                CourierFile::bytes(IMAGE),
            );
            data(c.upload_proof(body)).await
        }
        "completeStop" => {
            let mut body = CompleteStopRequest::new(rider(), location(&b["location"]));
            if let Some(code) = b["code"].as_str() {
                body = body.code(code);
            }
            if b["proofIds"].is_array() {
                body = body.proof_ids(list(&b["proofIds"]));
            }
            if let Some(name) = b["receiverName"].as_str() {
                body = body.receiver_name(name);
            }
            if b["photoFallback"].is_object() {
                let reasons = [
                    PhotoFallbackReason::NoPhoneOrInternet,
                    PhotoFallbackReason::LinkNotReceived,
                    PhotoFallbackReason::CodeNotAccepted,
                    PhotoFallbackReason::NobodyAbleToConfirm,
                    PhotoFallbackReason::Other,
                ];
                let mut fallback =
                    PhotoFallback::new(pick(&reasons, &b["photoFallback"]["reason"]));
                if let Some(note) = b["photoFallback"]["note"].as_str() {
                    fallback = fallback.note(note);
                }
                body = body.photo_fallback(fallback);
            }
            data(c.complete_stop(id(), body)).await
        }
        "failStop" => {
            let reason = StopFailReason::from(b["reason"].as_str().unwrap());
            let mut body = FailStopRequest::new(rider(), location(&b["location"]), reason);
            if let Some(note) = b["note"].as_str() {
                body = body.note(note);
            }
            data(c.fail_stop(id(), body)).await
        }
        "createPracticeJob" => {
            let all = [
                PracticeScenario::Simple,
                PracticeScenario::ThreeDrops,
                PracticeScenario::PayOnDelivery,
                PracticeScenario::PriceOffer,
                PracticeScenario::Return,
            ];
            let body = CreatePracticeJobRequest::new(pick(&all, &b["scenario"]));
            data(c.create_practice_job(body)).await
        }
        "playPracticeEvent" => {
            let all = [
                PracticeEvent::SenderConfirmsPickup,
                PracticeEvent::ReceiverPays,
                PracticeEvent::CustomerPays,
                PracticeEvent::CustomerMissesPayment,
                PracticeEvent::CustomerChangesAddress,
                PracticeEvent::CustomerCancels,
                PracticeEvent::AnotherCourierAccepts,
                PracticeEvent::RequestExpires,
            ];
            let body = PlayPracticeEventRequest::new(pick(&all, &b["event"]));
            data(c.play_practice_event(id(), body)).await
        }
        "listPracticeEvents" => data(c.list_practice_events()).await,
        "listRiders" => {
            let all = [
                RiderStatusFilter::Pending,
                RiderStatusFilter::Active,
                RiderStatusFilter::Declined,
                RiderStatusFilter::Expired,
            ];
            let query = ListRidersQuery::default()
                .status(pick(&all, &q["status"]))
                .limit(limit())
                .cursor(text(&q["cursor"]));
            data(c.list_riders(query)).await
        }
        "inviteRider" => {
            let mut body = InviteRiderRequest::new(text(&b["name"]));
            if let Some(v) = b["phone"].as_str() {
                body = body.phone(v);
            }
            if let Some(v) = b["email"].as_str() {
                body = body.email(v);
            }
            if let Some(v) = b["title"].as_str() {
                body = body.title(v);
            }
            data(c.invite_rider(body)).await
        }
        "getRider" => data(c.get_rider(id())).await,
        "updateRider" => {
            data(c.update_rider(id(), UpdateRiderRequest::new(text(&b["title"])))).await
        }
        "removeRider" => data(c.remove_rider(id())).await,
        "sendRiderLocations" => {
            let entries = b["locations"].as_array().unwrap().iter().map(|v| {
                let mut e = RiderLocationEntry::new(
                    text(&v["riderId"]),
                    v["lat"].as_f64().unwrap(),
                    v["lon"].as_f64().unwrap(),
                );
                if let Some(a) = v["accuracyM"].as_f64() {
                    e = e.accuracy_m(a);
                }
                if let Some(at) = v["capturedAt"].as_str() {
                    e = e.captured_at(at);
                }
                if let Some(m) = v["mocked"].as_bool() {
                    e = e.mocked(m);
                }
                e
            });
            data(c.send_rider_locations(RiderLocationsRequest::new(entries))).await
        }
        "listVehicles" => {
            let query = ListVehiclesQuery::default()
                .rider_id(text(&q["riderId"]))
                .limit(limit())
                .cursor(text(&q["cursor"]));
            data(c.list_vehicles(query)).await
        }
        "addVehicle" => {
            let mut body = AddVehicleRequest::new(
                text(&b["typeId"]),
                text(&b["year"]),
                text(&b["imageUrl"]),
                VehicleStatus::from(b["status"].as_str().unwrap()),
            );
            if let Some(v) = b["registrationNumber"].as_str() {
                body = body.registration_number(v);
            }
            if let Some(v) = b["vin"].as_str() {
                body = body.vin(v);
            }
            if let Some(v) = b["make"].as_str() {
                body = body.make(v);
            }
            if let Some(v) = b["model"].as_str() {
                body = body.model(v);
            }
            if let Some(v) = b["colour"].as_str() {
                body = body.colour(v);
            }
            data(c.add_vehicle(body)).await
        }
        "listVehicleTypes" => data(c.list_vehicle_types()).await,
        "uploadVehiclePhoto" => {
            data(c.upload_vehicle_photo(UploadVehiclePhotoRequest::new(CourierFile::bytes(IMAGE))))
                .await
        }
        "getVehicle" => data(c.get_vehicle(id())).await,
        "updateVehicle" => {
            let mut body = UpdateVehicleRequest::new();
            for (name, v) in b.as_object().unwrap() {
                body = match (name.as_str(), v.as_str()) {
                    ("registrationNumber", Some(v)) => body.registration_number(v),
                    ("vin", Some(v)) => body.vin(v),
                    ("make", Some(v)) => body.make(v),
                    ("model", Some(v)) => body.model(v),
                    ("year", Some(v)) => body.year(v),
                    ("colour", Some(v)) => body.colour(v),
                    ("imageUrl", Some(v)) => body.image_url(v),
                    ("status", Some(v)) => body.status(VehicleStatus::from(v)),
                    ("riderId", Some(v)) => body.rider_id(v),
                    ("riderId", None) => body.clear_rider_id(),
                    other => panic!("no setter for {other:?}"),
                };
            }
            data(c.update_vehicle(id(), body)).await
        }
        "removeVehicle" => data(c.remove_vehicle(id())).await,
        other => panic!("the client has no method for {other}"),
    }
}

/// `1.0` and `1` are the same number.
fn plain_numbers(value: &Value) -> Value {
    match value {
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.fract() == 0.0 => json!(f as i64),
            _ => value.clone(),
        },
        Value::Array(items) => Value::Array(items.iter().map(plain_numbers).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), plain_numbers(v)))
                .collect(),
        ),
        _ => value.clone(),
    }
}

#[test]
fn contract_rs_is_what_the_contract_gives() {
    let committed = std::fs::read_to_string(generate::output_file(sdk())).unwrap();
    assert!(
        committed.replace("\r\n", "\n") == generate::generate(sdk()).unwrap(),
        "run `cargo run --manifest-path contract/Cargo.toml`"
    );
}

#[test]
fn error_codes_statuses_and_event_types_are_those_of_the_contract() {
    let contract = generate::read_contract(sdk()).unwrap();
    let schema = contract.at("components/schemas/CourierErrorCode").unwrap();
    let codes: Vec<&str> = schema
        .get("enum")
        .unwrap()
        .items()
        .iter()
        .filter_map(Yaml::str)
        .collect();
    let listed: Vec<&str> = COURIER_ERRORS.iter().map(|row| row.code.as_str()).collect();
    assert_eq!(listed, codes);
    let table = schema.get("description").and_then(Yaml::str).unwrap();
    for row in COURIER_ERRORS {
        assert!(
            table.contains(&format!("| `{}` | {} |", row.code, row.status)),
            "{}",
            row.code
        );
        assert!(!matches!(row.code, CourierErrorCode::Unknown(_)));
        assert_eq!(row.code.info(), Some(row));
        assert!(!row.meaning.is_empty() && !row.what_to_do.is_empty());
    }
    let events: Vec<&str> = contract
        .get("webhooks")
        .unwrap()
        .entries()
        .iter()
        .map(|(k, _)| k.as_str())
        .collect();
    assert_eq!(COURIER_EVENT_TYPES.len(), 10);
    assert_eq!(COURIER_EVENT_TYPES.to_vec(), events);
}

#[tokio::test]
async fn every_operation_sends_what_the_contract_says_and_gives_its_data() {
    let contract = generate::read_contract(sdk()).unwrap();
    let mut called = BTreeSet::new();
    for (path, methods) in contract.get("paths").unwrap().entries() {
        for (method, operation) in methods.entries() {
            let name = operation.get("operationId").and_then(Yaml::str).unwrap();
            let (status, response) = operation
                .get("responses")
                .unwrap()
                .entries()
                .iter()
                .find(|(s, _)| s.starts_with('2'))
                .unwrap();
            let media = response
                .get("content")
                .and_then(|c| c.get("application/json"))
                .unwrap();
            let example = to_json(media.get("example").unwrap());
            let data_schema = media.at("schema/allOf").unwrap().items()[1]
                .at("properties/data")
                .unwrap();

            let parameters: Vec<&Yaml> = operation
                .get("parameters")
                .map(Yaml::items)
                .unwrap_or_default()
                .iter()
                .map(|p| follow(&contract, p))
                .collect();
            let inside = |place: &str| -> Vec<(String, Value)> {
                parameters
                    .iter()
                    .filter(|p| p.get("in").and_then(Yaml::str) == Some(place))
                    .map(|p| {
                        let name = p.get("name").and_then(Yaml::str).unwrap().to_owned();
                        (
                            name,
                            p.at("schema/example").map(to_json).unwrap_or(Value::Null),
                        )
                    })
                    .collect()
            };
            let ids: Vec<String> = inside("path")
                .iter()
                .map(|(_, v)| v.as_str().unwrap().to_owned())
                .collect();
            let query: Map<String, Value> = inside("query").into_iter().collect();
            let content = operation.at("requestBody/content").map(|c| &c.entries()[0]);
            let body = content
                .map(|(_, m)| to_json(m.get("example").unwrap()))
                .unwrap_or(Value::Null);

            let reply = text(status.parse().unwrap(), &example.to_string());
            let server = stub(move |_, _| reply.clone()).await;
            let client =
                CourierClient::new(CourierClientOptions::new(TEST_KEY).base_url(&server.base_url))
                    .unwrap();
            let got = call(&client, name, &ids, &query, &body).await;
            called.insert(name.to_owned());

            // The answer: its `data`, whole and unchanged.
            assert_eq!(
                plain_numbers(&got),
                plain_numbers(&example["data"]),
                "{name}: data"
            );
            assert_eq!(
                problems(&contract, data_schema, &got, "data"),
                Vec::<String>::new(),
                "{name}"
            );

            // The request.
            let requests = server.requests();
            assert_eq!(requests.len(), 1, "{name}");
            let sent = &requests[0];
            assert_eq!(sent.method, method.to_uppercase(), "{name}");
            let expected = inside("path").iter().fold(path.clone(), |at, (n, v)| {
                at.replace(&format!("{{{n}}}"), v.as_str().unwrap())
            });
            assert_eq!(sent.path, expected, "{name}");
            let mut sent_query = sent.query.clone();
            sent_query.sort();
            let wanted: Vec<(String, String)> = query
                .iter()
                .map(|(k, v)| {
                    (
                        k.clone(),
                        v.as_str().map_or_else(|| v.to_string(), str::to_owned),
                    )
                })
                .collect();
            assert_eq!(sent_query, wanted, "{name}: query");

            // The headers: the key, and an Idempotency-Key exactly where the contract has one.
            assert_eq!(sent.header("api-key"), Some(TEST_KEY), "{name}");
            assert_eq!(sent.header("accept"), Some("application/json"), "{name}");
            let keyed = inside("header").iter().any(|(n, _)| n == "Idempotency-Key");
            match sent.header("idempotency-key") {
                Some(key) => {
                    assert!(keyed, "{name}: a key where the contract has none");
                    let pattern =
                        contract.at("components/parameters/IdempotencyKey/schema/pattern");
                    let pattern = pattern.and_then(Yaml::str).unwrap();
                    assert!(
                        regex::Regex::new(pattern).unwrap().is_match(key),
                        "{name}: {key}"
                    );
                }
                None => assert!(!keyed, "{name}: no Idempotency-Key"),
            }
            let extra: Vec<&str> = sent
                .headers
                .keys()
                .map(String::as_str)
                .filter(|h| {
                    ![
                        "host",
                        "content-length",
                        "api-key",
                        "accept",
                        "content-type",
                        "idempotency-key",
                    ]
                    .contains(h)
                })
                .collect();
            assert_eq!(extra, Vec::<&str>::new(), "{name}");

            // The body.
            let Some((media_type, media)) = content else {
                assert!(sent.body.is_empty(), "{name}: a body");
                assert_eq!(sent.header("content-type"), None, "{name}");
                continue;
            };
            let content_type = sent.header("content-type").unwrap();
            assert_eq!(
                content_type.split(';').next(),
                Some(media_type.as_str()),
                "{name}"
            );
            let schema = media.get("schema").unwrap();
            let sent_body = if media_type == "multipart/form-data" {
                let mut parts = sent.form();
                let (file_name, image_name, image) = parts.pop().unwrap();
                assert_eq!(
                    (file_name.as_str(), image_name.as_deref()),
                    ("file", Some("image")),
                    "{name}"
                );
                assert_eq!(image, IMAGE, "{name}");
                let mut fields: Map<String, Value> = parts
                    .into_iter()
                    .map(|(n, _, v)| (n, json!(String::from_utf8(v).unwrap())))
                    .collect();
                fields.insert("file".to_owned(), body["file"].clone());
                Value::Object(fields)
            } else {
                sent.json()
            };
            assert_eq!(
                plain_numbers(&sent_body),
                plain_numbers(&body),
                "{name}: body"
            );
            assert_eq!(
                problems(&contract, schema, &sent_body, "body"),
                Vec::<String>::new(),
                "{name}"
            );
        }
    }
    assert_eq!(called.len(), 29);
    // And the client has no method that the contract does not: they are all in `contract.rs`.
    let generated = std::fs::read_to_string(generate::output_file(sdk())).unwrap();
    let methods = generated
        .split("impl CourierClient {")
        .nth(1)
        .unwrap()
        .matches("pub fn ")
        .count();
    assert_eq!(methods, 29);
}

/// The module's documentation is compiled as doc tests; the README has the same text.
#[test]
fn the_readme_section_is_the_one_that_is_compiled() {
    let guide = include_str!("../src/courier/guide.md");
    assert!(
        include_str!("../README.md").contains(guide),
        "copy src/courier/guide.md into README.md"
    );
}
