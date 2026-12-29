//! `client.webhooks()`: what each call sends, and what an error says, against a local stub
//! (no network).

mod support;

use std::time::{Duration, UNIX_EPOCH};

use serde_json::{json, Value};
use support::{in_turn, ok, text, Reply, Stub};
use waysdrop::{
    CreateWebhookEndpoint, ListWebhookDeliveriesParams, ReplayWebhooks, UpdateWebhookEndpoint,
    WaysdropClient, WaysdropClientOptions, WaysdropError, WebhookDeliveryStatus,
    WebhookEndpointStatus, WebhookReplayScope, WEBHOOK_ERROR_STATUS,
};

const API_KEY: &str =
    "wsp_staging_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const ID: &str = "0193b2f4-0000-7000-8000-00000000a001";
const E: &str = "/v2/webhooks/endpoints";
const D: &str = "/v2/webhooks/deliveries";
const SECRET: &str = "whsec_EXAMPLESECRET";

fn client(server: &Stub) -> WaysdropClient {
    let mut options = WaysdropClientOptions::new(API_KEY);
    options.base_url = Some(server.base_url.clone());
    // The display currency belongs to other calls: it must not show up here.
    options.display_currency = Some("NGN".into());
    WaysdropClient::new(options).unwrap()
}

/// An error body as `/v2/*` sends it: the wrong fields are beside `details`.
fn problem(status: u16, code: &str, details: Value, extra: Value) -> Reply {
    let mut all = json!({ "code": code });
    all.as_object_mut()
        .unwrap()
        .extend(details.as_object().cloned().unwrap_or_default());
    let message = format!("Words about {code}.");
    let mut body = json!({
        "type": "about:blank", "title": "Title", "status": status, "detail": message,
        "code": code, "statusCode": status, "message": message,
        "correlationId": "call-1", "details": all,
    });
    body.as_object_mut()
        .unwrap()
        .extend(extra.as_object().cloned().unwrap_or_default());
    text(status, &body.to_string())
}

fn endpoint() -> Value {
    json!({
        "id": ID, "url": "https://shop.example/hook", "description": null,
        "enabledEvents": ["*"], "apiVersion": "2026-11-25", "format": "v2", "status": "enabled",
        "disabledReason": null, "disabledAt": null, "livemode": false, "apiKeyId": null,
        "secret": {"prefix": "whsec_abcd", "createdAt": "c", "previousExpiresAt": null},
        "failingSince": null, "lastSuccessAt": null, "createdAt": "c", "updatedAt": "u",
    })
}

fn delivery() -> Value {
    json!({
        "id": "d1", "endpointId": ID, "eventId": "evt_1", "eventType": "delivery.collected",
        "status": "succeeded", "attempts": 1, "nextAttemptAt": null, "lastAttemptAt": "a",
        "deadlineAt": "d", "responseStatus": 200, "latencyMs": 12, "errorCode": null,
        "responseBody": "ok", "createdAt": "c", "updatedAt": "u",
    })
}

fn create_body() -> CreateWebhookEndpoint {
    CreateWebhookEndpoint::new("https://shop.example/hook", ["*"])
}

