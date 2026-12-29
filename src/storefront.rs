//! The Storefront API client (`client.storefront()`): `catalogue()`, `stock()`, `shoppers()`,
//! `orders()`, `returns()` and `price_offers()`. Each call borrows the [`WaysdropClient`], sends no display
//! currency, and checks an idempotency key before any request (a shopper token is checked
//! when the [`ShopperToken`] is built, so a call cannot be made without a valid one).

use std::time::{SystemTime, UNIX_EPOCH};

use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};

use crate::client::{is_valid_idempotency_key, WaysdropClient};
use crate::error::WaysdropError;
use crate::storefront_types::*;
use crate::types::decode_value;

pub(crate) type Query = Vec<(String, String)>;

const SHOPPER_TOKEN_HEADER: &str = "X-Shopper-Token";
const IDEMPOTENCY_KEY_HEADER: &str = "Idempotency-Key";

/// `client.storefront()`: the six groups.
#[derive(Clone, Copy)]
pub struct Storefront<'a> {
    client: &'a WaysdropClient,
}

impl<'a> Storefront<'a> {
    pub(crate) fn new(client: &'a WaysdropClient) -> Self {
        Self { client }
    }
    /// Stores, branches, products, offers and product sync.
    pub fn catalogue(&self) -> StorefrontCatalogue<'a> {
        StorefrontCatalogue { client: self.client }
    }
    /// A branch's stock, read and set row by row.
    pub fn stock(&self) -> StorefrontStock<'a> {
        StorefrontStock { client: self.client }
    }
    /// Sign a shopper in with a one-time code, and out again.
    pub fn shoppers(&self) -> StorefrontShoppers<'a> {
        StorefrontShoppers { client: self.client }
    }
    /// Quote a bag, place an order, read and list orders.
    pub fn orders(&self) -> StorefrontOrders<'a> {
        StorefrontOrders { client: self.client }
    }
    /// An order's return: status, quote, booking.
    pub fn returns(&self) -> StorefrontReturns<'a> {
        StorefrontReturns { client: self.client }
    }
    /// Prices a shopper offers your store.
    pub fn price_offers(&self) -> StorefrontPriceOffers<'a> {
        StorefrontPriceOffers { client: self.client }
    }
}

// ---------------------------------------------------------------- helpers

/// Everything but the RFC 3986 unreserved characters is escaped (JavaScript's `encodeURIComponent`
/// leaves a few more; both are valid in a path segment).
const SEGMENT: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~');

pub(crate) fn seg(value: &str) -> String {
    utf8_percent_encode(value, SEGMENT).to_string()
}

fn store_path(store_id: &str, rest: &str) -> String {
    format!("/api/stores/{}{rest}", seg(store_id))
}

pub(crate) fn push<V: ToString>(query: &mut Query, name: &str, value: Option<V>) {
    if let Some(v) = value {
        query.push((name.to_string(), v.to_string()));
    }
}

fn page_query(page: Option<&StorefrontPageParams>) -> Query {
    let mut query = Query::new();
    if let Some(p) = page {
        push(&mut query, "limit", p.limit);
        push(&mut query, "cursor", p.cursor.as_deref());
    }
    query
}

/// Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm). O(1).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// ISO 8601 UTC with milliseconds and a `Z` (what JavaScript's `toISOString` gives).
pub(crate) fn iso_utc(time: SystemTime) -> String {
    let millis: i128 = match time.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_millis() as i128,
        Err(e) => -(e.duration().as_millis() as i128),
    };
    let days = millis.div_euclid(86_400_000) as i64;
    let in_day = millis.rem_euclid(86_400_000) as u64;
    let (y, mo, d) = civil_from_days(days);
    let (h, mi, s, ms) = (in_day / 3_600_000, in_day / 60_000 % 60, in_day / 1_000 % 60, in_day % 1_000);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}.{ms:03}Z")
}

fn key_header(idempotency_key: &str) -> Result<(&'static str, &str), WaysdropError> {
    if !is_valid_idempotency_key(idempotency_key) {
        return Err(WaysdropError::InvalidInput(
            "idempotency_key must match ^[A-Za-z0-9_.:-]{1,255}$".into(),
        ));
    }
    Ok((IDEMPOTENCY_KEY_HEADER, idempotency_key))
}

