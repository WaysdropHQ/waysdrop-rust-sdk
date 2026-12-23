# waysdrop (Rust crate)

Official Waysdrop SDK for Rust (async, Tokio).

Partner API (`/api/*`), webhook helpers, and **OAuth** (Sign in with Waysdrop) in module `waysdrop::oauth`.

```bash
cargo add waysdrop
```

## Authentication

API keys are sent as the `api-key` header.

| Key type | Prefix                                        | Default base URL                                                                |
| -------- | --------------------------------------------- | ------------------------------------------------------------------------------- |
| Secret   | `wsp_live_` / `wsp_staging_` + 64 hex         | staging → `https://staging-api.waysdrop.com`, live → `https://api.waysdrop.com` |
| Public   | `wsp_pub_live_` / `wsp_pub_staging_` + 64 hex | same                                                                            |

```rust
use waysdrop::{infer_key_type, validate_api_key, ApiKeyType};

validate_api_key("wsp_staging_...")?;
let kind = infer_key_type("wsp_pub_live_...")?; // ApiKeyType::Public
```

### Public API keys (v1.2+)

Public keys work in the browser on quote/geo and payment routes (configure **allowed origins** in the dashboard). Deliveries, wallet, and packages require the **secret** key on your backend.

## Client

```rust
use waysdrop::{WaysdropClient, WaysdropClientOptions};

#[tokio::main]
async fn main() -> Result<(), waysdrop::WaysdropError> {
    let client = WaysdropClient::new(WaysdropClientOptions {
        api_key: std::env::var("WAYSDROP_API_KEY").expect("WAYSDROP_API_KEY"),
        display_currency: Some("NGN".into()),
        ..WaysdropClientOptions::new("wsp_staging_...")
    })?;

    let account = client.get_account().await?;
    println!("{:?}", account.user_id);
    Ok(())
}
```

Errors are `WaysdropError`. `Api` carries `message`, `status_code`, `details`, `quota` and `path`; `code()`, `field()` and `reason()` read `details.code`, `details.field` and `details.reason`. `RECIPIENT_PHONE_REQUIRED` stays an `Api` error: read it with `recipient_phone_required()`.

```rust
use waysdrop::{WaysdropError, MULTI_STOP_ERROR_STATUS};

match client.create_multi_stop_delivery(&body, &idempotency_key, None).await {
    Ok(booked) => println!("{:?}", booked.delivery.summary.id),
    Err(err) if err.recipient_phone_required().is_some() => {
        let phone = err.recipient_phone_required().unwrap();
        eprintln!("Add a phone to drop-off {:?} ({})", phone.dropoff_index, phone.field);
    }
    Err(err) if err.code() == Some("INSUFFICIENT_FUNDS") => {
        // Top up the merchant wallet; nothing was charged.
    }
    Err(WaysdropError::Api { status_code, message, .. }) => eprintln!("{status_code} {message}"),
    Err(other) => return Err(other),
}
```

`MULTI_STOP_ERROR_STATUS` lists the multi-stop codes with their status. New codes can appear: fall back on `status_code`. The Rust client does not read `Retry-After`, so there is no `retry_after` (for `IDEMPOTENCY_REQUEST_IN_PROGRESS`, wait a moment and retry with the same key). `WaysdropError::InvalidInput` is for input refused before any request (a malformed idempotency key, a bad amount or currency).

---

## API reference

All methods are `async` on `WaysdropClient`.

### Account

| Method          | HTTP               | Returns          |
| --------------- | ------------------ | ---------------- |
| `get_account()` | `GET /api/account` | `AccountSummary` |

### Locations

| Method                          | HTTP                 | Parameters                    |
| ------------------------------- | -------------------- | ----------------------------- |
| `list_countries(search, limit)` | `GET /api/countries` | `Option<&str>`, `Option<u32>` |
| `list_states(search, limit)`    | `GET /api/states`    | same                          |
| `list_cities(search, limit)`    | `GET /api/cities`    | same                          |

### Routing & pricing

| Method                                  | HTTP                   | Returns             |
| --------------------------------------- | ---------------------- | ------------------- |
| `get_route(origin, destination: Value)` | `POST /api/route`      | `RouteDataResponse` |
| `list_fleet_types()`                    | `GET /api/fleet-types` | `Vec<FleetType>`    |
| `get_pricing(body: Value, currency)`    | `POST /api/pricing`    | `PricingResponse`   |

