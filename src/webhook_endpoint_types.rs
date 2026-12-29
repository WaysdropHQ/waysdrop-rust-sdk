//! Types of webhook setup (`client.webhooks()`, `/v2/webhooks`).
//!
//! Every value the server sends back is open: the fields are `String`, so an unknown value
//! never fails a decode. What you send is a closed enum.

use std::fmt;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------- secret

/// An endpoint's signing secret (`whsec_...`): it checks the signature of what you receive.
/// Save it at once: it is never shown again. `Debug` prints `WebhookSecret(***)`, so a log
/// line cannot leak it. There is no `Display` and no `Serialize`: read it with
/// [`WebhookSecret::expose`] where you must store it.
#[derive(Clone, PartialEq, Eq, Deserialize)]
pub struct WebhookSecret(String);

impl WebhookSecret {
    /// The raw secret, for storing it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for WebhookSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("WebhookSecret(***)")
    }
}

// ---------------------------------------------------------------- endpoints

/// How an endpoint is sent events. `V2`: signed with the endpoint's own secret. `Legacy`: the
/// old `{ event, data }` format, only on endpoints made from an API key's old webhook address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum WebhookEndpointFormat {
    V2,
    Legacy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum WebhookEndpointStatus {
    Enabled,
    /// Also cancels what was waiting to be sent.
    Disabled,
}

/// About a signing secret, never the secret itself.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct WebhookSecretInfo {
    /// Its first 10 characters, to tell two secrets apart.
    pub prefix: String,
    pub created_at: String,
    /// Until when the secret before it still signs; `None` when it doesn't.
    pub previous_expires_at: Option<String>,
}

/// An address of yours that Waysdrop sends events to.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct WebhookEndpoint {
    pub id: String,
    pub url: String,
    pub description: Option<String>,
    /// Event types, or `*` for every event.
    pub enabled_events: Vec<String>,
    /// The version of the event bodies: `2026-11-25`.
    pub api_version: String,
    /// `v2` or `legacy`.
    pub format: String,
    /// `enabled` or `disabled`.
    pub status: String,
    /// Who switched it off. `manual`: you did. `gone`: your address answered 410. `failing`:
    /// your address accepted nothing for 3 days.
    pub disabled_reason: Option<String>,
    pub disabled_at: Option<String>,
    /// `true` on the live API, `false` on staging.
    pub livemode: bool,
    /// The key a `legacy` endpoint belongs to; `None` on `v2`.
    pub api_key_id: Option<String>,
    /// `None` on a `legacy` endpoint that has no signing secret.
    pub secret: Option<WebhookSecretInfo>,
    /// Since when every attempt failed; `None` after a success.
    pub failing_since: Option<String>,
    pub last_success_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// The body of `create_endpoint`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateWebhookEndpoint {
    /// `https`, reachable from the internet, on port 443 or 1024 to 65535, without a user name
    /// or password. At most 2048 characters.
    pub url: String,
    /// 1 to 40 event types, or `*` for every event, also the ones Waysdrop adds later. `ping`
    /// can't be chosen: it is only sent by `webhooks().ping`.
    pub enabled_events: Vec<String>,
    /// A note for your team, at most 280 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Left out: the newest version.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_version: Option<String>,
}

impl CreateWebhookEndpoint {
    pub fn new<S: Into<String>>(
        url: impl Into<String>,
        enabled_events: impl IntoIterator<Item = S>,
    ) -> Self {
        Self {
            url: url.into(),
            enabled_events: enabled_events.into_iter().map(Into::into).collect(),
            description: None,
            api_version: None,
        }
    }
}