fn body_of<B: Serialize>(body: &B) -> Result<Value, WaysdropError> {
    Ok(serde_json::to_value(body)?)
}

impl WaysdropClient {
    pub(crate) async fn storefront_call<T: DeserializeOwned>(
        &self,
        method: &str,
        path: String,
        body: Option<Value>,
        query: Query,
        headers: &[(&str, &str)],
    ) -> Result<T, WaysdropError> {
        decode_value(self.send(method, &path, body, Some(query), headers).await?)
    }
}

// ---------------------------------------------------------------- catalogue

/// Stores, branches, products, offers and product sync. A store that is suspended, inactive or
/// switched off answers 403 `STORE_NOT_TRADING` on every call here except `list_stores`. (It
/// also leaves `me`, `sign_out`, `orders().get`, `orders().list`, returns and reading price
/// offers open.)
#[derive(Clone, Copy)]
pub struct StorefrontCatalogue<'a> {
    client: &'a WaysdropClient,
}

impl StorefrontCatalogue<'_> {
    /// `GET /api/stores`: your account's stores. Stays open for a store that cannot trade.
    pub async fn list_stores(
        &self,
        page: Option<&StorefrontPageParams>,
    ) -> Result<StorefrontPage<StorefrontStore>, WaysdropError> {
        self.client
            .storefront_call("GET", "/api/stores".into(), None, page_query(page), &[])
            .await
    }

    /// `GET /api/stores/{storeId}`.
    pub async fn get_store(&self, store_id: &str) -> Result<StorefrontStore, WaysdropError> {
        self.client
            .storefront_call("GET", store_path(store_id, ""), None, Query::new(), &[])
            .await
    }

    /// `GET .../branches`.
    pub async fn list_branches(
        &self,
        store_id: &str,
        page: Option<&StorefrontPageParams>,
    ) -> Result<StorefrontPage<StorefrontBranch>, WaysdropError> {
        self.client
            .storefront_call("GET", store_path(store_id, "/branches"), None, page_query(page), &[])
            .await
    }

    /// `GET .../products`. `tags` repeat as `tag=key=value` (one per filter, in order), `ids`
    /// are comma-joined (left out when empty), `updated_since` is ISO 8601 UTC with a `Z`.
    pub async fn list_products(
        &self,
        store_id: &str,
        params: Option<&ListStorefrontProductsParams>,
    ) -> Result<StorefrontPage<StorefrontProduct>, WaysdropError> {
        let mut query = Query::new();
        if let Some(p) = params {
            push(&mut query, "limit", p.limit);
            push(&mut query, "cursor", p.cursor.as_deref());
            push(&mut query, "q", p.q.as_deref());
            push(&mut query, "category", p.category.as_deref());
            for (key, value) in &p.tags {
                query.push(("tag".into(), format!("{key}={value}")));
            }
            if !p.ids.is_empty() {
                query.push(("ids".into(), p.ids.join(",")));
            }
            push(&mut query, "updatedSince", p.updated_since.map(iso_utc));
            push(&mut query, "currency", p.currency.as_deref());
        }
        self.client
            .storefront_call("GET", store_path(store_id, "/products"), None, query, &[])
            .await
    }

    /// `GET .../products/{idOrSlug}`. `currency` is the display currency of the prices.
    pub async fn get_product(
        &self,
        store_id: &str,
        id_or_slug: &str,
        currency: Option<&str>,
    ) -> Result<StorefrontProduct, WaysdropError> {
        let mut query = Query::new();
        push(&mut query, "currency", currency);
        let path = store_path(store_id, &format!("/products/{}", seg(id_or_slug)));
        self.client.storefront_call("GET", path, None, query, &[]).await
    }

    /// `GET .../offers`: offers checkout applies by itself and the store pays for (never
    /// Waysdrop-funded ones), audiences `EVERYONE` and `PAST_BUYERS` only.
    pub async fn list_offers(
        &self,
        store_id: &str,
        params: Option<&ListStorefrontOffersParams>,
    ) -> Result<StorefrontPage<StorefrontOffer>, WaysdropError> {
        let mut query = Query::new();
        if let Some(p) = params {
            push(&mut query, "limit", p.limit);
            push(&mut query, "cursor", p.cursor.as_deref());
            push(&mut query, "currency", p.currency.as_deref());
        }
        self.client
            .storefront_call("GET", store_path(store_id, "/offers"), None, query, &[])
            .await
    }

    /// `POST .../products/sync`: create and update products by SKU. `idempotency_key` is
    /// required (`^[A-Za-z0-9_.:-]{1,255}$`, checked before any request with
    /// [`WaysdropError::InvalidInput`]). The answer is 200 even when rows fail: read each
    /// row's `status`.
    pub async fn sync_products(
        &self,
        store_id: &str,
        body: &StorefrontProductSyncRequest,
        idempotency_key: &str,
    ) -> Result<StorefrontProductSyncResult, WaysdropError> {
        let key = key_header(idempotency_key)?;
        self.client
            .storefront_call(
                "POST",
                store_path(store_id, "/products/sync"),
                Some(body_of(body)?),
                Query::new(),
                &[key],
            )
            .await
    }
}

