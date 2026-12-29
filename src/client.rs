use std::time::Duration;
use percent_encoding::{percent_decode_str, utf8_percent_encode, NON_ALPHANUMERIC};
use serde_json::{json, Value};
use std::collections::HashMap;
use serde::de::DeserializeOwned;
use reqwest::header::{HeaderMap, RETRY_AFTER};
use reqwest::Client as HttpClient;
use crate::error::{infer_base_url, validate_api_key, WaysdropError};
use crate::storefront::seg;
use crate::multi_stop::{
    CreateMultiStopDelivery, DeliveryStopsRequest, MultiStopDeliveryResult, MultiStopQuote,
};
use crate::types::{
    decode_value, AccountSummary, CancelDeliveryResponse, CityLocation, ConvertCurrencyResponse,
    CountryLocation, CreateDeliveryResponse, DeliveryDetail, DeliveryPackage, ExchangeRateResponse,
    FleetType, ListDeliveriesResponse, MerchantWallet, PaymentCheckoutResponse, PricingResponse,
    ResendCollectionLinkResponse, RouteDataResponse, StateLocation,
};

pub struct WaysdropClient {
    api_key: String,
    base_url: String,
    http: HttpClient,
    display_currency: Option<String>,
    correlation_id: Option<String>,
}

pub struct WaysdropClientOptions {
    pub api_key: String,
    pub base_url: Option<String>,
    pub timeout: Option<Duration>,
    pub display_currency: Option<String>,
    pub correlation_id: Option<String>,
}

impl WaysdropClientOptions {
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            base_url: None,
            timeout: None,
            display_currency: None,
            correlation_id: None,
        }
    }
}

