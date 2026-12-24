//! Sends calls with the key, and sends them again when that is safe.

use std::future::{Future, IntoFuture};
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use rand::Rng;
use reqwest::header::{HeaderValue, ACCEPT, CONTENT_TYPE, RETRY_AFTER};
use reqwest::{Method, StatusCode};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{Map, Value};

use super::list::CourierList;
use super::{CourierError, CourierErrorCode, CourierErrorDetails, CourierFailure, CourierFile};
use crate::client::is_valid_idempotency_key;

/// The longest we wait between two tries. A longer `Retry-After` is yours to plan.
const MAX_WAIT_SECONDS: f64 = 60.0;
/// The first wait when Waysdrop named none.
const FIRST_WAIT_SECONDS: f64 = 0.5;

/// The courier key. `Debug` hides it, and it has no `Display` and no `Serialize`.
#[derive(Clone)]
pub(crate) struct ApiKey(pub(crate) String);

impl std::fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ApiKey(hidden)")
    }
}

pub(crate) struct Transport {
    pub(crate) key: HeaderValue,
    pub(crate) base_url: String,
    pub(crate) timeout: Duration,
    pub(crate) max_retries: u32,
    pub(crate) http: reqwest::Client,
}

pub(crate) enum Body {
    Empty,
    /// The JSON bytes, made once; or why they could not be made.
    Json(Result<Vec<u8>, String>),
    Form {
        fields: Vec<(&'static str, String)>,
        file: CourierFile,
    },
}

impl Body {
    pub(crate) fn json(body: &impl Serialize) -> Self {
        Self::Json(serde_json::to_vec(body).map_err(|e| format!("the body is not JSON: {e}")))
    }

    pub(crate) fn form(fields: Vec<(&'static str, String)>, file: CourierFile) -> Self {
        Self::Form { fields, file }
    }
}

/// A path with ids in it, one for each `{}`. An empty id would reach another route (`/jobs/`
/// is the list), and `..` would climb out of this one, so only the letters of an id pass.
pub(crate) fn route(template: &str, ids: &[&str]) -> Result<String, String> {
    let mut parts = template.split("{}");
    let mut path = parts.next().unwrap_or_default().to_owned();
    for (id, part) in ids.iter().zip(parts) {
        let is_id = !id.is_empty()
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'));
        if !is_id {
            return Err(
                "the id is missing or is not an id from the courier API. Is it a rider who \
                        has not accepted the invitation yet? Then `id` is `None`."
                    .to_owned(),
            );
        }
        path.push_str(id);
        path.push_str(part);
    }
    Ok(path)
}

#[derive(Clone, Default)]
pub(crate) struct Options {
    pub(crate) timeout: Option<Duration>,
    pub(crate) correlation_id: Option<String>,
}

pub(crate) struct Request {
    pub(crate) operation: &'static str,
    pub(crate) method: Method,
    pub(crate) path: Result<String, String>,
    pub(crate) query: Vec<(&'static str, String)>,
    pub(crate) body: Body,
}

type CallFuture<T> = Pin<Box<dyn Future<Output = Result<T, CourierError>> + Send>>;

/// A call that is ready. Nothing is sent until you `.await` it. To stop it, drop the future
/// (for example with `tokio::select!`): that also ends the waits between tries.
#[must_use = "nothing is sent until you `.await` the call"]
pub struct CourierCall<T> {
    transport: Arc<Transport>,
    request: Request,
    options: Options,
    answer: PhantomData<fn() -> T>,
}

impl<T> CourierCall<T> {
    pub(crate) fn new(transport: Arc<Transport>, request: Request) -> Self {
        Self {
            transport,
            request,
            options: Options::default(),
            answer: PhantomData,
        }
    }

    /// How long one try of this call may take. Default: the client's `timeout`.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.options.timeout = Some(timeout);
        self
    }

    /// Your own id for this call, to find it in your logs and ours. A UUID is best. Left
    /// out: Waysdrop makes one.
    pub fn correlation_id(mut self, id: impl Into<String>) -> Self {
        self.options.correlation_id = Some(id.into());
        self
    }
}

impl<T: DeserializeOwned + Send + 'static> IntoFuture for CourierCall<T> {
    type Output = Result<T, CourierError>;
    type IntoFuture = CallFuture<T>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move { self.transport.send(self.request, self.options, None).await })
    }
}