```rust
use serde_json::json;

let pricing = client.get_pricing(
    json!({
        "origin": { "address": "Ikeja, Lagos" },
        "destination": { "address": "Lekki, Lagos" },
        "packagesId": ["package-uuid"],
        "courierSelection": "ANYONE"
    }),
    Some("NGN"),
).await?;
```

### Packages

| Method                                     | HTTP                      | Returns                |
| ------------------------------------------ | ------------------------- | ---------------------- |
| `create_or_update_package(body, currency)` | `POST /api/package`       | `DeliveryPackage`      |
| `delete_package(package_id)`               | `DELETE /api/package/:id` | `()`                   |
| `list_packages(currency)`                  | `GET /api/packages`       | `Vec<DeliveryPackage>` |

### Deliveries

| Method                                             | HTTP                           | Returns                  |
| -------------------------------------------------- | ------------------------------ | ------------------------ |
| `create_delivery_request(body, currency)`          | `POST /api/request`            | `CreateDeliveryResponse` |
| `create_delivery_request_with_key(body, idempotency_key, currency)` | `POST /api/request` | `CreateDeliveryResponse` |
| `cancel_delivery_request(delivery_id)`             | `POST /api/request/:id/cancel` | `CancelDeliveryResponse` |
| `list_deliveries(params: HashMap<String, String>)` | `GET /api/deliveries`          | `ListDeliveriesResponse` |
| `get_delivery(delivery_id, currency)`              | `GET /api/deliveries/:id`      | `DeliveryDetail`         |

To make a retry of a create safe, use `create_delivery_request_with_key` with one key per delivery and send the same key on every retry: a repeat returns the first delivery and charges nothing again.

### Multi-stop deliveries

Up to 10 pickups and 20 drop-offs (21 stops) as **one delivery for one courier**. Quote first (free), then book the quote, or book the stops directly. Secret key only.

| Method                                                                         | HTTP                         | Returns                   |
| ------------------------------------------------------------------------------ | ---------------------------- | ------------------------- |
| `quote_multi_stop_delivery(&DeliveryStopsRequest)`                             | `POST /api/deliveries/quote` | `MultiStopQuote`          |
| `create_multi_stop_delivery(&CreateMultiStopDelivery, idempotency_key, currency)` | `POST /api/deliveries`       | `MultiStopDeliveryResult` |

```rust
use serde_json::json;
use waysdrop::*;

// 1. Packages carry their weight: {"value", "unit"} with kg, g, lb, t or l.
let shoes = client
    .create_or_update_package(json!({"name": "Shoes", "quantity": 1, "weight": {"value": "1.2", "unit": "kg"}}), None)
    .await?;
let rice = client
    .create_or_update_package(json!({"name": "Rice", "quantity": 2, "weight": {"value": "25", "unit": "kg"}}), None)
    .await?;

// 2. Quote: refs name your pickups and packages; each package is collected once and delivered once.
let stops = DeliveryStopsRequest {
    pickups: vec![PickupInput {
        r#ref: "shop".into(),
        address: StopAddressInput { address: Some("12 Allen Avenue, Ikeja, Lagos".into()), ..Default::default() },
        packages: vec![
            PickupPackageInput { r#ref: "shoes".into(), package_id: shoes.id.clone() },
            PickupPackageInput { r#ref: "rice".into(), package_id: rice.id.clone() },
        ],
        ..Default::default()
    }],
    dropoffs: vec![
        DropoffInput {
            address: StopAddressInput { address: Some("45 Admiralty Way, Lekki, Lagos".into()), ..Default::default() },
            recipient: Some(RecipientContact {
                name: Some("Ada Obi".into()),
                phone: Some("+2348000000000".into()),
                ..Default::default()
            }),
            package_refs: vec!["shoes".into()],
            ..Default::default()
        },
        DropoffInput {
            address: StopAddressInput { address: Some("7 Awolowo Road, Ikoyi, Lagos".into()), ..Default::default() },
            recipient: Some(RecipientContact {
                name: Some("Tunde Bello".into()),
                phone: Some("+2348000000001".into()),
                ..Default::default()
            }),
            package_refs: vec!["rice".into()],
            // Collect NGN 15,000.00 for the goods before handing over.
            pay_on_delivery: Some(DropoffPayOnDeliveryInput { amount: minor_units(1_500_000, "NGN")?, remit_to: None }),
            ..Default::default()
        },
    ],
    ..Default::default()
};
let quote = client.quote_multi_stop_delivery(&stops).await?;
println!("{}", parse_minor_units(&quote.total)?); // 750000: integer minor units

// 3. Book it within 15 minutes. One idempotency key per booking; reuse it on every retry.
let mut body = CreateMultiStopDelivery::from_quote(&quote.quote_id, MultiStopPaymentInput::Wallet { wallet_currency: None });
body.external_reference = Some("order-48291".into());
let key = "order-48291:1"; // any key matching ^[A-Za-z0-9_.:-]{1,255}$, e.g. a UUID
match client.create_multi_stop_delivery(&body, key, None).await {
    Ok(booked) => {
        if let Some(MultiStopPayment::Pending(p)) = &booked.payment {
            // CHECKOUT: send your customer to p.checkout_url
        }
        let delivery = client.get_delivery(&booked.delivery.summary.id, None).await?;
        for stop in delivery.stops.iter().flatten() {
            println!("{} {}", stop.kind, stop.status);
        }
    }
    Err(err) => {
        if let Some(phone) = err.recipient_phone_required() {
            // A drop-off needs its delivery code but has no phone: phone.field, phone.dropoff_index
        }
    }
}
```

