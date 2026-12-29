//! Webhooks v2 verification against the spec vectors, the server signer's vectors and
//! generated cases (PORT-SPEC test groups 1-14).

use std::fs;
use std::path::Path;

use hmac::{Hmac, Mac};
use rand::rngs::StdRng;
use rand::{Rng, RngCore, SeedableRng};
use serde_json::Value;
use sha2::Sha256;
use waysdrop::{
    construct_webhook_event_v2, verify_signature, verify_webhook_v2, VerifyWebhookV2Options,
    WebhookSignatureError, WebhookSignatureErrorReason as Reason,
    WEBHOOK_V2_DEFAULT_TOLERANCE_SECONDS,
};

const T: i64 = 1764064800;
const BODY: &str = r#"{"id":"evt_1","type":"ping"}"#;
const S1: &str = "whsec_test_secret_1";
const S2: &str = "whsec_test_secret_2";
const SIG1: &str = "2d8c9de56f2119e98f2d7a387ed72076c1ac7cc613657e59acbcd83540bc523f";

fn fixture(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

fn at(now: i64) -> VerifyWebhookV2Options {
    VerifyWebhookV2Options { now: Some(now), ..Default::default() }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Independent signer (the server's algorithm), for generated cases.
fn sign(secrets: &[&str], t: &str, body: &[u8]) -> String {
    let mut parts = vec![format!("t={t}")];
    for s in secrets {
        let mut mac = Hmac::<Sha256>::new_from_slice(s.as_bytes()).unwrap();
        mac.update(format!("{t}.").as_bytes());
        mac.update(body);
        parts.push(format!("v1={}", hex(&mac.finalize().into_bytes())));
    }
    parts.join(",")
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_owned()).collect()
}

fn verify(body: &[u8], header: &str, secrets: &[&str], opts: VerifyWebhookV2Options) -> String {
    outcome(verify_webhook_v2(body, Some(header), secrets, opts))
}

fn outcome<T>(r: Result<T, WebhookSignatureError>) -> String {
    r.map(|_| "OK".to_owned()).unwrap_or_else(|e| e.reason.as_str().to_owned())
}

#[test]
fn reasons_match_the_specs_six_codes() {
    let spec = fixture("webhook-v2-signature.json");
    let mut want = strings(&spec["errorCodes"]);
    want.sort();
    let mut got: Vec<String> = [
        Reason::MissingHeader,
        Reason::NoSecrets,
        Reason::MalformedHeader,
        Reason::TimestampOutOfTolerance,
        Reason::SignatureMismatch,
        Reason::InvalidJson,
    ]
    .iter()
    .map(|r| r.as_str().to_owned())
    .collect();
    got.sort();
    assert_eq!(got, want);
    assert_eq!(spec["defaultToleranceSec"].as_u64().unwrap(), WEBHOOK_V2_DEFAULT_TOLERANCE_SECONDS);
}

#[test]
fn spec_signing_vectors_verify_and_our_signer_reproduces_them() {
    let spec = fixture("webhook-v2-signature.json");
    for v in spec["signing"].as_array().unwrap() {
        let secrets = strings(&v["secrets"]);
        let secrets: Vec<&str> = secrets.iter().map(String::as_str).collect();
        let body = v["rawBody"].as_str().unwrap();
        let header = v["header"].as_str().unwrap();
        let t = v["timestamp"].as_i64().unwrap();
        assert_eq!(verify(body.as_bytes(), header, &secrets, at(t)), "OK", "{}", v["name"]);
        assert_eq!(sign(&secrets, &t.to_string(), body.as_bytes()), header, "{}", v["name"]);
    }
}

#[test]
fn spec_verification_vectors() {
    let spec = fixture("webhook-v2-signature.json");
    for v in spec["verification"].as_array().unwrap() {
        let secrets = strings(&v["secrets"]);
        let secrets: Vec<&str> = secrets.iter().map(String::as_str).collect();
        let header = v["header"].as_str().unwrap();
        let opts = VerifyWebhookV2Options {
            tolerance_seconds: v["toleranceSec"].as_u64().unwrap(),
            now: Some(v["now"].as_i64().unwrap()),
        };
        let header = if header.is_empty() { None } else { Some(header) };
        let got = outcome(construct_webhook_event_v2(
            v["rawBody"].as_str().unwrap().as_bytes(),
            header,
            &secrets,
            opts,
        ));
        assert_eq!(got, v["expected"].as_str().unwrap(), "{}", v["name"]);
    }
}

#[test]
fn server_signer_vectors_as_bytes_and_each_secret_alone() {
    let file = fixture("webhook-v2-server-vectors.json");
    let vectors = file["vectors"].as_array().unwrap();
    assert!(!vectors.is_empty());
    for v in vectors {
        let hex_body = v["rawBodyHex"].as_str().unwrap();
        let bytes: Vec<u8> = (0..hex_body.len() / 2)
            .map(|i| u8::from_str_radix(&hex_body[2 * i..2 * i + 2], 16).unwrap())
            .collect();
        assert_eq!(bytes, v["rawBody"].as_str().unwrap().as_bytes(), "{}", v["name"]);
        let header = v["header"].as_str().unwrap();
        let t = v["timestamp"].as_i64().unwrap();
        let secrets = strings(&v["secrets"]);
        let all: Vec<&str> = secrets.iter().map(String::as_str).collect();
        assert_eq!(verify(&bytes, header, &all, at(t)), "OK", "{}", v["name"]);
        for s in &all {
            assert_eq!(verify(&bytes, header, &[s], at(t)), "OK", "{} alone", v["name"]);
        }
    }
}

#[test]
fn tampered_body_and_wrong_secret_are_a_mismatch() {
    let header = format!("t={T},v1={SIG1}");
    let spaced = format!("{BODY} ");
    assert_eq!(verify(spaced.as_bytes(), &header, &[S1], at(T)), "SIGNATURE_MISMATCH");
    let mut flipped = BODY.as_bytes().to_vec();
    flipped[5] ^= 1;
    assert_eq!(verify(&flipped, &header, &[S1], at(T)), "SIGNATURE_MISMATCH");
    assert_eq!(verify(BODY.as_bytes(), &header, &["whsec_wrong"], at(T)), "SIGNATURE_MISMATCH");
}

#[test]
fn tolerance_is_inclusive_in_both_directions() {
    let header = format!("t={T},v1={SIG1}");
    let b = BODY.as_bytes();
    assert_eq!(verify(b, &header, &[S1], at(T + 300)), "OK");
    assert_eq!(verify(b, &header, &[S1], at(T - 300)), "OK");
    assert_eq!(verify(b, &header, &[S1], at(T + 301)), "TIMESTAMP_OUT_OF_TOLERANCE");
    assert_eq!(verify(b, &header, &[S1], at(T - 301)), "TIMESTAMP_OUT_OF_TOLERANCE");
    let ten = VerifyWebhookV2Options { tolerance_seconds: 10, now: Some(T + 11) };
    assert_eq!(verify(b, &header, &[S1], ten), "TIMESTAMP_OUT_OF_TOLERANCE");
    // Default clock: a 2025 header is long expired; a freshly signed one verifies.
    assert_eq!(
        verify(b, &header, &[S1], VerifyWebhookV2Options::default()),
        "TIMESTAMP_OUT_OF_TOLERANCE"
    );
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let fresh = sign(&[S1], &now.to_string(), b);
    assert_eq!(verify(b, &fresh, &[S1], VerifyWebhookV2Options::default()), "OK");
    // Milliseconds from a caller fail closed.
    assert_eq!(verify(b, &header, &[S1], at(T * 1000)), "TIMESTAMP_OUT_OF_TOLERANCE");
}

#[test]
fn a_negative_now_is_out_of_tolerance_even_with_a_huge_tolerance() {
    let header = format!("t={T},v1={SIG1}");
    let huge = |now| VerifyWebhookV2Options { tolerance_seconds: u64::MAX, now: Some(now) };
    for now in [-1, i64::MIN] {
        assert_eq!(verify(BODY.as_bytes(), &header, &[S1], huge(now)), "TIMESTAMP_OUT_OF_TOLERANCE");
    }
    assert_eq!(verify(BODY.as_bytes(), &header, &[S1], huge(i64::MAX)), "OK");
}

#[test]
fn the_mac_covers_t_as_sent_so_leading_zeros_differ() {
    let b = BODY.as_bytes();
    assert_eq!(verify(b, &format!("t=0{T},v1={SIG1}"), &[S1], at(T)), "SIGNATURE_MISMATCH");
    assert_eq!(verify(b, &sign(&[S1], &format!("0{T}"), b), &[S1], at(T)), "OK");
}

#[test]
fn rotation_with_two_v1_and_either_or_both_secrets() {
    let b = BODY.as_bytes();
    let header = sign(&[S1, S2], &T.to_string(), b);
    let sets: [&[&str]; 5] = [&[S1], &[S2], &[S1, S2], &[S2, S1], &["whsec_x", S2]];
    for secrets in sets {
        assert_eq!(verify(b, &header, secrets, at(T)), "OK", "{secrets:?}");
    }
    let pre = sign(&[S1], &T.to_string(), b);
    assert_eq!(verify(b, &pre, &[S2, S1], at(T)), "OK");
    assert_eq!(verify(b, &header, &["whsec_x", "whsec_y"], at(T)), "SIGNATURE_MISMATCH");
}

#[test]
fn malformed_headers() {
    let mut cases: Vec<String> = vec![
        "garbage".into(),
        "t=".into(),
        format!("v1={SIG1}"),
        format!("t={T}"),
        format!("t={T},"),
        format!(",t={T},v1={SIG1}"),
        format!("t={T},=x,v1={SIG1}"),
        format!("t={T},v1"),
        format!("t=-1,v1={SIG1}"),
        format!("t=1.5,v1={SIG1}"),
        format!("t=0x10,v1={SIG1}"),
        format!("t=1234567890123,v1={SIG1}"),
        format!("t={T},t={T},v1={SIG1}"),
        format!("t= {T},v1={SIG1}"),
        format!("t={T}, v1={SIG1}"),
        format!("t={T},v1={}", &SIG1[1..]),
        format!("t={T},v1={SIG1}0"),
        format!("t={T},v1={}", SIG1.to_uppercase()),
        format!("t={T},v1={}", "z".repeat(64)),
        format!("t={T},v1={SIG1},{}", "x".repeat(1024)),
        // Whole-string matching: a trailing newline is not a digit or a hex digit.
        format!("t={T}\n,v1={SIG1}"),
        format!("t={T},v1={SIG1}\n"),
        // ASCII only: Arabic-Indic digits, and any non-ASCII byte.
        format!("t=\u{661}\u{662},v1={SIG1}"),
        format!("t={T},v1={SIG1},x=\u{e9}"),
        // Over 1024 BYTES while under 1024 characters.
        format!("t={T},v1={SIG1},x={}", "\u{e9}".repeat(600)),
    ];
    cases.push(format!("t={T},v1={SIG1},{}", "x".repeat(2000)));
    for h in cases {
        assert_eq!(verify(BODY.as_bytes(), &h, &[S1], at(T)), "MALFORMED_HEADER", "{h:?}");
    }
}

#[test]
fn unknown_schemes_and_bad_v1_are_skipped_and_at_most_eight_are_compared() {
    let b = BODY.as_bytes();
    let zeros = "0".repeat(64);
    let h = format!("v2=ab,t={T},x=y,v1={zeros},v1={SIG1}");
    assert_eq!(verify(b, &h, &[S1], at(T)), "OK");
    let build = |decoys: usize| {
        let mut parts = vec![format!("t={T}")];
        parts.extend((0..decoys).map(|_| format!("v1={zeros}")));
        parts.push(format!("v1={SIG1}"));
        parts.join(",")
    };
    assert_eq!(verify(b, &build(8), &[S1], at(T)), "SIGNATURE_MISMATCH");
    assert_eq!(verify(b, &build(7), &[S1], at(T)), "OK");
}

#[test]
fn check_order_header_secrets_format_time_mac() {
    let b = BODY.as_bytes();
    let good = format!("t={T},v1={SIG1}");
    let miss = |h: Option<&str>, s: &[&str]| outcome(verify_webhook_v2(b, h, s, at(T)));
    assert_eq!(miss(None, &[]), "MISSING_HEADER");
    assert_eq!(miss(Some(""), &[S1]), "MISSING_HEADER");
    assert_eq!(miss(Some("garbage"), &[]), "NO_SECRETS");
    let none: [&[&str]; 3] = [&[], &[""], &["", ""]];
    for s in none {
        assert_eq!(miss(Some(&good), s), "NO_SECRETS");
    }
    let early = format!("t=1,v1={}", "0".repeat(64));
    assert_eq!(miss(Some(&early), &[S1]), "TIMESTAMP_OUT_OF_TOLERANCE");
}

#[test]
fn errors_never_carry_the_secret_the_signature_or_the_body() {
    let secret = "whsec_do_not_leak_me";
    let body = "secret body text";
    let header = format!("t={T},v1={SIG1}");
    let err = verify_webhook_v2(body.as_bytes(), Some(&header), &[secret], at(T)).unwrap_err();
    assert_eq!(err.reason, Reason::SignatureMismatch);
    let text = format!("{err} {err:?} {}", err.reason.as_str());
    for leak in [secret, SIG1, body, header.as_str()] {
        assert!(!text.contains(leak), "{leak}");
    }
    let _: &dyn std::error::Error = &err;
}

#[test]
fn construct_returns_the_parsed_event() {
    let spec = fixture("webhook-v2-signature.json");
    let ping = spec["signing"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "ping-fixture-body")
        .unwrap();
    let event = construct_webhook_event_v2(
        ping["rawBody"].as_str().unwrap().as_bytes(),
        ping["header"].as_str(),
        &[S1],
        at(ping["timestamp"].as_i64().unwrap()),
    )
    .unwrap();
    assert_eq!(event.event_type, "ping");
    assert_eq!(event.sequence, 24);
    assert_eq!(event.data["object"]["object"], "ping");
}

#[test]
fn construct_signed_but_not_json_or_not_utf8_is_invalid_json() {
    let bodies: Vec<Vec<u8>> = vec![
        b"not json".to_vec(),
        b"".to_vec(),
        b"{".to_vec(),
        br#"{"id":"e"} x"#.to_vec(),
        "\u{feff}{}".as_bytes().to_vec(),
        b"{\"id\":\"\xff\"}".to_vec(), // invalid UTF-8
        br#"{"sequence":NaN}"#.to_vec(),
        br#"{"sequence":Infinity}"#.to_vec(),
    ];
    for body in bodies {
        let header = sign(&[S1], &T.to_string(), &body);
        let got = outcome(construct_webhook_event_v2(&body, Some(&header), &[S1], at(T)));
        assert_eq!(got, "INVALID_JSON", "{body:?}");
    }
}

#[test]
fn construct_verifies_before_parsing() {
    let header = format!("t={T},v1={SIG1}");
    let got = outcome(construct_webhook_event_v2(b"not json", Some(&header), &[S1], at(T)));
    assert_eq!(got, "SIGNATURE_MISMATCH");
}

#[test]
fn property_random_bodies_secrets_and_times_round_trip_and_any_change_fails() {
    let mut rng = StdRng::seed_from_u64(0x5eed); // seeded: a failure is reproducible
    for i in 0..300 {
        let mut body = vec![0u8; rng.gen_range(0..512)];
        rng.fill_bytes(&mut body);
        let secrets: Vec<String> = (0..rng.gen_range(1..=3))
            .map(|_| {
                let mut k = [0u8; 32];
                rng.fill_bytes(&mut k);
                format!("whsec_{}", hex(&k))
            })
            .collect();
        let all: Vec<&str> = secrets.iter().map(String::as_str).collect();
        let t: i64 = rng.gen_range(0..(1i64 << 31));
        let header = sign(&all, &t.to_string(), &body);
        let skew: i64 = rng.gen_range(-300..=300);
        let one = [all[rng.gen_range(0..all.len())]];
        assert_eq!(verify(&body, &header, &one, at(t + skew)), "OK", "case {i}");

        if !body.is_empty() {
            let mut tampered = body.clone();
            let idx = rng.gen_range(0..tampered.len());
            tampered[idx] ^= 1 << rng.gen_range(0..8);
            assert_eq!(verify(&tampered, &header, &all, at(t)), "SIGNATURE_MISMATCH", "case {i}");
        }
        let mut appended = body.clone();
        appended.push(rng.gen());
        assert_eq!(verify(&appended, &header, &all, at(t)), "SIGNATURE_MISMATCH", "case {i}");
        let changed = format!("{}x", all[0]);
        assert_eq!(verify(&body, &header, &[&changed], at(t)), "SIGNATURE_MISMATCH", "case {i}");
        let moved = header.replacen(&format!("t={t}"), &format!("t={}", t + 1), 1);
        assert_eq!(verify(&body, &moved, &all, at(t)), "SIGNATURE_MISMATCH", "case {i}");
    }
}

#[test]
fn the_legacy_verify_signature_is_unchanged() {
    let key = format!("wsp_staging_{}", "a".repeat(64));
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).unwrap();
    mac.update(BODY.as_bytes());
    let sig = hex(&mac.finalize().into_bytes());
    assert!(verify_signature(BODY.as_bytes(), &sig, &key));
    assert!(!verify_signature(BODY.as_bytes(), &format!("t={T},v1={sig}"), &key));
}

#[test]
fn delivery_method_comes_through_known_null_or_unknown() {
    for method in [Value::from(waysdrop::delivery_method::STORE), Value::Null, Value::from("drone")] {
        let body = serde_json::json!({
            "id": "evt_m",
            "type": "delivery.collected",
            "data": { "object": { "object": "delivery", "id": "d1", "method": method } }
        })
        .to_string();
        let header = sign(&[S1], &T.to_string(), body.as_bytes());
        let event = construct_webhook_event_v2(body.as_bytes(), Some(&header), &[S1], at(T)).unwrap();
        assert_eq!(event.data["object"]["method"], method);
    }
}
