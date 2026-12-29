//! Multi-stop deliveries: up to 10 pickups and 20 drop-offs (21 stops) as one delivery for
//! one courier. Request types make the either/or rules unrepresentable (a quote or stops,
//! WALLET or CHECKOUT, SCHEDULED with a slot); response enums the server can extend are
//! `String` fields with constants, so an unknown value never fails a decode.

use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};

use crate::types::DisplayMoney;

// ---------------------------------------------------------------- money

/// Money as the API sends it: integer minor units in a string, and an ISO 4217 code.
/// Read the amount with [`crate::parse_minor_units`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoneyWire {
    pub amount_minor: String,
    pub currency: String,
}

/// Money as the API accepts it (`payOnDelivery.amount`): non-negative minor units.
/// Build it with [`crate::minor_units`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoneyInput {
    pub amount_minor: String,
    pub currency: String,
}

// ---------------------------------------------------------------- request types

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AddressPinSource {
    ConfirmedPin,
    Gps,
    Place,
    Geocode,
}

/// One stop's address. Every field is optional; unset ones are omitted.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StopAddressInput {
    /// A saved address of the account (uuid).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Max 500 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// Max 100 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub floor: Option<String>,
    /// -90..90.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lat: Option<f64>,
    /// -180..180 (`lon`, not `lng`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lon: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub google_place_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin_source: Option<AddressPinSource>,
    /// 0..5000.
    #[serde(rename = "gpsAccuracyM", skip_serializing_if = "Option::is_none")]
    pub gps_accuracy_m: Option<u32>,
    /// ISO 8601.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gps_fix_at: Option<String>,
    /// Max 120 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub landmark: Option<String>,
    /// Max 500 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery_instructions: Option<String>,
    /// Max 120 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact_name: Option<String>,
    /// International, `+234...`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact_phone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact_email: Option<String>,
    /// Max 500 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub additional_note: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct StopContact {
    /// Max 120 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phone: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipientContact {
    /// Max 120 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phone: Option<String>,
    /// Default true when unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub share_tracking: Option<bool>,
}

/// A saved package (`package_id`) under your own `ref` (`^[A-Za-z0-9_-]{1,40}$`, unique in the request).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickupPackageInput {
    pub r#ref: String,
    pub package_id: String,
}

/// One pickup (1..10 per request).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickupInput {
    pub r#ref: String,
    pub address: StopAddressInput,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact: Option<StopContact>,
    /// 1..20.
    pub packages: Vec<PickupPackageInput>,
    /// ISO 8601.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_start: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_end: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RemitTo {
    MyWallet,
    CourierWallet,
}

/// Collect the goods price from the recipient before handing over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DropoffPayOnDeliveryInput {
    /// Goods price only, in the quote currency.
    pub amount: MoneyInput,
    /// Default `MY_WALLET` when unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remit_to: Option<RemitTo>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DeliverySlotInput {
    /// `YYYY-MM-DD`.
    pub date: String,
    /// `"09:00 - 12:00"`.
    pub window: String,
}

/// The delivery's urgency. A missing urgency means `STANDARD`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum UrgencyType {
    Priority,
    Standard,
    Scheduled,
}

/// Timing: `SCHEDULED` always with a slot, the others never. `Default` sends neither
/// `urgency` nor `slot`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum DeliveryTiming {
    #[default]
    Default,
    Priority,
    Standard,
    Scheduled(DeliverySlotInput),
}

impl Serialize for DeliveryTiming {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            DeliveryTiming::Default => serializer.serialize_map(Some(0))?.end(),
            DeliveryTiming::Priority => {
                let mut map = serializer.serialize_map(Some(1))?;
                map.serialize_entry("urgency", "PRIORITY")?;
                map.end()
            }
            DeliveryTiming::Standard => {
                let mut map = serializer.serialize_map(Some(1))?;
                map.serialize_entry("urgency", "STANDARD")?;
                map.end()
            }
            DeliveryTiming::Scheduled(slot) => {
                let mut map = serializer.serialize_map(Some(2))?;
                map.serialize_entry("urgency", "SCHEDULED")?;
                map.serialize_entry("slot", slot)?;
                map.end()
            }
        }
    }
}