- **Either/or:** a create books `CreateSource::Quote` **or** `CreateSource::Stops` (`CreateMultiStopDelivery::from_quote` / `from_stops`). `CHECKOUT` carries `callback_url` and `WALLET` carries `wallet_currency`, and `DeliveryTiming::Scheduled` always carries its slot, so the illegal combinations (a stop option beside a `quoteId`, `callbackUrl` with `WALLET`, a `SCHEDULED` time without a `slot`) do not compile. The only runtime checks are the idempotency key and the money helpers.
- **Delivery codes:** each drop-off completes with its recipient's code, so each needs `recipient.phone` (or `address.contact_phone`). `require_delivery_proof_code: Some(false)` turns codes off, except when any drop-off has `pay_on_delivery`. Otherwise the create is a 422 `RECIPIENT_PHONE_REQUIRED`. The quote checks only pay-on-delivery drops, because the code setting comes with the create.
- **One courier:** drop-offs with a different `fleet_type_id`, timing or `courier` are 400 `STOPS_INVALID_INPUT` (`err.reason()`: `VEHICLES_DIFFER`, `TIMING` or `COURIERS_DIFFER`). Book them as separate deliveries.
- **Money** is `MoneyWire` (`amount_minor` is an integer string). Use `parse_minor_units` (to `i128`) and `minor_units` (from `u64`); never parse it as a float.
- **Reads:** `get_delivery` returns `engine`. A `V2` delivery (`is_v2()`) has `stops` (visiting order), `plan_version` and `outcome` (`All`, `Some` or `None` of the drop-offs completed, once delivered). `list_deliveries` items (`DeliveryListItem`) have `engine` and `stop_count`. Enums the server can extend (`kind`, `status`, `failed_reason`, price line `code`, `route_type`, `matching`) are `String`s with constants in `delivery_stop_kind`, `delivery_stop_status`, `failed_reason`, `price_line_code`, `route_type` and `courier_matching`.

### Storefront (sell your own store on your own site)

`client.storefront()` is the Storefront API (`/api/stores`, API 3.1.0): your account's own stores only, secret key only, from your server. Lists are `StorefrontPage<T>` (`items` and `page.next_cursor`; pass it back as `cursor`). Money is `MoneyWire` (read it with `parse_minor_units`). These routes never take the client's display currency: pass `currency` where a call has it. A malformed `idempotency_key` fails with `WaysdropError::InvalidInput` before any request. A shopper token is a `ShopperToken`: `ShopperToken::new("")` fails with `InvalidInput` (so a call cannot be made without one), its `Debug` prints `ShopperToken(***)`, and it travels as `X-Shopper-Token`, never in the URL.

