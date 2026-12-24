//! The Storefront API against a local HTTP/1.1 stub (no network). The stub answers every
//! request with one canned response and records what it saw.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use waysdrop::{
    is_storefront_webhook_event, parse_storefront_webhook_event, ListStorefrontOffersParams,
    ListStorefrontProductsParams, ShopperToken, StorefrontAddressInput, StorefrontBagItem,
    StorefrontContact, StorefrontCreateOrderRequest, StorefrontDelivery, StorefrontDeliveryNow,
    StorefrontDeliveryScheduled, StorefrontDeliverySpeed, StorefrontLoginCodeRequest,
    StorefrontDeclinePriceOfferRequest, StorefrontMakePriceOfferRequest, StorefrontPageParams,
    StorefrontPickup, StorefrontPriceOfferDeclineReason, StorefrontPriceOfferItem, StorefrontProductSyncRequest, StorefrontQuoteRequest,
    StorefrontReturnBookRequest, StorefrontReturnQuoteItem, StorefrontReturnQuoteRequest,
    StorefrontReturnReason, StorefrontStockRow, StorefrontSyncPrice, StorefrontSyncProduct,
    StorefrontVerifyRequest, StorefrontWebhookPayload, WaysdropClient, WaysdropClientOptions,
    WaysdropError, MULTI_STOP_ERROR_STATUS, STOREFRONT_ERROR_STATUS,
    STOREFRONT_WEBHOOK_EVENT_TYPES,
};

const API_KEY: &str = "wsp_staging_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const STORE: &str = "0193b2f4-0000-7000-8000-00000000b001";
const BRANCH: &str = "0193b2f4-0000-7000-8000-00000000b002";
const ORDER: &str = "0193b2f4-0000-7000-8000-00000000f001";

struct Seen {
    request_line: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

impl Seen {
    /// "METHOD /path?query".
    fn line(&self) -> String {
        let mut parts = self.request_line.split_whitespace();
        format!("{} {}", parts.next().unwrap(), parts.next().unwrap())
    }
    fn path(&self) -> String {
        self.line().split_once(' ').unwrap().1.split('?').next().unwrap().to_string()
    }
    fn query(&self) -> Vec<(String, String)> {
        let raw = self.line().split_once(' ').unwrap().1.to_string();
        match raw.split_once('?') {
            None => vec![],
            Some((_, q)) => url::form_urlencoded::parse(q.as_bytes())
                .map(|(k, v)| (k.into_owned(), v.into_owned()))
                .collect(),
        }
    }
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(&name.to_ascii_lowercase()).map(String::as_str)
    }
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap()
    }
}

type Log = Arc<Mutex<Vec<Seen>>>;

/// Serves `status` + `payload` to every request until the test ends; returns the base URL and the log.
async fn stub(status: u16, payload: Value, extra_headers: &[(&str, &str)]) -> (String, Log) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let log: Log = Arc::default();
    let seen = log.clone();
    let extra: String = extra_headers.iter().map(|(k, v)| format!("{k}: {v}\r\n")).collect();
    let payload = payload.to_string();
    tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            let head_end = loop {
                let n = socket.read(&mut chunk).await.unwrap();
                if n == 0 {
                    break 0;
                }
                buf.extend_from_slice(&chunk[..n]);
                if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break i + 4;
                }
            };
            if head_end == 0 {
                continue;
            }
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
            seen.lock().unwrap().push(Seen { request_line, headers, body });
            let response = format!(
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                payload.len()
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            socket.shutdown().await.unwrap();
        }
    });
    (base, log)
}

fn client(base: &str, display_currency: Option<&str>) -> WaysdropClient {
    let mut opts = WaysdropClientOptions::new(API_KEY);
    opts.base_url = Some(base.to_string());
    opts.display_currency = display_currency.map(String::from);
    WaysdropClient::new(opts).unwrap()
}

fn ok(data: Value) -> Value {
    json!({"success": true, "message": "OK", "data": data})
}

fn money(minor: &str) -> Value {
    json!({"amountMinor": minor, "currency": "NGN"})
}

fn token() -> ShopperToken {
    ShopperToken::new("shopper-token-example").unwrap()
}

fn empty_page() -> Value {
    ok(json!({"items": [], "page": {"limit": 20, "nextCursor": null}}))
}

fn api_error(status: u16, message: &str, details: Value) -> Value {
    json!({
        "statusCode": status, "correlationId": "corr-1", "method": "POST",
        "timestamp": "2026-12-21T10:00:00.000Z", "path": "/api/stores", "message": message, "details": details,
    })
}

fn delivery() -> StorefrontDelivery {
    StorefrontDelivery::Now(StorefrontDeliveryNow {
        address: Some(StorefrontAddressInput { address: Some("1 Example Road".into()), ..Default::default() }),
        speed: Some(StorefrontDeliverySpeed::Standard),
        notes: None,
    })
}