#[tokio::test]
async fn each_call_sends_its_method_path_and_body_and_gives_back_the_data() {
    let answers = [
        json!({"apiVersions": ["2026-11-25"], "types": [{"type": "ping", "object": "ping", "description": "d"}]}),
        json!({"endpoint": endpoint(), "secret": SECRET}),
        json!({"items": [endpoint()]}),
        endpoint(),
        json!({"endpoint": endpoint()}),
        json!({"id": ID, "deleted": true}),
        json!({"secret": SECRET, "previousExpiresAt": null}),
        json!({"secret": SECRET, "previousExpiresAt": null}),
        json!({"eventId": "evt_1", "deliveryId": "d1"}),
        json!({"items": [delivery()], "page": {"limit": 20, "nextCursor": null}}),
        json!({"queued": 0, "nextFrom": null}),
        {
            let mut detail = delivery();
            detail["request"] = json!({"body": "{}"});
            detail
        },
        delivery(),
    ];
    let server = in_turn(answers.into_iter().map(ok).collect()).await;
    let client = client(&server);
    let webhooks = client.webhooks();

    assert_eq!(
        webhooks.list_event_types().await.unwrap().types[0].r#type,
        "ping"
    );
    assert_eq!(
        webhooks
            .create_endpoint(&create_body())
            .await
            .unwrap()
            .secret
            .expose(),
        SECRET
    );
    assert_eq!(webhooks.list_endpoints().await.unwrap().items[0].id, ID);
    assert_eq!(
        webhooks
            .get_endpoint(ID)
            .await
            .unwrap()
            .secret
            .unwrap()
            .prefix,
        "whsec_abcd"
    );
    let update = UpdateWebhookEndpoint {
        status: Some(WebhookEndpointStatus::Disabled),
        ..Default::default()
    };
    assert_eq!(
        webhooks.update_endpoint(ID, &update).await.unwrap().secret,
        None
    );
    assert!(webhooks.delete_endpoint(ID).await.unwrap().deleted);
    assert_eq!(
        webhooks
            .rotate_secret(ID, None)
            .await
            .unwrap()
            .secret
            .expose(),
        SECRET
    );
    assert_eq!(
        webhooks
            .rotate_secret(ID, Some(0))
            .await
            .unwrap()
            .previous_expires_at,
        None
    );
    assert_eq!(webhooks.ping(ID).await.unwrap().delivery_id, "d1");
    assert_eq!(
        webhooks.list_deliveries(ID, None).await.unwrap().items[0].attempts,
        1
    );
    let replay = ReplayWebhooks::new("a", "b");
    assert_eq!(webhooks.replay(ID, &replay).await.unwrap().queued, 0);
    let detail = webhooks.get_delivery(ID).await.unwrap();
    assert_eq!(
        (detail.delivery.id.as_str(), detail.request.body.as_deref()),
        ("d1", Some("{}"))
    );
    assert_eq!(
        webhooks.resend_delivery(ID).await.unwrap().response_status,
        Some(200)
    );

    let calls: [(&str, String, Option<Value>); 13] = [
        ("GET", "/v2/webhooks/event-types".into(), None),
        (
            "POST",
            E.into(),
            Some(json!({"url": "https://shop.example/hook", "enabledEvents": ["*"]})),
        ),
        ("GET", E.into(), None),
        ("GET", format!("{E}/{ID}"), None),
        (
            "PATCH",
            format!("{E}/{ID}"),
            Some(json!({"status": "disabled"})),
        ),
        ("DELETE", format!("{E}/{ID}"), None),
        ("POST", format!("{E}/{ID}/secret/rotate"), Some(json!({}))),
        (
            "POST",
            format!("{E}/{ID}/secret/rotate"),
            Some(json!({"expiresInSeconds": 0})),
        ),
        ("POST", format!("{E}/{ID}/ping"), None),
        ("GET", format!("{E}/{ID}/deliveries"), None),
        (
            "POST",
            format!("{E}/{ID}/replay"),
            Some(json!({"from": "a", "to": "b"})),
        ),
        ("GET", format!("{D}/{ID}"), None),
        ("POST", format!("{D}/{ID}/resend"), None),
    ];
    let seen = server.requests();
    assert_eq!(seen.len(), calls.len());
    for (sent, (method, path, body)) in seen.iter().zip(calls) {
        assert_eq!(
            (sent.method.as_str(), sent.path.as_str()),
            (method, path.as_str())
        );
        assert!(sent.query.is_empty(), "{path}");
        match body {
            Some(body) => assert_eq!(sent.json(), body, "{path}"),
            None => assert!(sent.body.is_empty(), "{path}"),
        }
        assert_eq!(sent.header("api-key"), Some(API_KEY));
        assert_eq!(sent.header("idempotency-key"), None);
    }
}

#[tokio::test]
async fn a_removed_description_is_sent_as_null_and_a_left_out_one_is_not() {
    let server = in_turn(vec![ok(json!({"endpoint": endpoint()}))]).await;
    let client = client(&server);
    for update in [
        UpdateWebhookEndpoint {
            remove_description: true,
            ..Default::default()
        },
        UpdateWebhookEndpoint {
            remove_description: true,
            description: Some("loses".into()),
            ..Default::default()
        },
        UpdateWebhookEndpoint::default(),
    ] {
        client
            .webhooks()
            .update_endpoint(ID, &update)
            .await
            .unwrap();
    }
    let sent: Vec<Value> = server.requests().iter().map(|r| r.json()).collect();
    assert_eq!(
        sent,
        [
            json!({"description": null}),
            json!({"description": null}),
            json!({})
        ]
    );
}

