//! The courier client against a server on this computer: keys, errors, retries, lists, files.

#![cfg(feature = "async")]

mod support;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use support::{api_error, in_turn, ok, stub, text, Reply, Stub, TEST_KEY};
use waysdrop::courier::*;

const JOB: &str = "0193b2f4-0000-7000-8000-00000000d001";
const STOP: &str = "0193b2f4-0000-7000-8000-00000000c001";
const RIDER: &str = "0193b2f4-0000-7000-8000-00000000a101";

fn client(server: &Stub) -> CourierClient {
    CourierClient::new(CourierClientOptions::new(TEST_KEY).base_url(&server.base_url)).unwrap()
}

fn once(server: &Stub) -> CourierClient {
    let options = CourierClientOptions::new(TEST_KEY)
        .base_url(&server.base_url)
        .max_retries(0);
    CourierClient::new(options).unwrap()
}

fn now(reply: Reply) -> Reply {
    reply.header("Retry-After", "0")
}

fn accepted() -> Reply {
    ok(json!({ "status": "ASSIGNED", "payBy": null, "job": null }))
}

fn removed() -> Reply {
    ok(json!({ "imageUrl": "https://cdn.example.com/v.webp" }))
}

fn accept(courier: &CourierClient) -> CourierWrite<AcceptJobResult> {
    courier.accept_job(JOB, AcceptJobRequest::new(RIDER))
}

fn failure(error: CourierError) -> Box<CourierFailure> {
    match error {
        CourierError::Failed(failure) => failure,
        other => panic!("not a failed call: {other}"),
    }
}

fn refused<T>(result: Result<T, CourierError>) -> String {
    match result {
        Err(CourierError::InvalidArgument(why)) => why,
        Err(other) => panic!("not an argument error: {other}"),
        Ok(_) => panic!("it was accepted"),
    }
}

// ------------------------------------------------------------- the client

#[test]
fn the_key_chooses_the_address_and_base_url_replaces_it() {
    let secret = "0".repeat(64);
    let address = |key: &str| CourierClient::new(key).unwrap().base_url().to_owned();
    assert_eq!(
        address(&format!("wsc_test_{secret}")),
        "https://api.waysdrop.com"
    );
    assert_eq!(
        address(&format!("wsc_live_{secret}")),
        "https://api.waysdrop.com"
    );
    assert_eq!(
        address(&format!("wsc_staging_{secret}")),
        "https://staging-api.waysdrop.com"
    );
    for good in [
        "https://other.example.com/",
        "http://localhost:3000",
        "http://127.0.0.1:1",
        "http://[::1]:1",
    ] {
        let options = CourierClientOptions::new(TEST_KEY).base_url(good);
        assert_eq!(
            CourierClient::new(options).unwrap().base_url(),
            good.trim_end_matches('/')
        );
    }
}

#[test]
fn a_wrong_key_is_refused_at_once_and_never_repeated() {
    let wrong = [
        ("", "missing"),
        ("wsp_live_secretsecret", "merchant key"),
        ("wsc_test_secretsecret\n", "not a courier key"),
        ("wsc_test_secret secret", "not a courier key"),
        ("Bearer wsc_test_secretsecret", "not a courier key"),
        ("wsc_", "not a courier key"),
    ];
    for (key, words) in wrong {
        let why = refused(CourierClient::new(key));
        assert!(why.contains(words), "{key:?}: {why}");
        assert!(!why.contains("secretsecret"));
    }
}

#[test]
fn wrong_settings_are_refused_and_nothing_printed_shows_the_key() {
    for base_url in [
        "http://api.example.com",
        "ftp://x.example.com",
        "api.example.com",
        "https://a:b@x.example.com",
        "https://x.example.com/?k=1",
    ] {
        refused(CourierClient::new(
            CourierClientOptions::new(TEST_KEY).base_url(base_url),
        ));
    }
    refused(CourierClient::new(
        CourierClientOptions::new(TEST_KEY).timeout(Duration::ZERO),
    ));
    refused(CourierClient::new(
        CourierClientOptions::new(TEST_KEY).max_retries(11),
    ));

    let options = CourierClientOptions::new(TEST_KEY);
    let courier = CourierClient::new(options.clone()).unwrap();
    for printed in [
        format!("{options:?}"),
        format!("{courier:?}"),
        format!("{options:#?}{courier:#?}"),
    ] {
        assert!(!printed.contains("ab12"), "{printed}");
    }
}