fn order_body() -> StorefrontCreateOrderRequest {
    StorefrontCreateOrderRequest {
        items: vec![StorefrontBagItem::variant("v1", 1)],
        codes: None,
        delivery: delivery(),
        expected_total_minor: "2650000".into(),
        currency: "NGN".into(),
        pay_on_delivery: None,
        return_url: "https://shop.example/thanks".into(),
        cancel_url: "https://shop.example/bag".into(),
    }
}

// 1. Catalogue reads: paths, query, no display currency, no shopper header, no body.
#[tokio::test]
async fn catalogue_reads_never_add_the_display_currency() {
    let (base, log) = stub(200, empty_page(), &[]).await;
    let c = client(&base, Some("USD"));
    let sf = c.storefront();
    let page = StorefrontPageParams { limit: Some(5), cursor: Some("abc_-1".into()) };
    sf.catalogue().list_stores(Some(&page)).await.unwrap();
    sf.catalogue().list_branches(STORE, None).await.unwrap();
    sf.catalogue()
        .list_offers(STORE, Some(&ListStorefrontOffersParams { currency: Some("GHS".into()), ..Default::default() }))
        .await
        .unwrap();
    sf.stock().list(STORE, BRANCH, Some(&StorefrontPageParams { limit: Some(50), cursor: None })).await.unwrap();
    let seen = log.lock().unwrap();
    let lines: Vec<String> = seen.iter().map(Seen::line).collect();
    assert_eq!(
        lines,
        vec![
            "GET /api/stores?limit=5&cursor=abc_-1".to_string(),
            format!("GET /api/stores/{STORE}/branches"),
            format!("GET /api/stores/{STORE}/offers?currency=GHS"),
            format!("GET /api/stores/{STORE}/branches/{BRANCH}/stock?limit=50"),
        ]
    );
    for s in seen.iter() {
        assert_eq!(s.header("x-shopper-token"), None);
        assert!(s.body.is_empty());
        assert_eq!(s.header("api-key"), Some(API_KEY));
    }
}

#[tokio::test]
async fn get_store_and_a_store_profile_decode() {
    let store = json!({
        "id": STORE, "name": "Example Store", "tag": null, "tagline": null, "logo": null, "description": null,
        "currency": "NGN", "support": {"email": null, "phone": null}, "returnPolicy": null,
        "openNow": null, "takingOrders": true, "opensAt": null, "timezone": "Africa/Lagos",
        "openingHours": [{"day": "MONDAY", "opens": "08:00", "closes": "18:00"}],
        "updatedAt": "2026-12-21T10:00:00.000Z"
    });
    let (base, _log) = stub(200, ok(store), &[]).await;
    let c = client(&base, None);
    let got = c.storefront().catalogue().get_store(STORE).await.unwrap();
    assert_eq!(got.id, STORE);
    assert!(got.hours.taking_orders);
    assert_eq!(got.hours.open_now, None);
    assert_eq!(got.hours.opening_hours[0].day, "MONDAY");
}

// 2. list_products encoding.
#[tokio::test]
async fn list_products_encodes_tags_ids_and_updated_since() {
    let (base, log) = stub(200, empty_page(), &[]).await;
    let c = client(&base, Some("USD"));
    let params = ListStorefrontProductsParams {
        limit: Some(10),
        q: Some("trail shoe".into()),
        category: Some("Shoes".into()),
        tags: vec![("range".into(), "Active".into()), ("fit".into(), "Wide & long".into())],
        ids: vec!["id-1".into(), "id-2".into()],
        // 2026-12-01T00:00:00.123Z
        updated_since: Some(std::time::UNIX_EPOCH + std::time::Duration::from_millis(1_796_083_200_123)),
        currency: Some("NGN".into()),
        ..Default::default()
    };
    c.storefront().catalogue().list_products(STORE, Some(&params)).await.unwrap();
    // A second call with nothing set sends no query at all.
    c.storefront().catalogue().list_products(STORE, None).await.unwrap();
    let seen = log.lock().unwrap();
    assert_eq!(seen[0].path(), format!("/api/stores/{STORE}/products"));
    let pairs = |k: &str| -> Vec<String> {
        seen[0].query().into_iter().filter(|(name, _)| name == k).map(|(_, v)| v).collect()
    };
    assert_eq!(pairs("tag"), vec!["range=Active", "fit=Wide & long"]);
    assert_eq!(pairs("ids"), vec!["id-1,id-2"]);
    assert_eq!(pairs("updatedSince"), vec!["2026-12-01T00:00:00.123Z"]);
    assert_eq!(pairs("limit"), vec!["10"]);
    assert_eq!(pairs("q"), vec!["trail shoe"]);
    assert_eq!(pairs("category"), vec!["Shoes"]);
    assert_eq!(pairs("currency"), vec!["NGN"]);
    assert!(seen[0].query().iter().all(|(k, _)| k != "displayCurrency"));
    assert_eq!(seen[1].line(), format!("GET /api/stores/{STORE}/products"));
}

