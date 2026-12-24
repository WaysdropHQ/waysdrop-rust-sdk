#![doc = include_str!("guide.md")]
#![warn(missing_docs)]

#[macro_use]
mod enums;
mod client;
// Made from the API contract; see `contract/generate.rs`.
#[rustfmt::skip]
mod contract;
mod error;
mod events;
mod file;
mod http;
mod list;

pub use client::{CourierClient, CourierClientOptions};
pub use contract::*;
use enums::Hidden;
pub use error::{CourierError, CourierErrorDetails, CourierErrorInfo, CourierFailure};
pub use events::{construct_courier_event, CourierEvent, CourierEventAccount, CourierEventData};
pub use file::CourierFile;
pub use http::{CourierCall, CourierWrite};
pub use list::{CourierItems, CourierList, Page};

pub use crate::webhooks_v2::{
    VerifyWebhookV2Options, WebhookSignatureError, WebhookSignatureErrorReason,
    WEBHOOK_V2_DEFAULT_TOLERANCE_SECONDS, WEBHOOK_V2_SIGNATURE_HEADER,
};

use serde::{Deserialize, Deserializer, Serialize};

/// What `get_job` answers: a request you can take, or a job you have.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
#[non_exhaustive]
pub enum JobOrRequest {
    /// A job your riders may take.
    Request(Box<JobRequest>),
    /// A job you accepted.
    Job(Box<Job>),
    /// Something this version does not know (`object` has another value).
    Unknown(serde_json::Value),
}

impl JobOrRequest {
    /// The request, when it is one.
    pub fn as_request(&self) -> Option<&JobRequest> {
        match self {
            Self::Request(request) => Some(request),
            _ => None,
        }
    }

    /// The job, when it is one.
    pub fn as_job(&self) -> Option<&Job> {
        match self {
            Self::Job(job) => Some(job),
            _ => None,
        }
    }
}

impl<'de> Deserialize<'de> for JobOrRequest {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        let kind = value.get("object").and_then(serde_json::Value::as_str);
        let parsed = match kind {
            Some("job_request") => serde_json::from_value(value).map(Self::Request),
            Some("job") => serde_json::from_value(value).map(Self::Job),
            _ => Ok(Self::Unknown(value)),
        };
        parsed.map_err(serde::de::Error::custom)
    }
}

/// Where a practice job asks the rider to stand: `location` for that stop.
impl From<&PracticePoint> for RiderLocation {
    fn from(point: &PracticePoint) -> Self {
        Self::new(point.lat, point.lon)
    }
}

impl MoneyWire {
    /// The amount as a whole number of minor units (kobo, cents). `None` when the text is not
    /// a whole number. No float is involved.
    pub fn minor_units(&self) -> Option<i128> {
        let digits = self
            .amount_minor
            .strip_prefix('-')
            .unwrap_or(&self.amount_minor);
        let whole = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
        if whole {
            self.amount_minor.parse().ok()
        } else {
            None
        }
    }
}
