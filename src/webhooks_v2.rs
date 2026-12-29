//! Webhooks v2 signature verification.
//!
//! The header is `Waysdrop-Signature: t=<unix seconds>,v1=<hex>[,v1=<hex>]`, where each
//! `v1` is lowercase hex `HMAC-SHA256(key = your endpoint secret "whsec_...", message =
//! t + "." + rawBody)`. Verify the RAW request body, never a re-serialised one. Legacy
//! endpoints (`x-waysdrop-signature`) keep using [`crate::verify_signature`].

use std::fmt;

use hmac::{Hmac, Mac};
use serde::Deserialize;
use sha2::Sha256;
use subtle::ConstantTimeEq;

type HmacSha256 = Hmac<Sha256>;

/// The request header that carries the v2 signature.
pub const WEBHOOK_V2_SIGNATURE_HEADER: &str = "Waysdrop-Signature";

/// Default allowed clock difference between Waysdrop and you, in seconds.
pub const WEBHOOK_V2_DEFAULT_TOLERANCE_SECONDS: u64 = 300;

const MAX_HEADER_BYTES: usize = 1024;
const MAX_V1_SIGNATURES: usize = 8;
const MAX_TIMESTAMP_DIGITS: usize = 12;
const SIGNATURE_BYTES: usize = 32;

/// Why a v2 webhook was refused, in the order the checks run. The same six codes in
/// every Waysdrop SDK.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WebhookSignatureErrorReason {
    MissingHeader,
    NoSecrets,
    MalformedHeader,
    TimestampOutOfTolerance,
    SignatureMismatch,
    InvalidJson,
}

impl WebhookSignatureErrorReason {
    /// The code shared by every SDK, e.g. `"SIGNATURE_MISMATCH"`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MissingHeader => "MISSING_HEADER",
            Self::NoSecrets => "NO_SECRETS",
            Self::MalformedHeader => "MALFORMED_HEADER",
            Self::TimestampOutOfTolerance => "TIMESTAMP_OUT_OF_TOLERANCE",
            Self::SignatureMismatch => "SIGNATURE_MISMATCH",
            Self::InvalidJson => "INVALID_JSON",
        }
    }

    const fn message(self) -> &'static str {
        match self {
            Self::MissingHeader => "The Waysdrop-Signature header is missing or empty",
            Self::NoSecrets => "No webhook signing secret is configured",
            Self::MalformedHeader => "The Waysdrop-Signature header is malformed",
            Self::TimestampOutOfTolerance => "The webhook timestamp is outside the allowed tolerance",
            Self::SignatureMismatch => {
                "No signature in the header matches the body for any configured secret"
            }
            Self::InvalidJson => "The signed webhook body is not valid JSON",
        }
    }
}

/// A v2 webhook was refused: answer the request with 400 (or 401) and do not act on it.
/// The message never contains the body, the header or a secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WebhookSignatureError {
    pub reason: WebhookSignatureErrorReason,
}

impl WebhookSignatureError {
    const fn new(reason: WebhookSignatureErrorReason) -> Self {
        Self { reason }
    }
}

impl fmt::Display for WebhookSignatureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "waysdrop: {}", self.reason.message())
    }
}

impl std::error::Error for WebhookSignatureError {}

/// Options for [`verify_webhook_v2`] and [`construct_webhook_event_v2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerifyWebhookV2Options {
    /// Allowed |now - t| in seconds, inclusive. Default 300.
    pub tolerance_seconds: u64,
    /// The current time in unix SECONDS (not milliseconds); `None` reads the clock. For tests.
    pub now: Option<i64>,
}

impl Default for VerifyWebhookV2Options {
    fn default() -> Self {
        Self { tolerance_seconds: WEBHOOK_V2_DEFAULT_TOLERANCE_SECONDS, now: None }
    }
}

struct ParsedHeader {
    timestamp: i64,
    /// The `t` digits as sent: the MAC covers this text, not the integer.
    timestamp_text: String,
    signatures: Vec<[u8; SIGNATURE_BYTES]>,
}

/// Decodes a value that is exactly 64 characters of `[0-9a-f]` (whole string, ASCII only).
fn decode_v1(value: &str) -> Option<[u8; SIGNATURE_BYTES]> {
    let bytes = value.as_bytes();
    if bytes.len() != SIGNATURE_BYTES * 2 {
        return None;
    }
    let nibble = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    };
    let mut out = [0u8; SIGNATURE_BYTES];
    for (slot, pair) in out.iter_mut().zip(bytes.chunks_exact(2)) {
        *slot = (nibble(pair[0])? << 4) | nibble(pair[1])?;
    }
    Some(out)
}

/// `t=<1-12 digits [0-9]>,v1=<64 chars [0-9a-f]>[,v1=...]`. Unknown keys (a future `v2=`)
/// and v1 values that do not match are skipped; at most the first 8 usable v1 values are
/// kept. Nothing is trimmed. A header over 1024 bytes or with any non-ASCII byte, a part
/// without a key (`=` missing or first), a repeated or bad `t`, no `t`, or no usable v1 is
/// malformed. O(header length), bounded by 1024.
fn parse_header(header: &str) -> Result<ParsedHeader, WebhookSignatureError> {
    let malformed = WebhookSignatureError::new(WebhookSignatureErrorReason::MalformedHeader);
    if header.len() > MAX_HEADER_BYTES || !header.is_ascii() {
        return Err(malformed);
    }
    let mut timestamp: Option<(i64, String)> = None;
    let mut signatures = Vec::new();
    for part in header.split(',') {
        let eq = match part.find('=') {
            Some(i) if i >= 1 => i,
            _ => return Err(malformed),
        };
        let (key, value) = (&part[..eq], &part[eq + 1..]);
        match key {
            "t" => {
                let digits_ok = !value.is_empty()
                    && value.len() <= MAX_TIMESTAMP_DIGITS
                    && value.bytes().all(|b| matches!(b, b'0'..=b'9'));
                if timestamp.is_some() || !digits_ok {
                    return Err(malformed);
                }
                let parsed = value.parse::<i64>().map_err(|_| malformed)?;
                timestamp = Some((parsed, value.to_owned()));
            }
            "v1" if signatures.len() < MAX_V1_SIGNATURES => {
                if let Some(sig) = decode_v1(value) {
                    signatures.push(sig);
                }
            }
            _ => {}
        }
    }
    match timestamp {
        Some((timestamp, timestamp_text)) if !signatures.is_empty() => {
            Ok(ParsedHeader { timestamp, timestamp_text, signatures })
        }
        _ => Err(malformed),
    }
}