// ---------------------------------------------------------------- stock

/// A branch's stock. 403 `STORE_NOT_TRADING` when the store cannot trade.
#[derive(Clone, Copy)]
pub struct StorefrontStock<'a> {
    client: &'a WaysdropClient,
}

impl StorefrontStock<'_> {
    /// `GET .../branches/{branchId}/stock`. Pass the store's own id as `branch_id` for the main
    /// store. To sell from a branch, quote and order with the row's branch ids: its
    /// `branchVariantId`, or its `branchProductId` when that is null. The store's own ids sell
    /// from the main store.
    pub async fn list(
        &self,
        store_id: &str,
        branch_id: &str,
        page: Option<&StorefrontPageParams>,
    ) -> Result<StorefrontPage<StorefrontBranchStock>, WaysdropError> {
        let path = store_path(store_id, &format!("/branches/{}/stock", seg(branch_id)));
        self.client.storefront_call("GET", path, None, page_query(page), &[]).await
    }

    /// `PUT .../branches/{branchId}/stock` with `{"items": rows}` (at most 500 rows).
    /// `idempotency_key` is required and checked before any request. The answer is 200 even
    /// when rows fail: read each row's `status`.
    pub async fn set(
        &self,
        store_id: &str,
        branch_id: &str,
        rows: &[StorefrontStockRow],
        idempotency_key: &str,
    ) -> Result<StorefrontStockPushResult, WaysdropError> {
        let key = key_header(idempotency_key)?;
        let path = store_path(store_id, &format!("/branches/{}/stock", seg(branch_id)));
        let body = json!({ "items": serde_json::to_value(rows)? });
        self.client.storefront_call("PUT", path, Some(body), Query::new(), &[key]).await
    }
}

// ---------------------------------------------------------------- shoppers

/// Sign a shopper in with a one-time code. Keep the shopper token on your server and pass it
/// per call (sent as `X-Shopper-Token`, never in the URL). The token ends 30 minutes after its
/// last use, at the latest 2 hours after sign-in. It never changes.
#[derive(Clone, Copy)]
pub struct StorefrontShoppers<'a> {
    client: &'a WaysdropClient,
}

