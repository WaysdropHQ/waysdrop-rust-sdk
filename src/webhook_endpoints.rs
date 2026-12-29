//! Webhook setup (`client.webhooks()`, `/v2/webhooks`): tell Waysdrop which address of yours
//! to call when something happens, see what was sent, and send it again. Secret key only,
//! from your server. To check a webhook you receive, use
//! [`crate::construct_webhook_event_v2`].

use serde_json::{json, Map, Value};

use crate::client::WaysdropClient;
use crate::error::WaysdropError;
use crate::storefront::{iso_utc, push, seg, Query};
use crate::webhook_endpoint_types::*;

const ENDPOINTS: &str = "/v2/webhooks/endpoints";

fn endpoint_path(endpoint_id: &str, rest: &str) -> String {
    format!("{ENDPOINTS}/{}{rest}", seg(endpoint_id))
}

fn delivery_path(delivery_id: &str, rest: &str) -> String {
    format!("/v2/webhooks/deliveries/{}{rest}", seg(delivery_id))
}

fn time_text(time: &WebhookTime) -> String {
    match time {
        WebhookTime::At(at) => iso_utc(*at),
        WebhookTime::Text(text) => text.clone(),
    }
}

/// `client.webhooks()`: set up where Waysdrop sends events. None of it is billed, nothing is
/// sent again by itself, and these calls never take the client's display currency.
///
/// The limits, a minute: 180 calls per IP address; create, rotate and replay 10; update and
/// resend 30; ping 5 per endpoint. At most 16 endpoints. When the key is refused,
/// `err.code()` is a general `UNAUTHENTICATED` or `FORBIDDEN` and `err.reason()` has the exact
/// one, such as `API_KEY_EXPIRED`. The codes are in [`crate::WEBHOOK_ERROR_STATUS`].
#[derive(Clone, Copy)]
pub struct WebhookEndpoints<'a> {
    client: &'a WaysdropClient,
}

impl<'a> WebhookEndpoints<'a> {
    pub(crate) fn new(client: &'a WaysdropClient) -> Self {
        Self { client }
    }

    /// Every event type an endpoint can be sent, with what it means.
    pub async fn list_event_types(&self) -> Result<WebhookEventCatalogue, WaysdropError> {
        self.client
            .storefront_call(
                "GET",
                "/v2/webhooks/event-types".into(),
                None,
                Query::new(),
                &[],
            )
            .await
    }

    /// Adds an address. Save `secret` at once: it is shown only here. Not safe to repeat: a
    /// second call makes a second endpoint, so after a lost answer look in `list_endpoints`
    /// first. At most 16 per account.
    pub async fn create_endpoint(
        &self,
        body: &CreateWebhookEndpoint,
    ) -> Result<WebhookEndpointCreated, WaysdropError> {
        let body = serde_json::to_value(body)?;
        self.client
            .storefront_call("POST", ENDPOINTS.into(), Some(body), Query::new(), &[])
            .await
    }

    /// All your endpoints, newest first. There are no pages.
    pub async fn list_endpoints(&self) -> Result<WebhookEndpointList, WaysdropError> {
        self.client
            .storefront_call("GET", ENDPOINTS.into(), None, Query::new(), &[])
            .await
    }

    pub async fn get_endpoint(&self, endpoint_id: &str) -> Result<WebhookEndpoint, WaysdropError> {
        self.client
            .storefront_call(
                "GET",
                endpoint_path(endpoint_id, ""),
                None,
                Query::new(),
                &[],
            )
            .await
    }

    /// Changes the fields you set. `remove_description` removes the note.
    pub async fn update_endpoint(
        &self,
        endpoint_id: &str,
        body: &UpdateWebhookEndpoint,
    ) -> Result<WebhookEndpointUpdated, WaysdropError> {
        let mut json = serde_json::to_value(body)?;
        if body.remove_description {
            if let Value::Object(map) = &mut json {
                map.insert("description".into(), Value::Null);
            }
        }
        self.client
            .storefront_call(
                "PATCH",
                endpoint_path(endpoint_id, ""),
                Some(json),
                Query::new(),
                &[],
            )
            .await
    }

