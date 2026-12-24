//! The order list, sign-out, and what a failed Partner API call carries, against a local stub
//! (no network).

mod support;

use std::collections::{HashMap, HashSet};
use std::time::{Duration, UNIX_EPOCH};

use serde_json::{json, Value};
use support::{api_error, in_turn, ok, text, Reply, Stub};
use waysdrop::{
    ListStorefrontOrdersParams, ShopperToken, StorefrontBagItem, StorefrontBranchStock,
    StorefrontContact, StorefrontCreateOrderRequest, StorefrontDelivery, StorefrontHours,
    StorefrontPickup, StorefrontShipmentOpening, StorefrontVerifyRequest, WaysdropClient,
    WaysdropClientOptions, WaysdropError, COLLECTION_LINK_ERROR_STATUS, COMMON_ERROR_STATUS,
    DELIVERY_REQUEST_ERROR_STATUS, MULTI_STOP_ERROR_STATUS, STOREFRONT_ERROR_STATUS,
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
    assert_eq!(page.items[0].summary.checkout_id.as_deref(), Some("c1"));
    assert_eq!(page.items[0].summary.payment_reference, None);
    assert_eq!(page.items[0].updated_at, "2026-12-10T10:04:00.000Z");
    assert_eq!(page.items[1].summary.checkout_id, None);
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

/// The data of a successful answer, decoded as `T`.
fn decode<T: serde::de::DeserializeOwned>(data: Value) -> T {
    serde_json::from_value(data).unwrap()
}

#[test]
fn holidays_and_branch_ids_decode_and_may_be_missing() {
    let hours = json!({"openNow": false, "takingOrders": false, "opensAt": null,
        "closedUntil": "2026-12-27T07:00:00.000Z", "timezone": "Africa/Lagos", "openingHours": []});
    assert_eq!(
        decode::<StorefrontHours>(hours).closed_until.as_deref(),
        Some("2026-12-27T07:00:00.000Z")
    );

    let opening: StorefrontShipmentOpening = decode(json!({"isOpenNow": false, "opensAt": null,
        "opensLabel": null, "closedUntil": "2026-12-27T07:00:00.000Z", "closedUntilLabel": "Sun 8:00 AM"}));
    assert_eq!(opening.closed_until_label.as_deref(), Some("Sun 8:00 AM"));
    assert!(opening.closed_until.is_some());

    let mut row = json!({"productId": "p1", "variantId": "v1", "branchProductId": "bp1",
        "branchVariantId": "bv1", "sku": null, "available": 3, "stockState": "IN_STOCK"});
    let full: StorefrontBranchStock = decode(row.clone());
    assert_eq!(
        (
            full.branch_product_id.as_deref(),
            full.branch_variant_id.as_deref()
        ),
        (Some("bp1"), Some("bv1"))
    );
    row.as_object_mut()
        .unwrap()
        .retain(|key, _| !key.starts_with("branch"));
    let older: StorefrontBranchStock = decode(row);
    assert_eq!(
        (older.branch_product_id, older.branch_variant_id),
        (None, None)
    );
}

#[tokio::test]
async fn sign_in_times_and_payment_ids_arrive_with_each_answer() {
    let summary = order_list_item(json!("c1"), "CONFIRMED");
    let server = in_turn(vec![
        ok(json!({"shopperToken": "t", "expiresAt": "e1", "sessionEndsAt": "s1", "canOrder": true})),
        ok(json!({"name": null, "phone": null, "email": null, "canOrder": true, "expiresAt": "e2",
            "sessionEndsAt": "s2", "orders": {"items": [summary], "page": {"limit": 20, "nextCursor": null}}})),
        ok(json!({"orders": [], "checkoutId": "c2", "paymentReference": "PAY-2",
            "total": {"amountMinor": "1", "currency": "NGN"}, "dueNow": {"amountMinor": "1", "currency": "NGN"},
            "dueOnDelivery": {"amountMinor": "0", "currency": "NGN"}, "paymentUrl": null,
            "cancelUrlUsed": null, "payBefore": null})),
    ])
    .await;
    let client = client(&server);
    let storefront = client.storefront();
    let session = storefront
        .shoppers()
        .verify(
            STORE,
            &StorefrontVerifyRequest {
                contact: StorefrontContact::Email("shopper@example.com".into()),
                login_id: "l1".into(),
                code: "000000".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(session.session_ends_at.as_deref(), Some("s1"));
    let me = storefront
        .shoppers()
        .me(STORE, &session.shopper_token, None)
        .await
        .unwrap();
    assert_eq!(
        (me.expires_at.as_deref(), me.session_ends_at.as_deref()),
        (Some("e2"), Some("s2"))
    );
    assert_eq!(me.orders.items[0].checkout_id.as_deref(), Some("c1"));
    assert_eq!(me.orders.items[0].payment_reference, None);
    let request = StorefrontCreateOrderRequest {
        items: vec![StorefrontBagItem::variant("v1", 1)],
        codes: None,
        delivery: StorefrontDelivery::Pickup(StorefrontPickup::default()),
        expected_total_minor: "1".into(),
        currency: "NGN".into(),
        pay_on_delivery: None,
        return_url: "https://shop.example/thanks".into(),
        cancel_url: "https://shop.example/bag".into(),
    };
    let placed = storefront
        .orders()
        .create(STORE, &request, &session.shopper_token, "k1")
        .await
        .unwrap();
    assert_eq!(
        (
            placed.checkout_id.as_deref(),
            placed.payment_reference.as_deref()
        ),
        (Some("c2"), Some("PAY-2"))
    );
}

#[tokio::test]
async fn a_created_delivery_says_what_you_paid_and_an_older_match_says_nothing() {
    let naira = |minor: &str| json!({"amountMinor": minor, "currency": "NGN"});
    let server = in_turn(vec![
        ok(json!({"id": "d1", "status": "PENDING", "engine": "V2", "quote": {"total": naira("500000")},
            "payment": {"status": "PAID", "method": "WALLET", "walletChannel": "MERCHANT", "reference": "PAY-1",
                "due": naira("500000"), "debits": [{"amount": naira("500000"), "covers": naira("500000"), "fx": {}}],
                "packageValue": {"amount": naira("100"), "debits": []}}})),
        ok(json!({"id": "d1", "status": "PENDING", "payment": {"status": "A_NEW_STATUS"}, "quote": {"total": null}})),
        ok(json!({"id": "d0", "status": "DELIVERED"})),
    ])
    .await;
    let client = client(&server);
    let created = client
        .create_delivery_request(json!({}), None)
        .await
        .unwrap();
    assert_eq!(created.engine.as_deref(), Some("V2"));
    let payment = created.payment.unwrap();
    assert_eq!(
        (payment.status.as_str(), payment.method.as_deref()),
        ("PAID", Some("WALLET"))
    );
    assert_eq!(payment.debits.unwrap()[0].covers.amount_minor, "500000");
    assert_eq!(payment.package_value.unwrap().amount.amount_minor, "100");
    assert_eq!(created.quote.unwrap().total.unwrap().amount_minor, "500000");

    let retried = client
        .create_delivery_request_with_key(json!({}), "k1", None)
        .await
        .unwrap();
    let payment = retried.payment.unwrap();
    assert_eq!(
        (payment.status.as_str(), payment.method, payment.due),
        ("A_NEW_STATUS", None, None)
    );
    assert_eq!(retried.quote.unwrap().total, None);

    let older = client
        .create_delivery_request(json!({}), None)
        .await
        .unwrap();
    assert!(older.engine.is_none() && older.payment.is_none() && older.quote.is_none());
    // Serialised, an answer without them looks as it did before.
    let back = serde_json::to_value(&older).unwrap();
    assert!(["engine", "payment", "quote"]
        .iter()
        .all(|key| back.get(key).is_none()));
}

#[tokio::test]
async fn resend_collection_link_posts_no_body_and_reads_where_it_went() {
    let server = in_turn(vec![ok(json!({
        "sentTo": ["SMS", "A_NEW_CHANNEL"], "expiresAt": "2026-12-24T12:00:00.000Z"
    }))])
    .await;
    let sent = client(&server)
        .resend_collection_link("d 1/x")
        .await
        .unwrap();
    assert_eq!(sent.sent_to, ["SMS", "A_NEW_CHANNEL"]);
    assert_eq!(sent.expires_at, "2026-12-24T12:00:00.000Z");
    let seen = server.requests();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, "/api/deliveries/d%201%2Fx/collection-link");
    // No body, and no display currency in the query.
    assert!(seen[0].body.is_empty() && seen[0].query.is_empty());
}

#[tokio::test]
async fn resend_collection_link_says_how_long_to_wait() {
    let server = in_turn(vec![api_error(
        429,
        "COLLECTION_LINK_LIMIT",
        json!({"retryAfterSec": 42}),
    )])
    .await;
    let error = client(&server)
        .resend_collection_link("d1")
        .await
        .unwrap_err();
    assert_eq!(
        (error.code(), status_of(&error)),
        (Some("COLLECTION_LINK_LIMIT"), 429)
    );
    assert_eq!(error.retry_after_seconds(), Some(42));
    assert!(COLLECTION_LINK_ERROR_STATUS.contains(&("COLLECTION_LINK_LIMIT", 429)));
}