/// How the courier is chosen. Each mode carries the id it needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "mode", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CourierChoice {
    Anyone,
    Saved {
        /// 1..10 uuids; unset means all your saved couriers.
        #[serde(rename = "courierProfileIds", skip_serializing_if = "Option::is_none")]
        courier_profile_ids: Option<Vec<String>>,
    },
    Company {
        #[serde(rename = "companyProfileId")]
        company_profile_id: String,
    },
    Specific {
        #[serde(rename = "courierProfileId")]
        courier_profile_id: String,
    },
}

/// One drop-off (1..20 per request).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DropoffInput {
    pub address: StopAddressInput,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recipient: Option<RecipientContact>,
    /// 1..20 refs of the request's pickup packages.
    pub package_refs: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pay_on_delivery: Option<DropoffPayOnDeliveryInput>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_start: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_end: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fleet_type_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub courier: Option<CourierChoice>,
    #[serde(flatten)]
    pub timing: DeliveryTiming,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FeePayer {
    Creator,
    Recipient,
    Split,
}

/// The body of the quote route, and the stops of a create that is not made from a quote.
/// 1..10 pickups, 1..20 drop-offs, at most 21 stops in all.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryStopsRequest {
    pub pickups: Vec<PickupInput>,
    pub dropoffs: Vec<DropoffInput>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_order: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fleet_type_id: Option<String>,
    /// IANA, e.g. `Africa/Lagos`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_zone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fee_payer: Option<FeePayer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub courier: Option<CourierChoice>,
    #[serde(flatten)]
    pub timing: DeliveryTiming,
}

/// What a create books: EITHER a quote OR the stops. Beside a quote none of the stop
/// options can be sent.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum CreateSource {
    Quote {
        #[serde(rename = "quoteId")]
        quote_id: String,
    },
    Stops(DeliveryStopsRequest),
}

/// How a create is paid: `WALLET` may carry a wallet currency and never a callback URL;
/// `CHECKOUT` never a wallet currency and may carry a callback URL. Leave the callback URL out
/// (`callback_url: None` is the normal use).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MultiStopPaymentInput {
    Wallet {
        /// `^[A-Z]{3}$`.
        wallet_currency: Option<String>,
    },
    Checkout {
        /// Leave it out. Only pages of Waysdrop itself are accepted (400 otherwise).
        callback_url: Option<String>,
    },
}

impl Serialize for MultiStopPaymentInput {
    /// Writes `payment: {method, walletCurrency?}` and, for `CHECKOUT`, a top-level `callbackUrl`.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Wallet<'a> {
            method: &'static str,
            #[serde(rename = "walletCurrency", skip_serializing_if = "Option::is_none")]
            wallet_currency: Option<&'a str>,
        }
        #[derive(Serialize)]
        struct Checkout {
            method: &'static str,
        }
        match self {
            MultiStopPaymentInput::Wallet { wallet_currency } => {
                let mut map = serializer.serialize_map(Some(1))?;
                map.serialize_entry(
                    "payment",
                    &Wallet { method: "WALLET", wallet_currency: wallet_currency.as_deref() },
                )?;
                map.end()
            }
            MultiStopPaymentInput::Checkout { callback_url } => {
                let mut map = serializer.serialize_map(Some(1 + usize::from(callback_url.is_some())))?;
                map.serialize_entry("payment", &Checkout { method: "CHECKOUT" })?;
                if let Some(url) = callback_url {
                    map.serialize_entry("callbackUrl", url)?;
                }
                map.end()
            }
        }
    }
}

/// The body of the create route.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateMultiStopDelivery {
    #[serde(flatten)]
    pub source: CreateSource,
    #[serde(flatten)]
    pub payment: MultiStopPaymentInput,
    /// Max 128 characters, unique per account.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_reference: Option<String>,
    /// Max 128 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Default true when unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub require_collection_proof_code: Option<bool>,
    /// Default true when unset; ignored when any drop-off has `payOnDelivery`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub require_delivery_proof_code: Option<bool>,
    /// Default true when unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notify_recipients: Option<bool>,
}

impl CreateMultiStopDelivery {
    /// Book a quote at the price it was given, with every option unset.
    pub fn from_quote(quote_id: impl Into<String>, payment: MultiStopPaymentInput) -> Self {
        Self::with_source(CreateSource::Quote { quote_id: quote_id.into() }, payment)
    }

    /// Price and book the stops now, with every option unset.
    pub fn from_stops(stops: DeliveryStopsRequest, payment: MultiStopPaymentInput) -> Self {
        Self::with_source(CreateSource::Stops(stops), payment)
    }

