//! Types of the Storefront API (`client.storefront()`, `/api/stores`, API 3.1.0), field for
//! field the same as the Node SDK's `src/storefront.ts`.
//!
//! - A field the API sends as `null` is an `Option`. An optional request field is left out of
//!   the JSON when unset (never sent as `null`).
//! - Money is [`MoneyWire`] (integer minor units in a string, never a float).
//! - Enums the server sends back are open: the fields are `String` (the `Storefront...` type
//!   aliases name them), so an unknown value never fails a decode. Request enums are closed.
//! - Request shapes that name exactly one thing (a stock row's identifier, a bag item, a
//!   delivery, a sign-in contact) are built with constructors or enum cases, so an invalid
//!   combination cannot be written.

use std::collections::BTreeMap;
use std::fmt;

use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::WaysdropError;
use crate::multi_stop::{AddressPinSource, MoneyWire};

// ---------------------------------------------------------------- shopper token

/// A shopper's session token (from [`StorefrontShopperSession`]). It ends 30 minutes after its
/// last use, at the latest 2 hours after sign-in, and never changes. Keep it on your server: it
/// travels as the `X-Shopper-Token` header, never in a URL. It is never empty, and `Debug`
/// prints `ShopperToken(***)`, so a log line cannot leak it. There is no `Display` and no
/// `Serialize`: read it with [`ShopperToken::expose`] where you must store it.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct ShopperToken(String);

impl ShopperToken {
    /// Fails with [`WaysdropError::InvalidInput`] for an empty token, or one with a space, a
    /// line break or another character that can't be in it, before any request.
    pub fn new(token: impl Into<String>) -> Result<Self, WaysdropError> {
        let token = token.into();
        if token.is_empty() {
            return Err(WaysdropError::InvalidInput(
                "shopperToken is required: sign the shopper in first".into(),
            ));
        }
        if !crate::client::is_plain_secret(&token) {
            // Not repeated: it is a secret.
            return Err(WaysdropError::InvalidInput(
                "shopperToken has a space, line break or other character that can't be in it"
                    .into(),
            ));
        }
        Ok(Self(token))
    }

    /// The raw token, for storing it or sending it yourself.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ShopperToken {
    type Error = WaysdropError;
    fn try_from(token: String) -> Result<Self, Self::Error> {
        Self::new(token)
    }
}

impl fmt::Debug for ShopperToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ShopperToken(***)")
    }
}

// ---------------------------------------------------------------- paging

/// The paging block of a list answer. `next_cursor` is `None` on the last page.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontPageInfo {
    pub limit: u32,
    pub next_cursor: Option<String>,
}

/// One page of a list: pass `page.next_cursor` back as `cursor`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct StorefrontPage<T> {
    pub items: Vec<T>,
    pub page: StorefrontPageInfo,
}

/// The paging query fields. Unset ones are left out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StorefrontPageParams {
    pub limit: Option<u32>,
    pub cursor: Option<String>,
}

// ---------------------------------------------------------------- open enums (response)

/// `SUNDAY` .. `SATURDAY`.
pub type StorefrontWeekday = String;
/// `STORE`, `CUSTOMER`, `SPLIT`.
pub type StorefrontReturnPayer = String;
/// `IN_STOCK`, `LOW_STOCK`, `SOLD_OUT`, `UNLIMITED`.
pub type StorefrontStockState = String;
/// `DISCOUNT`, `BXGY`, `QTY_TIERS`, `SPEND_TIERS`, `GIFT`, `FREE_DELIVERY`.
pub type StorefrontOfferKind = String;
/// `STOCK_CHANGED`, `NOT_FOUND`, `AMBIGUOUS_SKU`, `VARIANT_REQUIRED`, `DUPLICATE_ROW`,
/// `ONE_IDENTIFIER`, `TRY_AGAIN`, `REFUSED`.
pub type StorefrontStockRowErrorCode = String;
/// `FIELDS_REQUIRED`, `PRICE_REQUIRED`, `PRICE_TOO_PRECISE`, `CURRENCY_MISMATCH`,
/// `ATTRIBUTES_INVALID`, `OPTIONS_AND_VARIANTS`, `OPTION_TYPES_CHANGED`, `VARIANT_OPTIONS`,
/// `VARIANT_SKU_REPEATED`, `VARIANT_IMAGE`, `IMAGE_HOST_NOT_ALLOWED`, `IMAGE_REFUSED`,
/// `SKU_OF_DELETED_PRODUCT`, `DUPLICATE_ROW`, `TRY_AGAIN`, `REFUSED`.
pub type StorefrontSyncRowErrorCode = String;
/// `INSUFFICIENT_STOCK`, `PRODUCT_UNAVAILABLE`, `STORE_UNAVAILABLE`, `DELIVERY_BLOCKED`,
/// `PICKUP_UNAVAILABLE`, `INVALID_OPTIONS`, `PRICE_OFFER_UNAVAILABLE`.
pub type StorefrontLineIssueCode = String;
/// `LIST` (the store's price), `OFFER` (a deal, offer or gift), `PRICE_OFFER` (an agreed price).
pub type StorefrontPriceSource = String;
/// Why a price offer cannot be used on a line: `EXPIRED`, `QUANTITY_CHANGED`, `PRODUCT_CHANGED`,
/// `CURRENCY`, `IN_USE`.
pub type StorefrontPriceOfferMissReason = String;
/// Open: `AWAITING_STORE`, `AWAITING_CUSTOMER`, `ACCEPTED`. Ended: `USED`, `LAPSED`, `DECLINED`,
/// `WITHDRAWN`, `EXPIRED`, `CANCELLED`. Treat an unknown value as ended.
pub type StorefrontPriceOfferStatus = String;
/// `ACCEPT`, `COUNTER`, `DECLINE`, `WITHDRAW`.
pub type StorefrontPriceOfferAction = String;
/// `STORE_OFF`, `PICKUP`, `OVER_LIMIT`, `UNDER_MINIMUM`, `BUYER_BLOCKED`, `NOTHING_TO_COLLECT`,
/// `PHONE_REQUIRED`, `UNAVAILABLE`.
pub type StorefrontPodBlock = String;
/// `UNKNOWN_CODE`, `NOT_FOR_THESE_STORES`, `NOT_FOR_THESE_ITEMS`, `NOT_ELIGIBLE`,
/// `MISCONFIGURED`, `ONE_PLATFORM_CODE`, `ONE_STORE_CODE_PER_STORE`, `USED_UP`, `OWN_STORE`,
/// `STORE_FUNDED_ONLY`, `NOT_APPLIED`.
pub type StorefrontCodeRefusal = String;
/// `AWAITING_STORE`, `DISPUTED`, `DUE` (on its way), `REFUNDED`, `DECLINED` (no refund),
/// `NEEDS_SUPPORT` (Waysdrop support is finishing it by hand, so it is not a "no").
pub type StorefrontRefundStatus = String;
/// `PRIORITY`, `STANDARD`, `SCHEDULED`.
pub type StorefrontSpeed = String;
/// `NO_RETURN_POLICY`, `RETURNS_NOT_ACCEPTED`, `NOT_DELIVERED`, `WINDOW_CLOSED`,
/// `RETURN_EXISTS`, `NOT_SUPPORTED`, `NEEDS_SUPPORT`.
pub type StorefrontReturnIneligibleReason = String;

