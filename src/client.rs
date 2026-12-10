use std::time::Duration;
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use serde_json::{json, Value};
use std::collections::HashMap;
use serde::de::DeserializeOwned;
use reqwest::Client as HttpClient;
use crate::error::{infer_base_url, validate_api_key, WaysdropError};
use crate::types::{
    decode_value, AccountSummary, CancelDeliveryResponse, CityLocation, ConvertCurrencyResponse,
    CountryLocation, CreateDeliveryResponse, DeliveryDetail, DeliveryPackage, ExchangeRateResponse,
    FleetType, ListDeliveriesResponse, MerchantWallet, PaymentCheckoutResponse, PricingResponse,
    RouteDataResponse, StateLocation,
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
        let http = HttpClient::builder().timeout(timeout).build()?;
        Ok(Self {
            base_url: opts
                .base_url
                .unwrap_or_else(|| infer_base_url(&opts.api_key).to_string())
                .trim_end_matches('/')
                .to_string(),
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

    pub async fn create_delivery_request(
        &self,
        body: Value,
        currency: Option<&str>,
    ) -> Result<CreateDeliveryResponse, WaysdropError> {
        self.post_decoded("/api/request", self.with_currency(body, currency), currency)
            .await
    }

    pub async fn cancel_delivery_request(
        &self,
        delivery_id: &str,
    ) -> Result<CancelDeliveryResponse, WaysdropError> {
        self.post_decoded(
            &format!("/api/request/{delivery_id}/cancel"),
            json!({}),
            None,
        )
        .await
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
        self.request("DELETE", &format!("/api/package/{package_id}"), None, None)
            .await?;
        Ok(())
    }

    pub async fn list_packages(&self, currency: Option<&str>) -> Result<Vec<DeliveryPackage>, WaysdropError> {
        self.get_decoded("/api/packages", self.currency_query(currency)).await
    }

    pub async fn get_wallet(&self, currency: Option<&str>) -> Result<MerchantWallet, WaysdropError> {
        self.get_decoded("/api/wallet", self.currency_query(currency)).await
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

    pub async fn convert_currency(
        &self,
        amount: f64,
        from: &str,
        to: &str,
    ) -> Result<ConvertCurrencyResponse, WaysdropError> {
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
        self.get_decoded(
            &format!("/api/deliveries/{delivery_id}"),
            self.currency_query(currency),
        )
        .await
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
        self.request("GET", path, None, query).await
    }

    async fn post(
        &self,
        path: &str,
        body: Value,
        currency: Option<&str>,
    ) -> Result<Value, WaysdropError> {
        self.request("POST", path, Some(body), self.currency_query(currency))
            .await
    }

    async fn request(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
        query: Option<HashMap<String, String>>,
    ) -> Result<Value, WaysdropError> {
        let url = format!("{}{}", self.base_url, path);
        let mut req = self.http.request(method.parse().unwrap(), &url);
        req = req.header("api-key", &self.api_key).header("Accept", "application/json");
        if let Some(id) = &self.correlation_id {
            req = req.header("X-Correlation-Id", id);
        }
        if let Some(q) = query {
            req = req.query(&q);
        }
        if let Some(b) = body {
            req = req.json(&b);
        }

        let resp = req.send().await?;
        if resp.status().as_u16() == 204 {
            return Ok(Value::Null);
        }

        let status = resp.status().as_u16();
        let parsed: Value = resp.json().await.unwrap_or(Value::Null);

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
                details: parsed.get("details").cloned(),
                quota: parsed.get("quota").cloned(),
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