impl WaysdropClient {
    pub fn new(opts: WaysdropClientOptions) -> Result<Self, WaysdropError> {
        validate_api_key(&opts.api_key)?;
        let timeout = opts.timeout.unwrap_or(Duration::from_secs(30));
        // A redirect that is followed would carry the `api-key` header to another address.
        let http = HttpClient::builder()
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        let base_url = opts
            .base_url
            .unwrap_or_else(|| infer_base_url(&opts.api_key).to_string());
        if !is_base_address(&base_url) {
            // Not repeated: an address can hold a password.
            return Err(WaysdropError::InvalidInput(
                "base_url must be a full address, such as https://api.waysdrop.com".into(),
            ));
        }
        Ok(Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key: opts.api_key,
            http,
            display_currency: opts.display_currency,
            correlation_id: opts.correlation_id,
        })
    }

    pub async fn get_account(&self) -> Result<AccountSummary, WaysdropError> {
        self.get_decoded("/api/account", None).await
    }

    pub async fn list_fleet_types(&self) -> Result<Vec<FleetType>, WaysdropError> {
        self.get_decoded("/api/fleet-types", None).await
    }

    pub async fn list_countries(
        &self,
        search: Option<&str>,
        limit: Option<u32>,
    ) -> Result<Vec<CountryLocation>, WaysdropError> {
        let mut q = HashMap::new();
        if let Some(s) = search {
            q.insert("search".into(), s.to_string());
        }
        if let Some(l) = limit {
            q.insert("limit".into(), l.to_string());
        }
        self.get_decoded("/api/countries", Some(q)).await
    }

    pub async fn list_states(
        &self,
        search: Option<&str>,
        limit: Option<u32>,
    ) -> Result<Vec<StateLocation>, WaysdropError> {
        let mut q = HashMap::new();
        if let Some(s) = search {
            q.insert("search".into(), s.to_string());
        }
        if let Some(l) = limit {
            q.insert("limit".into(), l.to_string());
        }
        self.get_decoded("/api/states", Some(q)).await
    }

    pub async fn list_cities(
        &self,
        search: Option<&str>,
        limit: Option<u32>,
    ) -> Result<Vec<CityLocation>, WaysdropError> {
        let mut q = HashMap::new();
        if let Some(s) = search {
            q.insert("search".into(), s.to_string());
        }
        if let Some(l) = limit {
            q.insert("limit".into(), l.to_string());
        }
        self.get_decoded("/api/cities", Some(q)).await
    }

    pub async fn get_route(
        &self,
        origin: Value,
        destination: Value,
    ) -> Result<RouteDataResponse, WaysdropError> {
        self.post_decoded(
            "/api/route",
            json!({ "origin": origin, "destination": destination }),
            None,
        )
        .await
    }

    pub async fn get_pricing(
        &self,
        body: Value,
        currency: Option<&str>,
    ) -> Result<PricingResponse, WaysdropError> {
        self.post_decoded("/api/pricing", self.with_currency(body, currency), currency)
            .await
    }

    /// Create a delivery (`POST /api/request`). Every call creates one: use
    /// [`Self::create_delivery_request_with_key`] to make a retry safe.
    pub async fn create_delivery_request(
        &self,
        body: Value,
        currency: Option<&str>,
    ) -> Result<CreateDeliveryResponse, WaysdropError> {
        self.post_decoded("/api/request", self.with_currency(body, currency), currency)
            .await
    }

    /// [`Self::create_delivery_request`] with an idempotency key, which makes a retry safe: use
    /// a new key for each delivery, and the same key with the same body on every retry of it.
    /// You then get the first delivery back and are charged once. The same key with another
    /// body is a 409 `IDEMPOTENCY_KEY_REUSED`: nothing is created or charged. Without a key,
    /// every call creates a delivery. The key is `^[A-Za-z0-9_.:-]{1,255}$`, checked before
    /// any request with [`WaysdropError::InvalidInput`].
    pub async fn create_delivery_request_with_key(
        &self,
        body: Value,
        idempotency_key: &str,
        currency: Option<&str>,
    ) -> Result<CreateDeliveryResponse, WaysdropError> {
        if !is_valid_idempotency_key(idempotency_key) {
            return Err(WaysdropError::InvalidInput(
                "idempotency_key must match ^[A-Za-z0-9_.:-]{1,255}$".into(),
            ));
        }
        decode_value(
            self.request(
                "POST",
                "/api/request",
                Some(self.with_currency(body, currency)),
                self.currency_query(currency),
                &[("Idempotency-Key", idempotency_key)],
            )
            .await?,
        )
    }

    pub async fn cancel_delivery_request(
        &self,
        delivery_id: &str,
    ) -> Result<CancelDeliveryResponse, WaysdropError> {
        self.post_decoded(
            &format!("/api/request/{}/cancel", seg(delivery_id)),
            json!({}),
            None,
        )
        .await
    }

    /// Send the pickup contact a new link to confirm the courier's code, with no app
    /// (`POST /api/deliveries/{deliveryId}/collection-link`). The old link stops working.
    /// Secret key only; 1 a minute and 5 a day per pickup. The codes it can answer are in
    /// [`crate::COLLECTION_LINK_ERROR_STATUS`].
    pub async fn resend_collection_link(
        &self,
        delivery_id: &str,
    ) -> Result<ResendCollectionLinkResponse, WaysdropError> {
        let path = format!("/api/deliveries/{}/collection-link", seg(delivery_id));
        decode_value(self.request("POST", &path, None, None, &[]).await?)
    }

    pub async fn create_or_update_package(
        &self,
        body: Value,
        currency: Option<&str>,
    ) -> Result<DeliveryPackage, WaysdropError> {
        self.post_decoded("/api/package", self.with_currency(body, currency), currency)
            .await
    }

    pub async fn delete_package(&self, package_id: &str) -> Result<(), WaysdropError> {
        self.request(
            "DELETE",
            &format!("/api/package/{}", seg(package_id)),
            None,
            None,
            &[],
        )
        .await?;
        Ok(())
    }

    pub async fn list_packages(&self, currency: Option<&str>) -> Result<Vec<DeliveryPackage>, WaysdropError> {
        self.get_decoded("/api/packages", self.currency_query(currency)).await
    }

    pub async fn get_wallet(&self, currency: Option<&str>) -> Result<MerchantWallet, WaysdropError> {
        self.get_decoded("/api/wallet", self.currency_query(currency)).await
    }

    /// Upload 1 to 7 photos of packages (`POST /file/bulk-upload`) and get an address for
    /// each, to use as a package's `image`.
    ///
    /// An image that is over 9 MB, a HEIC photo or not an image is
    /// [`WaysdropError::InvalidInput`], and nothing is sent. The files go without their names,
    /// which can say something about a person. An address opens for 15 to 30 minutes and can be
    /// used on a package for 24 hours. One billed call, however many images; many large ones
    /// can need a longer `timeout`.
    #[cfg(feature = "async")]
    pub async fn upload_images(
        &self,
        files: Vec<crate::image_file::ImageFile>,
    ) -> Result<crate::image_file::UploadImagesResponse, WaysdropError> {
        let form = crate::image_file::images_form(files).await?;
        let query = vec![("use".to_string(), "delivery".to_string())];
        decode_value(
            self.send_bytes("POST", "/file/bulk-upload", Some(form), Some(query), &[])
                .await?,
        )
    }

    pub async fn create_payment_checkout(
        &self,
        body: Value,
        currency: Option<&str>,
    ) -> Result<PaymentCheckoutResponse, WaysdropError> {
        self.post_decoded(
            "/api/payments/checkout",
            self.with_currency(body, currency),
            currency,
        )
        .await
    }

    pub async fn get_exchange_rate(&self, from: &str, to: &str) -> Result<ExchangeRateResponse, WaysdropError> {
        let mut q = HashMap::new();
        q.insert("from".into(), from.to_string());
        q.insert("to".into(), to.to_string());
        self.get_decoded("/api/exchange-rate", Some(q)).await
    }

    /// An estimate to show people. Never use it to charge or to pay out.
    pub async fn convert_currency(
        &self,
        amount: f64,
        from: &str,
        to: &str,
    ) -> Result<ConvertCurrencyResponse, WaysdropError> {
        // `NaN` is not 0 or more either.
        if !(amount.is_finite() && amount >= 0.0) {
            return Err(WaysdropError::InvalidInput(
                "amount must be a number of 0 or more".into(),
            ));
        }
        let mut q = HashMap::new();
        q.insert("amount".into(), amount.to_string());
        q.insert("from".into(), from.to_string());
        q.insert("to".into(), to.to_string());
        self.get_decoded("/api/convert", Some(q)).await
    }

    pub async fn list_deliveries(
        &self,
        params: HashMap<String, String>,
    ) -> Result<ListDeliveriesResponse, WaysdropError> {
        self.get_decoded("/api/deliveries", Some(params)).await
    }

    pub async fn get_delivery(
        &self,
        delivery_id: &str,
        currency: Option<&str>,
    ) -> Result<DeliveryDetail, WaysdropError> {
        let encoded = utf8_percent_encode(delivery_id, NON_ALPHANUMERIC).to_string();
        self.get_decoded(
            &format!("/api/deliveries/{encoded}"),
            self.currency_query(currency),
        )
        .await
    }

    /// Price up to 10 pickups and 20 drop-offs as one delivery (`POST /api/deliveries/quote`).
    /// Free. Sends the body as given: no currency in the query or the body, no idempotency key.
    ///
    /// The quote checks phones only on drop-offs with `payOnDelivery`; the create checks them
    /// all, so a quote can succeed and its create fail with `RECIPIENT_PHONE_REQUIRED`.
    pub async fn quote_multi_stop_delivery(
        &self,
        body: &DeliveryStopsRequest,
    ) -> Result<MultiStopQuote, WaysdropError> {
        let body = serde_json::to_value(body)?;
        decode_value(
            self.request("POST", "/api/deliveries/quote", Some(body), None, &[])
                .await?,
        )
    }

    /// Book a quote or the stops (`POST /api/deliveries`).
    ///
    /// `idempotency_key` is required (`^[A-Za-z0-9_.:-]{1,255}$`, checked before any request
    /// with [`WaysdropError::InvalidInput`]): use a new key for each booking, and the same key
    /// with the same body on every retry of it. The same key with another body is a 409
    /// `IDEMPOTENCY_KEY_REUSED`: use a new key for a new booking.
    /// `currency` goes in the query (else the client's display currency); the body never
    /// carries a currency. `requireDeliveryProofCode: false` is ignored by the server when any
    /// drop-off has `payOnDelivery`. A 422 `RECIPIENT_PHONE_REQUIRED` reads with
    /// [`WaysdropError::recipient_phone_required`].
    pub async fn create_multi_stop_delivery(
        &self,
        body: &CreateMultiStopDelivery,
        idempotency_key: &str,
        currency: Option<&str>,
    ) -> Result<MultiStopDeliveryResult, WaysdropError> {
        if !is_valid_idempotency_key(idempotency_key) {
            return Err(WaysdropError::InvalidInput(
                "idempotency_key must match ^[A-Za-z0-9_.:-]{1,255}$".into(),
            ));
        }
        let body = serde_json::to_value(body)?;
        decode_value(
            self.request(
                "POST",
                "/api/deliveries",
                Some(body),
                self.currency_query(currency),
                &[("Idempotency-Key", idempotency_key)],
            )
            .await?,
        )
    }

    pub async fn get_payment_by_external_reference(
        &self,
        external_reference: &str,
    ) -> Result<serde_json::Value, WaysdropError> {
        let encoded = utf8_percent_encode(external_reference, NON_ALPHANUMERIC).to_string();
        self.get_decoded(
            &format!("/api/payments/by-external-reference/{encoded}"),
            None,
        )
        .await
    }

    async fn get_decoded<T: DeserializeOwned>(
        &self,
        path: &str,
        query: Option<HashMap<String, String>>,
    ) -> Result<T, WaysdropError> {
        decode_value(self.get(path, query).await?)
    }

    async fn post_decoded<T: DeserializeOwned>(
        &self,
        path: &str,
        body: Value,
        currency: Option<&str>,
    ) -> Result<T, WaysdropError> {
        decode_value(self.post(path, body, currency).await?)
    }

    async fn get(
        &self,
        path: &str,
        query: Option<HashMap<String, String>>,
    ) -> Result<Value, WaysdropError> {
        self.request("GET", path, None, query, &[]).await
    }

    async fn post(
        &self,
        path: &str,
        body: Value,
        currency: Option<&str>,
    ) -> Result<Value, WaysdropError> {
        self.request("POST", path, Some(body), self.currency_query(currency), &[])
            .await
    }

    async fn request(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
        query: Option<HashMap<String, String>>,
        extra_headers: &[(&str, &str)],
    ) -> Result<Value, WaysdropError> {
        let pairs = query.map(|q| q.into_iter().collect::<Vec<_>>());
        self.send(method, path, body, pairs, extra_headers).await
    }

    /// The transport of `client.storefront()`: query pairs keep their order and may repeat a
    /// name (`tag=a&tag=b`), and the client's display currency is never added.
    pub(crate) async fn send(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
        query: Option<Vec<(String, String)>>,
        extra_headers: &[(&str, &str)],
    ) -> Result<Value, WaysdropError> {
        let body = match body {
            Some(json) => Some((serde_json::to_vec(&json)?, "application/json".to_string())),
            None => None,
        };
        self.send_bytes(method, path, body, query, extra_headers)
            .await
    }

    /// [`Self::send`] for a body already made: its bytes and its `Content-Type`.
    async fn send_bytes(
        &self,
        method: &str,
        path: &str,
        body: Option<(Vec<u8>, String)>,
        query: Option<Vec<(String, String)>>,
        extra_headers: &[(&str, &str)],
    ) -> Result<Value, WaysdropError> {
        // An empty id, "." or "..", would take the key to another route.
        if path.split('/').skip(1).any(is_empty_or_dots) {
            return Err(WaysdropError::InvalidInput(
                "an id is empty, \".\" or \"..\": nothing was sent".into(),
            ));
        }
        let url = format!("{}{}", self.base_url, path);
        let mut req = self.http.request(method.parse().unwrap(), &url);
        // A caller can never override auth: these two are always the client's own.
        for (name, value) in extra_headers {
            if !name.eq_ignore_ascii_case("api-key") && !name.eq_ignore_ascii_case("accept") {
                req = req.header(*name, *value);
            }
        }
        req = req.header("api-key", &self.api_key).header("Accept", "application/json");
        if let Some(id) = &self.correlation_id {
            req = req.header("X-Correlation-Id", id);
        }
        if let Some(q) = query.filter(|q| !q.is_empty()) {
            req = req.query(&q);
        }
        if let Some((bytes, content_type)) = body {
            req = req.header("Content-Type", content_type).body(bytes);
        }

        let resp = req.send().await?;
        let status = resp.status().as_u16();
        let call = CallInfo::of(resp.headers());
        if resp.status().is_redirection() {
            return Err(answer_error(
                status,
                "is a redirect. It is not followed, because your key would go along",
                call,
            ));
        }
        if status == 204 {
            return Ok(Value::Null);
        }

        // Reading can fail or run out of time: that is an error, not an empty answer.
        let bytes = resp.bytes().await?;
        let parsed: Value = if bytes.is_empty() {
            Value::Null
        } else {
            match serde_json::from_slice::<Value>(&bytes) {
                Ok(value) if status < 400 || value.is_object() => value,
                // Its text is not repeated: we don't know who wrote it.
                _ => return Err(answer_error(status, "is not from the Waysdrop API", call)),
            }
        };

        if status >= 400 {
            let message = parsed
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("request failed")
                .to_string();
            return Err(WaysdropError::Api {
                message,
                status_code: parsed
                    .get("statusCode")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(status as u64) as u16,
                details: call.with_body(&parsed).add_to(details_of(&parsed)),
                quota: quota_of(&parsed),
                path: parsed
                    .get("path")
                    .and_then(|v| v.as_str())
                    .map(String::from),
            });
        }

        if parsed.get("success").and_then(|v| v.as_bool()) == Some(true) {
            return Ok(parsed.get("data").cloned().unwrap_or(Value::Null));
        }

        Ok(parsed)
    }

    /// The Storefront API (`/api/stores`, API 3.1.0): sell your own stores on your own site.
    /// Secret key only. Its routes never take the client's display currency: pass `currency`
    /// where a call has it.
    pub fn storefront(&self) -> crate::storefront::Storefront<'_> {
        crate::storefront::Storefront::new(self)
    }

    /// Webhook setup (`/v2/webhooks`): where Waysdrop sends events. Secret key only, from your
    /// server.
    pub fn webhooks(&self) -> crate::webhook_endpoints::WebhookEndpoints<'_> {
        crate::webhook_endpoints::WebhookEndpoints::new(self)
    }

    fn with_currency(&self, mut body: Value, currency: Option<&str>) -> Value {
        let c = currency.or(self.display_currency.as_deref());
        if let (Some(cur), Value::Object(ref mut map)) = (c, &mut body) {
            if !map.contains_key("currency") {
                map.insert("currency".into(), Value::String(cur.to_string()));
            }
        }
        body
    }

    fn currency_query(&self, currency: Option<&str>) -> Option<HashMap<String, String>> {
        let c = currency.or(self.display_currency.as_deref())?;
        let mut q = HashMap::new();
        q.insert("currency".into(), c.to_string());
        Some(q)
    }
}

