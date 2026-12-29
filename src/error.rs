use regex::Regex;
use thiserror::Error;
use std::sync::LazyLock;

static SECRET_KEY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^wsp_(live|staging)_[a-f0-9]{64}$").unwrap());
static PUBLIC_KEY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^wsp_pub_(live|staging)_[a-f0-9]{64}$").unwrap());

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiKeyType {
    Secret,
    Public,
}

#[derive(Debug, Error)]
pub enum WaysdropError {
    #[error("waysdrop: {message} (status {status_code})")]
    Api {
        message: String,
        status_code: u16,
        details: Option<serde_json::Value>,
        quota: Option<serde_json::Value>,
        path: Option<String>,
    },
    #[error("invalid API key: {0}")]
    InvalidApiKey(String),
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    /// The caller's input was refused before any request was sent (a malformed
    /// idempotency key, or an amount or currency [`crate::minor_units`] refuses).
    #[error("invalid input: {0}")]
    InvalidInput(String),
}

static DROPOFF_INDEX_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^dropoffs\[(\d+)\]").unwrap());

/// `details.code` values any `/api/*` call can return, with their HTTP status: the request
/// can't be read, the key is refused, a limit is reached, or Waysdrop is busy.
/// [`WaysdropError::next_step`] says what to do about a refused key, a limit, `MAINTENANCE`
/// and `SERVICE_BUSY`. On `client.webhooks()` these codes are in [`WaysdropError::reason`]
/// instead: see [`WEBHOOK_ERROR_STATUS`].
pub const COMMON_ERROR_STATUS: &[(&str, u16)] = &[
    // A field is wrong: see `WaysdropError::errors`.
    ("VALIDATION_FAILED", 400),
    ("API_KEY_MISSING", 401),
    ("API_KEY_WRONG_HEADER", 401),
    ("API_KEY_MALFORMED", 401),
    ("API_KEY_WRONG_TYPE", 401),
    ("API_KEY_INVALID", 401),
    ("API_KEY_WRONG_ENVIRONMENT", 401),
    ("API_KEY_IP_NOT_ALLOWED", 401),
    ("API_BILLING_UNPAID", 402),
    ("API_KEY_INACTIVE", 403),
    ("API_KEY_EXPIRED", 403),
    // Waysdrop suspended a store of this account: contact support. The same key works again
    // afterwards.
    ("API_KEY_STORE_SUSPENDED", 403),
    ("API_KEY_ORIGIN_NOT_ALLOWED", 403),
    // 401 on a route that takes no public key at all.
    ("API_KEY_PUBLIC_NOT_ALLOWED", 403),
    ("API_KEY_ROUTE_NOT_ALLOWED", 403),
    ("SECRET_KEY_IN_BROWSER", 403),
    // Sending the same request again does not help.
    ("PAYLOAD_TOO_LARGE", 413),
    ("UNSUPPORTED_MEDIA_TYPE", 415),
    ("QUOTA_EXCEEDED", 429),
    ("RATE_LIMITED", 429),
    // Nothing was done: send it again after the wait, with the same idempotency key.
    ("MAINTENANCE", 503),
    // Our side. Keep the key and the shopper token, and try again.
    ("SERVICE_BUSY", 503),
];

/// `details.code` values only [`crate::WaysdropClient::create_delivery_request`] (and its
/// `_with_key` form) returns.
pub const DELIVERY_REQUEST_ERROR_STATUS: &[(&str, u16)] =
    &[("PAYMENT_METHOD_NOT_SUPPORTED", 422), ("DELIVERY_TYPE_NOT_SUPPORTED", 422)];

/// `details.code` values [`crate::WaysdropClient::resend_collection_link`] returns.
pub const COLLECTION_LINK_ERROR_STATUS: &[(&str, u16)] = &[
    ("DELIVERY_NOT_FOUND", 404),
    // No courier has taken the delivery yet: the link is sent by itself once one does.
    ("COLLECTION_NOT_READY", 409),
    // `details.reason`: `FINISHED`, `NO_LINK_USED` or `NO_CONTACT`.
    ("COLLECTION_LINK_NOT_NEEDED", 409),
    // 1 a minute and 5 a day per pickup.
    ("COLLECTION_LINK_LIMIT", 429),
];