impl StorefrontShoppers<'_> {
    /// `POST .../shoppers/login-code`: send a 6-digit code to a phone or an email.
    pub async fn send_code(
        &self,
        store_id: &str,
        body: &StorefrontLoginCodeRequest,
    ) -> Result<StorefrontLoginCodeSent, WaysdropError> {
        self.client
            .storefront_call(
                "POST",
                store_path(store_id, "/shoppers/login-code"),
                Some(body_of(body)?),
                Query::new(),
                &[],
            )
            .await
    }

    /// `POST .../shoppers/verify`: the same contact, the `login_id` and the code. Returns the shopper token.
    pub async fn verify(
        &self,
        store_id: &str,
        body: &StorefrontVerifyRequest,
    ) -> Result<StorefrontShopperSession, WaysdropError> {
        self.client
            .storefront_call(
                "POST",
                store_path(store_id, "/shoppers/verify"),
                Some(body_of(body)?),
                Query::new(),
                &[],
            )
            .await
    }

    /// `GET .../shoppers/me`: the shopper and their orders.
    pub async fn me(
        &self,
        store_id: &str,
        shopper_token: &ShopperToken,
        page: Option<&StorefrontPageParams>,
    ) -> Result<StorefrontShopper, WaysdropError> {
        self.client
            .storefront_call(
                "GET",
                store_path(store_id, "/shoppers/me"),
                None,
                page_query(page),
                &[(SHOPPER_TOKEN_HEADER, shopper_token.expose())],
            )
            .await
    }

    /// `POST .../shoppers/sign-out`: end this shopper token at once. The shopper's other
    /// sign-ins stay. `SHOPPER_TOKEN_INVALID` means it had ended already: treat it as signed
    /// out. After any other failure the token may still work: send the sign-out again.
    pub async fn sign_out(
        &self,
        store_id: &str,
        shopper_token: &ShopperToken,
    ) -> Result<StorefrontSignedOut, WaysdropError> {
        self.client
            .storefront_call(
                "POST",
                store_path(store_id, "/shoppers/sign-out"),
                None,
                Query::new(),
                &[(SHOPPER_TOKEN_HEADER, shopper_token.expose())],
            )
            .await
    }
}

// ---------------------------------------------------------------- orders

/// Quote a bag, place an order, read and list orders. When the store cannot trade, `quote` and
/// `create` answer 403 `STORE_NOT_TRADING`; `get` and `list` still work.
#[derive(Clone, Copy)]
pub struct StorefrontOrders<'a> {
    client: &'a WaysdropClient,
}

impl StorefrontOrders<'_> {
    /// `POST .../quote`. With a `shopper_token`, offers the shopper qualifies for are included.
    pub async fn quote(
        &self,
        store_id: &str,
        body: &StorefrontQuoteRequest,
        shopper_token: Option<&ShopperToken>,
    ) -> Result<StorefrontBagQuote, WaysdropError> {
        let headers: Vec<(&str, &str)> =
            shopper_token.map(|t| (SHOPPER_TOKEN_HEADER, t.expose())).into_iter().collect();
        self.client
            .storefront_call("POST", store_path(store_id, "/quote"), Some(body_of(body)?), Query::new(), &headers)
            .await
    }

    /// `POST .../orders`. The shopper token and `idempotency_key` are both required; the key
    /// is checked before any request. A total that changed since the quote is 409
    /// `TOTAL_CHANGED` (`details.total` is the new one).
    pub async fn create(
        &self,
        store_id: &str,
        body: &StorefrontCreateOrderRequest,
        shopper_token: &ShopperToken,
        idempotency_key: &str,
    ) -> Result<StorefrontOrderPlaced, WaysdropError> {
        let key = key_header(idempotency_key)?;
        self.client
            .storefront_call(
                "POST",
                store_path(store_id, "/orders"),
                Some(body_of(body)?),
                Query::new(),
                &[(SHOPPER_TOKEN_HEADER, shopper_token.expose()), key],
            )
            .await
    }

    /// `GET .../orders`: the orders of this store and its branches placed with any of your
    /// account's API keys, newest first. No shopper token. To catch up after your server was
    /// down, set `updated_since` a minute before your last good read, keep it the same on every
    /// page, and expect an order to come twice.
    pub async fn list(
        &self,
        store_id: &str,
        params: Option<&ListStorefrontOrdersParams>,
    ) -> Result<StorefrontPage<StorefrontOrderListItem>, WaysdropError> {
        let mut query = Query::new();
        if let Some(p) = params {
            let since = p.updated_since.as_ref().map(|since| match since {
                StorefrontUpdatedSince::At(time) => iso_utc(*time),
                StorefrontUpdatedSince::Text(text) => text.clone(),
            });
            push(&mut query, "updatedSince", since);
            push(&mut query, "limit", p.limit);
            push(&mut query, "cursor", p.cursor.as_deref());
        }
        self.client
            .storefront_call("GET", store_path(store_id, "/orders"), None, query, &[])
            .await
    }

    /// `GET .../orders/{orderId}`. The shopper token is optional.
    pub async fn get(
        &self,
        store_id: &str,
        order_id: &str,
        shopper_token: Option<&ShopperToken>,
    ) -> Result<StorefrontOrder, WaysdropError> {
        let headers: Vec<(&str, &str)> =
            shopper_token.map(|t| (SHOPPER_TOKEN_HEADER, t.expose())).into_iter().collect();
        let path = store_path(store_id, &format!("/orders/{}", seg(order_id)));
        self.client.storefront_call("GET", path, None, Query::new(), &headers).await
    }
}