#[tokio::test]
async fn the_key_is_in_no_error_and_an_id_that_climbs_sends_nothing() {
    let server = in_turn(vec![Reply::Drop]).await;
    let error = once(&server).get_courier_account().await.unwrap_err();
    assert!(!format!("{error:?} {error}").contains("ab12"));

    let server = in_turn(vec![ok(json!({}))]).await;
    let courier = client(&server);
    for id in ["", "..", "a/b", "a?b", "%2E%2E"] {
        refused(courier.get_job(id).await);
        refused(courier.remove_vehicle(id).await);
    }
    refused(courier.get_courier_account().correlation_id("a\nb").await);
    refused(courier.get_courier_account().timeout(Duration::ZERO).await);
    for key in ["", "has space", "line\nbreak", &"x".repeat(256)] {
        refused(accept(&courier).idempotency_key(key).await);
    }
    assert!(server.requests().is_empty());
}

#[tokio::test]
async fn a_redirect_is_not_followed_because_the_key_would_go_along() {
    let other = in_turn(vec![ok(json!({}))]).await;
    for status in [301, 302, 303, 307, 308] {
        let location = format!("{}/x?token=PRIVATE", other.base_url);
        let server = in_turn(vec![text(status, "").header("Location", &location)]).await;
        let failure = failure(accept(&client(&server)).await.unwrap_err());
        assert_eq!(failure.code, CourierErrorCode::UnexpectedResponse);
        assert_eq!(failure.status_code, Some(status));
        assert!(!format!("{failure:?}").contains("PRIVATE"));
        assert_eq!(server.requests().len(), 1);
    }
    assert!(other.requests().is_empty());
}

// ----------------------------------------------------------------- errors

#[tokio::test]
async fn an_error_of_the_api_has_all_its_parts() {
    let details = json!({ "attemptsLeft": 3, "errors": [{ "field": "code", "message": "wrong" }] });
    let server = in_turn(vec![api_error(422, "CODE_INVALID", details)]).await;
    let body = CompleteStopRequest::new(RIDER, RiderLocation::new(1.0, 2.0)).code("0000");
    let error = client(&server)
        .complete_stop(STOP, body)
        .idempotency_key("k-1")
        .await
        .unwrap_err();
    assert_eq!(error.code(), Some(&CourierErrorCode::CodeInvalid));
    assert_eq!(
        error.to_string(),
        "waysdrop courier: complete_stop: Words about CODE_INVALID. (CODE_INVALID)"
    );
    let failure = failure(error);
    assert_eq!(failure.operation, "complete_stop");
    assert_eq!(failure.status_code, Some(422));
    assert_eq!(failure.message, "Words about CODE_INVALID.");
    assert_eq!(failure.next_step, "What to do about CODE_INVALID.");
    assert_eq!(failure.details.attempts_left(), Some(3));
    assert_eq!(failure.details.errors()[0].field, "code");
    assert_eq!(
        failure.correlation_id.as_deref(),
        Some("0f9a6c1e-7b8d-4c2a-9e51-3d2f1a7b6c90")
    );
    assert_eq!(failure.retry_after_seconds, None);
    assert_eq!(failure.idempotency_key.as_deref(), Some("k-1"));
    assert_eq!(server.requests().len(), 1);
}

#[tokio::test]
async fn a_code_of_a_newer_api_is_passed_on_and_the_wait_can_come_from_the_details() {
    let server = in_turn(vec![
        api_error(418, "SOMETHING_NEW", json!({})),
        api_error(423, "CODE_LOCKED", json!({ "retryAfterSeconds": 600 })),
    ])
    .await;
    let courier = client(&server);
    let first = failure(courier.get_courier_account().await.unwrap_err());
    assert_eq!(
        first.code,
        CourierErrorCode::Unknown("SOMETHING_NEW".into())
    );
    assert_eq!(
        (first.status_code, first.idempotency_key),
        (Some(418), None)
    );
    let second = failure(courier.get_courier_account().await.unwrap_err());
    assert_eq!(second.retry_after_seconds, Some(600));
}

