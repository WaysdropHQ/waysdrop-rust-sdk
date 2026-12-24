//! The order list, sign-out, and what a failed Partner API call carries, against a local stub
//! (no network).

mod support;

use std::collections::{HashMap, HashSet};
use std::time::{Duration, UNIX_EPOCH};

use serde_json::{json, Value};
use support::{api_error, in_turn, ok, text, Reply, Stub};
use waysdrop::{
    ListStorefrontOrdersParams, ShopperToken, WaysdropClient, WaysdropClientOptions, WaysdropError,
    COMMON_ERROR_STATUS, DELIVERY_REQUEST_ERROR_STATUS, MULTI_STOP_ERROR_STATUS,
    STOREFRONT_ERROR_STATUS,
};

const API_KEY: &str =
    "wsp_staging_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const STORE: &str = "0193b2f4-0000-7000-8000-00000000b001";
/// The `correlationId` of [`api_error`]'s body.
const BODY_ID: &str = "0f9a6c1e-7b8d-4c2a-9e51-3d2f1a7b6c90";

fn client(server: &Stub) -> WaysdropClient {
    let mut options = WaysdropClientOptions::new(API_KEY);
    options.base_url = Some(server.base_url.clone());
    options.display_currency = Some("USD".into());
    WaysdropClient::new(options).unwrap()
}

fn token() -> ShopperToken {
    ShopperToken::new("shopper-token-example").unwrap()
}

fn status_of(error: &WaysdropError) -> u16 {
    match error {
        WaysdropError::Api { status_code, .. } => *status_code,
        other => panic!("not an API error: {other:?}"),
    }
}

/// The error a call gets when the server gives `reply`.
async fn error_of(reply: Reply) -> WaysdropError {
    let server = in_turn(vec![reply]).await;
    client(&server).get_account().await.map(|_| ()).unwrap_err()
}

fn order_list_item(checkout_id: Value, status: &str) -> Value {
    json!({
        "orderId": "o1", "orderNumber": "ORD-100045", "branchId": "b1", "branchName": null,
        "status": status, "method": "DELIVERY", "placedAt": "2026-12-10T10:00:00.000Z",
        "total": {"amountMinor": "1550000", "currency": "NGN"}, "payment": "PAID",
        "checkoutId": checkout_id, "paymentReference": null,
        "updatedAt": "2026-12-10T10:04:00.000Z", "somethingNew": true
    })
}

#[tokio::test]
async fn orders_list_sends_the_path_the_query_and_no_shopper_token() {
    let server = in_turn(vec![
        ok(json!({
            "items": [order_list_item(json!("c1"), "CONFIRMED"), order_list_item(Value::Null, "A_NEW_STATUS")],
            "page": {"limit": 50, "nextCursor": "next_1"}
        })),
        ok(json!({"items": [], "page": {"limit": 50, "nextCursor": null}})),
    ])
    .await;
    let client = client(&server);
    let orders = client.storefront().orders();
    // 2026-12-01T00:00:00.123Z
    let time = UNIX_EPOCH + Duration::from_millis(1_796_083_200_123);
    let mut params = ListStorefrontOrdersParams {
        updated_since: Some(time.into()),
        limit: Some(50),
        cursor: None,
    };
    let page = orders.list(STORE, Some(&params)).await.unwrap();
    assert_eq!(page.items[0].summary.order_id, "o1");
    assert_eq!(page.items[0].checkout_id.as_deref(), Some("c1"));
    assert_eq!(page.items[0].payment_reference, None);
    assert_eq!(page.items[0].updated_at, "2026-12-10T10:04:00.000Z");
    assert_eq!(page.items[1].checkout_id, None);
    assert_eq!(page.items[1].summary.status, "A_NEW_STATUS");

    params.updated_since = Some("2026-12-01T01:00:00+01:00".into());
    params.cursor = page.page.next_cursor;
    orders.list(STORE, Some(&params)).await.unwrap();
    orders.list(STORE, None).await.unwrap();

    let seen = server.requests();
    let query = |i: usize| {
        seen[i]
            .query
            .iter()
            .cloned()
            .collect::<HashMap<String, String>>()
    };
    for request in &seen {
        assert_eq!(
            (request.method.as_str(), request.path.as_str()),
            ("GET", &*format!("/api/stores/{STORE}/orders"))
        );
        assert_eq!(request.header("x-shopper-token"), None);
        assert!(request.body.is_empty());
    }
    assert_eq!(query(0)["updatedSince"], "2026-12-01T00:00:00.123Z");
    assert_eq!(query(0)["limit"], "50");
    assert_eq!(query(0).len(), 2);
    // Text goes as given: the `+` arrives as a `+`, not as a space.
    assert_eq!(query(1)["updatedSince"], "2026-12-01T01:00:00+01:00");
    assert_eq!(query(1)["cursor"], "next_1");
    assert_eq!(query(1).len(), 3);
    assert!(seen[2].query.is_empty());
}