/// What `update_endpoint` changes. A field left `None` stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateWebhookEndpoint {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// An empty text changes nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Removes the note. It wins over `description`.
    #[serde(skip)]
    pub remove_description: bool,
    /// Replaces the whole list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled_events: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_version: Option<String>,
    /// `V2` moves a `legacy` endpoint to the new format. There is no way back.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<WebhookEndpointFormat>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<WebhookEndpointStatus>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct WebhookEndpointCreated {
    pub endpoint: WebhookEndpoint,
    /// Checks the signature. Save it now: it is never shown again.
    pub secret: WebhookSecret,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct WebhookEndpointUpdated {
    pub endpoint: WebhookEndpoint,
    /// Only when a `legacy` endpoint without a secret moved to `v2`. Save it now.
    #[serde(default)]
    pub secret: Option<WebhookSecret>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct WebhookEndpointList {
    pub items: Vec<WebhookEndpoint>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct WebhookEndpointDeleted {
    pub id: String,
    pub deleted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct WebhookSecretRotated {
    /// The new secret. Save it now: it is never shown again.
    pub secret: WebhookSecret,
    /// When the old one stops signing; `None` when it already has.
    pub previous_expires_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct WebhookPingSent {
    pub event_id: String,
    /// Read it with `webhooks().get_delivery` to see how the ping went.
    pub delivery_id: String,
}

// ---------------------------------------------------------------- catalogue

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct WebhookEventTypeInfo {
    pub r#type: String,
    /// What `data.object` is in this event.
    pub object: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct WebhookEventCatalogue {
    pub api_versions: Vec<String>,
    pub types: Vec<WebhookEventTypeInfo>,
}

// ---------------------------------------------------------------- deliveries

/// `Failed`: we stopped trying. `Cancelled`: the endpoint was switched off or deleted before
/// it could be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum WebhookDeliveryStatus {
    Pending,
    Sending,
    Succeeded,
    Failed,
    Cancelled,
}

impl WebhookDeliveryStatus {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Sending => "sending",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }
}

/// One event on its way to one endpoint, with all its attempts.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct WebhookDelivery {
    /// The same as the `Waysdrop-Delivery-Id` header.
    pub id: String,
    pub endpoint_id: String,
    /// `evt_...`: the same as `id` of the event you receive.
    pub event_id: String,
    /// On a `legacy` endpoint the old name, such as `p2p.delivery.created`.
    pub event_type: String,
    /// `pending`, `sending`, `succeeded`, `failed` or `cancelled`.
    pub status: String,
    pub attempts: u32,
    pub next_attempt_at: Option<String>,
    pub last_attempt_at: Option<String>,
    /// We stop trying at this time.
    pub deadline_at: String,
    /// The HTTP status your address answered with.
    pub response_status: Option<u32>,
    pub latency_ms: Option<u64>,
    /// Why the last attempt failed: `TIMEOUT`, `CONNECTION_FAILED`, `DNS_FAILED`,
    /// `TLS_FAILED`, `URL_REFUSED`, `HTTP_STATUS` (see `response_status`),
    /// `REDIRECT_NOT_FOLLOWED`, `API_KEY_INACTIVE`, `NOT_A_LEGACY_EVENT`, `NOT_A_V2_EVENT`,
    /// `INTERNAL_ERROR`, `ENDPOINT_DISABLED`, `MAX_ATTEMPTS` or `DEADLINE_EXCEEDED`. New codes
    /// can be added.
    pub error_code: Option<String>,
    /// The first 1024 characters of what your address answered.
    pub response_body: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// What was sent.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct WebhookDeliveryRequest {
    /// The exact text we sent; `None` before the first attempt.
    pub body: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct WebhookDeliveryDetail {
    #[serde(flatten)]
    pub delivery: WebhookDelivery,
    pub request: WebhookDeliveryRequest,
}

/// Filters of `list_deliveries`. Unset fields are left out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListWebhookDeliveriesParams {
    /// 1 to 50. Default 20.
    pub limit: Option<u32>,
    /// `page.next_cursor` of the page before.
    pub cursor: Option<String>,
    pub status: Option<WebhookDeliveryStatus>,
    pub event_type: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct WebhookDeliveryPageInfo {
    pub limit: u32,
    /// `None` on the last page.
    pub next_cursor: Option<String>,
}

/// Newest first.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct WebhookDeliveryPage {
    pub items: Vec<WebhookDelivery>,
    pub page: WebhookDeliveryPageInfo,
}

// ---------------------------------------------------------------- replay

/// A time of a replay: a [`SystemTime`] (sent in UTC, ISO 8601), or ISO 8601 text sent as
/// given, such as a `next_from`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebhookTime {
    At(SystemTime),
    Text(String),
}

impl From<SystemTime> for WebhookTime {
    fn from(time: SystemTime) -> Self {
        Self::At(time)
    }
}

impl From<&str> for WebhookTime {
    fn from(text: &str) -> Self {
        Self::Text(text.to_string())
    }
}

impl From<String> for WebhookTime {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

/// Which events a replay sends again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum WebhookReplayScope {
    /// The default: also what your address already accepted.
    All,
    /// What it never accepted, or was never sent.
    Undelivered,
    /// Only what we tried to send and could not.
    Failed,
}

/// The body of `replay`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayWebhooks {
    /// From this time on, at most 28 days ago.
    pub from: WebhookTime,
    /// Up to, not including, this time: at most 7 days after `from`.
    pub to: WebhookTime,
    /// At most 40. Left out: everything the endpoint is sent.
    pub types: Option<Vec<String>>,
    pub scope: Option<WebhookReplayScope>,
}

impl ReplayWebhooks {
    pub fn new(from: impl Into<WebhookTime>, to: impl Into<WebhookTime>) -> Self {
        Self {
            from: from.into(),
            to: to.into(),
            types: None,
            scope: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct WebhookReplayQueued {
    /// How many events are on their way again.
    pub queued: u32,
    /// There is more: call again with this as `from`. `None` when done.
    pub next_from: Option<String>,
}