#[tokio::test]
async fn an_answer_that_is_not_from_the_api_is_one_error_without_its_text() {
    let page = "<html>SECRET PAGE</html>";
    let answers = [
        (502, page),
        (200, page),
        (200, ""),
        (200, "null"),
        (404, r#"{"message":"SECRET PAGE"}"#),
        // Our envelope, but not what `get_courier_account` answers.
        (200, r#"{"success":true,"data":"SECRET PAGE"}"#),
    ];
    for (status, body) in answers {
        let server = in_turn(vec![
            text(status, body).header("X-Correlation-Id", "abc-12345")
        ])
        .await;
        let failure = failure(once(&server).get_courier_account().await.unwrap_err());
        assert_eq!(
            failure.code,
            CourierErrorCode::UnexpectedResponse,
            "{status} {body}"
        );
        assert_eq!(failure.status_code, Some(status));
        assert_eq!(failure.correlation_id.as_deref(), Some("abc-12345"));
        assert!(!format!("{failure:?}").contains("SECRET PAGE"));
    }
}

#[tokio::test]
async fn values_a_newer_api_sends_never_break_anything() {
    let vehicle = json!({
        "id": "v", "type": { "id": "t", "name": "Hoverboard" }, "riderId": null, "status": "ON_THE_MOON",
        "approval": "VERIFIED", "registrationNumber": null, "vin": null, "make": null, "model": null,
        "year": null, "colour": null, "imageUrl": "https://x.example.com/a", "papers": [],
        "createdAt": "2026-12-24T00:00:00.000Z", "updatedAt": "2026-12-24T00:00:00.000Z",
        "somethingNew": { "a": 1 }
    });
    let server = in_turn(vec![
        ok(vehicle),
        ok(json!({ "object": "job_bundle", "id": "b" })),
    ])
    .await;
    let courier = client(&server);
    let got = courier.get_vehicle("v").await.unwrap();
    assert_eq!(got.status, VehicleStatus::Unknown("ON_THE_MOON".into()));
    assert_eq!(got.status.to_string(), "ON_THE_MOON");
    let answer = courier.get_job(JOB).await.unwrap();
    assert!(matches!(answer, JobOrRequest::Unknown(_)));
    assert!(answer.as_job().is_none() && answer.as_request().is_none());
    let money = |amount: &str| {
        serde_json::from_value::<MoneyWire>(json!({ "amountMinor": amount, "currency": "NGN" }))
            .unwrap()
            .minor_units()
    };
    assert_eq!(
        money("123456789012345678901234567890"),
        Some(123_456_789_012_345_678_901_234_567_890)
    );
    assert_eq!(
        (money("-5"), money("1.5"), money("")),
        (Some(-5), None, None)
    );
}

// ---------------------------------------------------- retries, idempotency

#[tokio::test]
async fn a_write_is_sent_again_with_the_same_key_and_body_and_each_action_has_its_own() {
    let server = in_turn(vec![
        Reply::Drop,
        now(api_error(503, "SERVICE_BUSY", json!({}))),
        accepted(),
    ])
    .await;
    let courier = client(&server);
    accept(&courier).await.unwrap();
    accept(&courier).await.unwrap();
    accept(&courier).idempotency_key("accept:42").await.unwrap();
    let requests = server.requests();
    let keys: Vec<&str> = requests
        .iter()
        .map(|r| r.header("idempotency-key").unwrap())
        .collect();
    assert_eq!(requests.len(), 5);
    assert!(keys[0] == keys[1] && keys[1] == keys[2]);
    assert!(requests[0].body == requests[1].body && requests[1].body == requests[2].body);
    let uuid =
        regex::Regex::new("^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$")
            .unwrap();
    assert!(uuid.is_match(keys[0]) && uuid.is_match(keys[3]));
    assert_ne!(keys[0], keys[3]);
    assert_eq!(keys[4], "accept:42");
}

#[tokio::test]
async fn a_failed_server_a_proxy_and_our_own_first_try_are_waited_for() {
    let page = |status| now(text(status, "<html></html>"));
    let again = [
        now(api_error(500, "INTERNAL_ERROR", json!({}))),
        now(api_error(409, "IDEMPOTENCY_REQUEST_IN_PROGRESS", json!({}))),
        now(api_error(429, "RATE_LIMITED", json!({}))),
        page(500),
        page(502),
        page(503),
        page(504),
    ];
    for reply in again {
        let server = in_turn(vec![reply, accepted()]).await;
        accept(&client(&server)).await.unwrap();
        let requests = server.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(
            requests[0].header("idempotency-key"),
            requests[1].header("idempotency-key")
        );
        assert_eq!(requests[0].body, requests[1].body);
    }
}

#[tokio::test]
async fn no_other_error_is_sent_again() {
    let never = [
        (400, "VALIDATION_FAILED"),
        (401, "API_KEY_INVALID"),
        (403, "API_KEY_SCOPE_REQUIRED"),
        (404, "OFFER_NOT_FOUND"),
        (409, "ALREADY_ASSIGNED"),
        (409, "CODE_UNAVAILABLE"),
        (503, "CODE_UNAVAILABLE"),
        (422, "TOO_FAR_FROM_STOP"),
        (423, "CODE_LOCKED"),
        (500, "SOMETHING_NEW"),
    ];
    for (status, code) in never {
        let server = in_turn(vec![now(api_error(status, code, json!({})))]).await;
        let failure = failure(accept(&client(&server)).await.unwrap_err());
        assert_eq!(failure.code.as_str(), code);
        assert_eq!(server.requests().len(), 1, "{code}");
    }
}

#[tokio::test]
async fn it_stops_after_max_retries_and_the_error_has_the_key_to_go_on_with() {
    let limited = now(api_error(
        429,
        "RATE_LIMITED",
        json!({ "limit": "calls", "max": 60 }),
    ));
    let server = in_turn(vec![limited.clone()]).await;
    let got = failure(accept(&client(&server)).await.unwrap_err());
    assert_eq!(
        (got.details.limit(), got.details.max()),
        (Some("calls"), Some(60))
    );
    let requests = server.requests();
    assert_eq!(requests.len(), 3);
    assert_eq!(
        got.idempotency_key.as_deref(),
        requests[0].header("idempotency-key")
    );

    let server = in_turn(vec![limited]).await;
    accept(&once(&server)).await.unwrap_err();
    assert_eq!(server.requests().len(), 1);

    // A day limit: the error comes at once.
    let server = in_turn(vec![
        api_error(429, "RATE_LIMITED", json!({})).header("Retry-After", "3600")
    ])
    .await;
    let got = failure(accept(&client(&server)).await.unwrap_err());
    assert_eq!(got.retry_after_seconds, Some(3600));
    assert_eq!(server.requests().len(), 1);
}

#[tokio::test]
async fn retry_after_is_waited_out() {
    let wait = api_error(429, "RATE_LIMITED", json!({})).header("Retry-After", "1");
    let server = in_turn(vec![wait, accepted()]).await;
    let start = Instant::now();
    accept(&client(&server)).await.unwrap();
    assert!(start.elapsed() >= Duration::from_millis(990));
}

#[tokio::test]
async fn no_answer_in_time_and_no_connection_say_what_to_do() {
    let server = in_turn(vec![Reply::Hang, Reply::Drop]).await;
    let courier = once(&server);
    let late = failure(
        accept(&courier)
            .timeout(Duration::from_millis(100))
            .await
            .unwrap_err(),
    );
    assert_eq!(late.code, CourierErrorCode::RequestTimedOut);
    assert_eq!(late.status_code, None);
    assert!(late.next_step.contains("same `idempotency_key`"));
    assert_eq!(
        late.idempotency_key.as_deref(),
        server.requests()[0].header("idempotency-key")
    );
    let lost = failure(courier.get_courier_account().await.unwrap_err());
    assert_eq!(lost.code, CourierErrorCode::ConnectionFailed);
    assert!(!lost.next_step.contains("idempotency_key"));
}

#[tokio::test]
async fn dropping_the_future_stops_the_call_and_the_wait_between_tries() {
    let wait = api_error(429, "RATE_LIMITED", json!({})).header("Retry-After", "1");
    let server = in_turn(vec![wait, Reply::Hang]).await;
    let courier = client(&server);
    // During the wait: no second try goes out later.
    let stopped =
        tokio::time::timeout(Duration::from_millis(200), courier.get_courier_account()).await;
    assert!(stopped.is_err());
    tokio::time::sleep(Duration::from_millis(2200)).await;
    assert_eq!(server.requests().len(), 1);
    // During a call.
    let stopped =
        tokio::time::timeout(Duration::from_millis(200), courier.get_courier_account()).await;
    assert!(stopped.is_err());
    assert_eq!(server.requests().len(), 2);
}

#[tokio::test]
async fn the_correlation_id_goes_along_and_a_call_can_be_spawned() {
    let server = in_turn(vec![accepted()]).await;
    let courier = client(&server);
    let call = accept(&courier).correlation_id("my-call-0001");
    tokio::spawn(async move { call.await })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        server.requests()[0].header("x-correlation-id"),
        Some("my-call-0001")
    );
}

// ------------------------------------------------------------------ lists

fn pages() -> impl Fn(&support::Seen, usize) -> Reply + Send + Sync + 'static {
    let item = |id: &str| json!({ "id": id, "name": "Motorcycle" });
    move |request, _| {
        let cursor = request
            .query
            .iter()
            .find(|(k, _)| k == "cursor")
            .map(|(_, v)| v.as_str());
        let (items, next): (Vec<Value>, Option<&str>) = match cursor {
            None => (vec![vehicle(&item("1")), vehicle(&item("2"))], Some("c2")),
            Some("c2") => (vec![], Some("c3")),
            _ => (vec![vehicle(&item("3"))], None),
        };
        ok(json!({ "items": items, "page": { "limit": 2, "nextCursor": next } }))
    }
}