// ---------------------------------------------------------------- shared shapes

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorefrontImageSize {
    pub width: u32,
    pub webp: String,
    pub avif: String,
}

/// A picture with its resized copies.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorefrontImage {
    pub url: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub sizes: Vec<StorefrontImageSize>,
}

/// One day's opening times (`HH:mm`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorefrontOpeningDay {
    pub day: StorefrontWeekday,
    pub opens: String,
    pub closes: String,
}

/// Opening state, shared by a store and a branch. `open_now` is `None` when unknown.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontHours {
    pub open_now: Option<bool>,
    /// False while suspended, switched off or "Unavailable", and during a planned holiday.
    pub taking_orders: bool,
    pub opens_at: Option<String>,
    /// During a holiday the store planned: when it opens again.
    pub closed_until: Option<String>,
    pub timezone: String,
    pub opening_hours: Vec<StorefrontOpeningDay>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorefrontSupport {
    pub email: Option<String>,
    pub phone: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontStoreReturnPolicy {
    pub accepted: bool,
    pub window_days: Option<u32>,
    pub note: Option<String>,
    pub paid_by: Option<StorefrontReturnPayer>,
    pub store_share_bps: Option<u32>,
}

/// A store's profile (`GET /api/stores`, `GET /api/stores/{storeId}`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontStore {
    #[serde(flatten)]
    pub hours: StorefrontHours,
    pub id: String,
    pub name: Option<String>,
    pub tag: Option<String>,
    pub tagline: Option<String>,
    pub logo: Option<StorefrontImage>,
    pub description: Option<String>,
    pub currency: String,
    pub support: StorefrontSupport,
    pub return_policy: Option<StorefrontStoreReturnPolicy>,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontBranchAddress {
    pub line1: String,
    pub line2: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub postal_code: Option<String>,
    pub country: String,
    pub country_code: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct StorefrontLatLng {
    pub lat: f64,
    pub lng: f64,
}

impl StorefrontLatLng {
    /// The longitude, under the name the rest of the API uses. The same value as `lng`.
    pub fn lon(&self) -> f64 {
        self.lng
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontBranch {
    #[serde(flatten)]
    pub hours: StorefrontHours,
    pub id: String,
    pub name: Option<String>,
    pub main: bool,
    pub address: Option<StorefrontBranchAddress>,
    pub location: Option<StorefrontLatLng>,
    pub pickup: bool,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorefrontAttribute {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorefrontProductOption {
    pub name: String,
    pub values: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontVariant {
    pub id: Option<String>,
    pub sku: Option<String>,
    pub options: BTreeMap<String, String>,
    pub image: Option<StorefrontImage>,
    pub price: MoneyWire,
    pub compare_at: Option<MoneyWire>,
    pub offer_ends_at: Option<String>,
    pub currency: String,
    pub available: Option<i64>,
    pub stock_state: StorefrontStockState,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontProduct {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub sku: Option<String>,
    pub description: Option<String>,
    pub images: Vec<StorefrontImage>,
    pub category: Vec<String>,
    pub attributes: Vec<StorefrontAttribute>,
    pub options: Vec<StorefrontProductOption>,
    pub variants: Vec<StorefrontVariant>,
    pub needs_choices: bool,
    /// `NEW` or `USED`; `None` when the store has not said.
    pub condition: Option<String>,
    /// A signed-in shopper can offer a lower price now (`price_offers().make`).
    pub takes_price_offers: bool,
    pub weight_grams: u32,
    pub updated_at: String,
}

/// Query of `GET .../products`. `tags` repeat as `tag=key=value`, `ids` are comma-joined (left
/// out when empty), `updated_since` is sent as ISO 8601 UTC with a `Z`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListStorefrontProductsParams {
    pub limit: Option<u32>,
    pub cursor: Option<String>,
    pub q: Option<String>,
    pub category: Option<String>,
    /// `(key, value)` pairs.
    pub tags: Vec<(String, String)>,
    pub ids: Vec<String>,
    pub updated_since: Option<std::time::SystemTime>,
    pub currency: Option<String>,
}

// ---------------------------------------------------------------- offers

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorefrontBuyGet {
    pub buy: u32,
    pub get: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontOfferTier {
    pub min_quantity: Option<u32>,
    pub min_spend: Option<MoneyWire>,
    pub percent_off: Option<String>,
    pub amount_off: Option<MoneyWire>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontOfferGift {
    pub product_id: String,
    pub name: String,
    pub units_left: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorefrontOfferProduct {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontOffer {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub note: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub kind: StorefrontOfferKind,
    /// `ITEMS`, `DELIVERY_FEE`, `SERVICE_FEE` (open).
    pub applies_to: String,
    pub percent_off: Option<String>,
    pub amount_off: Option<MoneyWire>,
    pub max_discount: Option<MoneyWire>,
    pub buy_get: Option<StorefrontBuyGet>,
    pub tiers: Vec<StorefrontOfferTier>,
    pub gift: Option<StorefrontOfferGift>,
    pub min_spend: Option<MoneyWire>,
    pub max_spend: Option<MoneyWire>,
    pub products: Vec<StorefrontOfferProduct>,
    /// `EVERYONE`, `PAST_BUYERS` (open). Only these two are listed.
    pub audience: String,
    pub ends_at: Option<String>,
}

/// Query of `GET .../offers`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListStorefrontOffersParams {
    pub limit: Option<u32>,
    pub cursor: Option<String>,
    pub currency: Option<String>,
}

// ---------------------------------------------------------------- stock

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontBranchStock {
    pub product_id: Option<String>,
    pub variant_id: Option<String>,
    /// This branch's own id for the product. To sell from this branch, quote and order with
    /// `branch_variant_id`, or with this one when that is `None`. The store's own ids sell
    /// from the main store.
    pub branch_product_id: Option<String>,
    /// This branch's own variant id; `None` for a product without variants.
    pub branch_variant_id: Option<String>,
    pub sku: Option<String>,
    pub available: Option<i64>,
    pub stock_state: StorefrontStockState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
enum StockIdentifier {
    Sku {
        sku: String,
    },
    Variant {
        #[serde(rename = "variantId")]
        variant_id: String,
    },
    Product {
        #[serde(rename = "productId")]
        product_id: String,
    },
}

/// One row of a stock push: exactly one of `sku`, `variantId`, `productId` (one constructor
/// each), the new `available` count, and the `expected` count you last read (compare-and-set
/// on the listed `available`, min(product, variant) for a variant capped by its product, read
/// under the lock: a sale on Waysdrop since then is reported as a `CONFLICT` row, never
/// overwritten).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StorefrontStockRow {
    #[serde(flatten)]
    identifier: StockIdentifier,
    available: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    expected: Option<u32>,
}

impl StorefrontStockRow {
    fn with(identifier: StockIdentifier, available: u32) -> Self {
        Self { identifier, available, expected: None }
    }
    pub fn by_sku(sku: impl Into<String>, available: u32) -> Self {
        Self::with(StockIdentifier::Sku { sku: sku.into() }, available)
    }
    pub fn by_variant_id(variant_id: impl Into<String>, available: u32) -> Self {
        Self::with(StockIdentifier::Variant { variant_id: variant_id.into() }, available)
    }
    pub fn by_product_id(product_id: impl Into<String>, available: u32) -> Self {
        Self::with(StockIdentifier::Product { product_id: product_id.into() }, available)
    }
    /// The `available` you last read for this row, as listed (min(product, variant) for a
    /// variant capped by its product).
    pub fn expected(mut self, expected: u32) -> Self {
        self.expected = Some(expected);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorefrontStockRowError {
    pub code: StorefrontStockRowErrorCode,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorefrontStockResult {
    pub index: u32,
    /// `UPDATED`, `UNCHANGED`, `CONFLICT`, `FAILED` (open).
    pub status: String,
    /// The count now; on `CONFLICT`, the current listed `available`, read under the lock.
    pub available: Option<i64>,
    pub error: Option<StorefrontStockRowError>,
}

/// The answer is 200 even when rows fail: read each row's `status`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorefrontStockPushResult {
    pub updated: u32,
    pub unchanged: u32,
    pub conflicts: u32,
    pub failed: u32,
    pub items: Vec<StorefrontStockResult>,
}

// ---------------------------------------------------------------- product sync

/// A price: integer minor units in a string, and the store's currency.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontSyncPrice {
    pub amount_minor: String,
    pub currency: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StorefrontSyncAttribute {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StorefrontSyncOption {
    pub name: String,
    pub values: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct StorefrontSyncVariant {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sku: Option<String>,
    /// Option name to value; always sent (`{}` when empty).
    pub options: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price: Option<StorefrontSyncPrice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StorefrontSyncStatus {
    Published,
    Unpublished,
}

/// Whether a synced product is new or used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorefrontSyncCondition {
    New,
    Used,
    /// Removes the saved condition: it is sent as `null`.
    Clear,
}

impl Serialize for StorefrontSyncCondition {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::New => serializer.serialize_str("NEW"),
            Self::Used => serializer.serialize_str("USED"),
            Self::Clear => serializer.serialize_none(),
        }
    }
}

/// One product of a sync, keyed by `sku`. Unset fields are left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontSyncProduct {
    pub sku: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price: Option<StorefrontSyncPrice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub images: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight_grams: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attributes: Option<Vec<StorefrontSyncAttribute>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<StorefrontSyncOption>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variants: Option<Vec<StorefrontSyncVariant>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<StorefrontSyncStatus>,
    /// Left `None`, the saved one stays; [`StorefrontSyncCondition::Clear`] removes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub condition: Option<StorefrontSyncCondition>,
}

impl StorefrontSyncProduct {
    /// A product with only its `sku` set.
    pub fn new(sku: impl Into<String>) -> Self {
        Self {
            sku: sku.into(),
            name: None,
            description: None,
            price: None,
            images: None,
            category: None,
            weight_grams: None,
            attributes: None,
            options: None,
            variants: None,
            status: None,
            condition: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontProductSyncRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch_id: Option<String>,
    pub products: Vec<StorefrontSyncProduct>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorefrontSyncRowError {
    pub code: StorefrontSyncRowErrorCode,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontSyncResult {
    pub index: u32,
    pub sku: String,
    /// `CREATED`, `UPDATED`, `UNCHANGED`, `FAILED` (open).
    pub status: String,
    pub product_id: Option<String>,
    pub images_pending: bool,
    pub error: Option<StorefrontSyncRowError>,
}

/// The answer is 200 even when rows fail: read each row's `status`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorefrontProductSyncResult {
    pub created: u32,
    pub updated: u32,
    pub unchanged: u32,
    pub failed: u32,
    pub items: Vec<StorefrontSyncResult>,
}

// ---------------------------------------------------------------- bag, delivery, quote

/// A delivery address. Every field is optional; unset ones are omitted.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontAddressInput {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub floor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact_phone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact_email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub additional_note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lat: Option<f64>,
    /// `lon`, not `lng`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lon: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub google_place_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin_source: Option<AddressPinSource>,
    #[serde(rename = "gpsAccuracyM", skip_serializing_if = "Option::is_none")]
    pub gps_accuracy_m: Option<u32>,
    /// ISO 8601.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gps_fix_at: Option<String>,
}

/// A product option choice on a bag item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontBagItemOption {
    pub option_id: String,
    pub item_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
enum BagItemTarget {
    Variant {
        #[serde(rename = "variantId")]
        variant_id: String,
        #[serde(rename = "productId", skip_serializing_if = "Option::is_none")]
        product_id: Option<String>,
    },
    Product {
        #[serde(rename = "productId")]
        product_id: String,
    },
}

/// One line of a bag: a `variantId` (with an optional `productId`) or a `productId` alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StorefrontBagItem {
    #[serde(flatten)]
    target: BagItemTarget,
    quantity: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    options: Option<Vec<StorefrontBagItemOption>>,
    #[serde(rename = "priceOfferId", skip_serializing_if = "Option::is_none")]
    price_offer_id: Option<String>,
}

impl StorefrontBagItem {
    pub fn variant(variant_id: impl Into<String>, quantity: u32) -> Self {
        Self {
            target: BagItemTarget::Variant { variant_id: variant_id.into(), product_id: None },
            quantity,
            options: None,
            price_offer_id: None,
        }
    }
    pub fn product(product_id: impl Into<String>, quantity: u32) -> Self {
        Self {
            target: BagItemTarget::Product { product_id: product_id.into() },
            quantity,
            options: None,
            price_offer_id: None,
        }
    }
    /// The product of a variant line; no effect on a product line (which already has it).
    pub fn with_product_id(mut self, product_id: impl Into<String>) -> Self {
        if let BagItemTarget::Variant { product_id: slot, .. } = &mut self.target {
            *slot = Some(product_id.into());
        }
        self
    }
    pub fn with_options(mut self, options: Vec<StorefrontBagItemOption>) -> Self {
        self.options = Some(options);
        self
    }
    /// Buy at the price agreed on this offer ([`StorefrontPriceOffer::can_order`]). Needs the
    /// shopper token and the offer's own variant, options and quantity. The line is sold at the
    /// agreed price or refused, never at the full price instead.
    pub fn with_price_offer_id(mut self, price_offer_id: impl Into<String>) -> Self {
        self.price_offer_id = Some(price_offer_id.into());
        self
    }
}

/// Speed of a `DELIVERY` that is not scheduled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StorefrontDeliverySpeed {
    Priority,
    Standard,
}

/// `DELIVERY` now: no date and no slot.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StorefrontDeliveryNow {
    pub address: Option<StorefrontAddressInput>,
    pub speed: Option<StorefrontDeliverySpeed>,
    pub notes: Option<String>,
}

/// `DELIVERY` with `speed: SCHEDULED`: needs a `date` and a `slot`.
#[derive(Debug, Clone, PartialEq)]
pub struct StorefrontDeliveryScheduled {
    pub address: Option<StorefrontAddressInput>,
    pub date: String,
    pub slot: String,
    pub notes: Option<String>,
}

/// `PICKUP`: only `branchId` and `notes`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StorefrontPickup {
    pub branch_id: Option<String>,
    pub notes: Option<String>,
}

/// How the order reaches the shopper: three shapes, so a date on an immediate delivery or an
/// address on a pickup cannot be written.
#[derive(Debug, Clone, PartialEq)]
pub enum StorefrontDelivery {
    Now(StorefrontDeliveryNow),
    Scheduled(StorefrontDeliveryScheduled),
    Pickup(StorefrontPickup),
}

impl Serialize for StorefrontDelivery {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        match self {
            StorefrontDelivery::Now(d) => {
                map.serialize_entry("method", "DELIVERY")?;
                if let Some(a) = &d.address {
                    map.serialize_entry("address", a)?;
                }
                if let Some(s) = &d.speed {
                    map.serialize_entry("speed", s)?;
                }
                if let Some(n) = &d.notes {
                    map.serialize_entry("notes", n)?;
                }
            }
            StorefrontDelivery::Scheduled(d) => {
                map.serialize_entry("method", "DELIVERY")?;
                if let Some(a) = &d.address {
                    map.serialize_entry("address", a)?;
                }
                map.serialize_entry("speed", "SCHEDULED")?;
                map.serialize_entry("date", &d.date)?;
                map.serialize_entry("slot", &d.slot)?;
                if let Some(n) = &d.notes {
                    map.serialize_entry("notes", n)?;
                }
            }
            StorefrontDelivery::Pickup(d) => {
                map.serialize_entry("method", "PICKUP")?;
                if let Some(b) = &d.branch_id {
                    map.serialize_entry("branchId", b)?;
                }
                if let Some(n) = &d.notes {
                    map.serialize_entry("notes", n)?;
                }
            }
        }
        map.end()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StorefrontQuoteRequest {
    pub items: Vec<StorefrontBagItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codes: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery: Option<StorefrontDelivery>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontLineIssue {
    pub code: StorefrontLineIssueCode,
    pub message: String,
    pub available: Option<i64>,
    /// Only on `PRICE_OFFER_UNAVAILABLE`.
    pub reason: Option<StorefrontPriceOfferMissReason>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorefrontShipmentIssue {
    pub code: StorefrontLineIssueCode,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontBagLine {
    pub item: Option<u32>,
    pub product_id: String,
    pub variant_id: Option<String>,
    pub name: String,
    pub quantity: u32,
    pub unit_price: MoneyWire,
    pub gross: MoneyWire,
    pub discount: MoneyWire,
    pub net: MoneyWire,
    pub price_source: StorefrontPriceSource,
    /// Set only when `price_source` is `PRICE_OFFER`.
    pub price_offer_id: Option<String>,
    pub gift_offer_id: Option<String>,
    pub issue: Option<StorefrontLineIssue>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontPickupPlace {
    pub address_line1: String,
    pub area: Option<String>,
    pub landmark: Option<String>,
    pub country_code: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontShipmentOpening {
    pub is_open_now: Option<bool>,
    pub opens_at: Option<String>,
    pub opens_label: Option<String>,
    /// During a planned holiday, when the seller is back. It takes no orders until then.
    pub closed_until: Option<String>,
    /// The same in the seller's time, ready to show.
    pub closed_until_label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct StorefrontShipmentPickup {
    pub available: bool,
    pub location: Option<StorefrontPickupPlace>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorefrontShipmentPayOnDelivery {
    pub available: bool,
    pub reason: Option<StorefrontPodBlock>,
    pub collect: Option<MoneyWire>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontShipment {
    pub branch_id: String,
    pub name: String,
    /// `DELIVERY`, `PICKUP` (open).
    pub method: String,
    /// `PRICED`, `NEEDS_ADDRESS`, `BLOCKED` (open).
    pub status: String,
    pub fee: MoneyWire,
    pub fee_before_discount: MoneyWire,
    pub service_fee: MoneyWire,
    pub total: MoneyWire,
    pub distance_km: Option<f64>,
    pub eta_seconds: Option<u64>,
    pub opening: StorefrontShipmentOpening,
    pub pickup: StorefrontShipmentPickup,
    pub pay_on_delivery: StorefrontShipmentPayOnDelivery,
    pub issues: Vec<StorefrontShipmentIssue>,
    pub lines: Vec<StorefrontBagLine>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorefrontAppliedOffer {
    pub id: Option<String>,
    pub name: Option<String>,
    pub code: Option<String>,
    pub mechanic: StorefrontOfferKind,
    pub saving: MoneyWire,
}

impl StorefrontAppliedOffer {
    /// How it works, as `kind` in the list of offers. The same value as `mechanic`.
    pub fn kind(&self) -> &str {
        &self.mechanic
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontRefusedCode {
    pub code: String,
    pub reason_code: StorefrontCodeRefusal,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontOfferProgress {
    pub offer_id: String,
    pub mechanic: StorefrontOfferKind,
    pub text: String,
    pub more_units: Option<u32>,
    pub more_amount: Option<MoneyWire>,
    pub progress_bps: u32,
}

impl StorefrontOfferProgress {
    /// How it works, as `kind` in the list of offers. The same value as `mechanic`.
    pub fn kind(&self) -> &str {
        &self.mechanic
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorefrontDeliveryChoice {
    pub speed: StorefrontSpeed,
    pub available: bool,
    /// What the choice still needs: `date`, `slot` (open).
    pub needs: Vec<String>,
    pub fee: Option<MoneyWire>,
    pub total: Option<MoneyWire>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontTotals {
    pub items: MoneyWire,
    pub discount: MoneyWire,
    pub delivery: MoneyWire,
    pub service_fee: MoneyWire,
    pub total: MoneyWire,
    pub due_now: MoneyWire,
    pub due_on_delivery: MoneyWire,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontBagQuote {
    pub currency: String,
    pub orderable: bool,
    pub shipments: Vec<StorefrontShipment>,
    pub offers: Vec<StorefrontAppliedOffer>,
    pub refused_codes: Vec<StorefrontRefusedCode>,
    pub progress: Vec<StorefrontOfferProgress>,
    pub delivery_choices: Vec<StorefrontDeliveryChoice>,
    pub totals: StorefrontTotals,
    /// Send this back as `expectedTotalMinor` when you create the order.
    pub expected_total_minor: String,
}

// ---------------------------------------------------------------- shoppers

/// Exactly one of a phone (with its country code) and an email.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StorefrontContact {
    Phone(String),
    Email(String),
}

/// `POST .../shoppers/login-code`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontLoginCodeRequest {
    #[serde(flatten)]
    pub contact: StorefrontContact,
    /// The shopper's IP, for rate limits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shopper_ip: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontLoginCodeSent {
    pub login_id: String,
    /// `sms`, `email` (open).
    pub channel: String,
    pub expires_in_seconds: u32,
}

/// `POST .../shoppers/verify`: the same contact, the `loginId` and the 6-digit code. On staging
/// the code is always `000000`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontVerifyRequest {
    #[serde(flatten)]
    pub contact: StorefrontContact,
    pub login_id: String,
    pub code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontShopperSession {
    /// Pass it by reference to the calls that take a shopper.
    pub shopper_token: ShopperToken,
    /// When the token ends if it is not used again: 30 minutes after its last use. Every call
    /// with the token moves it, never past `session_ends_at`.
    pub expires_at: String,
    /// When it ends however much it is used: 2 hours after sign-in.
    pub session_ends_at: Option<String>,
    pub can_order: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontOrderSummary {
    pub order_id: String,
    pub order_number: String,
    pub branch_id: String,
    pub branch_name: Option<String>,
    /// `PENDING_PAYMENT`, `PENDING`, `CONFIRMED`, `PROCESSING`, `COMPLETED`, `DECLINED`, `CANCELLED` (open).
    pub status: String,
    /// `DELIVERY`, `PICKUP` (open).
    pub method: String,
    pub placed_at: String,
    pub total: MoneyWire,
    /// `PENDING`, `PAID`, `PAY_ON_DELIVERY`, `NOT_PAID`, `REFUNDING`, `REFUNDED` (open).
    pub payment: String,
    /// Orders paid together share it, and the webhooks carry it. `None` on an old order.
    pub checkout_id: Option<String>,
    /// The `ref` your return page gets. Orders paid together share it. `None` on an old order.
    pub payment_reference: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorefrontShopperOrders {
    pub items: Vec<StorefrontOrderSummary>,
    pub page: StorefrontPageInfo,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontShopper {
    pub name: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub can_order: bool,
    /// When the shopper token ends if it is not used again, as this call left it.
    pub expires_at: Option<String>,
    /// When it ends however much it is used: 2 hours after sign-in.
    pub session_ends_at: Option<String>,
    pub orders: StorefrontShopperOrders,
}

// ---------------------------------------------------------------- sign-out, order list

/// The answer of `shoppers().sign_out`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct StorefrontSignedOut {
    pub signed_out: bool,
}

/// From when `orders().list` returns changes: a time, or ISO 8601 text with a zone.
/// `SystemTime`, `String` and `&str` convert with `.into()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorefrontUpdatedSince {
    /// Sent as ISO 8601 UTC with a `Z`.
    At(std::time::SystemTime),
    /// Sent as given.
    Text(String),
}

impl From<std::time::SystemTime> for StorefrontUpdatedSince {
    fn from(time: std::time::SystemTime) -> Self {
        Self::At(time)
    }
}

impl From<String> for StorefrontUpdatedSince {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<&str> for StorefrontUpdatedSince {
    fn from(text: &str) -> Self {
        Self::Text(text.to_string())
    }
}

/// Query of `GET .../orders`. Unset fields are left out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListStorefrontOrdersParams {
    /// Only orders changed at or after this time. Keep it the same on every page.
    pub updated_since: Option<StorefrontUpdatedSince>,
    pub limit: Option<u32>,
    pub cursor: Option<String>,
}

/// One order of `orders().list`. It says nothing about the shopper.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct StorefrontOrderListItem {
    #[serde(flatten)]
    pub summary: StorefrontOrderSummary,
    /// The last change to the order, its delivery or its refund: what `updated_since` asks.
    pub updated_at: String,
}

// ---------------------------------------------------------------- orders

/// `POST .../orders`. `expected_total_minor` is the quote's total: a total that changed since is
/// 409 `TOTAL_CHANGED` (`details.total` is the new one).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontCreateOrderRequest {
    pub items: Vec<StorefrontBagItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codes: Option<Vec<String>>,
    pub delivery: StorefrontDelivery,
    pub expected_total_minor: String,
    pub currency: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pay_on_delivery: Option<bool>,
    /// Where the shopper comes back after paying, as `?ref=<payment reference>`. Coming back is
    /// not proof of payment: read the order.
    pub return_url: String,
    pub cancel_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontPlacedOrder {
    pub order_id: String,
    pub order_number: String,
    pub branch_id: String,
    pub status: String,
    pub total: MoneyWire,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontOrderPlaced {
    pub orders: Vec<StorefrontPlacedOrder>,
    /// The payment these orders share. Save it: orders and webhooks carry it too.
    pub checkout_id: Option<String>,
    /// The `ref` your return page gets. Save it to match the shopper who comes back.
    pub payment_reference: Option<String>,
    pub total: MoneyWire,
    pub due_now: MoneyWire,
    pub due_on_delivery: MoneyWire,
    /// Send the shopper here to pay; `None` when nothing is due now.
    pub payment_url: Option<String>,
    pub cancel_url_used: Option<bool>,
    pub pay_before: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontOrderItem {
    pub order_item_id: String,
    pub product_id: Option<String>,
    pub variant_id: Option<String>,
    pub name: String,
    pub quantity: u32,
    pub gift: bool,
    pub price_source: StorefrontPriceSource,
    pub price_offer_id: Option<String>,
    pub total: Option<MoneyWire>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontOrderTotals {
    pub total: MoneyWire,
    pub due_on_delivery: MoneyWire,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontProofOfDelivery {
    /// `NOT_YET`, `CODE_NEEDED`, `DONE`, `NOT_NEEDED` (open).
    pub step: String,
    pub completed_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontOrderPickup {
    pub location: Option<StorefrontPickupPlace>,
    pub ready_at: Option<String>,
    pub collect_by: Option<String>,
    pub expired: bool,
}

/// An order (`GET .../orders/{orderId}`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontOrder {
    #[serde(flatten)]
    pub summary: StorefrontOrderSummary,
    /// `PREPARING`, `READY_FOR_PICKUP` (open).
    pub preparation: Option<String>,
    /// The delivery's status string, as on [`crate::DeliveryDetail`].
    pub delivery_status: Option<String>,
    pub items: Vec<StorefrontOrderItem>,
    pub totals: StorefrontOrderTotals,
    pub payment_url: Option<String>,
    pub pay_before: Option<String>,
    pub tracking_url: Option<String>,
    pub proof_of_delivery: StorefrontProofOfDelivery,
    pub pickup: Option<StorefrontOrderPickup>,
}

// ---------------------------------------------------------------- returns

/// Why the shopper returns an item (request enum: closed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StorefrontReturnReason {
    WrongItem,
    Damaged,
    NotAsDescribed,
    ChangedMind,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontReturnItem {
    pub order_item_id: String,
    pub product_id: Option<String>,
    pub name: String,
    pub quantity: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontReturnFee {
    pub total: MoneyWire,
    pub store_pays: MoneyWire,
    pub shopper_pays: MoneyWire,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontReturnReasonDetail {
    pub reason: String,
    pub note: Option<String>,
    pub store_fault: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorefrontRefundAmounts {
    pub items: MoneyWire,
    pub cover: MoneyWire,
    pub deducted: MoneyWire,
    pub buyer: MoneyWire,
    pub store: MoneyWire,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontRefund {
    pub status: StorefrontRefundStatus,
    pub received_at: String,
    pub store_decide_by: String,
    pub store_confirmed_at: Option<String>,
    pub amounts: Option<StorefrontRefundAmounts>,
    pub settled_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontActiveReturn {
    /// `REQUEST_CREATED` .. `RETURNED`, `CANCELLED` (open).
    pub status: String,
    pub fee: StorefrontReturnFee,
    pub return_reason: Option<StorefrontReturnReasonDetail>,
    pub refund: Option<StorefrontRefund>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontReturn {
    pub order_id: String,
    pub eligible: bool,
    pub reason: Option<StorefrontReturnIneligibleReason>,
    pub return_by: Option<String>,
    pub items: Vec<StorefrontReturnItem>,
    pub reasons: Vec<String>,
    pub active_return: Option<StorefrontActiveReturn>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontReturnQuoteItem {
    pub order_item_id: String,
    pub quantity: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StorefrontReturnQuoteRequest {
    pub items: Vec<StorefrontReturnQuoteItem>,
    pub reason: StorefrontReturnReason,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontReturnQuote {
    pub quote_id: String,
    pub expires_at: String,
    pub fee: StorefrontReturnFee,
    pub bookable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontReturnBookRequest {
    pub quote_id: String,
    pub reason: StorefrontReturnReason,
}

// ---------------------------------------------------------------- price offers

/// How long each side has to answer, and how long an agreed price is held.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontPriceOfferWindows {
    pub store_reply_hours: u32,
    pub customer_reply_hours: u32,
    pub hold_hours: u32,
}

/// Offers left today on a product; `from` is when the next opens, with none left.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorefrontPriceOfferTriesLeft {
    pub left: u32,
    pub max: u32,
    pub from: Option<String>,
}

/// The prices a shopper may offer for an item. `min_unit_price` is Waysdrop's rule for every
/// store, never the store's own lowest price.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontPriceOfferBounds {
    pub product_id: String,
    pub variant_id: Option<String>,
    pub quantity: u32,
    pub list_unit_price: MoneyWire,
    pub min_unit_price: MoneyWire,
    pub max_unit_price: MoneyWire,
    pub step: MoneyWire,
    pub tries_left: StorefrontPriceOfferTriesLeft,
    pub windows: StorefrontPriceOfferWindows,
}

/// What an offer is for: a variant, or a product without variants. Built with [`Self::variant`]
/// or [`Self::product`], so one of the two is always named.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StorefrontPriceOfferItem {
    #[serde(flatten)]
    target: BagItemTarget,
    quantity: u32,
}

impl StorefrontPriceOfferItem {
    pub fn variant(variant_id: impl Into<String>, quantity: u32) -> Self {
        Self {
            target: BagItemTarget::Variant { variant_id: variant_id.into(), product_id: None },
            quantity,
        }
    }
    pub fn product(product_id: impl Into<String>, quantity: u32) -> Self {
        Self { target: BagItemTarget::Product { product_id: product_id.into() }, quantity }
    }
    pub(crate) fn query(&self) -> Vec<(String, String)> {
        let (name, id) = match &self.target {
            BagItemTarget::Variant { variant_id, .. } => ("variantId", variant_id),
            BagItemTarget::Product { product_id } => ("productId", product_id),
        };
        vec![(name.into(), id.clone()), ("quantity".into(), self.quantity.to_string())]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontMakePriceOfferRequest {
    #[serde(flatten)]
    pub item: StorefrontPriceOfferItem,
    /// The price for ONE, in minor units of the listed price's currency.
    pub unit_price_minor: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<StorefrontBagItemOption>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StorefrontPriceOfferDeclineReason {
    PriceTooHigh,
    Other,
}

/// Both fields are optional; a `note` (at most 200 characters) needs a `reason`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct StorefrontDeclinePriceOfferRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<StorefrontPriceOfferDeclineReason>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorefrontPriceOfferRange {
    pub min: MoneyWire,
    pub max: MoneyWire,
}

/// Whether the shopper can make another offer on the item, and `from` when.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorefrontPriceOfferTryAgain {
    pub allowed: bool,
    pub from: Option<String>,
    pub reason: Option<String>,
    pub left: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontPriceOfferStep {
    /// `SHOPPER`, `STORE` or `SYSTEM`.
    pub by: String,
    pub action: String,
    pub unit_price: Option<MoneyWire>,
    pub at: String,
}

/// A price negotiated for one item: for exactly this variant, options and quantity.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontPriceOffer {
    pub id: String,
    pub status: StorefrontPriceOfferStatus,
    /// The store or branch that sells the item.
    pub branch_id: String,
    pub product_id: String,
    pub variant_id: Option<String>,
    pub name: String,
    pub image: Option<String>,
    pub variant_names: Vec<String>,
    pub options: Vec<StorefrontBagItemOption>,
    pub quantity: u32,
    pub list_unit_price: MoneyWire,
    pub shopper_last_price: Option<MoneyWire>,
    pub store_last_price: Option<MoneyWire>,
    pub agreed_unit_price: Option<MoneyWire>,
    /// Whoever's turn it is answers before this.
    pub reply_by: Option<String>,
    /// The agreed price can be bought until this.
    pub hold_until: Option<String>,
    pub windows: StorefrontPriceOfferWindows,
    pub decline_reason: Option<String>,
    pub counter_range: Option<StorefrontPriceOfferRange>,
    /// What the shopper can do now.
    pub actions: Vec<StorefrontPriceOfferAction>,
    /// Send the id with [`StorefrontBagItem::with_price_offer_id`] to buy at the agreed price.
    pub can_order: bool,
    /// The unpaid order holding the price; when it is cancelled the price is free again.
    pub order_id: Option<String>,
    pub try_again: Option<StorefrontPriceOfferTryAgain>,
    pub history: Vec<StorefrontPriceOfferStep>,
    pub created_at: String,
}

// ---------------------------------------------------------------- webhooks (v2)

/// The Storefront webhook v2 event types, in this order.
pub const STOREFRONT_WEBHOOK_EVENT_TYPES: [&str; 6] = [
    "product.updated",
    "product.deleted",
    "inventory.updated",
    "offer.updated",
    "store.updated",
    "price_offer.updated",
];

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontProductEventObject {
    pub id: String,
    pub store_id: String,
    pub slug: Option<String>,
    pub sku: Option<String>,
    pub name: Option<String>,
    pub updated_at: String,
    /// `PUBLISHED` or `UNPUBLISHED` on `product.updated`, `DELETED` on `product.deleted`.
    pub status: String,
}

/// `id` is `<branchId>:<item id>`: NOT a UUID, never parse it as one.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontInventoryEventObject {
    pub id: String,
    pub store_id: String,
    pub branch_id: String,
    pub product_id: Option<String>,
    pub variant_id: Option<String>,
    pub sku: Option<String>,
    pub available: Option<i64>,
    pub stock_state: StorefrontStockState,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontOfferEventObject {
    pub id: String,
    pub store_id: String,
    pub title: Option<String>,
    pub live: bool,
    pub ends_at: Option<String>,
    pub updated_at: String,
}

/// On `store.updated`, read every list in `reload` again (`products`, `inventory`, `offers`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontStoreEventObject {
    pub id: String,
    pub name: Option<String>,
    pub reload: Vec<String>,
    pub updated_at: String,
}

/// A price offer after one change. It never says who the shopper is.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontPriceOfferEventObject {
    pub id: String,
    pub store_id: String,
    pub product_id: String,
    pub variant_id: Option<String>,
    pub quantity: u32,
    pub status: StorefrontPriceOfferStatus,
    /// Who answers next: `SHOPPER`, `STORE`, or `None`.
    pub turn: Option<String>,
    pub list_unit_price: MoneyWire,
    /// The last price for one that either side named.
    pub last_unit_price: MoneyWire,
    pub agreed_unit_price: Option<MoneyWire>,
    pub reply_by: Option<String>,
    pub hold_until: Option<String>,
    pub updated_at: String,
}

/// `data` of a webhook event: the one `object`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorefrontEventData<T> {
    pub object: T,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorefrontEventAccount {
    pub id: String,
}

/// What differs by `type`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "type")]
pub enum StorefrontWebhookPayload {
    #[serde(rename = "product.updated")]
    ProductUpdated { data: StorefrontEventData<StorefrontProductEventObject> },
    #[serde(rename = "product.deleted")]
    ProductDeleted { data: StorefrontEventData<StorefrontProductEventObject> },
    #[serde(rename = "inventory.updated")]
    InventoryUpdated { data: StorefrontEventData<StorefrontInventoryEventObject> },
    #[serde(rename = "offer.updated")]
    OfferUpdated { data: StorefrontEventData<StorefrontOfferEventObject> },
    #[serde(rename = "store.updated")]
    StoreUpdated { data: StorefrontEventData<StorefrontStoreEventObject> },
    #[serde(rename = "price_offer.updated")]
    PriceOfferUpdated { data: StorefrontEventData<StorefrontPriceOfferEventObject> },
}

/// The v2 envelope. Verify the signature of the raw body first.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontWebhookEvent {
    pub id: String,
    pub api_version: String,
    pub created_at: String,
    pub livemode: bool,
    pub account: StorefrontEventAccount,
    pub sequence: u64,
    #[serde(flatten)]
    pub payload: StorefrontWebhookPayload,
}

/// True when `event` (a decoded JSON event) is an object whose `type` is a Storefront event
/// type, and is `event_type` when given. A type check only (O(1)): it never looks at `data`
/// and does not verify the signature, so verify the raw body first.
pub fn is_storefront_webhook_event(event: &Value, event_type: Option<&str>) -> bool {
    match event.get("type").and_then(Value::as_str) {
        Some(kind) => {
            STOREFRONT_WEBHOOK_EVENT_TYPES.contains(&kind) && event_type.map_or(true, |t| t == kind)
        }
        None => false,
    }
}

/// Decode a verified raw body into the typed event. Fails with [`WaysdropError::Json`] for a
/// body that is not a Storefront v2 event.
pub fn parse_storefront_webhook_event(raw_body: &[u8]) -> Result<StorefrontWebhookEvent, WaysdropError> {
    serde_json::from_slice(raw_body).map_err(Into::into)
}
