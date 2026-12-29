# Changelog

## Unreleased

Nothing you wrote for 2.6.0 has to change.

- **Who brings a delivery.** `delivery.*` webhooks have a new field, `method`: `courier`, `warehouse`, `store`, or null (a store order not accepted yet, one the shopper collects, or one from before the field). With `store`, the store brings the order itself: `courier` is null and `delivery.assigned` is not sent. New values can be added, so keep a default branch. Constants: `waysdrop::delivery_method::{COURIER, WAREHOUSE, STORE}`, for `event.data["object"]["method"]`. No struct changed.

## 2.6.0 (API 3.1.0) - 2026-12-29

- **Some structs got new fields.** If your code only reads them, nothing changes. If it builds one by hand (in a test or a mock), add the new fields; if it takes one apart field by field, add `..`. They are `StorefrontProduct`, `StorefrontSyncProduct`, `PaymentCheckoutResponse` and `DisplayMoneyLocal`.
- **Set up webhooks from code.** `client.webhooks()`: `list_event_types`, `create_endpoint`, `list_endpoints`, `get_endpoint`, `update_endpoint`, `delete_endpoint`, `rotate_secret`, `ping`, `list_deliveries`, `get_delivery`, `resend_delivery` and `replay`. Choose which address of yours gets which events, see what was sent, and send it again up to 28 days back. Secret key only; none of it is billed. `Debug` never shows the signing secret (`WebhookSecret`).
- **Upload package photos.** `client.upload_images(files)` takes 1 to 7 images (`ImageFile::bytes`, `::path` or `::reader`) and gives back an address for each, to use as a package's `image`. A file over 9 MB, a HEIC photo, or a file that is not an image is `WaysdropError::InvalidInput`, and nothing is sent. It needs the `async` feature (on by default).
- **An idempotency key used again with another body is refused.** The API now answers 409 `IDEMPOTENCY_KEY_REUSED` on `create_delivery_request_with_key` too, as on `create_multi_stop_delivery`, and nothing is created or charged. Before, it gave the first delivery back. To retry, send the same body with the same key. For a new delivery, use a new key.
- **New error codes.** `API_KEY_STORE_SUSPENDED` in `COMMON_ERROR_STATUS`; `PAYMENT_UNAVAILABLE` and `CURRENCY_UNAVAILABLE` in `MULTI_STOP_ERROR_STATUS` (`create_delivery_request` returns them too). New lists: `PAYMENT_ERROR_STATUS` (`TOP_UP_OVER_MAXIMUM`, `PAYMENT_UNAVAILABLE`), `CANCEL_DELIVERY_ERROR_STATUS` and `WEBHOOK_ERROR_STATUS`.
- `err.errors()` and `quota` are also filled where the API sends them in the other of its two places, as on `client.webhooks()`.
- `CourierErrorDetails::errors()` no longer comes back empty when one entry can't be read.
- `convert_currency` refuses an amount that is not a number of 0 or more before sending. Its answer is an estimate to show people.
- **New or used.** `condition` on `StorefrontProduct` and `StorefrontSyncProduct`: `NEW`, `USED` or none. `StorefrontSyncCondition::Clear` removes it.
- `credit` on `create_payment_checkout`: what your wallet gets when the payment is made.
- Fields the API already took, in the JSON you send: `pinSource`, `gpsAccuracyM`, `gpsFixAt`, `landmark` and `deliveryInstructions` on an origin or destination; `courierIds`; `packageType` and `items` on `get_pricing`. `is_stale` and `from_snapshot` on display amounts.
- Docs: leave `callbackUrl` out. Only Waysdrop's own pages are accepted there.

## 2.5.0 (API 3.1.0) - 2026-12-24

2.4.0 was not published on its own; its changes are in 2.5.0.