/// `details` of an error body. `/v2/*` lists the wrong fields at the top of the body, so they
/// are copied into `details`, where [`WaysdropError::errors`] reads them.
fn details_of(body: &Value) -> Option<Value> {
    let details = body.get("details").cloned();
    let Some(errors) = body.get("errors").filter(|errors| errors.is_array()) else {
        return details;
    };
    let mut map = match details {
        None | Some(Value::Null) => serde_json::Map::new(),
        Some(Value::Object(map)) => map,
        other => return other,
    };
    if matches!(map.get("errors"), None | Some(Value::Null)) {
        map.insert("errors".into(), errors.clone());
    }
    Some(Value::Object(map))
}

/// The top `quota`, else `details.quota`, where `/v2/*` has it.
fn quota_of(body: &Value) -> Option<Value> {
    body.get("quota")
        .filter(|quota| !quota.is_null())
        .or_else(|| {
            body.get("details")?
                .get("quota")
                .filter(|quota| quota.is_object())
        })
        .cloned()
}

/// What identifies a call that did not work, and how long to wait.
struct CallInfo {
    correlation_id: Option<String>,
    retry_after_seconds: Option<u64>,
}

impl CallInfo {
    fn of(headers: &HeaderMap) -> Self {
        Self {
            correlation_id: headers
                .get("X-Correlation-Id")
                .and_then(|v| v.to_str().ok())
                .map(String::from),
            retry_after_seconds: retry_after_header(headers.get(RETRY_AFTER)),
        }
    }