#[tokio::test]
async fn list_deliveries_sends_only_the_filters_it_was_given() {
    let server = in_turn(vec![ok(
        json!({"items": [], "page": {"limit": 50, "nextCursor": null}}),
    )])
    .await;
    let client = client(&server);
    let all = ListWebhookDeliveriesParams {
        limit: Some(50),
        cursor: Some("a+/=".into()),
        status: Some(WebhookDeliveryStatus::Failed),
        event_type: Some("delivery.collected".into()),
    };
    let one = ListWebhookDeliveriesParams {
        status: Some(WebhookDeliveryStatus::Failed),
        ..Default::default()
    };
    for params in [all, one] {
        client
            .webhooks()
            .list_deliveries(ID, Some(&params))
            .await
            .unwrap();
    }
    let pair = |k: &str, v: &str| (k.to_string(), v.to_string());
    let seen = server.requests();
    assert_eq!(
        seen[0].query,
        [
            pair("limit", "50"),
            pair("cursor", "a+/="),
            pair("status", "failed"),
            pair("eventType", "delivery.collected"),
        ]
    );
    assert_eq!(seen[1].query, [pair("status", "failed")]);
}

#[tokio::test]
async fn replay_takes_times_and_sends_next_from_back_as_it_came() {
    const NEXT: &str = "2026-12-20T10:00:00.123Z";
    let server = in_turn(vec![
        ok(json!({"queued": 500, "nextFrom": NEXT})),
        ok(json!({"queued": 1, "nextFrom": null})),
    ])
    .await;
    let client = client(&server);
    // 2026-12-20T00:00:00Z and a day later.
    let from = UNIX_EPOCH + Duration::from_secs(1_797_724_800);
    let mut body = ReplayWebhooks::new(from, from + Duration::from_secs(86_400));
    body.types = Some(vec!["order.created".into()]);
    body.scope = Some(WebhookReplayScope::Undelivered);
    loop {
        let queued = client.webhooks().replay(ID, &body).await.unwrap();
        match queued.next_from {
            Some(next) => body.from = next.into(),
            None => break,
        }
    }
    let seen = server.requests();
    let sent = |from: &str| json!({"from": from, "to": "2026-12-21T00:00:00.000Z", "types": ["order.created"], "scope": "undelivered"});
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[0].path, format!("{E}/{ID}/replay"));
    assert_eq!(seen[0].json(), sent("2026-12-20T00:00:00.000Z"));
    assert_eq!(seen[1].json(), sent(NEXT));
}

