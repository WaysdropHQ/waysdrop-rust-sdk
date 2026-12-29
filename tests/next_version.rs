//! A reused idempotency key, product conditions, the checkout's credit, display amounts, the
//! currency estimate and courier field errors, against a local stub (no network).

mod support;

use serde_json::json;
use support::{api_error, in_turn, ok, Stub};
use waysdrop::{
    DisplayMoneyLocal, PaymentCheckoutResponse, StorefrontSyncCondition, StorefrontSyncProduct,
    WaysdropClient, WaysdropClientOptions, WaysdropError,
};

const API_KEY: &str =
    "wsp_staging_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn client(server: &Stub) -> WaysdropClient {
    let mut options = WaysdropClientOptions::new(API_KEY);
    options.base_url = Some(server.base_url.clone());
    WaysdropClient::new(options).unwrap()
}

#[tokio::test]
async fn a_reused_idempotency_key_is_a_409_sent_once() {
    let server = in_turn(vec![api_error(409, "IDEMPOTENCY_KEY_REUSED", json!({}))]).await;
    let error = client(&server)
        .create_delivery_request_with_key(json!({}), "order-1", None)
        .await
        .unwrap_err();
    assert_eq!(error.code(), Some("IDEMPOTENCY_KEY_REUSED"));
    assert!(matches!(
        error,
        WaysdropError::Api {
            status_code: 409,
            ..
        }
    ));
    assert_eq!(server.requests().len(), 1);
}

#[tokio::test]
async fn a_product_condition_is_read() {
    for (sent, want) in [
        (Some(json!("USED")), Some("USED")),
        (Some(json!(null)), None),
        (None, None),
    ] {
        let mut product = json!({
            "id": "p1", "slug": "s", "name": "n", "sku": null, "description": null, "images": [],
            "category": [], "attributes": [], "options": [], "variants": [], "needsChoices": false,
            "takesPriceOffers": false, "weightGrams": 1, "updatedAt": "u",
            "price": {"amountMinor": "1", "currency": "NGN"}, "compareAt": null,
            "offerEndsAt": null, "currency": "NGN", "available": null, "stockState": "IN_STOCK",
        });
        if let Some(value) = sent {
            product["condition"] = value;
        }
        let server = in_turn(vec![ok(product)]).await;
        let got = client(&server)
            .storefront()
            .catalogue()
            .get_product("store", "p1", None)
            .await
            .unwrap();
        assert_eq!(got.condition.as_deref(), want);
    }
}

#[test]
fn a_product_condition_is_written() {
    for (condition, want) in [
        (
            Some(StorefrontSyncCondition::New),
            json!({"sku": "A", "condition": "NEW"}),
        ),
        (
            Some(StorefrontSyncCondition::Used),
            json!({"sku": "A", "condition": "USED"}),
        ),
        (
            Some(StorefrontSyncCondition::Clear),
            json!({"sku": "A", "condition": null}),
        ),
        (None, json!({"sku": "A"})),
    ] {
        let mut product = StorefrontSyncProduct::new("A");
        product.condition = condition;
        assert_eq!(serde_json::to_value(&product).unwrap(), want);
    }
}

#[test]
fn the_checkout_credit_and_the_amount_flags_are_read_when_there() {
    for (credit, want) in [
        (
            Some(json!({"minor": "1000000", "currency": "NGN"})),
            Some("1000000"),
        ),
        (Some(json!(null)), None),
        (None, None),
    ] {
        let mut body = json!({"processor": "P", "reference": "r", "charge_currency": "NGN", "charge_amount": 1.0});
        if let Some(value) = credit {
            body["credit"] = value;
        }
        let checkout: PaymentCheckoutResponse = serde_json::from_value(body).unwrap();
        assert_eq!(checkout.credit.as_ref().map(|c| c.minor.as_str()), want);
    }
    let amount: DisplayMoneyLocal = serde_json::from_value(
        json!({"currency": "NGN", "amount": 1.0, "isStale": true, "fromSnapshot": false}),
    )
    .unwrap();
    assert_eq!(
        (amount.is_stale, amount.from_snapshot),
        (Some(true), Some(false))
    );
    let plain: DisplayMoneyLocal =
        serde_json::from_value(json!({"currency": "NGN", "amount": 1.0})).unwrap();
    assert_eq!((plain.is_stale, plain.from_snapshot), (None, None));
}

#[tokio::test]
async fn an_amount_that_is_not_0_or_more_is_refused_before_sending() {
    let server = in_turn(vec![ok(json!({}))]).await;
    for amount in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.01] {
        match client(&server).convert_currency(amount, "USD", "NGN").await {
            Err(WaysdropError::InvalidInput(why)) => {
                assert_eq!(why, "amount must be a number of 0 or more")
            }
            other => panic!("{amount}: {:?}", other.map(drop)),
        }
    }
    assert!(server.requests().is_empty());
}

#[cfg(feature = "async")]
#[tokio::test]
async fn one_unreadable_field_error_does_not_empty_the_courier_list() {
    use waysdrop::courier::{CourierClient, CourierClientOptions};

    let server = in_turn(vec![api_error(
        400,
        "VALIDATION_FAILED",
        json!({"errors": [
            {"field": "riderId", "message": "needed"},
            {"field": 7},
            {"field": "stopId", "message": "needed"},
        ]}),
    )])
    .await;
    let options = CourierClientOptions::new(support::TEST_KEY)
        .base_url(&server.base_url)
        .max_retries(0);
    let error = CourierClient::new(options)
        .unwrap()
        .get_courier_account()
        .await
        .unwrap_err();
    let failure = error.failure().expect("an answer");
    let fields: Vec<String> = failure
        .details
        .errors()
        .into_iter()
        .map(|e| e.field)
        .collect();
    assert_eq!(fields, ["riderId", "stopId"]);
}
