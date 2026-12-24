use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;
use std::time::Duration;

use reqwest::header::HeaderValue;
use reqwest::Method;

use super::http::{ApiKey, Body, CourierCall, CourierWrite, Options, Request, Transport};
use super::list::CourierList;
use super::CourierError;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_RETRIES: u32 = 2;
const MOST_RETRIES: u32 = 10;

const BASE_URL: &str = "https://api.waysdrop.com";
const STAGING_BASE_URL: &str = "https://staging-api.waysdrop.com";

/// The settings of a [`CourierClient`]. Only the key is needed.
#[derive(Debug, Clone)]
pub struct CourierClientOptions {
    api_key: ApiKey,
    base_url: Option<String>,
    timeout: Duration,
    max_retries: u32,
}

impl CourierClientOptions {
    /// `api_key` is the key from the courier website, under API. It decides everything:
    /// `wsc_test_...` works with practice jobs, `wsc_live_...` with real ones. Keep it on your
    /// server, in an environment variable or a secret store.
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            api_key: ApiKey(api_key.into()),
            base_url: None,
            timeout: DEFAULT_TIMEOUT,
            max_retries: DEFAULT_RETRIES,
        }
    }

    /// Another address for the API, for example a test server of your own. Must be `https`,
    /// or this computer.
    pub fn base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = Some(base_url.into());
        self
    }

    /// How long one try may take. Default 30 seconds.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// How many times a call is sent again when that is safe. Default 2; 0 turns it off.
    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.max_retries = max_retries;
        self
    }
}

impl From<&str> for CourierClientOptions {
    fn from(api_key: &str) -> Self {
        Self::new(api_key)
    }
}

impl From<String> for CourierClientOptions {
    fn from(api_key: String) -> Self {
        Self::new(api_key)
    }
}

/// Runs your courier company's Waysdrop jobs from your own server.
///
/// ```no_run
/// use waysdrop::courier::{CourierClient, CourierError};
///
/// async fn run() -> Result<(), CourierError> {
///     let key = std::env::var("WAYSDROP_COURIER_KEY").unwrap_or_default();
///     let courier = CourierClient::new(key)?;
///     let account = courier.get_courier_account().await?;
///     println!("{}", account.company.name);
///     Ok(())
/// }
/// ```
///
/// Every method has the name of the API's operation, and takes, in this order: the ids in the
/// path, then the body or the filters. It returns a call: set options on it
/// (`.timeout(..)`, `.correlation_id(..)`, and for a change `.idempotency_key(..)`), then
/// `.await` it. You get the answer's `data`, or a [`CourierError`].
///
/// Cloning is cheap, and clones share their connections.
#[derive(Clone)]
pub struct CourierClient {
    transport: Arc<Transport>,
}

impl CourierClient {
    /// `CourierClient::new(key)`, or `new(CourierClientOptions::new(key).max_retries(0))`.
    pub fn new(options: impl Into<CourierClientOptions>) -> Result<Self, CourierError> {
        let options = options.into();
        let key = check_key(&options.api_key.0)?;
        // Keys of our staging system start with wsc_staging_ and work only there.
        let home = if options.api_key.0.starts_with("wsc_staging_") {
            STAGING_BASE_URL
        } else {
            BASE_URL
        };
        let base_url = check_base_url(options.base_url.as_deref().unwrap_or(home))?;
        if options.timeout.is_zero() {
            return Err(invalid("timeout must be above 0"));
        }
        if options.max_retries > MOST_RETRIES {
            return Err(invalid("max_retries must be from 0 to 10"));
        }
        // A redirect that is followed would carry the key to another address.
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| invalid("the HTTP client could not be set up on this computer"))?;
        Ok(Self {
            transport: Arc::new(Transport {
                key,
                base_url,
                timeout: options.timeout,
                max_retries: options.max_retries,
                http,
            }),
        })
    }

    /// The address the calls go to.
    pub fn base_url(&self) -> &str {
        &self.transport.base_url
    }

    pub(crate) fn call<T>(
        &self,
        operation: &'static str,
        method: Method,
        path: Result<String, String>,
        query: Vec<(&'static str, String)>,
        body: Body,
    ) -> CourierCall<T> {
        CourierCall::new(
            self.transport.clone(),
            Request {
                operation,
                method,
                path,
                query,
                body,
            },
        )
    }

    pub(crate) fn write<T>(
        &self,
        operation: &'static str,
        method: Method,
        path: Result<String, String>,
        body: Body,
    ) -> CourierWrite<T> {
        let request = Request {
            operation,
            method,
            path,
            query: Vec::new(),
            body,
        };
        CourierWrite::new(self.transport.clone(), request)
    }

    pub(crate) fn list<T>(
        &self,
        operation: &'static str,
        path: Result<String, String>,
        query: Vec<(&'static str, String)>,
    ) -> CourierList<T> {
        CourierList {
            transport: self.transport.clone(),
            operation,
            path,
            query,
            options: Options::default(),
            item: PhantomData,
        }
    }
}

impl fmt::Debug for CourierClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CourierClient")
            .field("base_url", &self.transport.base_url)
            .finish_non_exhaustive()
    }
}

fn invalid(why: &str) -> CourierError {
    CourierError::InvalidArgument(why.to_owned())
}

/// The key's own words, never the key: it must not reach a log.
fn check_key(key: &str) -> Result<HeaderValue, CourierError> {
    if key.is_empty() {
        return Err(invalid(
            "the API key is missing. Make a test key on the courier website, under API, and pass \
             it in: CourierClient::new(std::env::var(\"WAYSDROP_COURIER_KEY\")...)",
        ));
    }
    if key.starts_with("wsp_") {
        return Err(invalid(
            "this is a merchant key (wsp_). The courier API needs a courier key, which starts \
             with wsc_. Make one on the courier website, under API.",
        ));
    }
    // Only its shape: Waysdrop says exactly what is wrong with the rest.
    let shaped = key.strip_prefix("wsc_").is_some_and(|rest| {
        !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    });
    let header = shaped.then(|| HeaderValue::from_str(key).ok()).flatten();
    let Some(mut header) = header else {
        return Err(invalid(
            "this is not a courier key. It starts with wsc_test_ or wsc_live_ and has no spaces \
             or line breaks. Copy it again.",
        ));
    };
    header.set_sensitive(true);
    Ok(header)
}

/// The key goes to this address, so it must be encrypted on the way.
fn check_base_url(text: &str) -> Result<String, CourierError> {
    let url = url::Url::parse(text)
        .map_err(|_| invalid("base_url must be a full address, such as https://api.example.com"))?;
    let here = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if !(url.scheme() == "https" || (url.scheme() == "http" && here)) {
        return Err(invalid("base_url must start with https://"));
    }
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(invalid(
            "base_url must be only an address: no password, ? or #",
        ));
    }
    Ok(url.as_str().trim_end_matches('/').to_owned())
}