    fn with_source(source: CreateSource, payment: MultiStopPaymentInput) -> Self {
        Self {
            source,
            payment,
            external_reference: None,
            note: None,
            require_collection_proof_code: None,
            require_delivery_proof_code: None,
            notify_recipients: None,
        }
    }
}

// ---------------------------------------------------------------- quote response

/// A quoted stop's address. The quote uses `lng`; delivery reads use `lon`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuoteStopAddress {
    pub address_line1: String,
    #[serde(default)]
    pub floor: Option<String>,
    pub lat: f64,
    pub lng: f64,
    #[serde(default)]
    pub landmark: Option<String>,
}

/// One stop of the plan, for every kind: `pickup_refs` is set on `DROPOFF` and `RETURN`
/// stops and `fee_share` on `DROPOFF` stops. An unknown `kind` keeps the base fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuoteStop {
    /// `p0`, `p1`... (`pickups[i]`) or `d0`, `d1`... (`dropoffs[i]`).
    pub r#ref: String,
    /// The visiting order.
    pub position: i64,
    /// See [`delivery_stop_kind`].
    pub kind: String,
    pub status: String,
    #[serde(default)]
    pub input_ref: Option<String>,
    pub address: QuoteStopAddress,
    #[serde(default)]
    pub window_start: Option<String>,
    #[serde(default)]
    pub window_end: Option<String>,
    pub service_s: i64,
    pub package_ids: Vec<String>,
    #[serde(default)]
    pub pickup_refs: Option<Vec<String>>,
    #[serde(default)]
    pub fee_share: Option<MoneyWire>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuoteLeg {
    pub seq: i64,
    pub from_ref: String,
    pub to_ref: String,
    pub distance_m: i64,
    pub duration_s: i64,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotePlan {
    pub version: i64,
    pub algorithm: String,
    pub stops: Vec<QuoteStop>,
    pub legs: Vec<QuoteLeg>,
    pub total_distance_m: i64,
    pub eta_s: i64,
    pub degraded: bool,
    #[serde(default)]
    pub optimized_savings_m: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriceLine {
    /// See [`price_line_code`].
    pub code: String,
    pub label: String,
    pub amount: MoneyWire,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuoteSlot {
    pub date: String,
    pub window: String,
    #[serde(default)]
    pub time_zone: Option<String>,
}

/// One drop-off's share of the total.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StopShare {
    pub r#ref: String,
    pub amount: MoneyWire,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuoteCourier {
    /// See [`courier_matching`].
    pub matching: String,
    pub courier_profile_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuoteFeePayer {
    pub payer: FeePayer,
    pub creator_due: MoneyWire,
    pub recipient_due: MoneyWire,
}

/// The response of `quote_multi_stop_delivery`. Money is in integer minor units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MultiStopQuote {
    pub quote_id: String,
    pub expires_at: String,
    pub currency: String,
    /// See [`crate::route_type`].
    pub route_type: String,
    pub fleet_type_id: Option<String>,
    /// `None` means `STANDARD`.
    pub urgency: Option<UrgencyType>,
    pub slot: Option<QuoteSlot>,
    pub plan: QuotePlan,
    pub price_lines: Vec<PriceLine>,
    pub total: MoneyWire,
    /// Sums to `total`.
    pub per_stop_share: Vec<StopShare>,
    pub courier: QuoteCourier,
    pub fee_payer: QuoteFeePayer,
}

// ---------------------------------------------------------------- delivery reads and the create result

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DeliveryEngine {
    V2,
    Legacy,
}

/// How many of a delivered delivery's drop-offs were completed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DropOutcome {
    All,
    Some,
    None,
}

/// A stop's address on a delivery read. Every key is optional (`get_delivery` drops `city`;
/// webhooks include it).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryStopAddress {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub address_line1: Option<String>,
    #[serde(default)]
    pub address_line2: Option<String>,
    #[serde(default)]
    pub floor: Option<String>,
    #[serde(default)]
    pub city: Option<String>,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub region: Option<String>,
    #[serde(default)]
    pub country: Option<String>,
    #[serde(default)]
    pub country_code: Option<String>,
    #[serde(default)]
    pub zip_code: Option<String>,
    #[serde(default)]
    pub lat: Option<f64>,
    #[serde(default)]
    pub lon: Option<f64>,
    #[serde(default)]
    pub contact_name: Option<String>,
    #[serde(default)]
    pub contact_phone: Option<String>,
    #[serde(default)]
    pub contact_email: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

/// One stop of a V2 delivery (also `data.object` of `delivery.stop.*` v2 webhooks).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryStop {
    pub object: String,
    pub id: String,
    pub delivery_id: String,
    pub tracking_id: Option<String>,
    /// The stop number, NOT the visiting order (the array order is).
    pub sequence: i64,
    /// See [`delivery_stop_kind`].
    pub kind: String,
    /// See [`delivery_stop_status`].
    pub status: String,
    pub address: Option<DeliveryStopAddress>,
    pub arrived_at: Option<String>,
    pub completed_at: Option<String>,
    /// See [`failed_reason`].
    pub failed_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListP2pDelivery {
    pub id: String,
    pub total_value: String,
    pub total_value_display: DisplayMoney,
}

/// A row of `list_deliveries`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryListItem {
    pub id: String,
    pub tracking_id: Option<String>,
    /// See [`delivery_status`].
    pub status: String,
    /// See [`delivery_type`].
    pub r#type: String,
    pub created_at: String,
    pub delivery_fee: String,
    pub delivery_fee_display: DisplayMoney,
    pub p2p_delivery: Option<ListP2pDelivery>,
    pub engine: DeliveryEngine,
    pub stop_count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WalletDebitFx {
    pub rate_usd_to_local: Option<String>,
    #[deprecated(note = "Waysdrop's own name for where the rate came from: don't use it")]
    pub source: Option<String>,
    pub captured_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WalletDebit {
    pub amount: MoneyWire,
    pub covers: MoneyWire,
    pub fx: WalletDebitFx,
}

/// The hosted checkout of a pending payment. Every key is optional; the keys are
/// snake_case as the API sends them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HostedCheckoutSession {
    #[serde(default)]
    pub reference: Option<String>,
    #[serde(default)]
    pub checkout_url: Option<String>,
    #[serde(default)]
    pub authorization_url: Option<String>,
    #[serde(default)]
    pub access_code: Option<String>,
    /// `PAYSTACK`, `NOMBA`, `STRIPE`, or a processor added later.
    #[serde(default)]
    pub processor: Option<String>,
    #[serde(default)]
    pub charge_currency: Option<String>,
    /// Display only.
    #[serde(default)]
    pub charge_amount: Option<f64>,
    #[serde(default)]
    pub amount_usd: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageValuePayment {
    pub amount: MoneyWire,
    pub debits: Vec<WalletDebit>,
}

/// A paid creator payment. Every field is optional: a replay after 24 h returns only
/// `status` (and `debits`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaidPayment {
    #[serde(default)]
    pub reference: Option<String>,
    #[serde(default)]
    pub payer: Option<String>,
    #[serde(default)]
    pub due: Option<MoneyWire>,
    #[serde(default)]
    pub package_value: Option<PackageValuePayment>,
    #[serde(default)]
    pub debits: Option<Vec<WalletDebit>>,
    /// [`wallet_channel::MERCHANT`] or [`wallet_channel::PRIMARY`].
    #[serde(default)]
    pub wallet_channel: Option<String>,
}

/// A creator payment that is waiting for the hosted checkout.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingPayment {
    #[serde(default)]
    pub reference: Option<String>,
    #[serde(default)]
    pub payer: Option<String>,
    #[serde(default)]
    pub due: Option<MoneyWire>,
    #[serde(default)]
    pub package_value: Option<PackageValuePayment>,
    #[serde(default)]
    pub checkout_url: Option<String>,
    #[serde(default)]
    pub hosted_checkout: Option<HostedCheckoutSession>,
}

/// The creator's payment, tagged by `status`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status")]
pub enum MultiStopPayment {
    #[serde(rename = "PAID")]
    Paid(PaidPayment),
    #[serde(rename = "PENDING")]
    Pending(PendingPayment),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RecipientPaymentStatus {
    Pending,
    Paid,
    Expired,
    Failed,
}

/// The recipient's part of the fee (`fee_payer` `RECIPIENT` or `SPLIT`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipientPayment {
    pub status: RecipientPaymentStatus,
    pub amount: MoneyWire,
    pub checkout_url: Option<String>,
}

/// The response of `create_multi_stop_delivery`. `payment` and `recipient` are `None` when
/// `externalReference` matched a delivery you already made: nothing was charged.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultiStopDeliveryResult {
    pub engine: DeliveryEngine,
    pub delivery: crate::types::DeliveryDetail,
    pub payment: Option<MultiStopPayment>,
    pub recipient: Option<RecipientPayment>,
}