fn vehicle(kind: &Value) -> Value {
    json!({
        "id": kind["id"], "type": kind, "riderId": null, "status": "AVAILABLE", "approval": "VERIFIED",
        "registrationNumber": null, "vin": null, "make": null, "model": null, "year": null,
        "colour": null, "imageUrl": "https://x.example.com/a", "papers": [],
        "createdAt": "2026-12-24T00:00:00.000Z", "updatedAt": "2026-12-24T00:00:00.000Z"
    })
}

#[tokio::test]
async fn a_list_gives_every_item_over_all_pages_with_the_same_filters() {
    let server = stub(pages()).await;
    let query = ListVehiclesQuery::default().rider_id(RIDER).limit(2);
    let mut vehicles = client(&server).list_vehicles(query).items();
    let mut ids = Vec::new();
    while let Some(vehicle) = vehicles.next().await {
        ids.push(vehicle.unwrap().id);
    }
    assert_eq!(ids, ["1", "2", "3"]);
    assert!(vehicles.next().await.is_none());
    let queries: Vec<String> = server
        .requests()
        .iter()
        .map(|r| {
            r.query
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join("&")
        })
        .collect();
    let filters = format!("riderId={RIDER}&limit=2");
    assert_eq!(
        queries,
        [
            filters.clone(),
            format!("{filters}&cursor=c2"),
            format!("{filters}&cursor=c3")
        ]
    );
}