/// `details.code` values [`crate::WaysdropClient::create_payment_checkout`] returns.
pub const PAYMENT_ERROR_STATUS: &[(&str, u16)] = &[
    // No payment page for this amount or country. Nothing was charged.
    ("PAYMENT_UNAVAILABLE", 422),
    // Too much for one payment: `details.maximum.charge` is the most the payer can pay now.
    ("TOP_UP_OVER_MAXIMUM", 422),
];

/// `details.code` values [`crate::WaysdropClient::cancel_delivery_request`] returns.
pub const CANCEL_DELIVERY_ERROR_STATUS: &[(&str, u16)] = &[
    // The courier has collected it, or it has ended.
    ("DELIVERY_NOT_CANCELLABLE", 409),
];

/// [`WaysdropError::code`] values of `client.webhooks()`, with their HTTP status. The general
/// ones come first. For a refused key or a limit [`WaysdropError::reason`] says exactly what is
/// wrong, with a code of [`COMMON_ERROR_STATUS`] such as `API_KEY_EXPIRED`.
pub const WEBHOOK_ERROR_STATUS: &[(&str, u16)] = &[
    // An id is not a UUID, or the body can't be read.
    ("BAD_REQUEST", 400),
    ("INVALID_CURSOR", 400),
    // A field is wrong: see `WaysdropError::errors`.
    ("VALIDATION_FAILED", 400),
    // The key is missing, wrong or a public one: see `reason()`.
    ("UNAUTHENTICATED", 401),
    // Unpaid API usage: top up your merchant wallet.
    ("HTTP_402", 402),
    // The key can't be used now: see `reason()`.
    ("FORBIDDEN", 403),
    ("RATE_LIMITED", 429),
    ("INTERNAL_ERROR", 500),
    ("SERVICE_UNAVAILABLE", 503),
    ("WEBHOOK_DELIVERY_NOT_FOUND", 404),
    ("WEBHOOK_ENDPOINT_NOT_FOUND", 404),
    // It is being sent right now: look at it again in a moment.
    ("WEBHOOK_DELIVERY_IN_FLIGHT", 409),
    // Switch the endpoint on first: `update_endpoint` with `WebhookEndpointStatus::Enabled`.
    ("WEBHOOK_ENDPOINT_DISABLED", 409),
    // You have `details.max` endpoints: delete one first.
    ("WEBHOOK_ENDPOINT_LIMIT", 409),
    // Only an endpoint that is `legacy` already can be sent `format: legacy`.
    ("WEBHOOK_FORMAT_LEGACY_ONLY", 409),
    // A `legacy` endpoint is always sent every event. Move it to `v2` to choose.
    ("WEBHOOK_LEGACY_EVENTS_FIXED", 409),
    // `details.types` names the ones we don't know.
    ("WEBHOOK_EVENT_TYPE_UNKNOWN", 422),
    // `from` must be before `to`, at most 7 days before it and 28 days ago.
    ("WEBHOOK_REPLAY_RANGE_INVALID", 422),
    // We can't send to this address: `reason()` says why, such as `NOT_HTTPS`.
    ("WEBHOOK_URL_INVALID", 422),
    // 5 pings a minute per endpoint.
    ("WEBHOOK_PING_RATE_LIMITED", 429),
];

/// `details.reason` of `RECIPIENT_PHONE_REQUIRED`.
pub const DROP_CODE_UNREACHABLE: &str = "DROP_CODE_UNREACHABLE";