    /// Deletes it for good. A second time is a 404 `WEBHOOK_ENDPOINT_NOT_FOUND`.
    pub async fn delete_endpoint(
        &self,
        endpoint_id: &str,
    ) -> Result<WebhookEndpointDeleted, WaysdropError> {
        self.client
            .storefront_call(
                "DELETE",
                endpoint_path(endpoint_id, ""),
                None,
                Query::new(),
                &[],
            )
            .await
    }

    /// Makes a new signing secret, shown only here. The old one goes on signing for a day, or
    /// `expires_in_seconds` (0 to 604800; 0 stops it at once): check with both until then.
    pub async fn rotate_secret(
        &self,
        endpoint_id: &str,
        expires_in_seconds: Option<u32>,
    ) -> Result<WebhookSecretRotated, WaysdropError> {
        // The route wants an object, also an empty one.
        let mut body = Map::new();
        if let Some(seconds) = expires_in_seconds {
            body.insert("expiresInSeconds".into(), seconds.into());
        }
        let path = endpoint_path(endpoint_id, "/secret/rotate");
        self.client
            .storefront_call("POST", path, Some(Value::Object(body)), Query::new(), &[])
            .await
    }

    /// Sends a test event of type `ping`. At most 5 a minute per endpoint.
    pub async fn ping(&self, endpoint_id: &str) -> Result<WebhookPingSent, WaysdropError> {
        self.client
            .storefront_call(
                "POST",
                endpoint_path(endpoint_id, "/ping"),
                None,
                Query::new(),
                &[],
            )
            .await
    }

    /// What was sent to an endpoint, or is waiting.
    pub async fn list_deliveries(
        &self,
        endpoint_id: &str,
        params: Option<&ListWebhookDeliveriesParams>,
    ) -> Result<WebhookDeliveryPage, WaysdropError> {
        let mut query = Query::new();
        if let Some(p) = params {
            push(&mut query, "limit", p.limit);
            push(&mut query, "cursor", p.cursor.as_deref());
            push(
                &mut query,
                "status",
                p.status.map(WebhookDeliveryStatus::as_str),
            );
            push(&mut query, "eventType", p.event_type.as_deref());
        }
        self.client
            .storefront_call(
                "GET",
                endpoint_path(endpoint_id, "/deliveries"),
                None,
                query,
                &[],
            )
            .await
    }

    /// Sends past events again, for example after your server was down: from `from` up to, not
    /// including, `to`, at most 7 days a call, from at most 28 days ago. At most 500 events a
    /// call: while `next_from` is not `None`, call again with it as `from`. Your address can
    /// get an event it already has: skip those by the event's id.
    pub async fn replay(
        &self,
        endpoint_id: &str,
        body: &ReplayWebhooks,
    ) -> Result<WebhookReplayQueued, WaysdropError> {
        let mut json = json!({ "from": time_text(&body.from), "to": time_text(&body.to) });
        if let Some(types) = &body.types {
            json["types"] = json!(types);
        }
        if let Some(scope) = body.scope {
            json["scope"] = json!(scope);
        }
        let path = endpoint_path(endpoint_id, "/replay");
        self.client
            .storefront_call("POST", path, Some(json), Query::new(), &[])
            .await
    }

    /// One delivery, with the exact body we sent. Accepted ones are kept 28 days.
    pub async fn get_delivery(
        &self,
        delivery_id: &str,
    ) -> Result<WebhookDeliveryDetail, WaysdropError> {
        self.client
            .storefront_call(
                "GET",
                delivery_path(delivery_id, ""),
                None,
                Query::new(),
                &[],
            )
            .await
    }

    /// Sends one delivery again now, whatever became of it before.
    pub async fn resend_delivery(
        &self,
        delivery_id: &str,
    ) -> Result<WebhookDelivery, WaysdropError> {
        self.client
            .storefront_call(
                "POST",
                delivery_path(delivery_id, "/resend"),
                None,
                Query::new(),
                &[],
            )
            .await
    }
}
