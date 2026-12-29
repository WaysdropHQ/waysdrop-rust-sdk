use serde_json::Value;
use std::collections::HashMap;
use serde::{Deserialize, Serialize};
use crate::multi_stop::{DeliveryEngine, DeliveryListItem, DeliveryStop, DropOutcome, MoneyWire};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayMoneyLocal {
    pub currency: String,
    pub amount: f64,
    #[serde(default)]
    pub symbol: Option<String>,
    /// `true` when the exchange rate is older than it should be.
    #[serde(default, rename = "isStale", skip_serializing_if = "Option::is_none")]
    pub is_stale: Option<bool>,
    /// `true` when the amount comes from the rate saved at the time.
    #[serde(
        default,
        rename = "fromSnapshot",
        skip_serializing_if = "Option::is_none"
    )]
    pub from_snapshot: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayMoney {
    pub usd: f64,
    #[serde(default)]
    pub local: Option<DisplayMoneyLocal>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DistanceInfo {
    #[serde(rename = "distanceKm")]
    pub distance_km: f64,
    #[serde(rename = "etaSeconds")]
    pub eta_seconds: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GeoLocation {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default, rename = "addressLine1")]
    pub address_line1: Option<String>,
    #[serde(default, rename = "lgaOrCity")]
    pub lga_or_city: Option<String>,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub country: Option<String>,
    #[serde(default, rename = "countryCode")]
    pub country_code: Option<String>,
    #[serde(default)]
    pub lat: Option<f64>,
    #[serde(default)]
    pub lon: Option<f64>,
    #[serde(default, rename = "googlePlaceId")]
    pub google_place_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CountryLocation {
    pub value: String,
    pub name: String,
    #[serde(rename = "type")]
    pub location_type: String,
    pub country: String,
    #[serde(rename = "countryCode")]
    pub country_code: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateLocation {
    pub value: String,
    pub name: String,
    #[serde(rename = "type")]
    pub location_type: String,
    pub state: String,
    pub country: String,
    #[serde(rename = "countryCode")]
    pub country_code: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CityLocation {
    #[serde(default, rename = "locationId")]
    pub location_id: Option<String>,
    pub value: String,
    pub country: String,
    #[serde(rename = "countryCode")]
    pub country_code: String,
    #[serde(default)]
    pub lat: Option<f64>,
    #[serde(default)]
    pub lon: Option<f64>,
    #[serde(default, rename = "lgaOrCity")]
    pub lga_or_city: Option<String>,
    #[serde(default)]
    pub state: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FleetType {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteDataResponse {
    pub distance: DistanceInfo,
    #[serde(rename = "routeType")]
    pub route_type: String,
    pub origin: GeoLocation,
    pub destination: GeoLocation,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PricingResponse {
    pub distance: DistanceInfo,
    #[serde(rename = "routeType")]
    pub route_type: String,
    pub costs: HashMap<String, Value>,
}

/// Package weight unit: 1 t = 1000 kg; 1 l counts as 0.98 kg.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PackageWeightUnit {
    #[serde(rename = "kg")]
    Kg,
    #[serde(rename = "g")]
    Gram,
    #[serde(rename = "lb")]
    Pound,
    #[serde(rename = "t")]
    Tonne,
    #[serde(rename = "l")]
    Litre,
}

/// The `weight` of a package create/edit body (required on create): one unit's
/// weight, `value` a decimal string above 0 with at most 5 decimal places.
/// Package `size` was removed in API 3.0.0 (a body carrying it is 400
/// `PACKAGE_SIZE_REMOVED`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageWeightInput {
    pub value: String,
    pub unit: PackageWeightUnit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageWeightDisplay {
    pub value: String,
    pub unit: PackageWeightUnit,
}

/// The weight as entered; kg (an estimate) when no unit was stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageWeightDetail {
    pub kg: String,
    pub display: PackageWeightDisplay,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeliveryPackage {
    pub id: String,
    pub name: String,
    pub quantity: i64,
    /// Stored kg.
    pub weight: Value,
    #[serde(default, rename = "weightDetail")]
    pub weight_detail: Option<PackageWeightDetail>,
    pub value: Value,
    #[serde(default, rename = "valueDisplay")]
    pub value_display: Option<DisplayMoney>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeliverySummary {
    pub id: String,
    #[serde(rename = "trackingId")]
    pub tracking_id: String,
    pub status: String,
    #[serde(default)]
    pub r#type: Option<String>,
    #[serde(default, rename = "routeType")]
    pub route_type: Option<String>,
    #[serde(default, rename = "deliveryFee")]
    pub delivery_fee: Option<Value>,
    #[serde(default)]
    pub origin: Option<GeoLocation>,
    #[serde(default)]
    pub destination: Option<GeoLocation>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeliveryDetail {
    #[serde(flatten)]
    pub summary: DeliverySummary,
    #[serde(default, rename = "deliverySteps")]
    pub delivery_steps: Vec<HashMap<String, Value>>,
    #[serde(default)]
    pub proofs: Vec<HashMap<String, Value>>,
    #[serde(default, rename = "fleetType")]
    pub fleet_type: Option<FleetType>,
    #[serde(default, rename = "p2pDelivery")]
    pub p2p_delivery: Option<HashMap<String, Value>>,
    #[serde(default)]
    pub courier: Option<HashMap<String, Value>>,
    pub engine: DeliveryEngine,
    /// V2 only: the stops in visiting order.
    #[serde(default)]
    pub stops: Option<Vec<DeliveryStop>>,
    /// V2 only.
    #[serde(default, rename = "planVersion")]
    pub plan_version: Option<i64>,
    /// V2 only: how many drop-offs were completed, once delivered.
    #[serde(default)]
    pub outcome: Option<DropOutcome>,
}

impl DeliveryDetail {
    /// True for a V2 delivery, which has `stops`, `plan_version` and `outcome`.
    pub fn is_v2(&self) -> bool {
        self.engine == DeliveryEngine::V2
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateDeliveryResponse {
    pub id: String,
    pub status: String,
    #[serde(default, rename = "totalWeight")]
    pub total_weight: Option<Value>,
    #[serde(default, rename = "totalValue")]
    pub total_value: Option<Value>,
    #[serde(default, rename = "deliveryId")]
    pub delivery_id: Option<String>,
    #[serde(default)]
    pub delivery: Option<DeliverySummary>,
    #[serde(default)]
    pub processor: Option<String>,
    #[serde(default)]
    pub reference: Option<String>,
    #[serde(default, rename = "charge_currency")]
    pub charge_currency: Option<String>,
    #[serde(default, rename = "charge_amount")]
    pub charge_amount: Option<f64>,
    #[serde(default, rename = "authorization_url")]
    pub authorization_url: Option<String>,
    #[serde(default, rename = "checkout_url")]
    pub checkout_url: Option<String>,
    /// `V2`. This and the next two are `None` when `externalReference` matched an older
    /// delivery.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    /// Your part of the payment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment: Option<DeliveryRequestPayment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<DeliveryRequestQuote>,
}

/// Your part of the payment of a delivery you created. A retry with the same idempotency key
/// can leave out every field but `status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct DeliveryRequestPayment {
    /// `PAID` (also when you owe nothing) or `PENDING`: the checkout is not paid yet (open).
    pub status: String,
    /// How the delivery was paid: `WALLET` or `CHECKOUT` (open). A retry leaves it out when
    /// you owed nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    /// `MERCHANT` (open), when money was taken from a wallet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wallet_channel: Option<String>,
    /// As in the `payment.*` webhooks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    /// Your part of the delivery fee; 0 when the recipient pays it all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<MoneyWire>,
    /// What was taken from each wallet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debits: Option<Vec<DeliveryRequestDebit>>,
    /// With `payPackageValue`: the package value taken with the fee.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package_value: Option<DeliveryRequestPackageValue>,
}

/// What was taken from one wallet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DeliveryRequestDebit {
    /// What left that wallet, in its own currency.
    pub amount: MoneyWire,
    /// The part of the charge it paid, in the delivery's currency.
    pub covers: MoneyWire,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DeliveryRequestPackageValue {
    pub amount: MoneyWire,
    pub debits: Vec<DeliveryRequestDebit>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DeliveryRequestQuote {
    /// The whole delivery fee, whoever pays it, in the delivery's currency.
    pub total: Option<MoneyWire>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CancelDeliveryResponse {
    pub delivery: HashMap<String, String>,
}

/// The answer of `resend_collection_link`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ResendCollectionLinkResponse {
    /// Where the new link went: `SMS`, `WHATSAPP`, `EMAIL`. Ignore a channel you don't know.
    pub sent_to: Vec<String>,
    /// When the new link stops working (ISO 8601).
    pub expires_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MerchantWallet {
    pub id: String,
    #[serde(rename = "currencyCode")]
    pub currency_code: String,
    pub balance: String,
    #[serde(default, rename = "balanceDisplay")]
    pub balance_display: Option<DisplayMoney>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaymentCheckoutResponse {
    pub processor: String,
    pub reference: String,
    #[serde(rename = "charge_currency")]
    pub charge_currency: String,
    #[serde(rename = "charge_amount")]
    pub charge_amount: f64,
    #[serde(default, rename = "authorization_url")]
    pub authorization_url: Option<String>,
    #[serde(default, rename = "checkout_url")]
    pub checkout_url: Option<String>,
    /// What your wallet gets when the payment is made.
    #[serde(default)]
    pub credit: Option<MinorAmount>,
}

/// Money as integer minor units in a text, with its currency.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MinorAmount {
    pub minor: String,
    pub currency: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoreProfile {
    pub id: String,
    pub name: String,
    pub tag: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountSummary {
    #[serde(rename = "userId")]
    pub user_id: String,
    #[serde(rename = "countryCode")]
    pub country_code: String,
    #[serde(rename = "displayCurrency")]
    pub display_currency: String,
    #[serde(rename = "merchantWalletCurrencyCode")]
    pub merchant_wallet_currency_code: String,
    #[serde(default, rename = "storeProfile")]
    pub store_profile: Option<StoreProfile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExchangeRateResponse {
    pub from: String,
    pub to: String,
    pub rate: f64,
    #[serde(default, rename = "isStale")]
    pub is_stale: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConvertCurrencyResponse {
    pub from: String,
    pub to: String,
    pub amount: f64,
    #[serde(rename = "convertedAmount")]
    pub converted_amount: f64,
    pub rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaginatedMeta {
    pub total: i64,
    pub page: i64,
    pub limit: i64,
    #[serde(rename = "totalPages")]
    pub total_pages: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListDeliveriesResponse {
    pub data: Vec<DeliveryListItem>,
    pub meta: PaginatedMeta,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebhookEnvelope {
    pub event: String,
    pub data: Value,
}

pub fn decode_value<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, crate::error::WaysdropError> {
    serde_json::from_value(value).map_err(Into::into)
}