// ---------------------------------------------------------------- open enums (strings the server can extend)

/// `DeliveryStop::kind` and `QuoteStop::kind`.
pub mod delivery_stop_kind {
    pub const PICKUP: &str = "PICKUP";
    pub const DROPOFF: &str = "DROPOFF";
    pub const RETURN: &str = "RETURN";
    pub const HANDOVER: &str = "HANDOVER";
}

/// `DeliveryStop::status`.
pub mod delivery_stop_status {
    pub const PENDING: &str = "PENDING";
    pub const EN_ROUTE: &str = "EN_ROUTE";
    pub const ARRIVED: &str = "ARRIVED";
    pub const COMPLETED: &str = "COMPLETED";
    pub const FAILED: &str = "FAILED";
    pub const SKIPPED: &str = "SKIPPED";
    pub const CANCELLED: &str = "CANCELLED";
}

/// `DeliveryStop::failed_reason`.
pub mod failed_reason {
    pub const RECIPIENT_UNREACHABLE: &str = "RECIPIENT_UNREACHABLE";
    pub const ADDRESS_NOT_FOUND: &str = "ADDRESS_NOT_FOUND";
    pub const RECIPIENT_REFUSED: &str = "RECIPIENT_REFUSED";
    pub const ACCESS_DENIED: &str = "ACCESS_DENIED";
    pub const UNSAFE: &str = "UNSAFE";
    pub const OTHER: &str = "OTHER";
}