// ---------------------------------------------------------------- returns

/// An order's return. Every call needs the shopper token.
#[derive(Clone, Copy)]
pub struct StorefrontReturns<'a> {
    client: &'a WaysdropClient,
}

impl StorefrontReturns<'_> {
    fn path(store_id: &str, order_id: &str, rest: &str) -> String {
        store_path(store_id, &format!("/orders/{}/return{rest}", seg(order_id)))
    }

    /// `GET .../orders/{orderId}/return`.
    pub async fn get(
        &self,
        store_id: &str,
        order_id: &str,
        shopper_token: &ShopperToken,
    ) -> Result<StorefrontReturn, WaysdropError> {
        self.client
            .storefront_call(
                "GET",
                Self::path(store_id, order_id, ""),
                None,
                Query::new(),
                &[(SHOPPER_TOKEN_HEADER, shopper_token.expose())],
            )
            .await
    }

    /// `POST .../orders/{orderId}/return/quote`.
    pub async fn quote(
        &self,
        store_id: &str,
        order_id: &str,
        body: &StorefrontReturnQuoteRequest,
        shopper_token: &ShopperToken,
    ) -> Result<StorefrontReturnQuote, WaysdropError> {
        self.client
            .storefront_call(
                "POST",
                Self::path(store_id, order_id, "/quote"),
                Some(body_of(body)?),
                Query::new(),
                &[(SHOPPER_TOKEN_HEADER, shopper_token.expose())],
            )
            .await
    }

    /// `POST .../orders/{orderId}/return`. The shopper token and `idempotency_key` are both
    /// required; the key is checked before any request.
    pub async fn book(
        &self,
        store_id: &str,
        order_id: &str,
        body: &StorefrontReturnBookRequest,
        shopper_token: &ShopperToken,
        idempotency_key: &str,
    ) -> Result<StorefrontReturn, WaysdropError> {
        let key = key_header(idempotency_key)?;
        self.client
            .storefront_call(
                "POST",
                Self::path(store_id, order_id, ""),
                Some(body_of(body)?),
                Query::new(),
                &[(SHOPPER_TOKEN_HEADER, shopper_token.expose()), key],
            )
            .await
    }
}

// ---------------------------------------------------------------- price offers

/// Prices a shopper offers your store ("offers" elsewhere are promotions). Your store answers in
/// Waysdrop, not here. Every call needs the shopper token; those that change something also need
/// an idempotency key (checked before any request) and a phone sign-in.
#[derive(Clone, Copy)]
pub struct StorefrontPriceOffers<'a> {
    client: &'a WaysdropClient,
}