| Call | HTTP | Returns |
| --- | --- | --- |
| `catalogue().list_stores(page)` | `GET /api/stores` | `StorefrontPage<StorefrontStore>` |
| `catalogue().get_store(store_id)` | `GET /api/stores/{storeId}` | `StorefrontStore` |
| `catalogue().list_branches(store_id, page)` | `GET .../branches` | `StorefrontPage<StorefrontBranch>` |
| `catalogue().list_products(store_id, params)` | `GET .../products` | `StorefrontPage<StorefrontProduct>` |
| `catalogue().get_product(store_id, id_or_slug, currency)` | `GET .../products/{idOrSlug}` | `StorefrontProduct` |
| `catalogue().list_offers(store_id, params)` | `GET .../offers` | `StorefrontPage<StorefrontOffer>` |
| `catalogue().sync_products(store_id, &body, idempotency_key)` | `POST .../products/sync` | `StorefrontProductSyncResult` |
| `stock().list(store_id, branch_id, page)` | `GET .../branches/{branchId}/stock` | `StorefrontPage<StorefrontBranchStock>` |
| `stock().set(store_id, branch_id, &rows, idempotency_key)` | `PUT .../branches/{branchId}/stock` | `StorefrontStockPushResult` |
| `shoppers().send_code(store_id, &body)` | `POST .../shoppers/login-code` | `StorefrontLoginCodeSent` |
| `shoppers().verify(store_id, &body)` | `POST .../shoppers/verify` | `StorefrontShopperSession` |
| `shoppers().me(store_id, &token, page)` | `GET .../shoppers/me` | `StorefrontShopper` |
| `orders().quote(store_id, &body, Option<&token>)` | `POST .../quote` | `StorefrontBagQuote` |
| `orders().create(store_id, &body, &token, idempotency_key)` | `POST .../orders` | `StorefrontOrderPlaced` |
| `orders().get(store_id, order_id, Option<&token>)` | `GET .../orders/{orderId}` | `StorefrontOrder` |
| `price_offers().bounds(store_id, &item, &token)` | `GET .../price-offers/bounds` | `StorefrontPriceOfferBounds` |
| `price_offers().make(store_id, &body, &token, idempotency_key)` | `POST .../price-offers` | `StorefrontPriceOffer` |
| `price_offers().list(store_id, page, &token)` | `GET .../price-offers` | `StorefrontPage<StorefrontPriceOffer>` |
| `price_offers().get(store_id, offer_id, &token)` | `GET .../price-offers/{offerId}` | `StorefrontPriceOffer` |
| `price_offers().accept` / `counter` / `decline` / `withdraw` | `POST .../price-offers/{offerId}/...` | `StorefrontPriceOffer` |
| `returns().get(store_id, order_id, &token)` | `GET .../orders/{orderId}/return` | `StorefrontReturn` |
| `returns().quote(store_id, order_id, &body, &token)` | `POST .../orders/{orderId}/return/quote` | `StorefrontReturnQuote` |
| `returns().book(store_id, order_id, &body, &token, idempotency_key)` | `POST .../orders/{orderId}/return` | `StorefrontReturn` |

A store that is suspended, inactive or switched off answers `403 STORE_NOT_TRADING` on every call except `catalogue().list_stores()` (`err.code() == Some("STORE_NOT_TRADING")`).

```rust
use waysdrop::*;

let sf = client.storefront();
let store = "0193b2f4-0000-7000-8000-00000000b001";

// Stock: send `expected` (the count you read) so a sale on Waysdrop since then is never undone.
let rows = [StorefrontStockRow::by_sku("BX-M-BLK", 7).expected(5)];
let pushed = sf.stock().set(store, store, &rows, &idempotency_key).await?;
for row in pushed.items.iter().filter(|r| r.status == "CONFLICT") {
    // row.index: Waysdrop's count is now row.available; read again
}

// Sign the shopper in, quote, order.
let contact = StorefrontContact::Phone("+2348000000000".into());
let sent = sf
    .shoppers()
    .send_code(store, &StorefrontLoginCodeRequest { contact: contact.clone(), shopper_ip: Some(ip) })
    .await?;
let session = sf
    .shoppers()
    .verify(store, &StorefrontVerifyRequest { contact, login_id: sent.login_id, code })
    .await?;
let token = &session.shopper_token;

let items = vec![StorefrontBagItem::variant("0193b2f4-0000-7000-8000-00000000e301", 1)];
let delivery = StorefrontDelivery::Now(StorefrontDeliveryNow {
    address: Some(StorefrontAddressInput { address: Some("1 Example Road, Ikeja".into()), ..Default::default() }),
    speed: Some(StorefrontDeliverySpeed::Standard),
    notes: None,
});
let quote = sf
    .orders()
    .quote(store, &StorefrontQuoteRequest { items: items.clone(), codes: None, delivery: Some(delivery.clone()) }, Some(token))
    .await?;

let placed = sf
    .orders()
    .create(
        store,
        &StorefrontCreateOrderRequest {
            items,
            codes: None,
            delivery,
            expected_total_minor: quote.expected_total_minor,
            currency: quote.currency,
            pay_on_delivery: None,
            return_url: "https://shop.example/thanks".into(),
            cancel_url: "https://shop.example/bag".into(),
        },
        token,
        &checkout_key, // one per checkout, reused on every retry
    )
    .await;
match placed {
    Ok(p) => { /* send the shopper to p.payment_url; on return, read the order: the return is not proof of payment */ }
    Err(e) if e.code() == Some("TOTAL_CHANGED") => { /* quote again and show the new total */ }
    Err(e) => return Err(e),
}
```

