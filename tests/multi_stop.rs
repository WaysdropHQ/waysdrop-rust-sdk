//! Multi-stop deliveries against a one-shot HTTP/1.1 stub on a local socket (no network).

use std::collections::HashMap;

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use waysdrop::{
    minor_units, parse_minor_units, CourierChoice, CreateMultiStopDelivery, DeliveryEngine,
    DeliveryStopsRequest, DeliveryTiming, DropOutcome, DropoffInput, DropoffPayOnDeliveryInput,
    MoneyWire, MultiStopPayment, MultiStopPaymentInput, PickupInput, PickupPackageInput,
    RecipientContact, RecipientPaymentStatus, StopAddressInput, WaysdropClient,
    WaysdropClientOptions, WaysdropError, DROP_CODE_UNREACHABLE, MULTI_STOP_ERROR_STATUS,
};

const API_KEY: &str = "wsp_staging_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

/// What the stub saw.
struct Seen {
    request_line: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

impl Seen {
    fn path(&self) -> &str {
        self.request_line.split_whitespace().nth(1).unwrap()
    }
    fn method(&self) -> &str {
        self.request_line.split_whitespace().next().unwrap()
    }
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(&name.to_ascii_lowercase()).map(String::as_str)
    }
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap()
    }
}

/// Answers one request with `status` + `payload` (plus `extra_headers`), and returns it.
async fn stub(status: u16, payload: Value, extra_headers: &[(&str, &str)]) -> (String, JoinHandle<Seen>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let extra: String = extra_headers.iter().map(|(k, v)| format!("{k}: {v}\r\n")).collect();
    let handle = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        let head_end = loop {
            let n = socket.read(&mut chunk).await.unwrap();
            assert!(n > 0, "client closed before sending headers");
            buf.extend_from_slice(&chunk[..n]);
            if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break i + 4;
            }
        };
        let head = String::from_utf8(buf[..head_end].to_vec()).unwrap();
        let mut lines = head.split("\r\n");
        let request_line = lines.next().unwrap().to_string();
        let headers: HashMap<String, String> = lines
            .filter_map(|l| l.split_once(':'))
            .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
            .collect();
        let length: usize = headers.get("content-length").map_or(0, |v| v.parse().unwrap());
        while buf.len() < head_end + length {
            let n = socket.read(&mut chunk).await.unwrap();
            assert!(n > 0, "client closed before sending the body");
            buf.extend_from_slice(&chunk[..n]);
        }
        let body = buf[head_end..head_end + length].to_vec();

        let payload = payload.to_string();
        let response = format!(
            "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{payload}",
            payload.len()
        );
        socket.write_all(response.as_bytes()).await.unwrap();
        socket.shutdown().await.unwrap();
        Seen { request_line, headers, body }
    });
    (base, handle)
}

fn client(base: &str, display_currency: Option<&str>) -> WaysdropClient {
    let mut opts = WaysdropClientOptions::new(API_KEY);
    opts.base_url = Some(base.to_string());
    opts.display_currency = display_currency.map(String::from);
    WaysdropClient::new(opts).unwrap()
}

fn money(minor: &str) -> Value {
    json!({"amountMinor": minor, "currency": "NGN"})
}

fn ok(data: Value) -> Value {
    json!({"success": true, "message": "OK", "data": data})
}

/// The `/api/*` error body (legacy envelope, machine code in `details.code`).
fn api_error(status: u16, message: &str, details: Value) -> Value {
    json!({
        "statusCode": status, "correlationId": "corr-1", "method": "POST",
        "timestamp": "2026-12-10T10:00:00.000Z", "path": "/api/deliveries",
        "url": "https://staging-api.waysdrop.com/api/deliveries",
        "message": message, "details": details,
        "health": "https://staging-api.waysdrop.com/health/status",
    })
}

fn addr(text: &str) -> StopAddressInput {
    StopAddressInput { address: Some(text.into()), ..Default::default() }
}