// 3. get_product escapes id_or_slug.
#[tokio::test]
async fn get_product_escapes_the_id_or_slug() {
    let (base, log) = stub(200, ok(Value::Null), &[]).await;
    let c = client(&base, None);
    // The answer is not a product: only the request matters here.
    let _ = c.storefront().catalogue().get_product(STORE, "trail shoe/2", Some("NGN")).await;
    let seen = log.lock().unwrap();
    assert_eq!(seen[0].line(), format!("GET /api/stores/{STORE}/products/trail%20shoe%2F2?currency=NGN"));
}

// 4. stock.set.
#[tokio::test]
async fn stock_set_sends_put_items_with_the_key_and_returns_the_row_results() {
    let result = json!({
        "updated": 1, "unchanged": 0, "conflicts": 1, "failed": 0,
        "items": [
            {"index": 0, "status": "UPDATED", "available": 7, "error": null},
            {"index": 1, "status": "CONFLICT", "available": 2, "error": {"code": "STOCK_CHANGED", "message": "The count changed."}},
            {"index": 2, "status": "BRAND_NEW_STATUS", "available": null, "error": {"code": "SOMETHING_NEW", "message": "x"}}
        ]
    });
    let (base, log) = stub(200, ok(result), &[]).await;
    let c = client(&base, Some("USD"));
    let rows = vec![
        StorefrontStockRow::by_sku("BX-M-BLK", 7).expected(5),
        StorefrontStockRow::by_variant_id("0193b2f4-0000-7000-8000-00000000e301", 4).expected(3),
        StorefrontStockRow::by_product_id("0193b2f4-0000-7000-8000-00000000e201", 9),
    ];
    let out = c.storefront().stock().set(STORE, BRANCH, &rows, "stock-2026-12-21T10:00").await.unwrap();
    assert_eq!((out.updated, out.conflicts), (1, 1));
    assert_eq!(out.items[1].error.as_ref().unwrap().code, "STOCK_CHANGED");
    // Open enums: an unknown status and code still decode.
    assert_eq!(out.items[2].status, "BRAND_NEW_STATUS");
    let seen = log.lock().unwrap();
    assert_eq!(seen[0].line(), format!("PUT /api/stores/{STORE}/branches/{BRANCH}/stock"));
    assert_eq!(seen[0].header("idempotency-key"), Some("stock-2026-12-21T10:00"));
    assert_eq!(
        seen[0].json(),
        json!({"items": [
            {"sku": "BX-M-BLK", "available": 7, "expected": 5},
            {"variantId": "0193b2f4-0000-7000-8000-00000000e301", "available": 4, "expected": 3},
            {"productId": "0193b2f4-0000-7000-8000-00000000e201", "available": 9}
        ]})
    );
}

// 5. sync_products.
#[tokio::test]
async fn sync_products_posts_the_body_with_the_key() {
    let (base, log) = stub(200, ok(json!({"created": 1, "updated": 0, "unchanged": 0, "failed": 0, "items": [
        {"index": 0, "sku": "BX-M-BLK", "status": "CREATED", "productId": "p1", "imagesPending": true, "error": null}
    ]})), &[])
    .await;
    let c = client(&base, None);
    let mut product = StorefrontSyncProduct::new("BX-M-BLK");
    product.name = Some("Trail shoe".into());
    product.price = Some(StorefrontSyncPrice { amount_minor: "2500000".into(), currency: "NGN".into() });
    let body = StorefrontProductSyncRequest { branch_id: None, products: vec![product] };
    let out = c.storefront().catalogue().sync_products(STORE, &body, "sync-1").await.unwrap();
    assert_eq!(out.items[0].product_id.as_deref(), Some("p1"));
    let seen = log.lock().unwrap();
    assert_eq!(seen[0].line(), format!("POST /api/stores/{STORE}/products/sync"));
    assert_eq!(seen[0].header("idempotency-key"), Some("sync-1"));
    assert_eq!(
        seen[0].json(),
        json!({"products": [{"sku": "BX-M-BLK", "name": "Trail shoe", "price": {"amountMinor": "2500000", "currency": "NGN"}}]})
    );
}

