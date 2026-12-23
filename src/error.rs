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

/// `details.reason` of `RECIPIENT_PHONE_REQUIRED`.
pub const DROP_CODE_UNREACHABLE: &str = "DROP_CODE_UNREACHABLE";

/// `details.code` values the multi-stop routes return (API 3.0.0), with their HTTP
/// status. The API adds codes over time: match on these, and fall back on the status
/// code for any other.
pub const MULTI_STOP_ERROR_STATUS: [(&str, u16); 32] = [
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
    ("RECIPIENT_PHONE_REQUIRED", 422),
    ("MAPS_UPSTREAM_UNAVAILABLE", 503),
];

/// `details.code` values the Storefront routes return (API 3.1.0), with their HTTP status.
/// A code shared with [`MULTI_STOP_ERROR_STATUS`] has the same status in both. Row results of
/// a stock push or a product sync are not errors: read each row's `status`. `STORE_NOT_TRADING`
/// (a store that is suspended, inactive or switched off) comes back from every catalogue,
/// stock and product-sync call except `list_stores`.
pub const STOREFRONT_ERROR_STATUS: &[(&str, u16)] = &[
    ("CONTACT_REQUIRED", 400),
    ("IDEMPOTENCY_KEY_INVALID", 400),
    ("IDEMPOTENCY_KEY_REQUIRED", 400),
    ("INVALID_CURSOR", 400),
    ("LOGIN_CODE_INVALID", 400),
    ("STOPS_INVALID_INPUT", 400),
    ("SHOPPER_TOKEN_INVALID", 401),
    ("INSUFFICIENT_FUNDS", 402),
    ("PASSWORD_LOGIN_REQUIRED", 403),
    ("PHONE_REQUIRED", 403),
    ("STORE_NOT_TRADING", 403),
    ("BRANCH_NOT_FOUND", 404),
    ("ORDER_NOT_FOUND", 404),
    ("PRICE_OFFER_NOT_FOUND", 404),
    ("PRODUCT_NOT_FOUND", 404),
    ("QUOTE_NOT_FOUND", 404),
    ("STORE_NOT_FOUND", 404),
    ("IDEMPOTENCY_KEY_REUSED", 409),
    ("IDEMPOTENCY_REQUEST_IN_PROGRESS", 409),
    ("IDEMPOTENCY_RESPONSE_UNAVAILABLE", 409),
    ("INSUFFICIENT_STOCK", 409),
    ("PRICE_OFFER_CHANGED", 409),
    ("PRICE_OFFER_IN_USE", 409),
    ("PRICE_OFFER_UNAVAILABLE", 409),
    ("RETURN_FEE_DUE", 409),
    ("RETURN_IN_APP", 409),
    ("RETURN_NOT_ELIGIBLE", 409),
    ("RETURN_TERMS_CHANGED", 409),
    ("TOTAL_CHANGED", 409),
    ("QUOTE_EXPIRED", 410),
    ("ADDRESS_PIN_MISMATCH", 422),
    ("ADDRESS_REQUIRED", 422),
    ("CURRENCY_UNAVAILABLE", 422),
    ("DELIVERY_OPTIONS_INVALID", 422),
    ("ITEM_REQUIRED", 422),
    ("PAYMENT_UNAVAILABLE", 422),
    ("PICKUP_BRANCH_MISMATCH", 422),
    ("POD_UNAVAILABLE", 422),
    // 409 when the offer has ended or its reply time is over, 400 for a malformed amount, reason or note.
    ("PRICE_OFFER_REFUSED", 422),
    ("RETURN_URL_NOT_ALLOWED", 422),
    ("LOGIN_RATE_LIMITED", 429),
    ("PRICE_OFFER_LIMIT", 429),
    ("PROMO_RATE_LIMITED", 429),
    ("QUOTE_RATE_LIMITED", 429),
    ("PAYMENT_START_FAILED", 503),
];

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
        match self {
            WaysdropError::Api { details, .. } => details.as_ref()?.get("code")?.as_str(),
            _ => None,
        }
    }

    /// `details.field`: the request field at fault (e.g. `dropoffs[2].recipient.phone`).
    pub fn field(&self) -> Option<&str> {
        match self {
            WaysdropError::Api { details, .. } => details.as_ref()?.get("field")?.as_str(),
            _ => None,
        }
    }

    /// `details.reason`: a finer machine reason (e.g. `DROP_CODE_UNREACHABLE`, `COURIERS_DIFFER`).
    pub fn reason(&self) -> Option<&str> {
        match self {
            WaysdropError::Api { details, .. } => details.as_ref()?.get("reason")?.as_str(),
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