- **One thing per request shape:** a stock row is built with `StorefrontStockRow::by_sku`, `by_variant_id` or `by_product_id` (exactly one identifier); a bag item is `StorefrontBagItem::variant` (with an optional `with_product_id`) or `::product`; a delivery is `StorefrontDelivery::Now` (no date or slot), `::Scheduled` (needs `date` and `slot`) or `::Pickup` (`branch_id` and `notes` only); a sign-in contact is `StorefrontContact::Phone` or `::Email`. Invalid combinations cannot be written.
- **Open enums:** what the server sends back (`status`, `stock_state`, error codes, ...) is a `String`, so a value the SDK does not know yet never fails a decode. Request enums (`StorefrontReturnReason`, `StorefrontDeliverySpeed`, `StorefrontSyncStatus`) are closed.
- **Row results are not errors:** `stock().set()` and `catalogue().sync_products()` answer 200 even when rows fail; read each row's `status` and `error`.
- **Errors:** `STOREFRONT_ERROR_STATUS` maps each `details.code` to its HTTP status; `err.code()` reads it. `WaysdropError::Api` has no `Retry-After` field in this SDK: on a 429 (`LOGIN_RATE_LIMITED`, `QUOTE_RATE_LIMITED`, `PROMO_RATE_LIMITED`) back off yourself.
- **Webhooks (v2):** `STOREFRONT_WEBHOOK_EVENT_TYPES` (`product.updated`, `product.deleted`, `inventory.updated`, `offer.updated`, `store.updated`, `price_offer.updated`). After you verify the signature of the raw body, `parse_storefront_webhook_event(raw)` decodes the typed `StorefrontWebhookEvent` (match on `payload`), and `is_storefront_webhook_event(&value, Some("inventory.updated"))` checks the type of an already decoded event (a type check only). An `inventory.updated` id is `<branchId>:<item id>`, not a UUID. On `store.updated`, read every list in `reload` again.

### Wallet & payments

| Method                                    | HTTP                                            | Returns                   |
| ----------------------------------------- | ----------------------------------------------- | ------------------------- |
| `get_wallet(currency)`                    | `GET /api/wallet`                               | `MerchantWallet`          |
| `create_payment_checkout(body, currency)` | `POST /api/payments/checkout`                   | `PaymentCheckoutResponse` |
| `get_payment_by_external_reference(ref)`  | `GET /api/payments/by-external-reference/{ref}` | deposit summary           |

Include `externalReference` in checkout / delivery bodies for idempotent reconciliation.

### FX

| Method                               | HTTP                     | Returns                   |
| ------------------------------------ | ------------------------ | ------------------------- |
| `get_exchange_rate(from, to)`        | `GET /api/exchange-rate` | `ExchangeRateResponse`    |
| `convert_currency(amount, from, to)` | `GET /api/convert`       | `ConvertCurrencyResponse` |

Request bodies for create/pricing/route use `serde_json::Value` or `json!()` macros.

---

## Webhooks

Crate-level functions:

| Function                                                | Returns                           |
| ------------------------------------------------------- | --------------------------------- |
| `verify_signature(raw_body, signature_header, api_key)` | `bool`                            |
| `parse_webhook(raw_body)`                               | `WebhookEnvelope { event, data }` |

```rust
use waysdrop::{parse_webhook, verify_signature};

assert!(verify_signature(raw_body, &sig, &api_key));
let envelope = parse_webhook(raw_body).expect("valid json");
```

### Webhooks v2