#[tokio::test]
async fn orders_list_errors_keep_their_code_and_status() {
    for (code, status) in [
        ("VALIDATION_FAILED", 400),
        ("INVALID_CURSOR", 400),
        ("STORE_NOT_FOUND", 404),
    ] {
        let server = in_turn(vec![api_error(status, code, json!({}))]).await;
        let error = client(&server)
            .storefront()
            .orders()
            .list(STORE, None)
            .await
            .unwrap_err();
        assert_eq!((error.code(), status_of(&error)), (Some(code), status));
    }
}

#[tokio::test]
async fn sign_out_sends_the_token_no_body_and_no_key_once() {
    let server = in_turn(vec![ok(json!({"signedOut": true}))]).await;
    let client = client(&server);
    // Without a token there is nothing to call it with: nothing is sent.
    assert!(ShopperToken::new("").is_err());
    assert!(server.requests().is_empty());

    let answer = client
        .storefront()
        .shoppers()
        .sign_out(STORE, &token())
        .await
        .unwrap();
    assert!(answer.signed_out);
    let seen = server.requests();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].method, "POST");
    assert_eq!(
        seen[0].path,
        format!("/api/stores/{STORE}/shoppers/sign-out")
    );
    assert_eq!(
        seen[0].header("x-shopper-token"),
        Some("shopper-token-example")
    );
    assert_eq!(seen[0].header("idempotency-key"), None);
    assert!(seen[0].query.is_empty() && seen[0].body.is_empty());
}

#[tokio::test]
async fn sign_out_tells_an_ended_token_from_a_busy_server() {
    for (code, status, wait) in [
        ("SHOPPER_TOKEN_INVALID", 401, None),
        ("SERVICE_BUSY", 503, Some(5)),
    ] {
        let mut reply = api_error(status, code, json!({}));
        if let Some(seconds) = wait {
            reply = reply.header("Retry-After", &format!("{seconds}"));
        }
        let server = in_turn(vec![reply]).await;
        let error = client(&server)
            .storefront()
            .shoppers()
            .sign_out(STORE, &token())
            .await
            .unwrap_err();
        assert_eq!((error.code(), status_of(&error)), (Some(code), status));
        assert_eq!(error.retry_after_seconds(), wait);
        assert_eq!(server.requests().len(), 1, "{code} was sent again");
    }
}

#[tokio::test]
async fn every_common_code_carries_its_status_next_step_and_call_id() {
    for (code, status) in COMMON_ERROR_STATUS {
        let error = error_of(api_error(*status, code, json!({}))).await;
        assert_eq!(error.code(), Some(*code));
        assert_eq!(status_of(&error), *status, "{code}");
        assert_eq!(
            error.next_step(),
            Some(&*format!("What to do about {code}."))
        );
        assert_eq!(error.correlation_id(), Some(BODY_ID));
        assert_eq!(error.retry_after_seconds(), None);
        assert!(error.errors().is_empty());
    }
}

#[tokio::test]
async fn a_busy_server_says_how_long_to_wait() {
    let error =
        error_of(api_error(503, "MAINTENANCE", json!({})).header("Retry-After", "300")).await;
    assert_eq!(
        (status_of(&error), error.retry_after_seconds()),
        (503, Some(300))
    );
    // Without the header, what the body says counts; a date is not a number of seconds.
    let reply = api_error(429, "RATE_LIMITED", json!({"retryAfterSeconds": 7}));
    assert_eq!(error_of(reply.clone()).await.retry_after_seconds(), Some(7));
    let date = reply.header("Retry-After", "Thu, 24 Dec 2026 10:00:00 GMT");
    assert_eq!(error_of(date).await.retry_after_seconds(), Some(7));
}

#[tokio::test]
async fn too_many_live_price_offers_has_no_wait() {
    let reply = api_error(429, "PRICE_OFFER_LIMIT", json!({"limit": "TOO_MANY_LIVE"}));
    let error = error_of(reply).await;
    assert_eq!(error.code(), Some("PRICE_OFFER_LIMIT"));
    assert_eq!(error.retry_after_seconds(), None);
}

