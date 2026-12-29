# waysdrop (Rust crate)

Official Waysdrop SDK for Rust (async, Tokio).

Partner API (`/api/*`), webhook helpers, and **OAuth** (Sign in with Waysdrop) in module `waysdrop::oauth`.

Run a courier company? See [Courier API](#courier-api-run-a-courier-company): module `waysdrop::courier`, with its own client and key.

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

Errors are `WaysdropError`. `Api` carries `message`, `status_code`, `details`, `quota` and `path`; `code()`, `field()`, `reason()`, `errors()`, `next_step()`, `correlation_id()` and `retry_after_seconds()` read from it (see [When a Partner API call fails](#when-a-partner-api-call-fails)). `RECIPIENT_PHONE_REQUIRED` stays an `Api` error: read it with `recipient_phone_required()`.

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

`MULTI_STOP_ERROR_STATUS` lists the multi-stop codes with their status. New codes can appear: fall back on `status_code`. `WaysdropError::InvalidInput` is for input refused before any request (a malformed idempotency key, a bad amount or currency).

### When a Partner API call fails

```rust
if let Err(err) = client.get_account().await {
    for problem in err.errors() {
        eprintln!("{}: {}", problem.field, problem.message);
    }
    eprintln!("{:?} {err}", err.code());
    eprintln!("next: {:?}, call id: {:?}", err.next_step(), err.correlation_id());
}
```

`COMMON_ERROR_STATUS` has the codes any `/api/*` call can return, `STOREFRONT_ERROR_STATUS` those of the Storefront API `DELIVERY_REQUEST_ERROR_STATUS` the two only `create_delivery_request` returns, `PAYMENT_ERROR_STATUS` those of `create_payment_checkout`, `CANCEL_DELIVERY_ERROR_STATUS` and `COLLECTION_LINK_ERROR_STATUS` those of cancelling and of the collection link, and `WEBHOOK_ERROR_STATUS` those of `client.webhooks()`. On `client.webhooks()` a refused key has the general code `UNAUTHENTICATED` or `FORBIDDEN`, and `err.reason()` has the exact one, such as `API_KEY_EXPIRED`. `PRICING_UNAVAILABLE` is 422 on a delivery or a return quote (sending it again does not help) and 503 on the Storefront (try again in a moment): read the status from the error.

| Status | `err.code()` | What to do |
| --- | --- | --- |
| 400 | `VALIDATION_FAILED` | Fix the fields in `err.errors()`. It is empty when no single field is wrong, such as a body that is not JSON: read the message. |
| 401, 403 | `API_KEY_...`, `SECRET_KEY_IN_BROWSER` | The key is missing, wrong, expired, switched off or not allowed here. `err.next_step()` says what to do. |
| 402 | `API_BILLING_UNPAID` | Top up your merchant wallet. |
| 403 | `API_KEY_STORE_SUSPENDED` | Waysdrop suspended a store of your account. Contact support. The same key works again when the suspension ends. |
| 409 | `IDEMPOTENCY_KEY_REUSED` | This key was used with another body. Nothing was done. To retry, send the first body again; for something new, use a new key. |
| 422 | `PAYMENT_UNAVAILABLE` | We can't open a payment page for this amount or country. Nothing was created or charged. |
| 413, 415 | `PAYLOAD_TOO_LARGE`, `UNSUPPORTED_MEDIA_TYPE` | Change the request. Sending it again does not help. |
| 429 | `RATE_LIMITED`, `QUOTA_EXCEEDED`, and the Storefront's limits | Wait `err.retry_after_seconds()`. Only a `PRICE_OFFER_LIMIT` with `details.limit` `TOO_MANY_LIVE` has none: an open offer must be answered or withdrawn first. |
| 503 | `MAINTENANCE` | Nothing was done. Send it again after `err.retry_after_seconds()`, with the same idempotency key. |
| 503 | `SERVICE_BUSY` | The problem is on our side. Keep the key and the shopper token, and try again after `err.retry_after_seconds()`, with the same idempotency key. |

The SDK sends nothing again by itself. `next_step()` is for you and your team: don't show it to shoppers. Log `correlation_id()`, and send it to Waysdrop support when you need help. An answer that is not JSON (a proxy's error page) or a redirect is an `Api` error too, with its status and no code.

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

#### Photos of a package

| Method                 | HTTP                                  | Returns                |
| ---------------------- | ------------------------------------- | ---------------------- |
| `upload_images(files)` | `POST /file/bulk-upload?use=delivery` | `UploadImagesResponse` |

Upload the photo first, then save its address on the package:

```rust
use std::path::Path;
use serde_json::json;
use waysdrop::ImageFile;

let uploaded = client.upload_images(vec![ImageFile::path(Path::new("shoes.jpg"))]).await?;
let Some(image) = &uploaded.urls[0].url else {
    panic!("the photo was not saved: send it again");
};

client
    .create_or_update_package(
        json!({
            "name": "Shoes", "quantity": 1, "weight": {"value": "1.2", "unit": "kg"},
            "image": image, // within 24 hours of the upload
        }),
        None,
    )
    .await?;
```

- **What you can send:** 1 to 7 images of up to 9 MB each, as JPG, PNG, WebP, GIF or AVIF. An image is `ImageFile::bytes`, `ImageFile::path` (a `Path`, never a plain text) or `ImageFile::reader` (an `AsyncRead`). Needs the `async` feature (on by default).
- **iPhone photos** are often HEIC files, which are not accepted. Turn them into a JPG or PNG first.
- **A wrong file is refused before anything is sent**, with `WaysdropError::InvalidInput` that says which one and why. The API checks again, and answers with status 400, 413 or 415.
- **`urls` has one entry per image, in your order.** One that could not be saved has `error` `UPLOAD_FAILED` and no `url`: send that one again.
- **Photos are private.** An address opens for 15 to 30 minutes, so don't save it to show later.
- Each upload is one billed call, however many images it has. Seven large photos can take longer than 30 seconds to send: give the client a longer `timeout`.

### Deliveries

| Method                                             | HTTP                           | Returns                  |
| -------------------------------------------------- | ------------------------------ | ------------------------ |
| `create_delivery_request(body, currency)`          | `POST /api/request`            | `CreateDeliveryResponse` |
| `create_delivery_request_with_key(body, idempotency_key, currency)` | `POST /api/request` | `CreateDeliveryResponse` |
| `cancel_delivery_request(delivery_id)`             | `POST /api/request/:id/cancel` | `CancelDeliveryResponse` |
| `list_deliveries(params: HashMap<String, String>)` | `GET /api/deliveries`          | `ListDeliveriesResponse` |
| `get_delivery(delivery_id, currency)`              | `GET /api/deliveries/:id`      | `DeliveryDetail`         |
| `resend_collection_link(delivery_id)`              | `POST /api/deliveries/:id/collection-link` | `ResendCollectionLinkResponse` |

To make a retry of a create safe, use `create_delivery_request_with_key` with a new key for each delivery, and the same key with the same body on every retry of it. You then get the first delivery back and are charged once. The same key with another body is a 409 `IDEMPOTENCY_KEY_REUSED`: nothing is created or charged. Without a key, every call creates a delivery.

`resend_collection_link` sends the pickup contact a new link to confirm the courier's code (1 a minute, 5 a day per pickup). Its codes are in `COLLECTION_LINK_ERROR_STATUS`.

A new delivery's answer has `engine` (`V2`), `payment` (your part: `status`, `method`, `due`, `debits`) and `quote.total` (the whole fee). All three are `None` when `externalReference` matched an older delivery.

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

// 3. Book it within 15 minutes. One idempotency key per booking: send the same key and the same body on every retry.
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

- **Idempotency key:** the same key with another body is a 409 `IDEMPOTENCY_KEY_REUSED`, and nothing is booked. Use a new key for a new booking.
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
| `shoppers().sign_out(store_id, &token)` | `POST .../shoppers/sign-out` | `StorefrontSignedOut` |
| `orders().quote(store_id, &body, Option<&token>)` | `POST .../quote` | `StorefrontBagQuote` |
| `orders().create(store_id, &body, &token, idempotency_key)` | `POST .../orders` | `StorefrontOrderPlaced` |
| `orders().get(store_id, order_id, Option<&token>)` | `GET .../orders/{orderId}` | `StorefrontOrder` |
| `orders().list(store_id, params)` | `GET .../orders` | `StorefrontPage<StorefrontOrderListItem>` |
| `price_offers().bounds(store_id, &item, &token)` | `GET .../price-offers/bounds` | `StorefrontPriceOfferBounds` |
| `price_offers().make(store_id, &body, &token, idempotency_key)` | `POST .../price-offers` | `StorefrontPriceOffer` |
| `price_offers().list(store_id, page, &token)` | `GET .../price-offers` | `StorefrontPage<StorefrontPriceOffer>` |
| `price_offers().get(store_id, offer_id, &token)` | `GET .../price-offers/{offerId}` | `StorefrontPriceOffer` |
| `price_offers().accept` / `counter` / `decline` / `withdraw` | `POST .../price-offers/{offerId}/...` | `StorefrontPriceOffer` |
| `returns().get(store_id, order_id, &token)` | `GET .../orders/{orderId}/return` | `StorefrontReturn` |
| `returns().quote(store_id, order_id, &body, &token)` | `POST .../orders/{orderId}/return/quote` | `StorefrontReturnQuote` |
| `returns().book(store_id, order_id, &body, &token, idempotency_key)` | `POST .../orders/{orderId}/return` | `StorefrontReturn` |

A product's `condition` is `NEW`, `USED`, or `None` when the store has not said. In `catalogue().sync_products`, leave `condition` `None` to keep it, or send `StorefrontSyncCondition::Clear` to clear it.

A store that is suspended, inactive or switched off answers `403 STORE_NOT_TRADING` (`err.code() == Some("STORE_NOT_TRADING")`). These calls still work: `list_stores`, `me`, `sign_out`, `orders().get`, `orders().list`, returns, and reading price offers.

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

**Sign-in.** A shopper token ends 30 minutes after its last use (`expires_at`), and at the latest 2 hours after sign-in (`session_ends_at`). It never changes. On staging the code is always `000000`. When the shopper signs out of your site, end the token:

```rust
match sf.shoppers().sign_out(store, token).await {
    Ok(_) => {}
    // It had ended already.
    Err(e) if e.code() == Some("SHOPPER_TOKEN_INVALID") => {}
    // Anything else: the token may still work, so send the sign-out again.
    Err(e) => return Err(e),
}
```

**Orders you missed.** Webhooks tell you when an order changes. If your server was down, ask for what changed since your last good read:

```rust
use std::time::Duration;

// A minute back, so nothing is missed. Keep the same value on every page.
let since = last_read_at - Duration::from_secs(60);
let mut params = ListStorefrontOrdersParams {
    updated_since: Some(since.into()), // a SystemTime, or ISO 8601 text with a zone
    limit: Some(50),
    cursor: None,
};
loop {
    let page = sf.orders().list(store, Some(&params)).await?;
    for order in &page.items {
        // An order can come twice: save by order id.
        save(&order.summary.order_id, order);
    }
    params.cursor = page.page.next_cursor;
    if params.cursor.is_none() {
        break;
    }
}
```

It lists the orders of the store and its branches placed with any of your account's API keys, newest first, with nothing about the shopper.

**Match the payment.** `orders().create` gives a `checkout_id` and a `payment_reference`. Save them: the shopper comes back to your `return_url` with `?ref=<payment reference>`, and orders carry both. Coming back is not proof of payment: read the order.

**Sell from a branch.** A product's own ids sell from the main store. To sell from a branch, quote and order with the ids of its stock row:

```rust
let stock = sf.stock().list(store, branch, None).await?;
let row = stock.items.iter().find(|r| r.sku.as_deref() == Some("BX-M-BLK") && r.stock_state != "SOLD_OUT");
let item = row.and_then(|r| match (&r.branch_variant_id, &r.branch_product_id) {
    (Some(variant), _) => Some(StorefrontBagItem::variant(variant, 1)),
    (None, Some(product)) => Some(StorefrontBagItem::product(product, 1)),
    (None, None) => None,
});
```

- **One thing per request shape:** a stock row is built with `StorefrontStockRow::by_sku`, `by_variant_id` or `by_product_id` (exactly one identifier); a bag item is `StorefrontBagItem::variant` (with an optional `with_product_id`) or `::product`; a delivery is `StorefrontDelivery::Now` (no date or slot), `::Scheduled` (needs `date` and `slot`) or `::Pickup` (`branch_id` and `notes` only); a sign-in contact is `StorefrontContact::Phone` or `::Email`. Invalid combinations cannot be written.
- **Open enums:** what the server sends back (`status`, `stock_state`, error codes, ...) is a `String`, so a value the SDK does not know yet never fails a decode. Request enums (`StorefrontReturnReason`, `StorefrontDeliverySpeed`, `StorefrontSyncStatus`) are closed.
- **Row results are not errors:** `stock().set()` and `catalogue().sync_products()` answer 200 even when rows fail; read each row's `status` and `error`.
- **Errors:** `STOREFRONT_ERROR_STATUS` maps each `details.code` to its HTTP status; `err.code()` reads it. On a 429 (such as `LOGIN_RATE_LIMITED` or `QUOTE_RATE_LIMITED`) wait `err.retry_after_seconds()`. See [When a Partner API call fails](#when-a-partner-api-call-fails).
- **Webhooks (v2):** `STOREFRONT_WEBHOOK_EVENT_TYPES` (`product.updated`, `product.deleted`, `inventory.updated`, `offer.updated`, `store.updated`, `price_offer.updated`). After you verify the signature of the raw body, `parse_storefront_webhook_event(raw)` decodes the typed `StorefrontWebhookEvent` (match on `payload`), and `is_storefront_webhook_event(&value, Some("inventory.updated"))` checks the type of an already decoded event (a type check only). An `inventory.updated` id is `<branchId>:<item id>`, not a UUID. On `store.updated`, read every list in `reload` again.

### Wallet & payments

| Method                                    | HTTP                                            | Returns                   |
| ----------------------------------------- | ----------------------------------------------- | ------------------------- |
| `get_wallet(currency)`                    | `GET /api/wallet`                               | `MerchantWallet`          |
| `create_payment_checkout(body, currency)` | `POST /api/payments/checkout`                   | `PaymentCheckoutResponse` |
| `get_payment_by_external_reference(ref)`  | `GET /api/payments/by-external-reference/{ref}` | deposit summary           |

Include `externalReference` in checkout / delivery bodies for idempotent reconciliation.

Leave `callbackUrl` out: only Waysdrop's own pages are accepted there. After paying, the payer sees Waysdrop's own "paid" page.

Two errors to expect, both 422, and nothing was charged: `PAYMENT_UNAVAILABLE` (we can't open a payment page for this amount or country) and `TOP_UP_OVER_MAXIMUM` (too much for one payment: `details.maximum` has the most you can ask for).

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

### Set up webhooks

A webhook is a message Waysdrop sends to your server when something happens, such as a delivery being collected. An **endpoint** is the address of yours it goes to. Set them up here or in the dashboard. Secret key only; none of these calls is billed.

| Method (on `client.webhooks()`)          | HTTP                                             | Returns                  |
| ---------------------------------------- | ------------------------------------------------ | ------------------------ |
| `list_event_types()`                     | `GET /v2/webhooks/event-types`                   | `WebhookEventCatalogue`  |
| `create_endpoint(&body)`                 | `POST /v2/webhooks/endpoints`                    | `WebhookEndpointCreated` |
| `list_endpoints()`                       | `GET /v2/webhooks/endpoints`                     | `WebhookEndpointList`    |
| `get_endpoint(endpoint_id)`              | `GET /v2/webhooks/endpoints/{id}`                | `WebhookEndpoint`        |
| `update_endpoint(endpoint_id, &body)`    | `PATCH /v2/webhooks/endpoints/{id}`              | `WebhookEndpointUpdated` |
| `delete_endpoint(endpoint_id)`           | `DELETE /v2/webhooks/endpoints/{id}`             | `WebhookEndpointDeleted` |
| `rotate_secret(endpoint_id, expires_in_seconds)` | `POST /v2/webhooks/endpoints/{id}/secret/rotate` | `WebhookSecretRotated` |
| `ping(endpoint_id)`                      | `POST /v2/webhooks/endpoints/{id}/ping`          | `WebhookPingSent`        |
| `list_deliveries(endpoint_id, params)`   | `GET /v2/webhooks/endpoints/{id}/deliveries`     | `WebhookDeliveryPage`    |
| `replay(endpoint_id, &body)`             | `POST /v2/webhooks/endpoints/{id}/replay`        | `WebhookReplayQueued`    |
| `get_delivery(delivery_id)`              | `GET /v2/webhooks/deliveries/{id}`               | `WebhookDeliveryDetail`  |
| `resend_delivery(delivery_id)`           | `POST /v2/webhooks/deliveries/{id}/resend`       | `WebhookDelivery`        |

```rust
use waysdrop::CreateWebhookEndpoint;

// 1. Add your address. Save the secret now: it is never shown again.
let mut body = CreateWebhookEndpoint::new(
    "https://shop.example/webhooks/waysdrop",
    ["delivery.collected", "delivery.delivered"], // or ["*"] for everything
);
body.description = Some("Order updates".into());
let created = client.webhooks().create_endpoint(&body).await?;
save_secret(created.secret.expose()); // your own function

// 2. Send a test event, and see how it went.
let ping = client.webhooks().ping(&created.endpoint.id).await?;
let delivery = client.webhooks().get_delivery(&ping.delivery_id).await?.delivery;
println!("{} {:?} {:?}", delivery.status, delivery.response_status, delivery.error_code); // "pending" for the first moments
```

`create_endpoint` is not safe to repeat: every call makes an endpoint. When an answer got lost, look in `list_endpoints` first. An account can have 16.

**Your server was down?** Send the events of that time again, up to 28 days back and 7 days per call:

```rust
use std::time::{Duration, SystemTime};
use waysdrop::{ReplayWebhooks, WebhookReplayScope};

let to = SystemTime::now();
let mut body = ReplayWebhooks::new(to - Duration::from_secs(24 * 60 * 60), to);
body.scope = Some(WebhookReplayScope::Undelivered);
loop {
    let queued = client.webhooks().replay(endpoint_id, &body).await?;
    match queued.next_from {
        Some(next) => body.from = next.into(), // there is more
        None => break,
    }
}
```

`WebhookReplayScope::Undelivered` sends only what your address never accepted. Your server can still get an event twice: skip an event id you already handled.

**An endpoint can switch itself off:** when your address answers 410, or accepts nothing for 3 days. `disabled_reason` says why. Switch it on with `update_endpoint` and `status: Some(WebhookEndpointStatus::Enabled)`, then replay what you missed.

**Errors.** `WEBHOOK_ERROR_STATUS` lists them. When the key is refused, `err.code()` is a general `UNAUTHENTICATED` or `FORBIDDEN`, and `err.reason()` has the exact one, such as `API_KEY_EXPIRED`:

```rust
use waysdrop::CreateWebhookEndpoint;

let body = CreateWebhookEndpoint::new("http://shop.example/hook", ["*"]);
if let Err(err) = client.webhooks().create_endpoint(&body).await {
    if err.code() == Some("WEBHOOK_URL_INVALID") {
        eprintln!("{:?}", err.reason()); // Some("NOT_HTTPS")
    }
}
```

### Webhooks v2

An endpoint sends one of two formats. **v2** endpoints (all new ones) carry a `Waysdrop-Signature` header and are verified with `verify_webhook_v2` / `construct_webhook_event_v2`. **Legacy** endpoints carry `x-waysdrop-signature` and use `verify_signature` (above, unchanged). **Always verify the raw request body**: re-serializing JSON breaks the signature.

| Function                                                           | Returns                                                                      |
| ------------------------------------------------------------------ | ---------------------------------------------------------------------------- |
| `verify_webhook_v2(raw_body, header, secrets, opts)`               | `Ok(())` only if a signature matches and `t` is fresh, else `WebhookSignatureError` |
| `construct_webhook_event_v2(raw_body, header, secrets, opts)`      | The same check, then the parsed `WebhookEventV2`                             |

Header: `Waysdrop-Signature: t=<unix seconds>,v1=<hex>[,v1=<hex>]`, where each `v1` is lowercase hex `HMAC-SHA256(key = your endpoint secret "whsec_…", message = t + "." + rawBody)`. The timestamp is inside the MAC, so a captured request cannot be replayed once it is older than the tolerance (default 300 s either way: `VerifyWebhookV2Options { tolerance_seconds, now }`; `now` is unix **seconds**, for tests).

**Secret rotation.** After a rotate (`client.webhooks().rotate_secret`), Waysdrop signs with the new and the previous secret (one `v1` each) until the previous one expires. Pass both during the window: `&[current, previous]`. Empty entries are skipped.

On `order.*` and `payment.*`, `total` and the other amounts are in US dollars. What the shopper pays is in `charge`, in their currency. An `order.*` object also has `checkoutId` and `paymentReference`.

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

## Courier API (run a courier company)

For companies whose riders deliver on Waysdrop: get job requests, accept them, choose the rider, finish each stop. It is its own module, `waysdrop::courier`, with its own client and its own key. Nothing here uses the Partner API client. It needs the `async` feature, which is on by default.

```rust,no_run
use waysdrop::courier::{CourierClient, CourierError};

async fn hello() -> Result<(), CourierError> {
    let key = std::env::var("WAYSDROP_COURIER_KEY").unwrap_or_default();
    let courier = CourierClient::new(key)?;

    let account = courier.get_courier_account().await?;
    println!("{}, live: {}", account.company.name, account.livemode);
    Ok(())
}
```

The company's owner makes the key on the courier website, under **API**. **The key decides everything:** `wsc_test_…` works with practice jobs, `wsc_live_…` with real ones. Going live means changing the key, nothing else. Keep it on your server. The client never prints it.

| Setting       | Default                    | Meaning                                                                        |
| ------------- | -------------------------- | ------------------------------------------------------------------------------ |
| the key       | required                   | Your courier key                                                               |
| `timeout`     | 30 seconds                 | How long one try may take                                                      |
| `max_retries` | `2`                        | How often a call is sent again, when that is safe (see the retries table below) |
| `base_url`    | `https://api.waysdrop.com` | Another address, for example your own test server                              |

`CourierClient::new(key)` takes the defaults. To change one: `CourierClient::new(CourierClientOptions::new(key).max_retries(0))`.

### One rule for every method

A method has the name of the API's operation (in snake case), and takes: **the ids in the path, then the body or the filters.** So when a guide or an error says "use `getPickupCode`", the method is `get_pickup_code`. It returns a call: add options, then `.await` it for the answer's `data`. Your editor shows what each method and field means.

| Work     | Methods                                                                                                                              |
| -------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| Your key | `get_courier_account`                                                                                                                |
| Jobs     | `list_job_requests`, `accept_job`, `decline_job`, `assign_job`, `list_jobs`, `get_job`                                               |
| Stops    | `start_stop`, `arrive_at_stop`, `get_pickup_code`, `upload_proof`, `complete_stop`, `fail_stop`                                      |
| Riders   | `list_riders`, `invite_rider`, `get_rider`, `update_rider`, `remove_rider`, `send_rider_locations`                                   |
| Vehicles | `list_vehicle_types`, `upload_vehicle_photo`, `add_vehicle`, `list_vehicles`, `get_vehicle`, `update_vehicle`, `remove_vehicle`      |
| Practice | `create_practice_job`, `play_practice_event`, `list_practice_events`                                                                 |

Options, on every call: `.timeout(..)` and `.correlation_id(..)` (your own id for the call). Writes also take `.idempotency_key(..)`. To stop a call, drop its future (for example with `tokio::time::timeout` or `tokio::select!`): that also ends the waits between tries.

Request bodies and filters are built with `new(..)` (what the API requires) and one method for each optional field, so a new optional field never breaks your code. Money is text in the smallest unit (`amount_minor`), never a float.

### Run a practice job

With a test key you can do the whole flow alone. Nobody is rung and no money moves.

```rust,no_run
use waysdrop::courier::*;

async fn practice(courier: &CourierClient) -> Result<(), CourierError> {
    let job_id = courier
        .create_practice_job(CreatePracticeJobRequest::new(PracticeScenario::Simple))
        .await?
        .job_id;

    // The request, with the riders who can take it.
    let answer = courier.get_job(&job_id).await?;
    let Some(offer) = answer.as_request().and_then(|request| request.offers.first()) else {
        return Ok(()); // already accepted, or nobody can take it
    };
    let rider_id = offer.rider_id.clone();
    courier.accept_job(&job_id, AcceptJobRequest::new(&rider_id)).await?;

    // Now it is a job, with addresses, and `next_stop_id` to work on.
    let answer = courier.get_job(&job_id).await?;
    if let Some(job) = answer.as_job() {
        if let (Some(stop_id), Some(practice)) = (&job.next_stop_id, &job.practice) {
            let location = RiderLocation::from(&practice.stand_here);
            courier
                .arrive_at_stop(stop_id, ArriveAtStopRequest::new(&rider_id, location))
                .await?;
        }
    }
    Ok(())
}
```

[`examples/courier_practice_job.rs`](https://github.com/WaysdropHQ/waysdrop-rust-sdk/blob/main/examples/courier_practice_job.rs) goes on to the end: the pickup code, every drop-off, and the events your system would get. Run it with `cargo run --example courier_practice_job`, with your test key in `WAYSDROP_COURIER_KEY`.

### Lists

A list can be read in two ways:

```rust,no_run
use waysdrop::courier::{CourierClient, CourierError, JobState, ListJobsQuery};

async fn lists(courier: &CourierClient) -> Result<(), CourierError> {
    // Every item. The next page is fetched when you get there.
    let mut jobs = courier.list_jobs(ListJobsQuery::default().state(JobState::Past)).items();
    while let Some(job) = jobs.next().await {
        let job = job?;
        println!("{} {}", job.id, job.status);
    }

    // One page.
    let page = courier.list_jobs(ListJobsQuery::default().limit(50)).await?;
    let next = page.page.next_cursor; // None on the last page
    Ok(())
}
```

Pass `None` for no filters: `courier.list_riders(None)`.

### Photos

A `CourierFile` is bytes (`CourierFile::bytes`), a stream (`CourierFile::reader`, any tokio `AsyncRead`) or a path (`CourierFile::path`). JPG, PNG, WebP or AVIF, up to 9 MB. The file's own name is not sent.

```rust,no_run
use waysdrop::courier::*;

async fn hand_over(
    courier: &CourierClient,
    rider_id: &str,
    stop_id: &str,
    location: RiderLocation,
    code: &str,
) -> Result<(), CourierError> {
    let photo = CourierFile::path(std::path::Path::new("handover.jpg"));
    let proof = courier
        .upload_proof(UploadProofRequest::new(rider_id, stop_id, ProofKind::Photo, photo))
        .await?;
    let done = CompleteStopRequest::new(rider_id, location).code(code).proof_ids([proof.id]);
    courier.complete_stop(stop_id, done).await?;
    Ok(())
}
```

A plain string is not a file, on purpose: a path that comes from someone else could read any file on your server.

### Retries and idempotency

Every write is sent with an `Idempotency-Key`, so Waysdrop never does it twice. The client makes one for each call and uses the same one when it tries again.

| What happened                                                           | Sent again?                                                                      |
| ----------------------------------------------------------------------- | -------------------------------------------------------------------------------- |
| No connection, or no answer in time                                     | Yes                                                                              |
| `429`, or `SERVICE_BUSY`                                                | Yes                                                                              |
| `INTERNAL_ERROR`, or a `500`, `502`, `503` or `504` from a proxy        | Yes                                                                              |
| `IDEMPOTENCY_REQUEST_IN_PROGRESS`: the first try is still being handled | Yes                                                                              |
| Anything else                                                           | No. That includes `CODE_UNAVAILABLE`: the receiver has a new code, so ask for it |

The wait is `Retry-After` (or half a second), doubled each time, at most a minute, plus a random part of a second. If `Retry-After` is over a minute, you get the error at once.

To be able to repeat an action after your program restarts, or after you stopped the call, make the key yourself and save it first:

```rust,no_run
use waysdrop::courier::{AcceptJobRequest, CourierClient, CourierError};

async fn accept(
    courier: &CourierClient,
    job_id: &str,
    rider_id: &str,
    saved_key: &str, // for example a UUID you saved with the action
) -> Result<(), CourierError> {
    courier
        .accept_job(job_id, AcceptJobRequest::new(rider_id))
        .idempotency_key(saved_key)
        .await?;
    Ok(())
}
```

A failed write has the key it used in `idempotency_key`. When a call still fails after its retries, send the same call with that key later.

`send_rider_locations` has no key: sending a position twice does no harm. Send `captured_at`, so a late one is not taken for a new one.

### When a call fails

Every failure is a `CourierError`. Match on `code`, never on `message`:

```rust,no_run
use waysdrop::courier::{CompleteStopRequest, CourierClient, CourierError, CourierErrorCode};

async fn complete(courier: &CourierClient, stop_id: &str, body: CompleteStopRequest) {
    match courier.complete_stop(stop_id, body).await {
        Ok(result) => println!("next stop: {:?}", result.job.next_stop_id),
        Err(CourierError::Failed(failure)) if failure.code == CourierErrorCode::CodeInvalid => {
            println!("wrong code, tries left: {:?}", failure.details.attempts_left());
        }
        Err(CourierError::Failed(failure)) => {
            eprintln!("{} {} {:?}", failure.code, failure.next_step, failure.correlation_id);
        }
        // Nothing was sent: an argument is wrong.
        Err(error) => eprintln!("{error}"),
    }
}
```

| Field                 | Meaning                                                                             |
| --------------------- | ----------------------------------------------------------------------------------- |
| `code`                | The stable name. `COURIER_ERRORS` lists them all, with what each means              |
| `message`             | What went wrong, for people                                                         |
| `next_step`           | What to do now                                                                      |
| `status_code`         | The HTTP status. `None` when there was no answer                                    |
| `details`             | More for your code, such as `errors()` (each wrong field) or `attempts_left()`      |
| `correlation_id`      | The id of this call. Log it, and send it to support                                 |
| `retry_after_seconds` | How long to wait, when Waysdrop said so                                             |
| `idempotency_key`     | The key of this write, to send the same action again                                |
| `operation`           | The method you called                                                               |

Three codes come from the SDK itself: `CONNECTION_FAILED`, `REQUEST_TIMED_OUT` and `UNEXPECTED_RESPONSE` (something else answered, such as a proxy). A mistake in the call, such as an empty id, is `CourierError::InvalidArgument`, and nothing is sent. An error never contains your key.

**New values can appear.** A newer API can send a state, code or event this version does not know. Enums you receive have `Unknown(String)`, so always have a `_` arm.

### Webhooks

`construct_courier_event` checks the signature and gives you the event. It needs no API key. Give it the body's bytes exactly as they arrived, not parsed JSON. Anybody can post to your address, so have your server stop reading a body at 1 MB.

```rust,no_run
use waysdrop::courier::{construct_courier_event, CourierEventObject, VerifyWebhookV2Options};

/// Returns the status to answer with. `signature` is the `Waysdrop-Signature` header.
fn receive(raw_body: &[u8], signature: Option<&str>, secret: &str, old_secret: &str) -> u16 {
    // `old_secret` only while you replace the secret; empty otherwise.
    let secrets = [secret, old_secret];
    let options = VerifyWebhookV2Options::default();
    let Ok(event) = construct_courier_event(raw_body, signature, &secrets, options) else {
        return 400;
    };
    // Save `event.id` first: the same event can come twice.
    match &event.data.object {
        CourierEventObject::JobRequested(job) => println!("offer {} to riders", job.id),
        CourierEventObject::JobCancelled(job) => println!("stop work on {}", job.id),
        _ => {} // the other types, `ping`, or a type from a newer API: nothing to do
    }
    200 // within 10 seconds, then do the work
}
```

There are ten typed events (`COURIER_EVENT_TYPES`), `ping` included, and `event.data.object` has that type's fields. Events carry ids and states, never customer details: read the job with `get_job` and work with that. A message more than 5 minutes old is refused.

The test button on the courier website sends `ping`. It is not about a job, and from a live address its `livemode` is `true`: answer 2xx and do nothing else. A type this version does not know still comes through, as `CourierEventObject::Unknown`.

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

See [OAuth docs](https://www.waysdrop.com/doc/get-started/oauth) (for partners: sign in with your Waysdrop account and ask for access).

---

## License

MIT