/// A [`CourierCall`] that changes something. It has an `Idempotency-Key`, so Waysdrop never
/// does it twice.
#[must_use = "nothing is sent until you `.await` the call"]
pub struct CourierWrite<T> {
    call: CourierCall<T>,
    idempotency_key: Option<String>,
}

impl<T> CourierWrite<T> {
    pub(crate) fn new(transport: Arc<Transport>, request: Request) -> Self {
        Self {
            call: CourierCall::new(transport, request),
            idempotency_key: None,
        }
    }

    /// Makes the action safe to repeat: for 24 hours, the same key never acts twice. The SDK
    /// makes one for you and uses it again on its own retries. Pass your own, saved with the
    /// action, when you want to be able to repeat the call after your program restarts or
    /// after you stopped it. A new key for each action: 1 to 255 letters, digits, `_`, `.`,
    /// `:` or `-`. A UUID is best.
    pub fn idempotency_key(mut self, key: impl Into<String>) -> Self {
        self.idempotency_key = Some(key.into());
        self
    }

    /// How long one try of this call may take. Default: the client's `timeout`.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.call = self.call.timeout(timeout);
        self
    }

    /// Your own id for this call, to find it in your logs and ours. A UUID is best. Left
    /// out: Waysdrop makes one.
    pub fn correlation_id(mut self, id: impl Into<String>) -> Self {
        self.call = self.call.correlation_id(id);
        self
    }
}

impl<T: DeserializeOwned + Send + 'static> IntoFuture for CourierWrite<T> {
    type Output = Result<T, CourierError>;
    type IntoFuture = CallFuture<T>;

    fn into_future(self) -> Self::IntoFuture {
        let key = self.idempotency_key.unwrap_or_else(new_uuid);
        let call = self.call;
        Box::pin(async move {
            call.transport
                .send(call.request, call.options, Some(key))
                .await
        })
    }
}

impl<T> CourierList<T> {
    pub(crate) fn request(&self) -> Request {
        Request {
            operation: self.operation,
            method: Method::GET,
            path: self.path.clone(),
            query: self.query.clone(),
            body: Body::Empty,
        }
    }
}

/// A random (version 4) UUID.
fn new_uuid() -> String {
    let mut bytes: [u8; 16] = rand::random();
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

/// An error made here, before or without an answer.
pub(crate) fn local_failure(
    operation: &'static str,
    code: CourierErrorCode,
    message: impl Into<String>,
    next_step: impl Into<String>,
) -> CourierError {
    CourierError::Failed(Box::new(CourierFailure {
        code,
        message: message.into(),
        next_step: next_step.into(),
        status_code: None,
        details: CourierErrorDetails::default(),
        correlation_id: None,
        retry_after_seconds: None,
        idempotency_key: None,
        operation,
    }))
}

/// What every try of one call has in common.
#[derive(Clone, Copy)]
struct Context<'a> {
    operation: &'static str,
    idempotency_key: Option<&'a str>,
}

impl Context<'_> {
    /// One of the SDK's own three errors.
    fn failure(&self, code: CourierErrorCode, message: String) -> Box<CourierFailure> {
        let mut next_step = match code {
            CourierErrorCode::ConnectionFailed => "Check your network, then make the call again.",
            CourierErrorCode::RequestTimedOut => {
                "Make the call again, or give it a longer `timeout`."
            }
            _ => "Check `base_url` and any proxy in between. If they are right, try again later.",
        }
        .to_owned();
        if self.idempotency_key.is_some() {
            next_step.push_str(
                " The action may have happened: use the same `idempotency_key` (it is on this \
                 error) and nothing happens twice.",
            );
        }
        Box::new(CourierFailure {
            code,
            message,
            next_step,
            status_code: None,
            details: CourierErrorDetails::default(),
            correlation_id: None,
            retry_after_seconds: None,
            idempotency_key: self.idempotency_key.map(str::to_owned),
            operation: self.operation,
        })
    }
}