    /// The body's own `correlationId` wins over the header's.
    fn with_body(mut self, body: &Value) -> Self {
        if let Some(id) = body.get("correlationId").and_then(Value::as_str) {
            self.correlation_id = Some(id.to_string());
        }
        self
    }

    /// Kept in `details`, so that `WaysdropError::Api` keeps the fields it has always had.
    /// `details` that is not an object is left as it came.
    fn add_to(self, details: Option<Value>) -> Option<Value> {
        if self.correlation_id.is_none() && self.retry_after_seconds.is_none() {
            return details;
        }
        let mut map = match details {
            None | Some(Value::Null) => serde_json::Map::new(),
            Some(Value::Object(map)) => map,
            other => return other,
        };
        if let Some(id) = self.correlation_id {
            map.insert("correlationId".into(), id.into());
        }
        if let Some(seconds) = self.retry_after_seconds {
            map.insert("retryAfterSeconds".into(), seconds.into());
        }
        Some(Value::Object(map))
    }
}

/// Seconds of a delta-seconds `Retry-After` (HTTP dates are ignored).
pub(crate) fn retry_after_header(value: Option<&reqwest::header::HeaderValue>) -> Option<u64> {
    let text = value?.to_str().ok()?.trim();
    let digits = (1..=6).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit());
    if digits {
        text.parse().ok()
    } else {
        None
    }
}