- **Some structs got new fields.** If your code only reads them, nothing changes. If it builds one by hand (in a test or a mock), add the new fields; if it takes one apart field by field, add `..`. They are `StorefrontHours` (inside `StorefrontStore` and `StorefrontBranch`), `StorefrontProduct`, `StorefrontBranchStock`, `StorefrontShipmentOpening`, `StorefrontBagLine`, `StorefrontLineIssue`, `StorefrontShopperSession`, `StorefrontShopper`, `StorefrontOrderSummary`, `StorefrontOrderItem`, `StorefrontOrderPlaced` and `CreateDeliveryResponse`.
- **Send the pickup link again.** `resend_collection_link(delivery_id)` sends the pickup contact a new link to confirm the courier's code. Its codes are in `COLLECTION_LINK_ERROR_STATUS`.
- **Courier API**, for courier companies: the new module `waysdrop::courier` (`CourierClient`, a key starting `wsc_`). All 29 operations of the contract as methods, typed bodies and answers, `CourierError` with the API's code and next step, safe retries with an `Idempotency-Key`, lists page by page, photo uploads, and `construct_courier_event` for its webhooks. See the README, "Courier API", and `examples/courier_practice_job.rs`. It needs the `async` feature (on by default); no new dependency (tokio's `time` feature is now on).
- **Redirects are no longer followed** by `WaysdropClient` and `OAuthClient`: a followed redirect could carry your API key, shopper token or client secret to another address. A 3xx is now an error that names the status.
- **An answer that is not from the API** (a proxy's page, a cut-off body) is now the SDK's own error with the HTTP status (`WaysdropError::Api`, `OAuthError::Request`) and never repeats the body. Before, `WaysdropClient` could report a parser error without the status, or count a successful status with a page as success.
- **Ids can't reach another route.** `cancel_delivery_request` and `delete_package` now escape the id in the path, and every call refuses an id that is empty, `.` or `..` (`WaysdropError::InvalidInput`), before anything is sent.
- **A bad base address is refused when the client is made:** `WaysdropClientOptions::base_url` and `OAuthClientOptions::issuer` must be `http(s)` with a host. Before, a bad `issuer` made `OAuthClient::build_authorize_url` panic.
- **Secrets stay out of logs:** `Debug` of `TokenResponse` and `PkcePair` shows the tokens and the verifier as `***`, as does `Debug` of every courier type that holds a delivery or pickup code, and `OAuthError::InvalidClientId` no longer repeats what it was given.
- **Tokens with a space, line break or other character that can't be in them** are refused before anything is sent: `ShopperToken::new`, `OAuthClient::new` (the client secret) and `OAuthClient::get_user_info`.
- **Price offers in the Storefront API.** `storefront().price_offers()`: `bounds`, `make`, `list`, `get`, `accept`, `counter`, `decline`, `withdraw`. A signed-in shopper offers your store a lower price on a product whose `takes_price_offers` is true. Every call takes the shopper token; those that change something also take an idempotency key and need a phone sign-in. Your store answers in Waysdrop.
- **Buy at the agreed price.** `StorefrontBagItem::with_price_offer_id` on the items of `orders().quote` and `orders().create`, when the offer's `can_order` is true. It is sold at the agreed price or refused (`PRICE_OFFER_UNAVAILABLE`), never at the full price instead. Quote lines and order items have `price_source` (`LIST`, `OFFER`, `PRICE_OFFER`) and `price_offer_id`.
- **Webhook `price_offer.updated`**: `StorefrontWebhookPayload::PriceOfferUpdated`. A `match` that lists every payload needs the new arm.
- New error codes: `PRICE_OFFER_NOT_FOUND`, `PRICE_OFFER_CHANGED`, `PRICE_OFFER_REFUSED`, `PRICE_OFFER_LIMIT`, `PRICE_OFFER_UNAVAILABLE`, `PRICE_OFFER_IN_USE`.
- **Your orders, without a shopper.** `storefront().orders().list(store_id, params)`: the orders of a store and its branches placed with any of your API keys, newest first. Use `updated_since` to catch up after your server was down.
- **Sign a shopper out.** `storefront().shoppers().sign_out(store_id, &token)` ends the token at once. A token ends 30 minutes after its last use, at the latest 2 hours after sign-in.
- **Clearer errors.** `WaysdropError` has `errors()` (each wrong field of a `VALIDATION_FAILED`), `next_step()`, `correlation_id()` and `retry_after_seconds()`. The `Api` variant has the same fields as before: the client also puts the call's id and the wait in `details` (`correlationId`, `retryAfterSeconds`), so `details` can be set where it was `None`.
- **Every error code.** New `COMMON_ERROR_STATUS` (any `/api/*` call) and `DELIVERY_REQUEST_ERROR_STATUS`. `STOREFRONT_ERROR_STATUS` has every code a quote, an order, a sign-in or a price offer can answer; `PRICING_UNAVAILABLE` is 503 there, and 422 on deliveries and return quotes.
- **Sell from a branch.** Stock rows have `branch_product_id` and `branch_variant_id`: quote and order with them.
- **Match payments.** `checkout_id` and `payment_reference` on a placed order, the order list, `orders().get` and `me`.
- **Sign-in times.** `session_ends_at` on `verify` and `me`, and `expires_at` on `me`.
- **Holidays.** `closed_until` on stores and branches, `closed_until` and `closed_until_label` on a quote's `opening`.
- **`create_delivery_request` answers are typed further:** `engine`, `payment` (`DeliveryRequestPayment`) and `quote`.
- `lon()` on a branch's `location`, `kind()` on a quote's offers and progress, and the refund states `DECLINED` and `NEEDS_SUPPORT`.
- **Deprecated:** `WalletDebitFx::source`. It is still sent; don't use it.
- Docs: `STORE_NOT_TRADING` does not stop `me`, `sign_out`, order reads, returns or reading price offers.

## 2.4.0 (API 3.1.0) - 2026-12-23

- **Safe retries on the single-delivery create.** New `create_delivery_request_with_key(body, idempotency_key, currency)` sends `Idempotency-Key` on `POST /api/request`. Use one per delivery and send the same key on every retry: a repeat returns the first delivery and charges nothing again. Never reuse a key for another delivery. The key is `^[A-Za-z0-9_.:-]{1,255}$`, checked before any request, as on the other calls. Calls without a key are unchanged, and every one of them creates a delivery. A malformed key is `WaysdropError::InvalidInput`. `create_delivery_request(body, currency)` keeps its signature.

## 2.3.0 (API 3.1.0) - 2026-12-21

- **Webhooks v2 verification.** `verify_webhook_v2(raw_body, header, secrets, opts)` checks the `Waysdrop-Signature` header (`t=<unix s>,v1=<hex>[,v1=…]`, HMAC-SHA256 over `t + "." + raw_body`) in constant time (`subtle`), accepts any `v1` against any of your secrets (rotation), and refuses a timestamp more than 300 s (default) from now. `construct_webhook_event_v2` does the same and returns the parsed `WebhookEventV2`.
- `WebhookSignatureError` with `reason: WebhookSignatureErrorReason` (`MissingHeader`, `NoSecrets`, `MalformedHeader`, `TimestampOutOfTolerance`, `SignatureMismatch`, `InvalidJson`; `as_str()` gives the spec's six codes).
- Tested against the spec vectors (`fixtures/webhooks/v2/signature.json`) and vectors made with the server's own signer. The legacy `verify_signature` (`x-waysdrop-signature`) is unchanged. No new dependency.

## 2.2.0 (API 3.1.0)

- **Storefront API** as `client.storefront()`, grouped as `catalogue()` (stores, branches, products, offers, product sync), `stock()` (read, and set with `expected`), `shoppers()` (sign-in code, verify, `me`), `orders()` (quote, create, get) and `returns()` (get, quote, book). Request and response types are `Storefront...` structs (a stock row, a bag item, a delivery and a sign-in contact are built so only valid shapes exist; server enums are open `String`s).
- **Shopper token** is a `ShopperToken` (never empty, `Debug` prints `ShopperToken(***)`), passed per call and sent as `X-Shopper-Token`. `stock().set()`, `catalogue().sync_products()`, `orders().create()` and `returns().book()` need an `idempotency_key`, checked before any request (`WaysdropError::InvalidInput`).
- `STOREFRONT_ERROR_STATUS` (each Storefront `details.code` with its HTTP status). A store that is suspended, inactive or switched off is `403 STORE_NOT_TRADING` on every call except `catalogue().list_stores()`.
- Storefront webhook v2 types: `STOREFRONT_WEBHOOK_EVENT_TYPES`, `StorefrontWebhookEvent`, `parse_storefront_webhook_event()` and `is_storefront_webhook_event()`.
- Docs: `expected` on a stock row is compared with the listed `available` (min(product, variant) for a variant capped by its product), read under the lock, and a `CONFLICT` row carries that current figure. The offers list holds only live offers your store pays for (audiences `EVERYONE` and `PAST_BUYERS`), so a page can be short.

## 2.1.0 (API 3.0.0)

- **Multi-stop deliveries:** `quote_multi_stop_delivery(&body)` (`POST /api/deliveries/quote`) and `create_multi_stop_delivery(&body, idempotency_key, currency)` (`POST /api/deliveries`, `Idempotency-Key` required and checked before any request). Strict request types: `CreateSource` (a quote **or** stops), `MultiStopPaymentInput` (`Wallet` with `wallet_currency` or `Checkout` with `callback_url`), `DeliveryTiming` (`Scheduled` always with a slot) and a `CourierChoice` enum that carries each mode's id.
- **Typed errors:** `WaysdropError::recipient_phone_required()` (422 `RECIPIENT_PHONE_REQUIRED`, with `field`, `reason` and `dropoff_index`), `MULTI_STOP_ERROR_STATUS`, `DROP_CODE_UNREACHABLE`, and `WaysdropError::field()` and `reason()`. The `Api` variant is unchanged and there is no `Retry-After` support in Rust.
- **Money:** `MoneyWire` / `MoneyInput` in integer minor units (strings), with `parse_minor_units` (to `i128`) and `minor_units` (from `u64`).
- **Reads:** `DeliveryDetail` gains `engine`, and on `V2` `stops` (`DeliveryStop`, the same object as `delivery.stop.*` webhooks), `plan_version` and `outcome` (`is_v2()`). `ListDeliveriesResponse.data` is now `Vec<DeliveryListItem>` (the summary the API returns, with `engine` and `stop_count`); it was typed as `Vec<DeliveryDetail>`. `get_delivery` percent-encodes the id.
- **Type fixes to match the server:** constants for `DeliveryType` (`P2P`, `ORDER`, `ERRAND`), `RouteType` (`INTER_CITY`, `INTER_STATE`, `INTER_REGION`, `INTER_COUNTRY`, `INTER_CONTINENT`) and `DeliveryStatus` (the server's thirteen values) in `delivery_type`, `route_type` and `delivery_status`. The existing `String` fields keep their type.
- **Breaking for exhaustive `match` users:** `WaysdropError` has a new variant, `InvalidInput(String)` (a malformed idempotency key, or an amount or currency the money helpers refuse). Also breaking: `DeliveryDetail` has a required `engine` field.

## 2.0.0 (API 3.0.0)

- **Breaking:** `DeliveryPackage.size` is removed (the API answers a body carrying `size` with `400 PACKAGE_SIZE_REMOVED`).
- `PackageWeightInput` / `PackageWeightUnit` for the package body's `weight` (required on create) and `DeliveryPackage.weight_detail`.
- `WaysdropError::code()`: the API's machine-readable code from `details.code`.

## 1.1.0

- OAuth module `waysdrop::oauth` — `OAuthClient`, PKCE, token exchange, userinfo

## 1.0.2

- Comprehensive README with full API reference and examples

## 1.0.1

- Fix CI tests by vendoring signature fixture inside the crate

## 1.0.0

- Initial release: Partner API client (18 endpoints) + webhook verify/parse
- Serde-typed response models and `WebhookEnvelope`
- OAuth deferred to v2