/// How long to wait before the same call is sent again, or `None` when it must not be.
///
/// Sent again: no answer, no answer in time, 429, a server that failed or was busy, and our own
/// first try that is still being handled. The `Idempotency-Key` makes that safe. Never by
/// status alone: `CODE_UNAVAILABLE` needs a new code from the receiver, and the old one would
/// count as a wrong guess.
///
/// The wait is `Retry-After` (or half a second), doubled for each retry before this one, at
/// most a minute, plus `jitter` (a random part of a second) so that servers don't come back
/// together.
fn retry_wait(failure: &CourierFailure, retries_done: u32, jitter: f64) -> Option<Duration> {
    use CourierErrorCode as Code;
    let again = match failure.code {
        Code::ConnectionFailed
        | Code::RequestTimedOut
        | Code::ServiceBusy
        | Code::InternalError
        | Code::IdempotencyRequestInProgress => true,
        // No code of ours: something in front of the API answered.
        Code::UnexpectedResponse => {
            matches!(failure.status_code, Some(429 | 500 | 502 | 503 | 504))
        }
        _ => failure.status_code == Some(429),
    };
    let first = failure
        .retry_after_seconds
        .map_or(FIRST_WAIT_SECONDS, |seconds| seconds as f64);
    if !again || first > MAX_WAIT_SECONDS {
        return None;
    }
    let doubled = first * f64::from(1u32 << retries_done.min(30));
    Some(Duration::from_secs_f64(
        doubled.min(MAX_WAIT_SECONDS) + jitter,
    ))
}

/// Seconds of a delta-seconds `Retry-After` (HTTP dates are ignored).
fn retry_after_header(value: Option<&HeaderValue>) -> Option<u64> {
    let text = value?.to_str().ok()?.trim();
    let digits = (1..=6).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit());
    if digits {
        text.parse().ok()
    } else {
        None
    }
}

/// `ConnectionRefused` and the like. Nothing else of the cause, which may hold the request.
fn network_kind(error: &reqwest::Error) -> String {
    let mut cause = std::error::Error::source(error);
    while let Some(current) = cause {
        if let Some(io) = current.downcast_ref::<std::io::Error>() {
            return format!(" ({:?})", io.kind());
        }
        cause = current.source();
    }
    String::new()
}

struct Answer {
    status: StatusCode,
    correlation_id: Option<String>,
    retry_after: Option<u64>,
    bytes: Vec<u8>,
}

/// Gives `data`, or the error the answer stands for.
fn open<T: DeserializeOwned>(
    answer: Answer,
    context: Context<'_>,
) -> Result<T, Box<CourierFailure>> {
    let status = answer.status.as_u16();
    // The text of an answer that is not ours is never repeated: we don't know who wrote it.
    let unexpected = |message: String| {
        let mut failure = context.failure(CourierErrorCode::UnexpectedResponse, message);
        failure.status_code = Some(status);
        failure.correlation_id = answer.correlation_id.clone();
        failure.retry_after_seconds = answer.retry_after;
        failure
    };
    if answer.status.is_redirection() {
        return Err(unexpected(format!(
            "The answer is a redirect (status {status}). It is not followed, because your key \
             would go along."
        )));
    }
    let foreign = || format!("The answer (status {status}) is not from the courier API.");
    let Ok(Value::Object(mut body)) = serde_json::from_slice::<Value>(&answer.bytes) else {
        return Err(unexpected(foreign()));
    };
    if answer.status.is_success() {
        let data = body.remove("data").ok_or_else(|| unexpected(foreign()))?;
        return serde_json::from_value(data).map_err(|_| {
            unexpected(format!(
                "The answer (status {status}) is not what this version of the SDK expects."
            ))
        });
    }

    let text = |map: &Map<String, Value>, name: &str| {
        map.get(name).and_then(Value::as_str).map(str::to_owned)
    };
    let Some(Value::Object(details)) = body.remove("details") else {
        return Err(unexpected(foreign()));
    };
    let Some(code) = text(&details, "code") else {
        return Err(unexpected(foreign()));
    };
    Err(Box::new(CourierFailure {
        code: CourierErrorCode::from(code.as_str()),
        message: text(&body, "message").unwrap_or_else(|| "This did not work.".to_owned()),
        next_step: text(&details, "nextStep")
            .unwrap_or_else(|| "See the error's code in the documentation.".to_owned()),
        status_code: Some(status),
        correlation_id: text(&body, "correlationId").or(answer.correlation_id),
        retry_after_seconds: answer
            .retry_after
            .or_else(|| details.get("retryAfterSeconds").and_then(Value::as_u64)),
        details: CourierErrorDetails(details),
        idempotency_key: context.idempotency_key.map(str::to_owned),
        operation: context.operation,
    }))
}