/// An answer the SDK cannot use. It says the status, and nothing the answer's body says.
fn answer_error(status: u16, why: &str, call: CallInfo) -> WaysdropError {
    WaysdropError::Api {
        message: format!("the answer (status {status}) {why}"),
        status_code: status,
        details: call.add_to(None),
        quota: None,
        path: None,
    }
}

/// Whether a path segment is empty or a dot segment. A URL parser reads `%2E` as a dot, so
/// the segment is decoded first. O(n).
fn is_empty_or_dots(segment: &str) -> bool {
    matches!(
        percent_decode_str(segment).collect::<Vec<u8>>().as_slice(),
        b"" | b"." | b".."
    )
}

/// Whether calls can be sent to this address: `http` or `https` with a host, and no `?` or
/// `#` that a path would end up behind.
pub(crate) fn is_base_address(text: &str) -> bool {
    // Paths are appended to the text, so the result must parse too: a space at the end is
    // trimmed off the address alone, but ends up inside the host once a path follows.
    let with_path = format!("{}/path", text.trim_end_matches('/'));
    url::Url::parse(text).is_ok()
        && url::Url::parse(&with_path).is_ok_and(|url| {
            matches!(url.scheme(), "http" | "https")
                && url.has_host()
                && url.query().is_none()
                && url.fragment().is_none()
        })
}