fn stops() -> DeliveryStopsRequest {
    DeliveryStopsRequest {
        pickups: vec![PickupInput {
            r#ref: "shop".into(),
            address: addr("12 Allen Avenue, Ikeja, Lagos"),
            packages: vec![
                PickupPackageInput { r#ref: "p1".into(), package_id: "0193b2f4-0000-7000-8000-0000000000a1".into() },
                PickupPackageInput { r#ref: "p2".into(), package_id: "0193b2f4-0000-7000-8000-0000000000a2".into() },
            ],
            ..Default::default()
        }],
        dropoffs: vec![
            DropoffInput {
                address: addr("45 Admiralty Way, Lekki, Lagos"),
                recipient: Some(RecipientContact {
                    name: Some("Ada Obi".into()),
                    phone: Some("+2348000000000".into()),
                    ..Default::default()
                }),
                package_refs: vec!["p1".into()],
                ..Default::default()
            },
            DropoffInput {
                address: addr("7 Awolowo Road, Ikoyi, Lagos"),
                recipient: Some(RecipientContact {
                    name: Some("Tunde Bello".into()),
                    phone: Some("+2348000000001".into()),
                    ..Default::default()
                }),
                package_refs: vec!["p2".into()],
                pay_on_delivery: Some(DropoffPayOnDeliveryInput {
                    amount: minor_units(1_500_000, "NGN").unwrap(),
                    remit_to: None,
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn stops_json() -> Value {
    json!({
        "pickups": [{
            "ref": "shop",
            "address": {"address": "12 Allen Avenue, Ikeja, Lagos"},
            "packages": [
                {"ref": "p1", "packageId": "0193b2f4-0000-7000-8000-0000000000a1"},
                {"ref": "p2", "packageId": "0193b2f4-0000-7000-8000-0000000000a2"},
            ],
        }],
        "dropoffs": [
            {
                "address": {"address": "45 Admiralty Way, Lekki, Lagos"},
                "recipient": {"name": "Ada Obi", "phone": "+2348000000000"},
                "packageRefs": ["p1"],
            },
            {
                "address": {"address": "7 Awolowo Road, Ikoyi, Lagos"},
                "recipient": {"name": "Tunde Bello", "phone": "+2348000000001"},
                "packageRefs": ["p2"],
                "payOnDelivery": {"amount": money("1500000")},
            },
        ],
    })
}

fn quote_json() -> Value {
    json!({
        "quoteId": "0193b2f4-0000-7000-8000-00000000q001",
        "expiresAt": "2026-12-10T10:15:00.000Z",
        "currency": "NGN",
        "routeType": "INTER_CITY",
        "fleetTypeId": null,
        "urgency": null,
        "slot": null,
        "plan": {
            "version": 1, "algorithm": "insertion+2opt",
            "stops": [
                {
                    "ref": "p0", "position": 0, "kind": "PICKUP", "status": "PENDING", "inputRef": "shop",
                    "address": {"addressLine1": "12 Allen Avenue", "lat": 6.6018, "lng": 3.3515},
                    "serviceS": 300, "packageIds": ["0193b2f4-0000-7000-8000-0000000000a1"],
                },
                {
                    "ref": "d1", "position": 1, "kind": "DROPOFF", "status": "PENDING", "pickupRefs": ["p0"],
                    "address": {"addressLine1": "7 Awolowo Road", "lat": 6.45, "lng": 3.43},
                    "serviceS": 180, "feeShare": money("312500"), "packageIds": ["0193b2f4-0000-7000-8000-0000000000a2"],
                },
                {
                    "ref": "d0", "position": 2, "kind": "DROPOFF", "status": "PENDING", "pickupRefs": ["p0"],
                    "address": {"addressLine1": "45 Admiralty Way", "lat": 6.44, "lng": 3.47},
                    "serviceS": 180, "feeShare": money("437500"), "packageIds": ["0193b2f4-0000-7000-8000-0000000000a1"],
                },
            ],
            "legs": [
                {"seq": 0, "fromRef": "p0", "toRef": "d1", "distanceM": 21000, "durationS": 2400, "source": "google"},
                {"seq": 1, "fromRef": "d1", "toRef": "d0", "distanceM": 6000, "durationS": 900, "source": "google"},
            ],
            "totalDistanceM": 27000, "etaS": 3780, "degraded": false, "optimizedSavingsM": 4200,
        },
        "priceLines": [
            {"code": "DISTANCE", "label": "Distance", "amount": money("650000")},
            {"code": "EXTRA_STOPS", "label": "Extra stops", "amount": money("100000")},
        ],
        "total": money("750000"),
        "perStopShare": [
            {"ref": "d0", "amount": money("437500")},
            {"ref": "d1", "amount": money("312500")},
        ],
        "courier": {"matching": "ANYONE", "courierProfileIds": []},
        "feePayer": {"payer": "CREATOR", "creatorDue": money("750000"), "recipientDue": money("0")},
    })
}

fn stop_json(sequence: u32, kind: &str, status: &str, failed_reason: Value) -> Value {
    json!({
        "object": "delivery_stop",
        "id": format!("0193b2f4-0000-7000-8000-00000000500{sequence}"),
        "deliveryId": "0193b2f4-0000-7000-8000-00000000d001",
        "trackingId": "P2P-7Q2K9X",
        "sequence": sequence, "kind": kind, "status": status,
        "address": {
            "id": format!("0193b2f4-0000-7000-8000-00000000a00{sequence}"),
            "label": null, "addressLine1": "Somewhere", "addressLine2": null, "floor": null,
            "state": "Lagos", "region": "Lagos", "country": "Nigeria", "countryCode": "NG", "zipCode": null,
            "lat": 6.5, "lon": 3.4,
            "contactName": null, "contactPhone": null, "contactEmail": null, "note": null,
        },
        "arrivedAt": null, "completedAt": null, "failedReason": failed_reason,
    })
}

fn v2_delivery(status: &str, outcome: Value) -> Value {
    json!({
        "id": "0193b2f4-0000-7000-8000-00000000d001",
        "trackingId": "P2P-7Q2K9X",
        "status": status, "type": "P2P", "engine": "V2",
        "stops": [
            stop_json(0, "PICKUP", "COMPLETED", Value::Null),
            stop_json(2, "DROPOFF", "COMPLETED", Value::Null),
            stop_json(1, "DROPOFF", "FAILED", json!("RECIPIENT_UNREACHABLE")),
            stop_json(3, "RETURN", "COMPLETED", Value::Null),
        ],
        "planVersion": 1, "outcome": outcome, "proofs": [], "deliverySteps": [],
    })
}

fn created_wallet() -> Value {
    json!({
        "engine": "V2",
        "delivery": v2_delivery("ASSIGNING", Value::Null),
        "payment": {
            "status": "PAID", "reference": "PAYMENT-abc",
            "debits": [{
                "amount": money("750000"), "covers": money("750000"),
                "fx": {"rateUsdToLocal": "1500", "source": "OPEN_EXCHANGE", "capturedAt": "2026-12-10T10:00:00.000Z"},
            }],
            "payer": "CREATOR", "due": money("750000"), "walletChannel": "MERCHANT",
        },
        "recipient": null,
    })
}

const QUOTE_ID: &str = "0193b2f4-0000-7000-8000-00000000q001";

fn wallet_body() -> CreateMultiStopDelivery {
    CreateMultiStopDelivery::from_quote(QUOTE_ID, MultiStopPaymentInput::Wallet { wallet_currency: None })
}

fn sum(parts: &[&MoneyWire]) -> i128 {
    parts.iter().map(|m| parse_minor_units(m).unwrap()).sum()
}

// ---------------------------------------------------------------- quote

#[tokio::test]
async fn quote_posts_the_stops_as_sent_with_no_currency_or_idempotency_key() {
    let (base, seen) = stub(200, ok(quote_json()), &[]).await;
    let quote = client(&base, Some("USD")).quote_multi_stop_delivery(&stops()).await.unwrap();
    let seen = seen.await.unwrap();

    assert_eq!(seen.method(), "POST");
    assert_eq!(seen.path(), "/api/deliveries/quote");
    assert_eq!(seen.json(), stops_json());
    assert_eq!(seen.header("idempotency-key"), None);
    assert_eq!(seen.header("api-key"), Some(API_KEY));
    assert_eq!(quote.quote_id, QUOTE_ID);
    assert_eq!(quote.plan.stops[1].kind, "DROPOFF");
    assert_eq!(quote.plan.stops[0].input_ref.as_deref(), Some("shop"));
    // Money stays integer minor units; the shares add up to the total exactly.
    let shares: Vec<&MoneyWire> = quote.per_stop_share.iter().map(|s| &s.amount).collect();
    assert_eq!(sum(&shares), parse_minor_units(&quote.total).unwrap());
    assert_eq!(parse_minor_units(&quote.total).unwrap(), 750_000);
}

// ---------------------------------------------------------------- create

#[tokio::test]
async fn create_from_a_quote_sends_key_body_and_currency() {
    let (base, seen) = stub(201, ok(created_wallet()), &[]).await;
    let mut body = CreateMultiStopDelivery::from_quote(
        QUOTE_ID,
        MultiStopPaymentInput::Wallet { wallet_currency: Some("NGN".into()) },
    );
    body.external_reference = Some("order-48291".into());
    body.require_delivery_proof_code = Some(true);
    let out = client(&base, None)
        .create_multi_stop_delivery(&body, "order-48291:attempt", Some("NGN"))
        .await
        .unwrap();
    let seen = seen.await.unwrap();

    assert_eq!(seen.method(), "POST");
    assert_eq!(seen.path(), "/api/deliveries?currency=NGN");
    assert_eq!(seen.header("idempotency-key"), Some("order-48291:attempt"));
    assert_eq!(seen.header("api-key"), Some(API_KEY));
    assert!(seen.header("content-type").unwrap().contains("application/json"));
    assert_eq!(
        seen.json(),
        json!({
            "quoteId": QUOTE_ID,
            "payment": {"method": "WALLET", "walletCurrency": "NGN"},
            "externalReference": "order-48291",
            "requireDeliveryProofCode": true,
        })
    );

    assert_eq!(out.engine, DeliveryEngine::V2);
    let Some(MultiStopPayment::Paid(paid)) = out.payment else { panic!("expected a PAID payment") };
    assert_eq!(paid.wallet_channel.as_deref(), Some("MERCHANT"));
    assert_eq!(parse_minor_units(&paid.debits.unwrap()[0].amount).unwrap(), 750_000);
    assert_eq!(out.delivery.stops.unwrap().len(), 4);
}

#[tokio::test]
async fn create_from_stops_with_checkout_returns_the_hosted_link_and_the_recipient_part() {
    let created = json!({
        "engine": "V2",
        "delivery": v2_delivery("DELIVERED", json!("SOME")),
        "payment": {
            "status": "PENDING", "checkoutUrl": "https://checkout.example/pay/abc", "reference": "PAYMENT-def",
            "hostedCheckout": {"reference": "PAYMENT-def", "processor": "PAYSTACK", "charge_amount": 3750, "charge_currency": "NGN"},
            "payer": "SPLIT", "due": money("375000"),
        },
        "recipient": {"status": "PENDING", "amount": money("375000"), "checkoutUrl": null},
    });
    let (base, seen) = stub(201, ok(created), &[]).await;
    let mut request = stops();
    request.dropoffs.truncate(1);
    request.fee_payer = Some(waysdrop::FeePayer::Split);
    request.timing = DeliveryTiming::Scheduled(waysdrop::DeliverySlotInput {
        date: "2026-12-11".into(),
        window: "09:00 - 12:00".into(),
    });
    request.time_zone = Some("Africa/Lagos".into());
    request.courier = Some(CourierChoice::Specific {
        courier_profile_id: "0193b2f4-0000-7000-8000-0000000000c1".into(),
    });
    let body = CreateMultiStopDelivery::from_stops(
        request,
        MultiStopPaymentInput::Checkout { callback_url: Some("https://shop.example/checkout/complete".into()) },
    );
    let out = client(&base, None)
        .create_multi_stop_delivery(&body, "8f1c2d3e-0000-4000-8000-000000000001", None)
        .await
        .unwrap();
    let seen = seen.await.unwrap();

    assert_eq!(seen.path(), "/api/deliveries");
    let mut expected = stops_json();
    expected["dropoffs"].as_array_mut().unwrap().truncate(1);
    expected["feePayer"] = json!("SPLIT");
    expected["urgency"] = json!("SCHEDULED");
    expected["slot"] = json!({"date": "2026-12-11", "window": "09:00 - 12:00"});
    expected["timeZone"] = json!("Africa/Lagos");
    expected["courier"] = json!({"mode": "SPECIFIC", "courierProfileId": "0193b2f4-0000-7000-8000-0000000000c1"});
    expected["payment"] = json!({"method": "CHECKOUT"});
    expected["callbackUrl"] = json!("https://shop.example/checkout/complete");
    assert_eq!(seen.json(), expected);

    let Some(MultiStopPayment::Pending(pending)) = out.payment else { panic!("expected a PENDING payment") };
    assert_eq!(pending.checkout_url.as_deref(), Some("https://checkout.example/pay/abc"));
    let recipient = out.recipient.unwrap();
    assert_eq!(recipient.status, RecipientPaymentStatus::Pending);
    assert_eq!(recipient.checkout_url, None);
    assert_eq!(sum(&[&recipient.amount, pending.due.as_ref().unwrap()]), 750_000);
}

#[tokio::test]
async fn a_repeated_external_reference_answers_with_the_existing_delivery_and_null_payment() {
    let (base, _seen) = stub(
        201,
        ok(json!({"engine": "V2", "delivery": v2_delivery("ASSIGNING", Value::Null), "payment": null, "recipient": null})),
        &[],
    )
    .await;
    let mut body = wallet_body();
    body.external_reference = Some("order-48291".into());
    let out = client(&base, None).create_multi_stop_delivery(&body, "k-2", None).await.unwrap();
    assert!(out.payment.is_none());
    assert!(out.recipient.is_none());
}

#[tokio::test]
async fn bad_idempotency_keys_are_refused_before_any_request() {
    let long = "x".repeat(256);
    for bad in ["", "has space", long.as_str(), "emoji-✓"] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let err = client(&base, None).create_multi_stop_delivery(&wallet_body(), bad, None).await.unwrap_err();
        assert!(matches!(err, WaysdropError::InvalidInput(_)), "key {bad:?}: {err:?}");
        // No connection is waiting in the listener's backlog: nothing was sent.
        let connected = std::future::poll_fn(|cx| std::task::Poll::Ready(listener.poll_accept(cx).is_ready())).await;
        assert!(!connected, "key {bad:?} opened a connection");
    }
}

// ---------------------------------------------------------------- POST /api/request

#[tokio::test]
async fn create_delivery_request_with_key_sends_the_key() {
    let (base, seen) = stub(201, ok(json!({"id": "p2p-1", "status": "PENDING", "deliveryId": "d-1"})), &[]).await;
    let out = client(&base, None)
        .create_delivery_request_with_key(json!({"origin": "Ikeja, Lagos"}), "order-48291", Some("NGN"))
        .await
        .unwrap();
    let seen = seen.await.unwrap();
    assert_eq!(seen.path(), "/api/request?currency=NGN");
    assert_eq!(seen.header("idempotency-key"), Some("order-48291"));
    assert_eq!(seen.json(), json!({"origin": "Ikeja, Lagos", "currency": "NGN"}));
    assert_eq!(out.delivery_id.as_deref(), Some("d-1"));
}

#[tokio::test]
async fn create_delivery_request_sends_no_key() {
    let (base, seen) = stub(201, ok(json!({"id": "p2p-1", "status": "PENDING"})), &[]).await;
    client(&base, None).create_delivery_request(json!({"origin": "Ikeja, Lagos"}), None).await.unwrap();
    assert_eq!(seen.await.unwrap().header("idempotency-key"), None);
}

#[tokio::test]
async fn create_delivery_request_with_a_bad_key_is_refused_before_any_request() {
    let long = "x".repeat(256);
    for bad in ["", "has space", long.as_str(), "emoji-✓"] {
        // Nothing listens there: only a check before the request gives InvalidInput.
        let err = client("http://127.0.0.1:9", None)
            .create_delivery_request_with_key(json!({}), bad, None)
            .await
            .unwrap_err();
        assert!(matches!(err, WaysdropError::InvalidInput(_)), "key {bad:?}: {err:?}");
    }
}

// ---------------------------------------------------------------- errors

#[tokio::test]
async fn recipient_phone_required_names_the_drop_off() {
    let (base, _seen) = stub(
        422,
        api_error(
            422,
            "Add the recipient's phone number. They need it to get the delivery code.",
            json!({"code": "RECIPIENT_PHONE_REQUIRED", "field": "dropoffs[2].recipient.phone", "reason": "DROP_CODE_UNREACHABLE"}),
        ),
        &[],
    )
    .await;
    let err = client(&base, None).create_multi_stop_delivery(&wallet_body(), "k-3", None).await.unwrap_err();
    assert_eq!(err.code(), Some("RECIPIENT_PHONE_REQUIRED"));
    assert_eq!(err.field(), Some("dropoffs[2].recipient.phone"));
    assert_eq!(err.reason(), Some(DROP_CODE_UNREACHABLE));
    let phone = err.recipient_phone_required().unwrap();
    assert_eq!(phone.field, "dropoffs[2].recipient.phone");
    assert_eq!(phone.reason.as_deref(), Some("DROP_CODE_UNREACHABLE"));
    assert_eq!(phone.dropoff_index, Some(2));
    assert!(matches!(err, WaysdropError::Api { status_code: 422, .. }));
}

#[tokio::test]
async fn recipient_phone_required_from_the_quote_route_without_a_field_index() {
    let (base, _seen) = stub(422, api_error(422, "Add the phone", json!({"code": "RECIPIENT_PHONE_REQUIRED"})), &[]).await;
    let err = client(&base, None).quote_multi_stop_delivery(&stops()).await.unwrap_err();
    let phone = err.recipient_phone_required().unwrap();
    assert_eq!(phone.field, "dropoffs.recipient.phone");
    assert_eq!(phone.dropoff_index, None);
}

#[tokio::test]
async fn stops_invalid_input_exposes_field_and_reason() {
    let (base, _seen) = stub(
        400,
        api_error(
            400,
            "One delivery has one vehicle, one pickup time and one courier choice.",
            json!({"code": "STOPS_INVALID_INPUT", "field": "dropoffs", "reason": "COURIERS_DIFFER"}),
        ),
        &[],
    )
    .await;
    let err = client(&base, None).quote_multi_stop_delivery(&stops()).await.unwrap_err();
    assert_eq!(err.code(), Some("STOPS_INVALID_INPUT"));
    assert_eq!(err.field(), Some("dropoffs"));
    assert_eq!(err.reason(), Some("COURIERS_DIFFER"));
    assert!(err.recipient_phone_required().is_none());
    assert_ne!(err.code(), Some("QUOTE_EXPIRED"));
}

#[test]
fn the_code_table_has_31_entries() {
    assert_eq!(MULTI_STOP_ERROR_STATUS.len(), 32);
}

#[tokio::test]
async fn every_multi_stop_code_surfaces() {
    for (code, status) in MULTI_STOP_ERROR_STATUS {
        let details = if code == "API_KEY_SCOPE_REQUIRED" {
            json!({"code": code, "scope": "wallet:spend"})
        } else {
            json!({"code": code})
        };
        let (base, _seen) = stub(status, api_error(status, "refused", details), &[]).await;
        let err = client(&base, None).create_multi_stop_delivery(&wallet_body(), "k-5", None).await.unwrap_err();
        assert_eq!(err.code(), Some(code), "{code}");
        match &err {
            WaysdropError::Api { status_code, details, .. } => {
                assert_eq!(*status_code, status, "{code}");
                if code == "API_KEY_SCOPE_REQUIRED" {
                    assert_eq!(details.as_ref().unwrap()["scope"], "wallet:spend");
                }
            }
            other => panic!("{code}: {other:?}"),
        }
    }
}

#[tokio::test]
async fn an_unknown_future_code_still_surfaces_with_its_status() {
    let (base, _seen) = stub(422, api_error(422, "new rule", json!({"code": "SOMETHING_NEW"})), &[]).await;
    let err = client(&base, None).quote_multi_stop_delivery(&stops()).await.unwrap_err();
    assert_eq!(err.code(), Some("SOMETHING_NEW"));
    assert!(matches!(err, WaysdropError::Api { status_code: 422, .. }));
}

// ---------------------------------------------------------------- reads

#[tokio::test]
async fn get_delivery_returns_a_v2_deliverys_stops_in_visiting_order_plan_version_and_outcome() {
    let (base, seen) = stub(200, ok(v2_delivery("DELIVERED", json!("SOME"))), &[]).await;
    let d = client(&base, None).get_delivery("0193b2f4-0000-7000-8000-00000000d001", None).await.unwrap();
    let seen = seen.await.unwrap();
    // The id is percent-encoded like the external reference is (every non-alphanumeric byte).
    assert_eq!(seen.path(), "/api/deliveries/0193b2f4%2D0000%2D7000%2D8000%2D00000000d001");
    assert_eq!(d.engine, DeliveryEngine::V2);
    assert!(d.is_v2());
    let stops = d.stops.unwrap();
    assert_eq!(stops.iter().map(|s| s.sequence).collect::<Vec<_>>(), vec![0, 2, 1, 3]);
    assert_eq!(stops[2].failed_reason.as_deref(), Some("RECIPIENT_UNREACHABLE"));
    assert_eq!(stops[0].address.as_ref().unwrap().lon, Some(3.4));
    assert_eq!(d.outcome, Some(DropOutcome::Some));
    assert_eq!(d.plan_version, Some(1));
}

#[tokio::test]
async fn get_delivery_of_a_legacy_delivery_has_no_stops() {
    let (base, _seen) = stub(
        200,
        ok(json!({"id": "d-legacy", "trackingId": "P2P-OLD", "status": "DELIVERED", "engine": "LEGACY"})),
        &[],
    )
    .await;
    let d = client(&base, None).get_delivery("d-legacy", None).await.unwrap();
    assert_eq!(d.engine, DeliveryEngine::Legacy);
    assert!(!d.is_v2());
    assert!(d.stops.is_none() && d.plan_version.is_none() && d.outcome.is_none());
}

#[tokio::test]
async fn list_deliveries_items_carry_engine_and_stop_count() {
    let page = json!({
        "data": [
            {"id": "d1", "trackingId": "P2P-1", "status": "IN_TRANSIT", "type": "P2P", "createdAt": "2026-12-10T10:00:00.000Z", "deliveryFee": "5.00", "deliveryFeeDisplay": {"usd": 5}, "p2pDelivery": null, "engine": "V2", "stopCount": 4},
            {"id": "d2", "trackingId": "P2P-2", "status": "DELIVERED", "type": "P2P", "createdAt": "2026-12-09T10:00:00.000Z", "deliveryFee": "3.00", "deliveryFeeDisplay": {"usd": 3}, "p2pDelivery": null, "engine": "LEGACY", "stopCount": 2},
        ],
        "meta": {"total": 2, "page": 1, "limit": 20, "totalPages": 1},
    });
    let (base, seen) = stub(200, ok(page), &[]).await;
    let params = HashMap::from([("status".to_string(), "IN_TRANSIT".to_string()), ("limit".to_string(), "20".to_string())]);
    let out = client(&base, None).list_deliveries(params).await.unwrap();
    let seen = seen.await.unwrap();
    assert!(seen.path().starts_with("/api/deliveries?"));
    assert!(seen.path().contains("status=IN_TRANSIT") && seen.path().contains("limit=20"));
    let rows: Vec<(DeliveryEngine, i64)> = out.data.iter().map(|d| (d.engine, d.stop_count)).collect();
    assert_eq!(rows, vec![(DeliveryEngine::V2, 4), (DeliveryEngine::Legacy, 2)]);
}

// ---------------------------------------------------------------- money

#[test]
fn minor_units_builds_pay_on_delivery_money_without_floats() {
    let built = minor_units(1_500_000, "NGN").unwrap();
    assert_eq!((built.amount_minor.as_str(), built.currency.as_str()), ("1500000", "NGN"));
    assert_eq!(minor_units(0, "GHS").unwrap().amount_minor, "0");
    assert_eq!(minor_units(999_999_999_999_999_999, "NGN").unwrap().amount_minor, "999999999999999999");
    assert!(matches!(minor_units(1_000_000_000_000_000_000, "NGN"), Err(WaysdropError::InvalidInput(_))));
    assert!(matches!(minor_units(u64::MAX, "NGN"), Err(WaysdropError::InvalidInput(_))));
    assert!(matches!(minor_units(1, "ngn"), Err(WaysdropError::InvalidInput(_))));
    assert!(matches!(minor_units(1, "NG"), Err(WaysdropError::InvalidInput(_))));
}

#[test]
fn parse_minor_units_reads_wire_money_exactly_and_refuses_non_integers() {
    let wire = |minor: &str| MoneyWire { amount_minor: minor.into(), currency: "NGN".into() };
    assert_eq!(parse_minor_units(&wire("9007199254740993")).unwrap(), 9_007_199_254_740_993);
    assert_eq!(parse_minor_units(&wire("-250")).unwrap(), -250);
    assert_eq!(parse_minor_units(&wire("0")).unwrap(), 0);
    for bad in ["1.5", "01", "", "-", "1e3", "+1"] {
        assert!(matches!(parse_minor_units(&wire(bad)), Err(WaysdropError::InvalidInput(_))), "{bad:?}");
    }
}

// ---------------------------------------------------------------- type-level: the accepted shapes compile and serialize

#[test]
fn the_accepted_shapes_serialize_as_the_api_expects() {
    let courier = |c: &CourierChoice| serde_json::to_value(c).unwrap();
    assert_eq!(courier(&CourierChoice::Anyone), json!({"mode": "ANYONE"}));
    assert_eq!(courier(&CourierChoice::Saved { courier_profile_ids: None }), json!({"mode": "SAVED"}));
    assert_eq!(
        courier(&CourierChoice::Saved { courier_profile_ids: Some(vec!["a".into()]) }),
        json!({"mode": "SAVED", "courierProfileIds": ["a"]})
    );
    assert_eq!(
        courier(&CourierChoice::Company { company_profile_id: "c".into() }),
        json!({"mode": "COMPANY", "companyProfileId": "c"})
    );

    let drop = |timing| serde_json::to_value(DropoffInput { timing, ..Default::default() }).unwrap();
    assert!(drop(DeliveryTiming::Default).get("urgency").is_none());
    assert_eq!(drop(DeliveryTiming::Priority)["urgency"], "PRIORITY");
    assert_eq!(drop(DeliveryTiming::Standard)["urgency"], "STANDARD");
    assert!(drop(DeliveryTiming::Standard).get("slot").is_none());

    let wallet = serde_json::to_value(wallet_body()).unwrap();
    assert_eq!(wallet, json!({"quoteId": QUOTE_ID, "payment": {"method": "WALLET"}}));
    let checkout = serde_json::to_value(CreateMultiStopDelivery::from_quote(
        QUOTE_ID,
        MultiStopPaymentInput::Checkout { callback_url: None },
    ))
    .unwrap();
    assert_eq!(checkout, json!({"quoteId": QUOTE_ID, "payment": {"method": "CHECKOUT"}}));
}
