use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

use super::CourierEventObject;
use crate::webhooks_v2::{
    verify_webhook_v2, VerifyWebhookV2Options, WebhookSignatureError, WebhookSignatureErrorReason,
};

/// A verified webhook. Match on `data.object`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct CourierEvent {
    /// `evt_` and a UUID. The same event can come twice, with the same id: skip one you have
    /// handled.
    pub id: String,
    /// What happened, such as `job.requested`. New types can appear.
    #[serde(rename = "type")]
    pub event_type: String,
    /// The shape of the body.
    pub api_version: String,
    /// When it happened.
    pub created_at: String,
    /// `true`: a real job. `false`: a practice job. For the test `ping` it follows the
    /// address it was sent to.
    pub livemode: bool,
    /// The Waysdrop account your webhook address belongs to.
    pub account: CourierEventAccount,
    /// Goes up for each job, rider or vehicle (`data.object.id()`). Skip an event lower than
    /// the last one you used. It can jump.
    pub sequence: i64,
    /// What it is about.
    pub data: CourierEventData,
}

/// The account of an event.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct CourierEventAccount {
    /// Its id.
    pub id: String,
}

/// `data` of an event.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[non_exhaustive]
pub struct CourierEventData {
    /// The job, rider or vehicle, as it is after the change.
    pub object: CourierEventObject,
    /// Only the changed fields, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous: Option<Map<String, Value>>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Envelope {
    id: String,
    #[serde(rename = "type")]
    event_type: String,
    api_version: String,
    created_at: String,
    livemode: bool,
    account: CourierEventAccount,
    sequence: i64,
    data: EnvelopeData,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct EnvelopeData {
    object: Value,
    previous: Option<Map<String, Value>>,
}

impl<'de> Deserialize<'de> for CourierEvent {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let envelope = Envelope::deserialize(deserializer)?;
        let object = CourierEventObject::parse(&envelope.event_type, envelope.data.object)
            .map_err(serde::de::Error::custom)?;
        Ok(Self {
            id: envelope.id,
            event_type: envelope.event_type,
            api_version: envelope.api_version,
            created_at: envelope.created_at,
            livemode: envelope.livemode,
            account: envelope.account,
            sequence: envelope.sequence,
            data: CourierEventData {
                object,
                previous: envelope.data.previous,
            },
        })
    }
}

/// Checks that a webhook came from Waysdrop, and gives you the event. Needs no API key.
///
/// - `raw_body`: the bytes exactly as they arrived. Don't parse them and write them again: the
///   signature would not match.
/// - `signature`: the `Waysdrop-Signature` header.
/// - `secrets`: the secret of this webhook address (`whsec_...`). While you replace it, pass
///   the new one and the old one; empty ones are skipped.
///
/// An error means it did not come from Waysdrop, or is more than 5 minutes old: answer with
/// status 400 and do nothing with it.
///
/// ```no_run
/// use waysdrop::courier::{construct_courier_event, CourierEventObject, VerifyWebhookV2Options};
///
/// /// Returns the status to answer with.
/// fn receive(raw_body: &[u8], signature: Option<&str>, secret: &str) -> u16 {
///     let Ok(event) =
///         construct_courier_event(raw_body, signature, &[secret], VerifyWebhookV2Options::default())
///     else {
///         return 400;
///     };
///     if let CourierEventObject::JobRequested(job) = &event.data.object {
///         println!("job {} is waiting", job.id);
///     }
///     200
/// }
/// ```
pub fn construct_courier_event(
    raw_body: &[u8],
    signature: Option<&str>,
    secrets: &[&str],
    options: VerifyWebhookV2Options,
) -> Result<CourierEvent, WebhookSignatureError> {
    verify_webhook_v2(raw_body, signature, secrets, options)?;
    serde_json::from_slice(raw_body).map_err(|_| WebhookSignatureError {
        reason: WebhookSignatureErrorReason::InvalidJson,
    })
}