#[tokio::test]
async fn pricing_unavailable_keeps_the_status_of_the_answer() {
    for status in [422, 503] {
        let error = error_of(api_error(status, "PRICING_UNAVAILABLE", json!({}))).await;
        assert_eq!(
            (error.code(), status_of(&error)),
            (Some("PRICING_UNAVAILABLE"), status)
        );
    }
}

#[tokio::test]
async fn an_unknown_code_still_arrives_with_everything() {
    let error = error_of(api_error(418, "SOMETHING_NEW", json!({"newThing": [1]}))).await;
    assert_eq!(
        (error.code(), status_of(&error)),
        (Some("SOMETHING_NEW"), 418)
    );
    assert_eq!(error.next_step(), Some("What to do about SOMETHING_NEW."));
}

#[tokio::test]
async fn validation_errors_are_a_list_and_bad_entries_are_left_out() {
    let reply = api_error(
        400,
        "VALIDATION_FAILED",
        json!({"errors": [
            {"field": "items.0.quantity", "message": "must be 1 or more", "extra": 1},
            {"field": "currency", "message": "must be a code"}
        ]}),
    );
    let errors = error_of(reply).await.errors();
    let pairs: Vec<(&str, &str)> = errors.iter().map(|e| (&*e.field, &*e.message)).collect();
    assert_eq!(
        pairs,
        [
            ("items.0.quantity", "must be 1 or more"),
            ("currency", "must be a code")
        ]
    );

    let mixed = json!([null, "text", 7, {}, {"field": "a"}, {"field": 1, "message": "x"}, {"field": "ok", "message": "kept"}]);
    for (details, kept) in [
        (json!({}), 0),
        (json!({"errors": null}), 0),
        (json!({"errors": "text"}), 0),
        (json!({"errors": mixed}), 1),
    ] {
        let error = error_of(api_error(400, "VALIDATION_FAILED", details.clone())).await;
        assert_eq!(error.errors().len(), kept, "{details}");
    }
}

#[tokio::test]
async fn the_call_id_is_read_from_the_header_when_the_body_has_none() {
    // A proxy's page: not JSON, and its text is never repeated.
    let page = text(502, "<html>SECRET PAGE</html>").header("X-Correlation-Id", "from-header");
    let error = error_of(page).await;
    assert_eq!((status_of(&error), error.code()), (502, None));
    assert_eq!(error.correlation_id(), Some("from-header"));
    assert!(!format!("{error:?} {error}").contains("SECRET"));

    let no_id = text(
        409,
        r#"{"statusCode":409,"message":"No.","details":{"code":"X"}}"#,
    );
    let error = error_of(no_id.clone().header("X-Correlation-Id", "from-header")).await;
    assert_eq!(
        (error.code(), error.correlation_id()),
        (Some("X"), Some("from-header"))
    );
    // The body's id wins over the header's.
    let both = api_error(409, "X", json!({})).header("X-Correlation-Id", "from-header");
    assert_eq!(error_of(both).await.correlation_id(), Some(BODY_ID));

    // With neither, `details` is exactly what came.
    match error_of(no_id).await {
        WaysdropError::Api { details, .. } => assert_eq!(details, Some(json!({"code": "X"}))),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_code_tables_name_each_code_once_and_agree() {
    assert_eq!(COMMON_ERROR_STATUS.len(), 21);
    assert_eq!(DELIVERY_REQUEST_ERROR_STATUS.len(), 2);
    assert_eq!(STOREFRONT_ERROR_STATUS.len(), 71);
    for table in [
        COMMON_ERROR_STATUS,
        DELIVERY_REQUEST_ERROR_STATUS,
        STOREFRONT_ERROR_STATUS,
    ] {
        let mut seen = HashSet::new();
        assert!(table.iter().all(|(code, _)| seen.insert(code)));
    }
    let multi: HashMap<&str, u16> = MULTI_STOP_ERROR_STATUS.iter().copied().collect();
    let differ: Vec<&str> = STOREFRONT_ERROR_STATUS
        .iter()
        .filter(|(code, status)| multi.get(code).is_some_and(|m| m != status))
        .map(|(code, _)| *code)
        .collect();
    assert_eq!(differ, ["PRICING_UNAVAILABLE"]);
    let map: HashMap<&str, u16> = STOREFRONT_ERROR_STATUS.iter().copied().collect();
    for (code, status) in [
        ("PHONE_COUNTRY_UNAVAILABLE", 422),
        ("PRICING_UNAVAILABLE", 503),
        ("MAPS_UPSTREAM_UNAVAILABLE", 503),
        ("CHECKOUT_SESSION_EXPIRED", 410),
        ("IDENTITY_BLOCKED", 403),
    ] {
        assert_eq!(map[code], status, "{code}");
    }
}