An endpoint sends one of two formats. **v2** endpoints (managed under `/v2/webhooks/*`) carry a `Waysdrop-Signature` header and are verified with `verify_webhook_v2` / `construct_webhook_event_v2`. **Legacy** endpoints carry `x-waysdrop-signature` and use `verify_signature` (above, unchanged). **Always verify the raw request body**: re-serializing JSON breaks the signature.

| Function                                                           | Returns                                                                      |
| ------------------------------------------------------------------ | ---------------------------------------------------------------------------- |
| `verify_webhook_v2(raw_body, header, secrets, opts)`               | `Ok(())` only if a signature matches and `t` is fresh, else `WebhookSignatureError` |
| `construct_webhook_event_v2(raw_body, header, secrets, opts)`      | The same check, then the parsed `WebhookEventV2`                             |

Header: `Waysdrop-Signature: t=<unix seconds>,v1=<hex>[,v1=<hex>]`, where each `v1` is lowercase hex `HMAC-SHA256(key = your endpoint secret "whsec_…", message = t + "." + rawBody)`. The timestamp is inside the MAC, so a captured request cannot be replayed once it is older than the tolerance (default 300 s either way: `VerifyWebhookV2Options { tolerance_seconds, now }`; `now` is unix **seconds**, for tests).

**Secret rotation.** After a rotate, Waysdrop signs with the new and the previous secret (one `v1` each) until the previous one expires. Pass both during the window: `&[current, previous]`. Empty entries are skipped.

`WebhookSignatureError.reason` is a `WebhookSignatureErrorReason`, in the order the checks run: `MissingHeader`, `NoSecrets`, `MalformedHeader`, `TimestampOutOfTolerance`, `SignatureMismatch`, `InvalidJson` (only from `construct_webhook_event_v2`); `reason.as_str()` gives `MISSING_HEADER` and so on. Messages never include the body, the header or a secret. Every secret is compared with every signature in constant time.

```rust
use waysdrop::{construct_webhook_event_v2, VerifyWebhookV2Options};

// `raw_body: &[u8]` is the exact bytes received; `header` is the Waysdrop-Signature value.
match construct_webhook_event_v2(
    raw_body,
    header,
    &[current_secret.as_str(), previous_secret.as_str()],
    VerifyWebhookV2Options::default(),
) {
    Ok(event) => {
        // Delivery is at least once: skip an event.id you already handled.
        match event.event_type.as_str() {
            "delivery.collected" => { /* event.data["object"] */ }
            _ => { /* new types are added over time */ }
        }
    }
    Err(err) => return respond_400(err.reason.as_str()),
}
```

---

## Types

Exported from the crate root: `AccountSummary`, `PricingResponse`, `DeliveryDetail`, `WebhookEnvelope`, etc. See `src/types.rs`.

---

## OAuth (Sign in with Waysdrop)

Module `waysdrop::oauth`. Client IDs: `wdo_live_<32 hex>` / `wdo_staging_<32 hex>`.

| Method                                                 | Description          |
| ------------------------------------------------------ | -------------------- |
| `OAuthClient::get_discovery()`                         | OpenID configuration |
| `OAuthClient::build_authorize_url(scope, state, pkce)` | Authorization URL    |
| `OAuthClient::exchange_code(code, code_verifier)`      | Code → tokens        |
| `OAuthClient::refresh_token(refresh_token)`            | Refresh access token |
| `OAuthClient::revoke_token(token)`                     | Revoke token         |
| `OAuthClient::get_user_info(access_token)`             | User profile         |

PKCE: `generate_pkce_pair()`, `generate_code_verifier()`, `generate_code_challenge()`.

```rust
use waysdrop::oauth::{OAuthClient, OAuthClientOptions, generate_pkce_pair};

let mut oauth = OAuthClient::new(OAuthClientOptions {
    client_id: "wdo_staging_…".into(),
    client_secret: Some("wdos_…".into()), // confidential apps only
    redirect_uri: "https://example.com/oauth/callback".into(),
    issuer: None,
    timeout_ms: None,
})?;

let pkce = generate_pkce_pair();
let authorize_url = oauth.build_authorize_url(
    Some("openid profile email"),
    Some("csrf"),
    Some(&pkce),
);
// Redirect → on callback:
let tokens = oauth.exchange_code(&code, Some(&pkce.code_verifier)).await?;
let user = oauth.get_user_info(&tokens.access_token).await?;
```

OAuth responses are raw JSON. Errors are `OAuthError`.

See [OAuth docs](https://docs.waysdrop.com/get-started/oauth).

---

## License

MIT