#[tokio::test]
async fn every_documented_code_comes_through_with_its_status() {
    assert_eq!(WEBHOOK_ERROR_STATUS.len(), 20);
    for &(code, status) in WEBHOOK_ERROR_STATUS {
        let server = in_turn(vec![problem(status, code, json!({}), json!({}))]).await;
        let err = client(&server)
            .webhooks()
            .get_endpoint(ID)
            .await
            .unwrap_err();
        assert_eq!(err.code(), Some(code));
        assert_eq!(err.correlation_id(), Some("call-1"), "{code}");
        match err {
            WaysdropError::Api {
                status_code,
                message,
                ..
            } => {
                assert_eq!(status_code, status, "{code}");
                assert_eq!(message, format!("Words about {code}."));
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(server.requests().len(), 1);
    }
}

#[tokio::test]
async fn a_wrong_field_a_refused_key_and_a_used_up_quota_are_readable() {
    let fail = |reply: Reply| async move {
        let server = in_turn(vec![reply]).await;
        client(&server)
            .webhooks()
            .create_endpoint(&create_body())
            .await
            .unwrap_err()
    };
    let used_up =
        json!({"limit": 100, "remaining": 0, "resetAt": "2026-12-30T00:00:00.000Z", "resetIn": 60});

    let wrong = fail(problem(
        400,
        "VALIDATION_FAILED",
        json!({}),
        json!({"errors": [{"field": "url", "message": "url should not be empty"}]}),
    ))
    .await;
    let errors = wrong.errors();
    assert_eq!(errors.len(), 1);
    assert_eq!(
        (errors[0].field.as_str(), errors[0].message.as_str()),
        ("url", "url should not be empty")
    );

    let refused = fail(problem(
        403,
        "FORBIDDEN",
        json!({"reason": "API_KEY_STORE_SUSPENDED", "nextStep": "Contact support."}),
        json!({}),
    ))
    .await;
    assert_eq!(refused.reason(), Some("API_KEY_STORE_SUSPENDED"));
    assert_eq!(refused.next_step(), Some("Contact support."));
    assert!(refused.errors().is_empty());

    match fail(problem(
        429,
        "RATE_LIMITED",
        json!({"reason": "QUOTA_EXCEEDED", "quota": used_up.clone()}),
        json!({}),
    ))
    .await
    {
        WaysdropError::Api { quota, .. } => assert_eq!(quota, Some(used_up)),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn unknown_values_in_an_answer_do_not_fail() {
    let mut odd = endpoint();
    odd["format"] = json!("v3");
    odd["status"] = json!("paused");
    odd["disabledReason"] = json!("moved");
    let mut sent = delivery();
    sent["status"] = json!("waiting");
    sent["errorCode"] = json!("SOMETHING_NEW");
    sent["request"] = json!({"body": null});
    let server = in_turn(vec![ok(odd), ok(sent)]).await;
    let client = client(&server);
    let got = client.webhooks().get_endpoint(ID).await.unwrap();
    assert_eq!((got.format.as_str(), got.status.as_str()), ("v3", "paused"));
    assert_eq!(got.disabled_reason.as_deref(), Some("moved"));
    let got = client.webhooks().get_delivery("d1").await.unwrap();
    assert_eq!(got.delivery.status, "waiting");
    assert_eq!(got.delivery.error_code.as_deref(), Some("SOMETHING_NEW"));
    assert_eq!(got.request.body, None);
}

#[tokio::test]
async fn an_id_that_would_reach_another_route_sends_nothing() {
    let server = in_turn(vec![ok(json!({}))]).await;
    let client = client(&server);
    let webhooks = client.webhooks();
    for id in ["", ".", ".."] {
        let errors = [
            webhooks.get_endpoint(id).await.map(drop),
            webhooks
                .update_endpoint(id, &Default::default())
                .await
                .map(drop),
            webhooks.delete_endpoint(id).await.map(drop),
            webhooks.rotate_secret(id, None).await.map(drop),
            webhooks.ping(id).await.map(drop),
            webhooks.list_deliveries(id, None).await.map(drop),
            webhooks
                .replay(id, &ReplayWebhooks::new("a", "b"))
                .await
                .map(drop),
            webhooks.get_delivery(id).await.map(drop),
            webhooks.resend_delivery(id).await.map(drop),
        ];
        for result in errors {
            assert!(
                matches!(result, Err(WaysdropError::InvalidInput(_))),
                "{id:?}"
            );
        }
    }
    assert!(server.requests().is_empty());
}

#[tokio::test]
async fn printing_an_answer_never_shows_the_secret() {
    let server = in_turn(vec![
        ok(json!({"endpoint": endpoint(), "secret": SECRET})),
        ok(json!({"endpoint": endpoint(), "secret": SECRET})),
        ok(json!({"secret": SECRET, "previousExpiresAt": null})),
    ])
    .await;
    let client = client(&server);
    let created = client
        .webhooks()
        .create_endpoint(&create_body())
        .await
        .unwrap();
    let updated = client
        .webhooks()
        .update_endpoint(ID, &Default::default())
        .await
        .unwrap();
    let rotated = client.webhooks().rotate_secret(ID, None).await.unwrap();
    for printed in [
        format!("{created:?} {created:#?}"),
        format!("{updated:?} {updated:#?}"),
        format!("{rotated:?} {rotated:#?}"),
    ] {
        assert!(!printed.contains("EXAMPLESECRET"), "{printed}");
        assert!(printed.contains("WebhookSecret(***)"), "{printed}");
    }
}