#[tokio::test]
async fn a_list_gives_one_page_asks_only_when_used_and_stops_early() {
    let server = stub(pages()).await;
    let courier = client(&server);
    let list = courier.list_vehicles(None);
    assert!(server.requests().is_empty());
    let first = list.await.unwrap();
    assert_eq!(
        (first.items.len(), first.page.next_cursor.as_deref()),
        (2, Some("c2"))
    );
    let last = courier
        .list_vehicles(ListVehiclesQuery::default().cursor("c3"))
        .await
        .unwrap();
    assert_eq!((last.items.len(), last.page.next_cursor), (1, None));
    let mut items = courier.list_vehicles(None).items();
    items.next().await.unwrap().unwrap();
    drop(items);
    assert_eq!(server.requests().len(), 3);
    assert!(server.requests()[0].query.is_empty());
}

#[tokio::test]
async fn a_list_that_fails_on_a_later_page_gives_the_error_and_ends() {
    let good = pages();
    let server = stub(move |request, index| match index {
        1 => api_error(400, "INVALID_CURSOR", json!({})),
        _ => good(request, index),
    })
    .await;
    let mut vehicles = client(&server).list_vehicles(None).items();
    for _ in 0..2 {
        vehicles.next().await.unwrap().unwrap();
    }
    let error = vehicles.next().await.unwrap().unwrap_err();
    assert_eq!(error.code(), Some(&CourierErrorCode::InvalidCursor));
    assert!(vehicles.next().await.is_none());
}

// ------------------------------------------------------------------ files