/// `details.code` values the multi-stop routes return (API 3.0.0), with their HTTP
/// status. The API adds codes over time: match on these, and fall back on the status
/// code for any other.
pub const MULTI_STOP_ERROR_STATUS: [(&str, u16); 34] = [
    ("STOPS_INVALID_INPUT", 400),
    ("DELIVERY_PRICING_BLOCKED", 400),
    ("IDEMPOTENCY_KEY_REQUIRED", 400),
    ("IDEMPOTENCY_KEY_INVALID", 400),
    ("INSUFFICIENT_FUNDS", 402),
    ("API_KEY_SCOPE_REQUIRED", 403),
    ("QUOTE_NOT_FOUND", 404),
    ("QUOTE_CONSUMED", 409),
    ("QUOTE_STALE", 409),
    ("CHECKOUT_LINK_UNAVAILABLE", 409),
    ("IDEMPOTENCY_KEY_REUSED", 409),
    ("IDEMPOTENCY_REQUEST_IN_PROGRESS", 409),
    ("IDEMPOTENCY_RESPONSE_UNAVAILABLE", 409),
    ("QUOTE_EXPIRED", 410),
    ("TOO_MANY_STOPS", 422),
    ("PACKAGE_REFS_INVALID", 422),
    ("PACKAGE_NOT_FOUND", 422),
    ("ADDRESS_NOT_FOUND", 422),
    ("ADDRESS_OUT_OF_SERVICE_AREA", 422),
    ("ADDRESS_PIN_MISMATCH", 422),
    ("TIME_WINDOW_INFEASIBLE", 422),
    ("ROUTE_UNREACHABLE", 422),
    ("CAPACITY_EXCEEDED", 422),
    ("PRICING_UNAVAILABLE", 422),
    ("PACKAGE_TOO_HEAVY_FOR_TYPE", 422),
    ("PACKAGE_TYPE_VEHICLE_NOT_ALLOWED", 422),
    ("PACKAGE_TYPES_INCOMPATIBLE", 422),
    ("NO_EQUIPPED_COURIERS", 422),
    ("POD_UNAVAILABLE", 422),
    ("PAYMENT_METHOD_UNAVAILABLE", 422),
    // We don't know this `currency`. Nothing was created or charged.
    ("CURRENCY_UNAVAILABLE", 422),
    // No payment page for this amount or country. Nothing was created or charged.
    ("PAYMENT_UNAVAILABLE", 422),
    ("RECIPIENT_PHONE_REQUIRED", 422),
    ("MAPS_UPSTREAM_UNAVAILABLE", 503),
];