fn unix_now() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
        // A clock before 1970: negative, so out of tolerance against any real timestamp.
        Err(_) => -1,
    }
}

/// Verifies the `Waysdrop-Signature` header of a v2 webhook against the RAW request body.
/// Returns `Ok(())` only when a `v1` signature matches one of `secrets` and the timestamp is
/// within tolerance. Pass every live secret during a rotation (current and previous); empty
/// entries are skipped.
///
/// Every secret is compared with every `v1` signature in constant time, with no early exit.
/// O(S * V + S * body length) for S secrets and V <= 8 signatures.
pub fn verify_webhook_v2(
    raw_body: &[u8],
    header: Option<&str>,
    secrets: &[&str],
    opts: VerifyWebhookV2Options,
) -> Result<(), WebhookSignatureError> {
    let header = match header {
        Some(h) if !h.is_empty() => h,
        _ => return Err(WebhookSignatureError::new(WebhookSignatureErrorReason::MissingHeader)),
    };
    let usable: Vec<&str> = secrets.iter().copied().filter(|s| !s.is_empty()).collect();
    if usable.is_empty() {
        return Err(WebhookSignatureError::new(WebhookSignatureErrorReason::NoSecrets));
    }
    let parsed = parse_header(header)?;
    let now = opts.now.unwrap_or_else(unix_now);
    // `t` is never negative, so a negative `now` is out of tolerance even with a huge tolerance.
    if now < 0 || now.abs_diff(parsed.timestamp) > opts.tolerance_seconds {
        return Err(WebhookSignatureError::new(WebhookSignatureErrorReason::TimestampOutOfTolerance));
    }

    let prefix = format!("{}.", parsed.timestamp_text);
    let mut matched = false;
    for secret in usable {
        // HMAC accepts a key of any length, so this never fails; skipping is the safe branch.
        let Ok(mut mac) = HmacSha256::new_from_slice(secret.as_bytes()) else { continue };
        mac.update(prefix.as_bytes());
        mac.update(raw_body);
        let expected = mac.finalize().into_bytes();
        for sig in &parsed.signatures {
            // `|=` on a bool, not `||`: no early exit.
            matched |= bool::from(expected.as_slice().ct_eq(sig.as_slice()));
        }
    }
    if matched {
        Ok(())
    } else {
        Err(WebhookSignatureError::new(WebhookSignatureErrorReason::SignatureMismatch))
    }
}

/// The account an event belongs to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct WebhookAccount {
    pub id: String,
}

/// Who brings a delivery: `data["object"]["method"]` of a `delivery.*` event. With `STORE`
/// the store brings the order itself: `courier` is null and `delivery.assigned` is not
/// sent. It is null on a store order not accepted yet, one the shopper collects, or one
/// from before this field. The list can grow.
pub mod delivery_method {
    pub const COURIER: &str = "courier";
    pub const WAREHOUSE: &str = "warehouse";
    pub const STORE: &str = "store";
}

/// A verified v2 event. `data` is the event's own JSON (`{"object": {...}, "previous": {...}}`);
/// read `data["object"]["object"]` for its kind. `type` is not checked against a list:
/// Waysdrop adds types over time, so keep a default branch when you match on it. Dedupe on
/// `id`; drop an event whose `sequence` is lower than one already applied for the same
/// `data.object.object` + `data.object.id`.
///
/// On `order.*` and `payment.*`, `total` and the other amounts are in US dollars; what the
/// shopper pays is in `charge`, in their currency.
///
/// The shape is not checked beyond JSON: a field the body lacks keeps its default (the spec's
/// vectors sign `{"id":"evt_1","type":"ping"}`). A field of the wrong JSON type is `InvalidJson`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct WebhookEventV2 {
    pub id: String,
    #[serde(rename = "type")]
    pub event_type: String,
    #[serde(rename = "apiVersion")]
    pub api_version: String,
    #[serde(rename = "createdAt")]
    pub created_at: String,
    pub livemode: bool,
    pub account: WebhookAccount,
    pub sequence: i64,
    pub data: serde_json::Value,
}

/// Verifies the signature (as [`verify_webhook_v2`]), then parses the body as strict UTF-8
/// JSON into a [`WebhookEventV2`]. A signed body that is invalid UTF-8, starts with a BOM or
/// is not JSON is `InvalidJson`. The signature is always checked first.
pub fn construct_webhook_event_v2(
    raw_body: &[u8],
    header: Option<&str>,
    secrets: &[&str],
    opts: VerifyWebhookV2Options,
) -> Result<WebhookEventV2, WebhookSignatureError> {
    verify_webhook_v2(raw_body, header, secrets, opts)?;
    let invalid = WebhookSignatureError::new(WebhookSignatureErrorReason::InvalidJson);
    let text = std::str::from_utf8(raw_body).map_err(|_| invalid)?;
    serde_json::from_str(text).map_err(|_| invalid)
}