fn temporary(name: &str, bytes: &[u8]) -> PathBuf {
    let path = std::env::temp_dir().join(format!("courier-sdk-{}-{name}", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    path
}

#[tokio::test]
async fn a_file_can_be_bytes_a_path_or_a_stream_and_is_sent_again_whole() {
    let bytes = vec![0xff, 0xd8, 0xff, 0, 1, b'\r', b'\n'];
    let path = temporary("private-name.jpg", &bytes);
    let files = [
        CourierFile::bytes(bytes.clone()),
        CourierFile::from(path.clone()),
        CourierFile::path(&path),
        CourierFile::reader(std::io::Cursor::new(bytes.clone())),
    ];
    for file in files {
        let server = in_turn(vec![
            now(api_error(503, "SERVICE_BUSY", json!({}))),
            removed(),
        ])
        .await;
        client(&server)
            .upload_vehicle_photo(UploadVehiclePhotoRequest::new(file))
            .await
            .unwrap();
        let requests = server.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].body, requests[1].body);
        let parts = requests[0].form();
        assert_eq!(
            parts,
            [("file".to_owned(), Some("image".to_owned()), bytes.clone())]
        );
        assert!(!String::from_utf8_lossy(&requests[0].body).contains("private-name"));
    }
    std::fs::remove_file(path).unwrap();
}

/// A stream that never ends.
struct Endless;

impl tokio::io::AsyncRead for Endless {
    fn poll_read(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
        buffer: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        let room = buffer.remaining();
        buffer.put_slice(&vec![0; room]);
        std::task::Poll::Ready(Ok(()))
    }
}

#[tokio::test]
async fn a_file_over_9_mb_or_missing_is_refused_before_anything_is_sent() {
    let server = in_turn(vec![removed()]).await;
    let courier = client(&server);
    let upload = |file| courier.upload_vehicle_photo(UploadVehiclePhotoRequest::new(file));
    let limit = 9 * 1024 * 1024;
    let path = temporary("big.jpg", &vec![0; limit + 1]);
    for file in [
        CourierFile::bytes(vec![0; limit + 1]),
        CourierFile::path(&path),
        CourierFile::reader(Endless),
    ] {
        let error = upload(file).await.unwrap_err();
        assert_eq!(error.code(), Some(&CourierErrorCode::UploadTooLarge));
        assert_eq!(failure(error).status_code, None);
    }
    let why = refused(upload(CourierFile::path("/nowhere/private-name.jpg")).await);
    assert!(
        why.contains("NotFound") && !why.contains("private-name"),
        "{why}"
    );
    assert!(server.requests().is_empty());
    // Exactly the limit goes through.
    upload(CourierFile::bytes(vec![0; limit])).await.unwrap();
    assert_eq!(server.requests().len(), 1);
    std::fs::remove_file(path).unwrap();
}

// ------------------------------------------------------------ logs, limits

#[test]
fn printing_shows_no_delivery_or_pickup_code() {
    let pickup: PickupCode = serde_json::from_value(json!({
        "stopId": STOP, "riderId": RIDER, "code": "0482", "qrText": "v1.PRIVATEQR",
        "expiresAt": "2026-12-24T09:21:00.000Z", "confirmBy": "CONTACT", "linkSent": true
    }))
    .unwrap();
    let practice: PracticeHelp = serde_json::from_value(json!({
        "dropoffCode": "0482", "wrongCode": "1111",
        "standHere": { "lat": 6.5, "lon": 3.4 }, "standTooFar": { "lat": 6.6, "lon": 3.4 }
    }))
    .unwrap();
    let complete = CompleteStopRequest::new(RIDER, RiderLocation::new(6.5, 3.4)).code("0482");
    for printed in [
        format!("{pickup:?} {pickup:#?}"),
        format!("{practice:?} {practice:#?}"),
        format!("{complete:?} {complete:#?}"),
    ] {
        assert!(
            !printed.contains("0482") && !printed.contains("PRIVATEQR"),
            "{printed}"
        );
        assert!(printed.contains("***"), "{printed}");
    }
    assert!(format!("{pickup:?}").contains(STOP));
    let without = CompleteStopRequest::new(RIDER, RiderLocation::new(6.5, 3.4));
    assert!(format!("{without:?}").contains("code: None"));
    // The code still goes to the API.
    assert_eq!(serde_json::to_value(&complete).unwrap()["code"], "0482");
}

#[tokio::test]
async fn the_time_limit_starts_after_a_stream_is_read() {
    use tokio::io::AsyncWriteExt;
    let server = in_turn(vec![removed()]).await;
    let (mut writer, reader) = tokio::io::duplex(64);
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(900)).await;
        writer.write_all(b"slow image").await.unwrap();
    });
    client(&server)
        .upload_vehicle_photo(UploadVehiclePhotoRequest::new(CourierFile::reader(reader)))
        .timeout(Duration::from_millis(500))
        .await
        .unwrap();
    assert_eq!(server.requests()[0].form()[0].2, b"slow image");
}
