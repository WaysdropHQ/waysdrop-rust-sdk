//! Courier webhooks, against the signature cases and the event examples of the contract.

#![cfg(feature = "async")]

use std::path::Path;

use hmac::{Hmac, Mac};
use serde_json::{json, Value};
use waysdrop::courier::*;

const T: i64 = 1_764_064_800;

fn fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("contract/courier/fixtures/webhooks/v2/{name}.json"));
    std::fs::read_to_string(path).unwrap()
}

fn at(now: i64) -> VerifyWebhookV2Options {
    VerifyWebhookV2Options {
        now: Some(now),
        ..Default::default()
    }
}

fn sign(secret: &str, body: &[u8]) -> String {
    let mut mac = Hmac::<sha2::Sha256>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(format!("{T}.").as_bytes());
    mac.update(body);
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn reason(
    body: &[u8],
    header: Option<&str>,
    secrets: &[&str],
    options: VerifyWebhookV2Options,
) -> &'static str {
    match construct_courier_event(body, header, secrets, options) {
        Ok(_) => "OK",
        Err(error) => error.reason.as_str(),
    }
}

#[test]
fn every_case_of_the_contracts_signature_file() {
    let file: Value = serde_json::from_str(&fixture("signature")).unwrap();
    let cases = file["verification"].as_array().unwrap();
    assert!(cases.len() > 20);
    for case in cases {
        let secrets: Vec<&str> = case["secrets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap())
            .collect();
        let options = VerifyWebhookV2Options {
            now: case["now"].as_i64(),
            tolerance_seconds: case["toleranceSec"].as_u64().unwrap(),
        };
        let got = reason(
            case["rawBody"].as_str().unwrap().as_bytes(),
            case["header"].as_str(),
            &secrets,
            options,
        );
        // The signed body is a bare `ping`, not a whole event: once the signature passes,
        // reading it as the typed ping fails.
        let want = match case["expected"].as_str().unwrap() {
            "OK" => "INVALID_JSON",
            refused => refused,
        };
        assert_eq!(got, want, "{}", case["name"]);
    }
}

#[test]
fn every_event_example_is_read_whole_and_refused_when_one_byte_changed() {
    for event_type in COURIER_EVENT_TYPES {
        let body = fixture(event_type).into_bytes();
        let header = format!("t={T},v1={}", sign("whsec_a", &body));
        let event = construct_courier_event(&body, Some(&header), &["whsec_a"], at(T)).unwrap();
        assert_eq!(event.event_type, event_type);
        assert!(
            !matches!(event.data.object, CourierEventObject::Unknown(_)),
            "{event_type}"
        );
        assert!(!event.data.object.id().is_empty() && !event.account.id.is_empty());
        // Nothing of the event is lost or changed.
        let example: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            serde_json::to_value(&event).unwrap(),
            example,
            "{event_type}"
        );

        let mut changed = body.clone();
        changed[body.len() / 2] ^= 1;
        assert_eq!(
            reason(&changed, Some(&header), &["whsec_a"], at(T)),
            "SIGNATURE_MISMATCH"
        );
    }
}

#[test]
fn while_a_secret_changes_the_old_and_the_new_one_both_work() {
    let both = format!(
        "t={T},v1={},v1={}",
        sign("whsec_new", b"{}"),
        sign("whsec_old", b"{}")
    );
    let old = format!("t={T},v1={}", sign("whsec_old", b"{}"));
    let check = |header: &str, secrets: &[&str]| reason(b"{}", Some(header), secrets, at(T));
    assert_eq!(check(&both, &["whsec_new"]), "OK");
    assert_eq!(check(&both, &["whsec_old"]), "OK");
    assert_eq!(check(&old, &["whsec_new", "whsec_old"]), "OK");
    assert_eq!(check(&both, &["whsec_new", ""]), "OK");
    assert_eq!(check(&both, &["whsec_other"]), "SIGNATURE_MISMATCH");
    assert_eq!(check(&both, &[""]), "NO_SECRETS");
}

#[test]
fn an_event_300_seconds_old_is_taken_and_301_is_not() {
    let header = format!("t={T},v1={}", sign("s", b"{}"));
    let check = |now| reason(b"{}", Some(&header), &["s"], at(now));
    assert_eq!(check(T + 300), "OK");
    assert_eq!(check(T - 300), "OK");
    assert_eq!(check(T + 301), "TIMESTAMP_OUT_OF_TOLERANCE");
    assert_eq!(reason(b"{}", None, &["s"], at(T)), "MISSING_HEADER");
}

#[test]
fn the_contracts_ping_is_typed() {
    let body = fixture("ping").into_bytes();
    let header = format!("t={T},v1={}", sign("whsec_a", &body));
    let event = construct_courier_event(&body, Some(&header), &["whsec_a"], at(T)).unwrap();
    assert_eq!(event.event_type, "ping");
    assert!(event.livemode && COURIER_EVENT_TYPES.contains(&"ping"));
    let CourierEventObject::Ping(ping) = event.data.object else {
        panic!("not a ping");
    };
    assert_eq!(ping.object, "ping");
    assert!(!ping.message.is_empty());
}

#[test]
fn an_event_of_a_newer_api_passes_with_its_object() {
    let body = json!({
        "id": "evt_1", "type": "job.something_new", "livemode": true,
        "data": { "object": { "id": "n-1", "note": "New" } }
    })
    .to_string();
    let header = format!("t={T},v1={}", sign("whsec_a", body.as_bytes()));
    let event =
        construct_courier_event(body.as_bytes(), Some(&header), &["whsec_a"], at(T)).unwrap();
    assert_eq!(event.event_type, "job.something_new");
    assert!(!COURIER_EVENT_TYPES.contains(&event.event_type.as_str()));
    assert_eq!(event.data.object.id(), "n-1");
    let CourierEventObject::Unknown(object) = event.data.object else {
        panic!("a known object");
    };
    assert_eq!(object["note"], "New");
}

#[test]
fn a_known_event_with_a_body_of_another_shape_is_an_error_not_a_crash() {
    for body in [
        r#"{"type":"job.requested","data":{"object":{"id":1}}}"#,
        r#"{"type":"job.requested"}"#,
        r#"[1]"#,
    ] {
        let header = format!("t={T},v1={}", sign("s", body.as_bytes()));
        assert_eq!(
            reason(body.as_bytes(), Some(&header), &["s"], at(T)),
            "INVALID_JSON",
            "{body}"
        );
    }
}
