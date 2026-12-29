use std::fmt;

use serde_json::{Map, Value};

use super::{CourierErrorCode, FieldError, StopFailRefusal, COURIER_ERRORS};

/// One row of [`COURIER_ERRORS`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CourierErrorInfo {
    /// The code.
    pub code: CourierErrorCode,
    /// The HTTP status it comes with.
    pub status: u16,
    /// What it means.
    pub meaning: &'static str,
    /// What to do about it.
    pub what_to_do: &'static str,
}

impl CourierErrorCode {
    /// Status, meaning and what to do. `None` for a code of the SDK itself and for one this
    /// version does not know.
    pub fn info(&self) -> Option<&'static CourierErrorInfo> {
        COURIER_ERRORS.iter().find(|row| row.code == *self)
    }
}

/// Why a courier call did not work.
///
/// It never contains your API key.
///
/// ```no_run
/// use waysdrop::courier::{CourierClient, CourierError, CourierErrorCode};
///
/// async fn show(courier: &CourierClient) {
///     if let Err(error) = courier.get_courier_account().await {
///         match &error {
///             CourierError::Failed(failure) if failure.code == CourierErrorCode::ApiKeyRevoked => {
///                 eprintln!("Make a new key.")
///             }
///             CourierError::Failed(failure) => {
///                 eprintln!("{} {} {:?}", failure.code, failure.next_step, failure.correlation_id)
///             }
///             other => eprintln!("{other}"),
///         }
///     }
/// }
/// ```
#[derive(Debug)]
#[non_exhaustive]
pub enum CourierError {
    /// Nothing was sent: an argument or a setting is wrong, and the text says which.
    InvalidArgument(String),
    /// The call did not work. Everything about it is inside.
    Failed(Box<CourierFailure>),
}

impl CourierError {
    /// Everything about a call that did not work; `None` for a wrong argument.
    pub fn failure(&self) -> Option<&CourierFailure> {
        match self {
            Self::Failed(failure) => Some(failure),
            Self::InvalidArgument(_) => None,
        }
    }

    /// The stable name of the problem; `None` for a wrong argument.
    ///
    /// ```no_run
    /// # use waysdrop::courier::{CourierError, CourierErrorCode};
    /// # fn f(error: CourierError) {
    /// if error.code() == Some(&CourierErrorCode::CodeInvalid) {
    ///     // Ask the receiver again.
    /// }
    /// # }
    /// ```
    pub fn code(&self) -> Option<&CourierErrorCode> {
        self.failure().map(|failure| &failure.code)
    }
}

impl fmt::Display for CourierError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidArgument(why) => write!(f, "waysdrop courier: {why}"),
            Self::Failed(failure) => write!(
                f,
                "waysdrop courier: {}: {} ({})",
                failure.operation, failure.message, failure.code
            ),
        }
    }
}

impl std::error::Error for CourierError {}

/// A call that did not work. Decide on `code`, never on `message`; for a code you don't know,
/// go by `status_code`.
#[derive(Debug)]
#[non_exhaustive]
pub struct CourierFailure {
    /// The stable name of the problem. New ones can appear.
    pub code: CourierErrorCode,
    /// What went wrong, for people.
    pub message: String,
    /// What to do now, in a sentence for you and your team.
    pub next_step: String,
    /// The HTTP status. `None` when there was no answer.
    pub status_code: Option<u16>,
    /// More about it, for your code.
    pub details: CourierErrorDetails,
    /// The id of this call. Log it, and send it to Waysdrop support. `None` when there was no
    /// answer.
    pub correlation_id: Option<String>,
    /// Wait this long before you try again. `None` when Waysdrop didn't say.
    pub retry_after_seconds: Option<u64>,
    /// The key this write was sent with, also when the SDK made it. Send it again to repeat
    /// the same action safely. `None` for a call that has none.
    pub idempotency_key: Option<String>,
    /// The method you called, such as `accept_job`.
    pub operation: &'static str,
}

/// `details` of an error. Which parts are there depends on `code`: see each code.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CourierErrorDetails(pub(crate) Map<String, Value>);

impl CourierErrorDetails {
    /// Any part, by the name the API gives it.
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.0.get(name)
    }

    fn text(&self, name: &str) -> Option<&str> {
        self.0.get(name)?.as_str()
    }

    fn number(&self, name: &str) -> Option<u64> {
        self.0.get(name)?.as_u64()
    }

    /// `VALIDATION_FAILED`: one entry for each bad field. Empty for any other error.
    pub fn errors(&self) -> Vec<FieldError> {
        self.0
            .get("errors")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(|entry| serde_json::from_value(entry.clone()).ok())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// `STOPS_INVALID_INPUT`: the bad field.
    pub fn field(&self) -> Option<&str> {
        self.text("field")
    }

    /// A finer reason, for example a `RiderIneligibleReason` with `RIDER_NOT_ELIGIBLE`.
    pub fn reason(&self) -> Option<&str> {
        self.text("reason")
    }

    /// `STOP_TRANSITION_CONFLICT`: why a drop-off can't be failed yet.
    pub fn refusal(&self) -> Option<StopFailRefusal> {
        self.text("refusal").map(StopFailRefusal::from)
    }

    /// `STOP_TRANSITION_CONFLICT`: when the stop can be failed.
    pub fn can_fail_at(&self) -> Option<&str> {
        self.text("canFailAt")
    }

    /// `STOP_TRANSITION_CONFLICT`: when the last wait ends.
    pub fn grace_ends_at(&self) -> Option<&str> {
        self.text("graceEndsAt")
    }

    /// `CODE_INVALID`: tries left. `None` when no code was sent.
    pub fn attempts_left(&self) -> Option<u64> {
        self.number("attemptsLeft")
    }

    /// `TOO_FAR_FROM_STOP`: how far the rider is, in metres.
    pub fn distance_m(&self) -> Option<f64> {
        self.0.get("distanceM")?.as_f64()
    }

    /// `JOB_RIDER_CHANGED`: who has the job now. It can be missing: read the job.
    pub fn rider_id(&self) -> Option<&str> {
        self.text("riderId")
    }

    /// `API_KEY_SCOPE_REQUIRED`: the permission the key lacks.
    pub fn scope(&self) -> Option<&str> {
        self.text("scope")
    }

    /// `RATE_LIMITED`: which limit.
    pub fn limit(&self) -> Option<&str> {
        self.text("limit")
    }

    /// `RATE_LIMITED`: the most it allows.
    pub fn max(&self) -> Option<u64> {
        self.number("max")
    }
}