/// The bytes of a body and its `Content-Type`. Made once: every try sends the same.
async fn prepare(
    body: Body,
    operation: &'static str,
) -> Result<Option<(Vec<u8>, String)>, CourierError> {
    Ok(match body {
        Body::Empty => None,
        Body::Json(bytes) => Some((
            bytes.map_err(CourierError::InvalidArgument)?,
            "application/json".to_owned(),
        )),
        Body::Form { fields, file } => {
            let file = file.read(operation).await?;
            let boundary = format!("waysdrop-{:032x}", rand::random::<u128>());
            Some((
                multipart(&boundary, &fields, &file),
                format!("multipart/form-data; boundary={boundary}"),
            ))
        }
    })
}

/// The form of an upload. The file goes last, and always as `image`: its own name can say
/// something about a person. The boundary is random, so no value can end a part early.
fn multipart(boundary: &str, fields: &[(&str, String)], file: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(file.len() + 512);
    for (name, value) in fields {
        body.extend_from_slice(
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
                .as_bytes(),
        );
    }
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"image\"\r\n\
             Content-Type: application/octet-stream\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(file);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

/// Everything a try sends.
struct Prepared {
    method: Method,
    url: String,
    query: Vec<(&'static str, String)>,
    correlation_id: Option<String>,
    body: Option<(Vec<u8>, String)>,
}

impl Transport {
    pub(crate) async fn send<T: DeserializeOwned>(
        &self,
        request: Request,
        options: Options,
        idempotency_key: Option<String>,
    ) -> Result<T, CourierError> {
        let invalid = |why: &str| CourierError::InvalidArgument(why.to_owned());
        let path = request.path.map_err(CourierError::InvalidArgument)?;
        if idempotency_key
            .as_deref()
            .is_some_and(|k| !is_valid_idempotency_key(k))
        {
            return Err(invalid(
                "idempotency_key must be 1-255 characters of letters, digits and _ . : -",
            ));
        }
        let timeout = options.timeout.unwrap_or(self.timeout);
        if timeout.is_zero() {
            return Err(invalid("timeout must be above 0"));
        }
        if let Some(id) = &options.correlation_id {
            if id.is_empty() || !id.bytes().all(|b| b.is_ascii_graphic()) {
                return Err(invalid(
                    "correlation_id must be plain text without spaces. A UUID is best.",
                ));
            }
        }
        let prepared = Prepared {
            method: request.method,
            url: format!("{}/api/courier{path}", self.base_url),
            query: request.query,
            correlation_id: options.correlation_id,
            body: prepare(request.body, request.operation).await?,
        };
        let context = Context {
            operation: request.operation,
            idempotency_key: idempotency_key.as_deref(),
        };

        let mut retries = 0;
        loop {
            let failure = match self.attempt(&prepared, timeout, context).await {
                Ok(data) => return Ok(data),
                Err(failure) => failure,
            };
            let wait = (retries < self.max_retries)
                .then(|| retry_wait(&failure, retries, rand::thread_rng().gen::<f64>()))
                .flatten();
            let Some(wait) = wait else {
                return Err(CourierError::Failed(failure));
            };
            tokio::time::sleep(wait).await;
            retries += 1;
        }
    }

    async fn attempt<T: DeserializeOwned>(
        &self,
        prepared: &Prepared,
        timeout: Duration,
        context: Context<'_>,
    ) -> Result<T, Box<CourierFailure>> {
        let mut request = self
            .http
            .request(prepared.method.clone(), &prepared.url)
            .header(ACCEPT, "application/json")
            .header("api-key", self.key.clone());
        if !prepared.query.is_empty() {
            request = request.query(&prepared.query);
        }
        if let Some(id) = &prepared.correlation_id {
            request = request.header("X-Correlation-Id", id);
        }
        if let Some(key) = context.idempotency_key {
            request = request.header("Idempotency-Key", key);
        }
        if let Some((bytes, content_type)) = &prepared.body {
            request = request
                .header(CONTENT_TYPE, content_type)
                .body(bytes.clone());
        }

        let exchange = async {
            let response = request.send().await?;
            let header = |name: &str| {
                response
                    .headers()
                    .get(name)
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_owned)
            };
            Ok::<_, reqwest::Error>(Answer {
                status: response.status(),
                correlation_id: header("X-Correlation-Id"),
                retry_after: retry_after_header(response.headers().get(RETRY_AFTER)),
                bytes: response.bytes().await?.to_vec(),
            })
        };
        let late = || {
            context.failure(
                CourierErrorCode::RequestTimedOut,
                format!("No answer within {} milliseconds.", timeout.as_millis()),
            )
        };
        match tokio::time::timeout(timeout, exchange).await {
            Err(_) => Err(late()),
            Ok(Err(error)) if error.is_timeout() => Err(late()),
            Ok(Err(error)) => Err(context.failure(
                CourierErrorCode::ConnectionFailed,
                format!("Could not reach Waysdrop{}.", network_kind(&error)),
            )),
            Ok(Ok(answer)) => open(answer, context),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failure(code: &str, status: Option<u16>, retry_after: Option<u64>) -> CourierFailure {
        let context = Context {
            operation: "accept_job",
            idempotency_key: None,
        };
        let mut failure = context.failure(CourierErrorCode::from(code), String::new());
        failure.status_code = status;
        failure.retry_after_seconds = retry_after;
        *failure
    }

    fn seconds(
        code: &str,
        status: Option<u16>,
        after: Option<u64>,
        done: u32,
        jitter: f64,
    ) -> Option<f64> {
        retry_wait(&failure(code, status, after), done, jitter).map(|d| d.as_secs_f64())
    }

    #[test]
    fn the_wait_is_retry_after_doubled_with_a_random_part_and_at_most_a_minute() {
        let limited = |after, done, jitter| seconds("RATE_LIMITED", Some(429), after, done, jitter);
        assert_eq!(limited(None, 0, 0.0), Some(0.5));
        assert_eq!(limited(None, 1, 0.0), Some(1.0));
        assert_eq!(limited(Some(10), 0, 0.25), Some(10.25));
        assert_eq!(limited(Some(10), 1, 0.0), Some(20.0));
        assert_eq!(limited(Some(40), 1, 0.0), Some(60.0));
        assert_eq!(limited(Some(61), 0, 0.0), None);
        assert_eq!(limited(None, 200, 0.0), Some(60.0));
    }

    #[test]
    fn only_the_failures_of_the_table_are_sent_again() {
        let again: [(&str, Option<u16>); 11] = [
            ("CONNECTION_FAILED", None),
            ("REQUEST_TIMED_OUT", None),
            ("RATE_LIMITED", Some(429)),
            ("SOMETHING_NEW", Some(429)),
            ("SERVICE_BUSY", Some(503)),
            ("INTERNAL_ERROR", Some(500)),
            ("IDEMPOTENCY_REQUEST_IN_PROGRESS", Some(409)),
            ("UNEXPECTED_RESPONSE", Some(500)),
            ("UNEXPECTED_RESPONSE", Some(502)),
            ("UNEXPECTED_RESPONSE", Some(503)),
            ("UNEXPECTED_RESPONSE", Some(504)),
        ];
        for (code, status) in again {
            assert_eq!(
                seconds(code, status, None, 0, 0.0),
                Some(0.5),
                "{code} {status:?}"
            );
        }
        let never: [(&str, u16); 11] = [
            ("VALIDATION_FAILED", 400),
            ("API_KEY_INVALID", 401),
            ("ALREADY_ASSIGNED", 409),
            ("CODE_UNAVAILABLE", 409),
            ("CODE_UNAVAILABLE", 503),
            ("CODE_LOCKED", 423),
            ("SOMETHING_NEW", 500),
            ("SOMETHING_NEW", 503),
            ("UNEXPECTED_RESPONSE", 200),
            ("UNEXPECTED_RESPONSE", 307),
            ("UNEXPECTED_RESPONSE", 404),
        ];
        for (code, status) in never {
            assert_eq!(
                seconds(code, Some(status), Some(0), 0, 0.0),
                None,
                "{code} {status}"
            );
        }
    }

    #[test]
    fn an_id_that_would_reach_another_path_is_refused() {
        assert_eq!(
            route("/jobs/{}/accept", &["ab-1_C"]),
            Ok("/jobs/ab-1_C/accept".to_owned())
        );
        for id in ["", "..", ".", "a/b", "a?b", "a#b", "%2e%2e", "a b", "é"] {
            assert!(route("/jobs/{}", &[id]).is_err(), "{id:?}");
        }
    }
}