/// `details.code` values the Storefront routes return (API 3.1.0), with their HTTP status.
/// A code shared with [`MULTI_STOP_ERROR_STATUS`] has the same status in both, except
/// `PRICING_UNAVAILABLE`: 503 here, 422 on deliveries and return quotes. The codes any call
/// can return are in [`COMMON_ERROR_STATUS`]. New codes can appear: go by the status of the
/// answer for one you don't know. Row results of a stock push or a product sync are not
/// errors: read each row's `status`.
///
/// `STORE_NOT_TRADING` (a store that is suspended, inactive or switched off) does not stop
/// `list_stores`, `me`, `sign_out`, `orders().get`, `orders().list`, returns, or reading
/// price offers.
pub const STOREFRONT_ERROR_STATUS: &[(&str, u16)] = &[
    ("CONTACT_REQUIRED", 400),
    ("IDEMPOTENCY_KEY_INVALID", 400),
    ("IDEMPOTENCY_KEY_REQUIRED", 400),
    ("INVALID_CURSOR", 400),
    // Choose another date or slot. 409 on an order whose slot ends before the store opens.
    ("INVALID_DELIVERY_SLOT", 400),
    // The variant or the add-ons are not right for the product.
    ("INVALID_OPTIONS", 400),
    ("LOGIN_CODE_INVALID", 400),
    // Take the code (`details.promoCode`) out. 409 when it stopped working while the order was placed.
    ("PROMO_INVALID", 400),
    ("STOPS_INVALID_INPUT", 400),
    ("SHOPPER_TOKEN_INVALID", 401),
    ("INSUFFICIENT_FUNDS", 402),
    // The next four: Waysdrop refuses this account a sign-in on your site. Don't send another
    // code. `ACCOUNT_CLOSED` has `details.restorableUntil` when it can still be brought back.
    ("ACCOUNT_BANNED", 403),
    ("ACCOUNT_CLOSED", 403),
    ("ACCOUNT_UNAVAILABLE", 403),
    ("IDENTITY_BLOCKED", 403),
    ("PASSWORD_LOGIN_REQUIRED", 403),
    ("PHONE_REQUIRED", 403),
    ("STORE_NOT_TRADING", 403),
    ("BRANCH_NOT_FOUND", 404),
    ("ORDER_NOT_FOUND", 404),
    ("PRICE_OFFER_NOT_FOUND", 404),
    ("PRODUCT_NOT_FOUND", 404),
    ("QUOTE_NOT_FOUND", 404),
    ("STORE_NOT_FOUND", 404),
    // A flash deal has ended, is over the shopper's limit, or has sold out: quote again.
    ("FLASH_ENDED", 409),
    ("FLASH_LIMIT_REACHED", 409),
    ("FLASH_SOLD_OUT", 409),
    ("IDEMPOTENCY_KEY_REUSED", 409),
    ("IDEMPOTENCY_REQUEST_IN_PROGRESS", 409),
    ("IDEMPOTENCY_RESPONSE_UNAVAILABLE", 409),
    // `details.stores` names the short lines and what is left.
    ("INSUFFICIENT_STOCK", 409),
    // The shopper owns or works for this store.
    ("OWN_STORE_PURCHASE", 409),
    ("PRICE_OFFER_CHANGED", 409),
    ("PRICE_OFFER_IN_USE", 409),
    ("PRICE_OFFER_UNAVAILABLE", 409),
    // An item is not on sale, or has no price, now: quote again without it.
    ("PRODUCT_UNAVAILABLE", 409),
    // Two of the codes can't be used together.
    ("PROMO_CONFLICT", 409),
    ("RETURN_FEE_DUE", 409),
    ("RETURN_IN_APP", 409),
    ("RETURN_NOT_ELIGIBLE", 409),
    ("RETURN_TERMS_CHANGED", 409),
    // The seller takes no orders now: quote again.
    ("STORE_UNAVAILABLE", 409),
    ("TOTAL_CHANGED", 409),
    // A failed order retried after more than 2 hours: quote again, with a new idempotency key.
    ("CHECKOUT_SESSION_EXPIRED", 410),
    ("QUOTE_EXPIRED", 410),
    // Not found in an area we serve: check the address, or use another one.
    ("ADDRESS_NOT_FOUND", 422),
    // We don't serve the address's country, or the shopper's own when there is no address.
    ("ADDRESS_OUT_OF_SERVICE_AREA", 422),
    ("ADDRESS_PIN_MISMATCH", 422),
    ("ADDRESS_REQUIRED", 422),
    // The items are sold by more than 10 branches: split them into separate orders.
    ("CHECKOUT_STORE_LIMIT", 422),
    ("CURRENCY_UNAVAILABLE", 422),
    ("DELIVERY_OPTIONS_INVALID", 422),
    // This bag can't be delivered to this address.
    ("DELIVERY_UNAVAILABLE", 422),
    ("ITEM_REQUIRED", 422),
    // Return quote: an item is too heavy to be sent back with us.
    ("PACKAGE_TOO_HEAVY_FOR_TYPE", 422),
    ("PAYMENT_UNAVAILABLE", 422),
    // Sign-in: we don't text numbers of this country. Let the shopper sign in with an email.
    ("PHONE_COUNTRY_UNAVAILABLE", 422),
    ("PICKUP_BRANCH_MISMATCH", 422),
    // This store's orders can't be collected: use delivery.
    ("PICKUP_UNAVAILABLE", 422),
    // 409 when it was switched off since the quote.
    ("POD_UNAVAILABLE", 422),
    // 409 when the offer has ended or its reply time is over, 400 for a malformed amount, reason or note.
    ("PRICE_OFFER_REFUSED", 422),
    ("RETURN_URL_NOT_ALLOWED", 422),
    // Return quote: no road joins the shopper and the store.
    ("ROUTE_UNREACHABLE", 422),
    // The address is farther than the store delivers.
    ("STORE_OUT_OF_RANGE", 422),
    ("LOGIN_RATE_LIMITED", 429),
    // `details.limit` says which. Always has a wait, except `TOO_MANY_LIVE`: an open offer must
    // be answered or withdrawn first.
    ("PRICE_OFFER_LIMIT", 429),
    ("PROMO_RATE_LIMITED", 429),
    ("QUOTE_RATE_LIMITED", 429),
    // The address could not be looked up: try again.
    ("MAPS_UPSTREAM_UNAVAILABLE", 503),
    ("PAYMENT_START_FAILED", 503),
    // No price or exchange rate right now: try again in a moment. 422 on deliveries and return
    // quotes, where sending it again does not help.
    ("PRICING_UNAVAILABLE", 503),
];

/// One problem of a `VALIDATION_FAILED` request. Read them with [`WaysdropError::errors`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ApiFieldError {
    /// The path from the top of the body, query or URL, such as `items.0.quantity`.
    pub field: String,
    /// What the field must be, in English.
    pub message: String,
}

/// What a 422 `RECIPIENT_PHONE_REQUIRED` says: a drop-off that is completed only with its
/// delivery code has no phone to send the code to. Add `recipient.phone` to that drop-off,
/// or create with `requireDeliveryProofCode: false` when no drop-off has `payOnDelivery`.
/// Nothing was charged. Read it with [`WaysdropError::recipient_phone_required`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipientPhoneRequired {
    /// `dropoffs[i].recipient.phone`; `dropoffs.recipient.phone` when the API names none.
    pub field: String,
    /// `details.reason`, e.g. [`DROP_CODE_UNREACHABLE`].
    pub reason: Option<String>,
    /// Index into your `dropoffs`, or `None` when the field names none.
    pub dropoff_index: Option<usize>,
}