// 6. A missing or malformed key fails with zero requests, on all four writes.
#[tokio::test]
async fn a_bad_idempotency_key_sends_nothing() {
    let (base, log) = stub(200, ok(Value::Null), &[]).await;
    let c = client(&base, None);
    let sf = c.storefront();
    let row = [StorefrontStockRow::by_sku("A", 1)];
    let sync = StorefrontProductSyncRequest { branch_id: None, products: vec![] };
    let tok = token();
    let long = "x".repeat(256);
    for key in ["", "has space", long.as_str(), "é", "key\n"] {
        let results = [
            sf.stock().set(STORE, BRANCH, &row, key).await.err(),
            sf.orders().create(STORE, &order_body(), &tok, key).await.err(),
            sf.returns()
                .book(
                    STORE,
                    ORDER,
                    &StorefrontReturnBookRequest { quote_id: "q1".into(), reason: StorefrontReturnReason::Damaged },
                    &tok,
                    key,
                )
                .await
                .err(),
            sf.catalogue().sync_products(STORE, &sync, key).await.err(),
        ];
        for r in results {
            match r {
                Some(WaysdropError::InvalidInput(m)) => assert!(m.contains("idempotency_key"), "{m}"),
                other => panic!("key {key:?} was accepted: {other:?}"),
            }
        }
    }
    assert!(log.lock().unwrap().is_empty(), "a request was sent");
}