impl StorefrontPriceOffers<'_> {
    fn path(store_id: &str, rest: &str) -> String {
        store_path(store_id, &format!("/price-offers{rest}"))
    }

    async fn read<T: DeserializeOwned>(
        &self,
        path: String,
        query: Query,
        shopper_token: &ShopperToken,
    ) -> Result<T, WaysdropError> {
        self.client
            .storefront_call("GET", path, None, query, &[(SHOPPER_TOKEN_HEADER, shopper_token.expose())])
            .await
    }

    async fn write(
        &self,
        path: String,
        body: Option<Value>,
        shopper_token: &ShopperToken,
        idempotency_key: &str,
    ) -> Result<StorefrontPriceOffer, WaysdropError> {
        let key = key_header(idempotency_key)?;
        self.client
            .storefront_call(
                "POST",
                path,
                body,
                Query::new(),
                &[(SHOPPER_TOKEN_HEADER, shopper_token.expose()), key],
            )
            .await
    }

    /// `GET .../price-offers/bounds`: the prices the shopper may offer for an item.
    pub async fn bounds(
        &self,
        store_id: &str,
        item: &StorefrontPriceOfferItem,
        shopper_token: &ShopperToken,
    ) -> Result<StorefrontPriceOfferBounds, WaysdropError> {
        self.read(Self::path(store_id, "/bounds"), item.query(), shopper_token).await
    }

    /// `POST .../price-offers`: offer the store a price. It can come back already answered.
    pub async fn make(
        &self,
        store_id: &str,
        body: &StorefrontMakePriceOfferRequest,
        shopper_token: &ShopperToken,
        idempotency_key: &str,
    ) -> Result<StorefrontPriceOffer, WaysdropError> {
        let path = Self::path(store_id, "");
        self.write(path, Some(body_of(body)?), shopper_token, idempotency_key).await
    }

    /// `GET .../price-offers`: the shopper's price offers at this store, newest first.
    pub async fn list(
        &self,
        store_id: &str,
        page: Option<&StorefrontPageParams>,
        shopper_token: &ShopperToken,
    ) -> Result<StorefrontPage<StorefrontPriceOffer>, WaysdropError> {
        self.read(Self::path(store_id, ""), page_query(page), shopper_token).await
    }

    /// `GET .../price-offers/{offerId}`.
    pub async fn get(
        &self,
        store_id: &str,
        offer_id: &str,
        shopper_token: &ShopperToken,
    ) -> Result<StorefrontPriceOffer, WaysdropError> {
        let path = Self::path(store_id, &format!("/{}", seg(offer_id)));
        self.read(path, Query::new(), shopper_token).await
    }

    /// Agree to the store's price.
    pub async fn accept(
        &self,
        store_id: &str,
        offer_id: &str,
        shopper_token: &ShopperToken,
        idempotency_key: &str,
    ) -> Result<StorefrontPriceOffer, WaysdropError> {
        let path = Self::path(store_id, &format!("/{}/accept", seg(offer_id)));
        self.write(path, None, shopper_token, idempotency_key).await
    }

    /// Answer the store with another price for one, within `counter_range`.
    pub async fn counter(
        &self,
        store_id: &str,
        offer_id: &str,
        unit_price_minor: &str,
        shopper_token: &ShopperToken,
        idempotency_key: &str,
    ) -> Result<StorefrontPriceOffer, WaysdropError> {
        let path = Self::path(store_id, &format!("/{}/counter", seg(offer_id)));
        self.write(path, Some(json!({ "unitPriceMinor": unit_price_minor })), shopper_token, idempotency_key).await
    }

    /// End the offer. `StorefrontDeclinePriceOfferRequest::default()` gives no reason.
    pub async fn decline(
        &self,
        store_id: &str,
        offer_id: &str,
        body: &StorefrontDeclinePriceOfferRequest,
        shopper_token: &ShopperToken,
        idempotency_key: &str,
    ) -> Result<StorefrontPriceOffer, WaysdropError> {
        let path = Self::path(store_id, &format!("/{}/decline", seg(offer_id)));
        self.write(path, Some(body_of(body)?), shopper_token, idempotency_key).await
    }

    /// Take the offer back, or give up an agreed price no order holds.
    pub async fn withdraw(
        &self,
        store_id: &str,
        offer_id: &str,
        shopper_token: &ShopperToken,
        idempotency_key: &str,
    ) -> Result<StorefrontPriceOffer, WaysdropError> {
        let path = Self::path(store_id, &format!("/{}/withdraw", seg(offer_id)));
        self.write(path, None, shopper_token, idempotency_key).await
    }
}