impl WaysdropError {
    /// The API's machine-readable code from `details.code` (e.g.
    /// `PACKAGE_SIZE_REMOVED`), when the error came from the API and had one.
    pub fn code(&self) -> Option<&str> {
        self.detail("code")?.as_str()
    }

    /// `details.field`: the request field at fault (e.g. `dropoffs[2].recipient.phone`).
    pub fn field(&self) -> Option<&str> {
        self.detail("field")?.as_str()
    }

    /// `details.reason`: a finer machine reason (e.g. `DROP_CODE_UNREACHABLE`, `COURIERS_DIFFER`).
    pub fn reason(&self) -> Option<&str> {
        self.detail("reason")?.as_str()
    }

    /// What is wrong with a `VALIDATION_FAILED` request, one entry per
    /// problem. Empty for any other error, and when no single field is to blame (a body that
    /// is not JSON): the message says what is. An entry without a text `field` and `message`
    /// is left out. O(n).
    pub fn errors(&self) -> Vec<ApiFieldError> {
        let text = |entry: &serde_json::Value, name: &str| {
            entry.get(name).and_then(|v| v.as_str()).map(String::from)
        };
        self.detail("errors")
            .and_then(|list| list.as_array())
            .map(|list| {
                list.iter()
                    .filter_map(|entry| {
                        Some(ApiFieldError {
                            field: text(entry, "field")?,
                            message: text(entry, "message")?,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// `details.nextStep`: what to do now, in words for you and your team. Don't show it to a
    /// shopper.
    pub fn next_step(&self) -> Option<&str> {
        self.detail("nextStep")?.as_str()
    }

    /// The id of this call, from the answer's body or its `X-Correlation-Id` header. Log it,
    /// and send it to Waysdrop support. The client puts it in `details.correlationId`.
    pub fn correlation_id(&self) -> Option<&str> {
        self.detail("correlationId")?.as_str()
    }

    /// How long to wait before you send the call again, from `Retry-After` (the client puts it
    /// in `details.retryAfterSeconds`), else from `details.retryAfterSec`, an older
    /// name that `COLLECTION_LINK_LIMIT` had. `None` when Waysdrop didn't say. Nothing is sent again
    /// for you.
    pub fn retry_after_seconds(&self) -> Option<u64> {
        self.detail("retryAfterSeconds")
            .or_else(|| self.detail("retryAfterSec"))?
            .as_u64()
    }

    fn detail(&self, name: &str) -> Option<&serde_json::Value> {
        match self {
            WaysdropError::Api { details, .. } => details.as_ref()?.get(name),
            _ => None,
        }
    }

    /// The typed view of a `RECIPIENT_PHONE_REQUIRED` error, or `None` for any other.
    pub fn recipient_phone_required(&self) -> Option<RecipientPhoneRequired> {
        if self.code() != Some("RECIPIENT_PHONE_REQUIRED") {
            return None;
        }
        let field = self.field().unwrap_or("dropoffs.recipient.phone").to_string();
        let dropoff_index = DROPOFF_INDEX_RE
            .captures(&field)
            .and_then(|c| c[1].parse::<usize>().ok());
        Some(RecipientPhoneRequired {
            field,
            reason: self.reason().map(String::from),
            dropoff_index,
        })
    }
}

pub fn infer_key_type(api_key: &str) -> Result<ApiKeyType, WaysdropError> {
    if PUBLIC_KEY_RE.is_match(api_key) {
        return Ok(ApiKeyType::Public);
    }
    if SECRET_KEY_RE.is_match(api_key) {
        return Ok(ApiKeyType::Secret);
    }
    Err(WaysdropError::InvalidApiKey(
        "expected wsp_live_/wsp_staging_ or wsp_pub_live_/wsp_pub_staging_ with 64 hex chars".into(),
    ))
}

pub fn validate_api_key(api_key: &str) -> Result<(), WaysdropError> {
    infer_key_type(api_key).map(|_| ())
}

pub fn infer_base_url(api_key: &str) -> &'static str {
    if api_key.contains("_staging_") {
        "https://staging-api.waysdrop.com"
    } else if api_key.contains("_live_") {
        "https://api.waysdrop.com"
    } else {
        "https://staging-api.waysdrop.com"
    }
}