// 7. Sign-in: send_code, verify, then me with X-Shopper-Token (and the token is not in the URL).
#[tokio::test]
async fn shopper_sign_in_then_me_with_the_token_header() {
    let (base, log) = stub(
        200,
        ok(json!({
            "loginId": "login-1", "channel": "sms", "expiresInSeconds": 300,
            "shopperToken": "tok-123", "expiresAt": "2026-12-21T12:00:00.000Z", "canOrder": true,
            "name": null, "phone": "+2348000000000", "email": null,
            "orders": {"items": [], "page": {"limit": 5, "nextCursor": null}}
        })),
        &[],
    )
    .await;
    let c = client(&base, None);
    let sf = c.storefront();
    let sent = sf
        .shoppers()
        .send_code(
            STORE,
            &StorefrontLoginCodeRequest {
                contact: StorefrontContact::Phone("+2348000000000".into()),
                shopper_ip: Some("203.0.113.7".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!((sent.login_id.as_str(), sent.expires_in_seconds), ("login-1", 300));
    let session = sf
        .shoppers()
        .verify(
            STORE,
            &StorefrontVerifyRequest {
                contact: StorefrontContact::Email("shopper@example.com".into()),
                login_id: sent.login_id.clone(),
                code: "123456".into(),
            },
        )
        .await
        .unwrap();
    // A log line cannot leak the token.
    assert!(!format!("{session:?}").contains("tok-123"));
    assert_eq!(format!("{:?}", session.shopper_token), "ShopperToken(***)");
    let me = sf
        .shoppers()
        .me(STORE, &session.shopper_token, Some(&StorefrontPageParams { limit: Some(5), cursor: None }))
        .await
        .unwrap();
    assert!(me.can_order);
    let seen = log.lock().unwrap();
    assert_eq!(seen[0].line(), format!("POST /api/stores/{STORE}/shoppers/login-code"));
    assert_eq!(seen[0].json(), json!({"phone": "+2348000000000", "shopperIp": "203.0.113.7"}));
    assert_eq!(seen[1].json(), json!({"email": "shopper@example.com", "loginId": "login-1", "code": "123456"}));
    assert_eq!(seen[0].header("x-shopper-token"), None);
    assert_eq!(seen[2].line(), format!("GET /api/stores/{STORE}/shoppers/me?limit=5"));
    assert_eq!(seen[2].header("x-shopper-token"), Some("tok-123"));
    assert!(!seen[2].line().contains("tok-123"));
}

// 8. A required token that is empty cannot be made: zero requests. (A missing one is a compile error.)
#[tokio::test]
async fn an_empty_shopper_token_is_refused_before_any_request() {
    let (base, log) = stub(200, ok(Value::Null), &[]).await;
    let _c = client(&base, None);
    match ShopperToken::new("") {
        Err(WaysdropError::InvalidInput(m)) => assert_eq!(m, "shopperToken is required: sign the shopper in first"),
        other => panic!("an empty token was accepted: {other:?}"),
    }
    let parsed: Result<waysdrop::StorefrontShopperSession, _> = serde_json::from_value(
        json!({"shopperToken": "", "expiresAt": "x", "canOrder": true}),
    );
    assert!(parsed.is_err(), "an empty token decoded");
    assert!(log.lock().unwrap().is_empty());
}

// 9. orders.quote and orders.get send the header only when given.
#[tokio::test]
async fn quote_and_order_reads_take_the_token_only_when_given() {
    let (base, log) = stub(200, ok(Value::Null), &[]).await;
    let c = client(&base, None);
    let sf = c.storefront();
    let bag = StorefrontQuoteRequest {
        items: vec![StorefrontBagItem::variant("v1", 2)],
        codes: None,
        delivery: Some(StorefrontDelivery::Pickup(StorefrontPickup::default())),
    };
    let tok = token();
    // The stub's answer is not a quote or an order: only the requests matter here.
    let _ = sf.orders().quote(STORE, &bag, None).await;
    let _ = sf.orders().quote(STORE, &bag, Some(&tok)).await;
    let _ = sf.orders().get(STORE, ORDER, None).await;
    let _ = sf.orders().get(STORE, ORDER, Some(&tok)).await;
    let seen = log.lock().unwrap();
    let headers: Vec<Option<&str>> = seen.iter().map(|s| s.header("x-shopper-token")).collect();
    assert_eq!(headers, vec![None, Some("shopper-token-example"), None, Some("shopper-token-example")]);
    assert_eq!(seen[0].path(), format!("/api/stores/{STORE}/quote"));
    assert_eq!(seen[2].line(), format!("GET /api/stores/{STORE}/orders/{ORDER}"));
    assert_eq!(seen[0].json(), json!({"items": [{"variantId": "v1", "quantity": 2}], "delivery": {"method": "PICKUP"}}));
}

// 10. orders.create sends both headers and the body as given.
#[tokio::test]
async fn orders_create_sends_both_headers_and_the_body() {
    let placed = json!({
        "orders": [{"orderId": ORDER, "orderNumber": "WD-1", "branchId": BRANCH, "status": "PENDING_PAYMENT", "total": money("2650000")}],
        "total": money("2650000"), "dueNow": money("2650000"), "dueOnDelivery": money("0"),
        "paymentUrl": "https://pay.example/checkout/abc", "cancelUrlUsed": true, "payBefore": "2026-12-21T10:30:00.000Z"
    });
    let (base, log) = stub(201, ok(placed), &[]).await;
    let c = client(&base, Some("USD"));
    let out = c.storefront().orders().create(STORE, &order_body(), &token(), "checkout-7f3a").await.unwrap();
    assert_eq!(out.payment_url.as_deref(), Some("https://pay.example/checkout/abc"));
    assert_eq!(out.orders[0].order_id, ORDER);
    let seen = log.lock().unwrap();
    assert_eq!(seen[0].line(), format!("POST /api/stores/{STORE}/orders"));
    assert_eq!(seen[0].header("x-shopper-token"), Some("shopper-token-example"));
    assert_eq!(seen[0].header("idempotency-key"), Some("checkout-7f3a"));
    assert_eq!(
        seen[0].json(),
        json!({
            "items": [{"variantId": "v1", "quantity": 1}],
            "delivery": {"method": "DELIVERY", "address": {"address": "1 Example Road"}, "speed": "STANDARD"},
            "expectedTotalMinor": "2650000", "currency": "NGN",
            "returnUrl": "https://shop.example/thanks", "cancelUrl": "https://shop.example/bag"
        })
    );
}

#[test]
fn the_second_names_and_new_refund_states_decode() {
    let place: waysdrop::StorefrontLatLng =
        serde_json::from_value(json!({"lat": 6.5, "lon": 3.3, "lng": 3.3})).unwrap();
    assert_eq!(place.lon(), 3.3);
    let offer: waysdrop::StorefrontAppliedOffer = serde_json::from_value(json!({
        "id": null, "name": null, "code": null, "kind": "BXGY", "mechanic": "BXGY", "saving": money("100")
    }))
    .unwrap();
    assert_eq!(offer.kind(), "BXGY");
    let progress: waysdrop::StorefrontOfferProgress = serde_json::from_value(json!({
        "offerId": "f1", "kind": "GIFT", "mechanic": "GIFT", "text": "Add one",
        "moreUnits": 1, "moreAmount": null, "progressBps": 5000
    }))
    .unwrap();
    assert_eq!(progress.kind(), "GIFT");
    for status in ["DECLINED", "NEEDS_SUPPORT"] {
        let refund: waysdrop::StorefrontRefund = serde_json::from_value(json!({
            "status": status, "receivedAt": "x", "storeDecideBy": "x",
            "storeConfirmedAt": null, "amounts": null, "settledAt": null
        }))
        .unwrap();
        assert_eq!(refund.status, status);
    }
}

#[test]
fn request_shapes_cannot_name_two_things() {
    // A variant line with a product; a product line alone; a scheduled delivery with date and slot.
    assert_eq!(
        serde_json::to_value(StorefrontBagItem::variant("v1", 1).with_product_id("p1")).unwrap(),
        json!({"variantId": "v1", "productId": "p1", "quantity": 1})
    );
    assert_eq!(
        serde_json::to_value(StorefrontBagItem::product("p1", 3).with_product_id("ignored")).unwrap(),
        json!({"productId": "p1", "quantity": 3})
    );
    let scheduled = StorefrontDelivery::Scheduled(StorefrontDeliveryScheduled {
        address: None,
        date: "2026-12-24".into(),
        slot: "10:00-12:00".into(),
        notes: Some("Gate B".into()),
    });
    assert_eq!(
        serde_json::to_value(scheduled).unwrap(),
        json!({"method": "DELIVERY", "speed": "SCHEDULED", "date": "2026-12-24", "slot": "10:00-12:00", "notes": "Gate B"})
    );
    let pickup = StorefrontDelivery::Pickup(StorefrontPickup { branch_id: Some(BRANCH.into()), notes: None });
    assert_eq!(serde_json::to_value(pickup).unwrap(), json!({"method": "PICKUP", "branchId": BRANCH}));
}

// 11. Returns: the three paths and headers.
#[tokio::test]
async fn returns_status_quote_and_book_paths() {
    let (base, log) = stub(200, ok(Value::Null), &[]).await;
    let c = client(&base, None);
    let r = c.storefront().returns();
    let tok = token();
    let quote = StorefrontReturnQuoteRequest {
        items: vec![StorefrontReturnQuoteItem { order_item_id: "i1".into(), quantity: 1 }],
        reason: StorefrontReturnReason::Damaged,
        note: None,
    };
    let book = StorefrontReturnBookRequest { quote_id: "q1".into(), reason: StorefrontReturnReason::Damaged };
    // The stub's answer is not a return: only the requests matter here.
    let _ = r.get(STORE, ORDER, &tok).await;
    let _ = r.quote(STORE, ORDER, &quote, &tok).await;
    let _ = r.book(STORE, ORDER, &book, &tok, "return-q1").await;
    let seen = log.lock().unwrap();
    let base_path = format!("/api/stores/{STORE}/orders/{ORDER}/return");
    assert_eq!(seen[0].line(), format!("GET {base_path}"));
    assert_eq!(seen[1].line(), format!("POST {base_path}/quote"));
    assert_eq!(seen[2].line(), format!("POST {base_path}"));
    assert_eq!(seen[2].header("idempotency-key"), Some("return-q1"));
    assert_eq!(seen[0].header("idempotency-key"), None);
    assert_eq!(seen[1].json(), json!({"items": [{"orderItemId": "i1", "quantity": 1}], "reason": "DAMAGED"}));
    assert_eq!(seen[2].json(), json!({"quoteId": "q1", "reason": "DAMAGED"}));
    assert!(seen.iter().all(|s| s.header("x-shopper-token") == Some("shopper-token-example")));
}

// 12. Errors: details.code, extras (details.total) and Retry-After.
#[tokio::test]
async fn errors_carry_the_code_and_extras() {
    let (base, _log) = stub(
        409,
        api_error(409, "The total changed.", json!({"code": "TOTAL_CHANGED", "total": money("2700000")})),
        &[],
    )
    .await;
    let c = client(&base, None);
    let err = c.storefront().orders().create(STORE, &order_body(), &token(), "k").await.unwrap_err();
    assert_eq!(err.code(), Some("TOTAL_CHANGED"));
    match &err {
        WaysdropError::Api { status_code, details, .. } => {
            assert_eq!(*status_code, 409);
            assert_eq!(details.as_ref().unwrap()["total"], money("2700000"));
        }
        other => panic!("expected an API error, got {other:?}"),
    }

    let (base, _log) = stub(
        429,
        api_error(429, "Too many codes.", json!({"code": "LOGIN_RATE_LIMITED"})),
        &[("Retry-After", "60")],
    )
    .await;
    let c = client(&base, None);
    let err = c
        .storefront()
        .shoppers()
        .send_code(
            STORE,
            &StorefrontLoginCodeRequest { contact: StorefrontContact::Email("shopper@example.com".into()), shopper_ip: None },
        )
        .await
        .unwrap_err();
    assert_eq!(err.code(), Some("LOGIN_RATE_LIMITED"));
    assert_eq!(err.retry_after_seconds(), Some(60));
    assert_eq!(err.correlation_id(), Some("corr-1"));
    assert!(matches!(err, WaysdropError::Api { status_code: 429, .. }));
}

// 13. STOREFRONT_ERROR_STATUS agrees with the multi-stop map on shared codes.
#[test]
fn storefront_error_status_agrees_with_multi_stop() {
    assert_eq!(STOREFRONT_ERROR_STATUS.len(), 71);
    let multi: HashMap<&str, u16> = MULTI_STOP_ERROR_STATUS.iter().copied().collect();
    let mut seen = std::collections::HashSet::new();
    for (code, status) in STOREFRONT_ERROR_STATUS {
        assert!(seen.insert(*code), "{code} is listed twice");
        assert!((400..600).contains(status), "{code}");
        // 422 on deliveries, 503 on the Storefront.
        if let Some(m) = multi.get(code).filter(|_| *code != "PRICING_UNAVAILABLE") {
            assert_eq!(m, status, "{code}");
        }
    }
    let map: HashMap<&str, u16> = STOREFRONT_ERROR_STATUS.iter().copied().collect();
    assert_eq!(map["SHOPPER_TOKEN_INVALID"], 401);
    assert_eq!(map["STORE_NOT_TRADING"], 403);
    assert_eq!(map["PAYMENT_START_FAILED"], 503);
    // Checkout confirm and buy-now session create answer 409, not 422.
    assert_eq!(map["INSUFFICIENT_STOCK"], 409);
}

// 14. Webhooks: the five fixtures parse into the typed event; the type check accepts each and refuses the rest.
fn fixture(kind: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/webhooks/v2/{kind}.json"));
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn webhook_fixtures_parse_into_the_typed_event() {
    assert_eq!(
        STOREFRONT_WEBHOOK_EVENT_TYPES,
        [
            "product.updated",
            "product.deleted",
            "inventory.updated",
            "offer.updated",
            "store.updated",
            "price_offer.updated"
        ]
    );
    for kind in STOREFRONT_WEBHOOK_EVENT_TYPES {
        let raw = fixture(kind);
        let value: Value = serde_json::from_str(&raw).unwrap();
        assert!(is_storefront_webhook_event(&value, None), "{kind}");
        assert!(is_storefront_webhook_event(&value, Some(kind)), "{kind}");
        let other = STOREFRONT_WEBHOOK_EVENT_TYPES.iter().find(|t| **t != kind).unwrap();
        assert!(!is_storefront_webhook_event(&value, Some(other)), "{kind}");

        let event = parse_storefront_webhook_event(raw.as_bytes()).unwrap();
        assert_eq!(event.account.id, value["account"]["id"].as_str().unwrap());
        assert_eq!(event.sequence, value["sequence"].as_u64().unwrap());
        match (kind, event.payload) {
            ("product.updated", StorefrontWebhookPayload::ProductUpdated { data }) => {
                assert!(["PUBLISHED", "UNPUBLISHED"].contains(&data.object.status.as_str()));
            }
            ("product.deleted", StorefrontWebhookPayload::ProductDeleted { data }) => {
                assert_eq!(data.object.status, "DELETED");
            }
            ("inventory.updated", StorefrontWebhookPayload::InventoryUpdated { data }) => {
                let o = data.object;
                // `id` is "<branchId>:<item id>", not a UUID.
                assert_eq!(o.id, format!("{}:{}", o.branch_id, o.variant_id.unwrap()));
            }
            ("offer.updated", StorefrontWebhookPayload::OfferUpdated { data }) => {
                assert!(!data.object.id.is_empty());
            }
            ("price_offer.updated", StorefrontWebhookPayload::PriceOfferUpdated { data }) => {
                assert!(!data.object.product_id.is_empty());
                assert_eq!(data.object.list_unit_price.currency, data.object.last_unit_price.currency);
            }
            ("store.updated", StorefrontWebhookPayload::StoreUpdated { data }) => {
                assert_eq!(data.object.reload, vec!["inventory"]);
            }
            (k, other) => panic!("{k} parsed as {other:?}"),
        }
    }
}

#[test]
fn webhook_type_check_refuses_what_is_not_a_storefront_event() {
    assert!(!is_storefront_webhook_event(&json!({"type": "order.created"}), None));
    assert!(!is_storefront_webhook_event(&Value::Null, None));
    assert!(!is_storefront_webhook_event(&json!("store.updated"), None));
    assert!(!is_storefront_webhook_event(&json!({}), None));
    assert!(!is_storefront_webhook_event(&json!({"type": 7}), None));
    assert!(parse_storefront_webhook_event(br#"{"type":"order.created"}"#).is_err());
}

fn price_offer() -> Value {
    json!({
        "id": "o1", "status": "ACCEPTED", "branchId": STORE, "productId": "p1", "variantId": "v1",
        "name": "Shirt", "image": null, "variantNames": ["Red"], "options": [], "quantity": 2,
        "listUnitPrice": money("1000000"), "shopperLastPrice": money("900000"),
        "storeLastPrice": money("950000"), "agreedUnitPrice": money("950000"), "replyBy": null,
        "holdUntil": "2026-12-24T10:00:00.000Z",
        "windows": {"storeReplyHours": 24, "customerReplyHours": 24, "holdHours": 24},
        "declineReason": null, "counterRange": null, "actions": ["WITHDRAW"], "canOrder": true,
        "orderId": null, "tryAgain": null,
        "history": [{"by": "SHOPPER", "action": "OFFER", "unitPrice": money("900000"), "at": "2026-12-23T10:00:00.000Z"}],
        "createdAt": "2026-12-23T10:00:00.000Z"
    })
}

// Price offers: paths, headers and bodies; a malformed key sends nothing.
#[tokio::test]
async fn price_offers_paths_headers_and_bodies() {
    let (base, log) = stub(200, ok(price_offer()), &[]).await;
    let c = client(&base, Some("USD"));
    let po = c.storefront().price_offers();
    let t = token();
    let got = po.get(STORE, "o1", &t).await.unwrap();
    assert!(got.can_order);
    assert_eq!(got.agreed_unit_price.unwrap().amount_minor, "950000");
    let body = StorefrontMakePriceOfferRequest {
        item: StorefrontPriceOfferItem::variant("v1", 2),
        unit_price_minor: "900000".into(),
        options: None,
    };
    po.make(STORE, &body, &t, "offer-1").await.unwrap();
    po.accept(STORE, "o1", &t, "offer-1").await.unwrap();
    po.counter(STORE, "o1", "950000", &t, "offer-1").await.unwrap();
    po.decline(STORE, "o1", &Default::default(), &t, "offer-1").await.unwrap();
    let why = StorefrontDeclinePriceOfferRequest {
        reason: Some(StorefrontPriceOfferDeclineReason::PriceTooHigh),
        note: Some("n".into()),
    };
    po.decline(STORE, "o1", &why, &t, "offer-1").await.unwrap();
    po.withdraw(STORE, "o1", &t, "offer-1").await.unwrap();
    assert!(matches!(
        po.accept(STORE, "o1", &t, "bad key").await,
        Err(WaysdropError::InvalidInput(_))
    ));
    let seen = log.lock().unwrap();
    let at = format!("/api/stores/{STORE}/price-offers");
    let lines: Vec<String> = seen.iter().map(Seen::line).collect();
    assert_eq!(
        lines,
        [
            format!("GET {at}/o1"),
            format!("POST {at}"),
            format!("POST {at}/o1/accept"),
            format!("POST {at}/o1/counter"),
            format!("POST {at}/o1/decline"),
            format!("POST {at}/o1/decline"),
            format!("POST {at}/o1/withdraw"),
        ]
    );
    for (i, r) in seen.iter().enumerate() {
        assert_eq!(r.header("x-shopper-token"), Some("shopper-token-example"));
        assert_eq!(r.header("idempotency-key"), (i > 0).then_some("offer-1"));
    }
    assert_eq!(seen[1].json(), json!({"variantId": "v1", "quantity": 2, "unitPriceMinor": "900000"}));
    assert_eq!(seen[3].json(), json!({"unitPriceMinor": "950000"}));
    assert_eq!(seen[4].json(), json!({}));
    assert_eq!(seen[5].json(), json!({"reason": "PRICE_TOO_HIGH", "note": "n"}));
}

#[tokio::test]
async fn price_offers_bounds_and_list_decode() {
    let bounds = json!({
        "productId": "p1", "variantId": null, "quantity": 1, "listUnitPrice": money("1000000"),
        "minUnitPrice": money("500000"), "maxUnitPrice": money("990000"), "step": money("100"),
        "triesLeft": {"left": 3, "max": 3, "from": null},
        "windows": {"storeReplyHours": 24, "customerReplyHours": 24, "holdHours": 24}
    });
    let (base, log) = stub(200, ok(bounds), &[]).await;
    let c = client(&base, None);
    let item = StorefrontPriceOfferItem::product("p1", 1);
    let b = c.storefront().price_offers().bounds(STORE, &item, &token()).await.unwrap();
    assert_eq!((b.tries_left.left, b.windows.hold_hours), (3, 24));
    assert_eq!(
        log.lock().unwrap()[0].line(),
        format!("GET /api/stores/{STORE}/price-offers/bounds?productId=p1&quantity=1")
    );
    let page = json!({"items": [price_offer()], "page": {"limit": 5, "nextCursor": null}});
    let (base, log) = stub(200, ok(page), &[]).await;
    let c = client(&base, None);
    let params = StorefrontPageParams { limit: Some(5), cursor: None };
    let list = c.storefront().price_offers().list(STORE, Some(&params), &token()).await.unwrap();
    assert_eq!(list.items[0].id, "o1");
    assert_eq!(
        log.lock().unwrap()[0].line(),
        format!("GET /api/stores/{STORE}/price-offers?limit=5")
    );
}

#[test]
fn a_bag_item_carries_its_price_offer() {
    let item = StorefrontBagItem::variant("v1", 2).with_price_offer_id("o1");
    assert_eq!(
        serde_json::to_value(item).unwrap(),
        json!({"variantId": "v1", "quantity": 2, "priceOfferId": "o1"})
    );
}