/// `PriceLine::code`.
pub mod price_line_code {
    pub const DISTANCE: &str = "DISTANCE";
    pub const EXTRA_STOPS: &str = "EXTRA_STOPS";
    pub const WEIGHT: &str = "WEIGHT";
    pub const SURCHARGE: &str = "SURCHARGE";
    pub const PROMO: &str = "PROMO";
    pub const PACKAGE_HANDLING: &str = "PACKAGE_HANDLING";
    pub const PRIORITY: &str = "PRIORITY";
}

/// `QuoteCourier::matching`.
pub mod courier_matching {
    pub const ANYONE: &str = "ANYONE";
    pub const SPECIFIC: &str = "SPECIFIC";
    pub const MERCHANT_SPECIAL_COURIERS: &str = "MERCHANT_SPECIAL_COURIERS";
}

/// `PaidPayment::wallet_channel`.
pub mod wallet_channel {
    pub const MERCHANT: &str = "MERCHANT";
    pub const PRIMARY: &str = "PRIMARY";
}

/// The server's `routeType` values (`MultiStopQuote::route_type`, `DeliverySummary::route_type`).
pub mod route_type {
    pub const INTER_CITY: &str = "INTER_CITY";
    pub const INTER_STATE: &str = "INTER_STATE";
    pub const INTER_REGION: &str = "INTER_REGION";
    pub const INTER_COUNTRY: &str = "INTER_COUNTRY";
    pub const INTER_CONTINENT: &str = "INTER_CONTINENT";
}

/// The server's delivery `type` values (`DeliverySummary::type`).
pub mod delivery_type {
    pub const P2P: &str = "P2P";
    pub const ORDER: &str = "ORDER";
    pub const ERRAND: &str = "ERRAND";
}

/// The server's delivery `status` values (`DeliverySummary::status`).
pub mod delivery_status {
    pub const REQUEST_CREATED: &str = "REQUEST_CREATED";
    pub const ASSIGNING: &str = "ASSIGNING";
    pub const REASSIGNING: &str = "REASSIGNING";
    pub const PACKAGE_ASSIGNED: &str = "PACKAGE_ASSIGNED";
    pub const AWAITING_COLLECTION: &str = "AWAITING_COLLECTION";
    pub const PACKAGE_COLLECTED: &str = "PACKAGE_COLLECTED";
    pub const IN_TRANSIT: &str = "IN_TRANSIT";
    pub const DELIVERED: &str = "DELIVERED";
    pub const CANCELLED: &str = "CANCELLED";
    pub const ORDER_ASSIGNED: &str = "ORDER_ASSIGNED";
    pub const ORDER_CONFIRMED: &str = "ORDER_CONFIRMED";
    pub const ORDER_COLLECTED: &str = "ORDER_COLLECTED";
    pub const AWAITING_CONFIRMATION: &str = "AWAITING_CONFIRMATION";
}