/// Whether a token or secret is plain visible ASCII, as all that Waysdrop issues are. A
/// space or a line break comes from a bad copy. O(n).
pub(crate) fn is_plain_secret(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|b| b.is_ascii_graphic())
}

/// `^[A-Za-z0-9_.:-]{1,255}$`. O(n).
pub(crate) fn is_valid_idempotency_key(key: &str) -> bool {
    (1..=255).contains(&key.len())
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::validate_api_key;
    use crate::error::WaysdropError;
    use crate::types::{DeliveryPackage, PackageWeightInput, PackageWeightUnit};

    #[test]
    fn api_error_code() {
        let err = WaysdropError::Api {
            message: "Package size is no longer accepted".into(),
            status_code: 400,
            details: Some(serde_json::json!({"code": "PACKAGE_SIZE_REMOVED", "field": "size"})),
            quota: None,
            path: None,
        };
        assert_eq!(err.code(), Some("PACKAGE_SIZE_REMOVED"));
        assert_eq!(WaysdropError::InvalidApiKey("x".into()).code(), None);
    }

    #[test]
    fn package_weight_detail_and_input() {
        let pkg: DeliveryPackage = serde_json::from_value(serde_json::json!({
            "id": "p1", "name": "Rice", "quantity": 1, "weight": "22.67962", "value": "0",
            "weightDetail": {"kg": "22.67962", "display": {"value": "50", "unit": "lb"}}
        }))
        .unwrap();
        let detail = pkg.weight_detail.unwrap();
        assert_eq!(detail.display.unit, PackageWeightUnit::Pound);
        let body = serde_json::to_value(PackageWeightInput { value: "2.5".into(), unit: PackageWeightUnit::Tonne }).unwrap();
        assert_eq!(body, serde_json::json!({"value": "2.5", "unit": "t"}));
    }

    #[test]
    fn validate_key() {
        let fixture_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/signature.json");
        let fixture: Value =
            serde_json::from_str(&std::fs::read_to_string(fixture_path).unwrap()).unwrap();
        validate_api_key(fixture["apiKey"].as_str().unwrap()).unwrap();
    }
}
