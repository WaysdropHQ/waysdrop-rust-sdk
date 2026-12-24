//! The merchant, storefront and sign-in clients: a redirect would carry the key along, an
//! answer that is not ours must not be repeated, every call has a time limit, a token with a
//! space or line break is never sent, an id stays in its own route, a bad address is
//! refused when the client is made, and printing shows no secret.

mod support;

use std::time::Duration;

use serde_json::json;
use support::{in_turn, ok, text, Reply};
use waysdrop::oauth::{validate_client_id, PkcePair, TokenResponse};
use waysdrop::{
    OAuthClient, OAuthClientOptions, OAuthError, ShopperToken, WaysdropClient,
    WaysdropClientOptions, WaysdropError,
};

const API_KEY: &str =
    "wsp_staging_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const PAGE: &str = "<html>SECRET PAGE</html>";

fn merchant(base_url: &str, timeout: Option<Duration>) -> WaysdropClient {
    let mut options = WaysdropClientOptions::new(API_KEY);
    options.base_url = Some(base_url.to_owned());
    options.timeout = timeout;
    WaysdropClient::new(options).unwrap()
}

fn oauth_options(issuer: &str) -> OAuthClientOptions {
    OAuthClientOptions {
        client_id: "wdo_staging_0123456789abcdef0123456789abcdef".into(),
        client_secret: Some("TOPSECRET".into()),
        redirect_uri: "https://app.example.com/callback".into(),
        issuer: Some(issuer.to_owned()),
        timeout_ms: Some(300),
    }
}

fn oauth(issuer: &str) -> OAuthClient {
    OAuthClient::new(oauth_options(issuer)).unwrap()
}

/// The status of an SDK error that has one.
fn status_of(error: &WaysdropError) -> u16 {
    match error {
        WaysdropError::Api { status_code, .. } => *status_code,
        other => panic!("not an API error: {other:?}"),
    }
}

fn oauth_status(error: &OAuthError) -> u16 {
    match error {
        OAuthError::Request { status, .. } => *status,
        other => panic!("not a request error: {other:?}"),
    }
}

/// Compiles only while `$type` has no `Debug`: printing it could show the key.
macro_rules! assert_not_debug {
    ($type:ty) => {{
        trait Ambiguous<A> {
            fn check() {}
        }
        impl<T: ?Sized> Ambiguous<()> for T {}
        #[allow(dead_code)]
        struct Printable;
        impl<T: ?Sized + std::fmt::Debug> Ambiguous<Printable> for T {}
        let _ = <$type as Ambiguous<_>>::check;
    }};
}

#[test]
fn nothing_that_holds_a_key_or_secret_can_be_printed() {
    assert_not_debug!(WaysdropClient);
    assert_not_debug!(WaysdropClientOptions);
    assert_not_debug!(OAuthClient);
    assert_not_debug!(OAuthClientOptions);
    let token = ShopperToken::new("sht_PRIVATE").unwrap();
    assert!(!format!("{token:?}").contains("PRIVATE"));
}

#[tokio::test]
async fn a_redirect_is_not_followed_by_any_client() {
    let other = in_turn(vec![ok(json!({}))]).await;
    for status in [301, 302, 303, 307, 308] {
        let location = format!("{}/x?token=PRIVATE", other.base_url);
        let server = in_turn(vec![text(status, "").header("Location", &location)]).await;

        let client = merchant(&server.base_url, None);
        let token = ShopperToken::new("sht_PRIVATE").unwrap();
        let errors = [
            client.get_account().await.map(|_| ()).unwrap_err(),
            client.delete_package("pkg_1").await.unwrap_err(),
            client
                .storefront()
                .shoppers()
                .me("store-1", &token, None)
                .await
                .map(|_| ())
                .unwrap_err(),
        ];
        for error in errors {
            assert_eq!(status_of(&error), status);
            assert!(error.to_string().contains("redirect"));
            assert!(!format!("{error:?} {error}").contains("PRIVATE"));
        }

        let mut sign_in = oauth(&server.base_url);
        let errors = [
            sign_in
                .exchange_code("code", None)
                .await
                .map(|_| ())
                .unwrap_err(),
            sign_in
                .refresh_token("refresh")
                .await
                .map(|_| ())
                .unwrap_err(),
            sign_in.revoke_token("token").await.unwrap_err(),
            sign_in
                .get_user_info("access")
                .await
                .map(|_| ())
                .unwrap_err(),
            sign_in.get_discovery().await.map(|_| ()).unwrap_err(),
        ];
        for error in errors {
            assert_eq!(oauth_status(&error), status);
            assert!(!format!("{error:?} {error}").contains("PRIVATE"));
        }
        assert_eq!(server.requests().len(), 8);
    }
    assert!(other.requests().is_empty());
}

#[tokio::test]
async fn an_answer_that_is_not_ours_is_the_sdks_error_with_its_status_and_no_text() {
    for (status, body) in [(502, PAGE), (200, PAGE), (404, "\"SECRET PAGE\"")] {
        let server = in_turn(vec![text(status, body)]).await;
        let client = merchant(&server.base_url, None);
        for error in [
            client.get_account().await.map(|_| ()).unwrap_err(),
            client.delete_package("pkg_1").await.unwrap_err(),
        ] {
            assert_eq!(status_of(&error), status);
            assert!(
                !format!("{error:?} {error}").contains("SECRET PAGE"),
                "{error:?}"
            );
        }

        let mut sign_in = oauth(&server.base_url);
        let mut errors = vec![
            sign_in
                .exchange_code("code", None)
                .await
                .map(|_| ())
                .unwrap_err(),
            sign_in
                .get_user_info("access")
                .await
                .map(|_| ())
                .unwrap_err(),
            sign_in.get_discovery().await.map(|_| ()).unwrap_err(),
        ];
        // Revoke reads no body: only a failure is one.
        if status >= 400 {
            errors.push(sign_in.revoke_token("token").await.unwrap_err());
        }
        for error in errors {
            assert_eq!(oauth_status(&error), status);
            assert!(
                !format!("{error:?} {error}").contains("SECRET PAGE"),
                "{error:?}"
            );
        }
    }
}

#[tokio::test]
async fn the_errors_of_the_api_are_still_as_they_were() {
    let body = r#"{"statusCode":409,"message":"Already paid.","details":{"code":"ALREADY_PAID"}}"#;
    let server = in_turn(vec![
        text(409, body),
        text(400, body),
        text(204, ""),
        text(200, ""),
    ])
    .await;
    let client = merchant(&server.base_url, None);
    let error = client.get_account().await.map(|_| ()).unwrap_err();
    assert_eq!(
        (status_of(&error), error.code()),
        (409, Some("ALREADY_PAID"))
    );

    let error = oauth(&server.base_url)
        .revoke_token("token")
        .await
        .unwrap_err();
    assert!(matches!(error, OAuthError::Request { status: 400, message } if message == body));
    // An empty success is still a success.
    client.delete_package("pkg_1").await.unwrap();
    client.delete_package("pkg_1").await.unwrap();
}

#[tokio::test]
async fn every_call_has_a_time_limit() {
    let server = in_turn(vec![Reply::Hang]).await;
    let client = merchant(&server.base_url, Some(Duration::from_millis(300)));
    let mut sign_in = oauth(&server.base_url);
    let finished = tokio::time::timeout(Duration::from_secs(5), async {
        client.get_account().await.map(|_| ()).unwrap_err();
        sign_in.get_discovery().await.map(|_| ()).unwrap_err();
        sign_in
            .get_user_info("access")
            .await
            .map(|_| ())
            .unwrap_err();
        sign_in
            .exchange_code("code", None)
            .await
            .map(|_| ())
            .unwrap_err();
    });
    finished.await.expect("a call waited for ever");
}

#[tokio::test]
async fn a_token_with_a_space_or_line_break_is_refused_before_anything_is_sent() {
    let server = in_turn(vec![ok(json!({}))]).await;
    for bad in [
        "PRIVATE\n",
        " PRIVATE",
        "PRIV ATE",
        "PRIVATE\r\nX-Other: 1",
        "PRIVATEé",
    ] {
        for error in [
            oauth(&server.base_url)
                .get_user_info(bad)
                .await
                .map(|_| ())
                .unwrap_err(),
            OAuthClient::new(OAuthClientOptions {
                client_secret: Some(bad.into()),
                ..oauth_options(&server.base_url)
            })
            .map(|_| ())
            .unwrap_err(),
        ] {
            assert_eq!(oauth_status(&error), 0);
            assert!(!format!("{error:?} {error}").contains("PRIV"));
        }
        let error = ShopperToken::new(bad).unwrap_err();
        assert!(!error.to_string().contains("PRIV"));
        let key = format!("{API_KEY}{bad}");
        let error = WaysdropClient::new(WaysdropClientOptions::new(&key))
            .map(|_| ())
            .unwrap_err();
        assert!(!format!("{error:?} {error}").contains("PRIV"));
    }
    // An empty secret is a public app, as before.
    let public = OAuthClientOptions {
        client_secret: Some(String::new()),
        ..oauth_options(&server.base_url)
    };
    assert!(OAuthClient::new(public).is_ok());
    assert!(server.requests().is_empty());
}

#[tokio::test]
async fn an_id_can_not_take_the_key_to_another_route() {
    let server = in_turn(vec![ok(json!({}))]).await;
    let client = merchant(&server.base_url, None);
    let store = client.storefront().catalogue();
    for id in ["", ".", ".."] {
        for result in [
            client.cancel_delivery_request(id).await.map(|_| ()),
            client.delete_package(id).await,
            client.get_delivery(id, None).await.map(|_| ()),
            client
                .get_payment_by_external_reference(id)
                .await
                .map(|_| ()),
            store.get_store(id).await.map(|_| ()),
            store.get_product("store-1", id, None).await.map(|_| ()),
        ] {
            assert!(
                matches!(result, Err(WaysdropError::InvalidInput(_))),
                "{id:?}: {result:?}"
            );
        }
    }
    assert!(server.requests().is_empty());

    // Anything else stays one segment of its own route.
    for id in ["../wallet", "a/b", "a?b=1", "a#b", "%2e%2e", "a\\..\\b"] {
        let before = server.requests().len();
        let _ = client.cancel_delivery_request(id).await;
        let _ = client.delete_package(id).await;
        let _ = client.get_delivery(id, None).await;
        let _ = client.get_payment_by_external_reference(id).await;
        let _ = store.get_store(id).await;
        let sent = server.requests().split_off(before);
        let routes = [
            ("/api/request/", "/cancel"),
            ("/api/package/", ""),
            ("/api/deliveries/", ""),
            ("/api/payments/by-external-reference/", ""),
            ("/api/stores/", ""),
        ];
        assert_eq!(sent.len(), routes.len(), "{id:?}");
        for (request, (before, after)) in sent.iter().zip(routes) {
            let segment = request
                .path
                .strip_prefix(before)
                .and_then(|rest| rest.strip_suffix(after))
                .unwrap_or_else(|| panic!("{id:?} reached {}", request.path));
            assert!(
                !segment.contains('/') && request.query.is_empty(),
                "{id:?}: {}",
                request.path
            );
        }
    }
}

#[test]
fn a_bad_address_is_refused_when_the_client_is_made() {
    for bad in [
        "",
        "api.waysdrop.com",
        "localhost:3000",
        "ftp://x.example.com",
        "https://",
        "https://x.example.com/?k=PRIVATE",
    ] {
        let mut options = WaysdropClientOptions::new(API_KEY);
        options.base_url = Some(bad.to_owned());
        let error = WaysdropClient::new(options).map(|_| ()).unwrap_err();
        assert!(
            matches!(error, WaysdropError::InvalidInput(_)),
            "{bad:?}: {error:?}"
        );
        assert!(!error.to_string().contains("PRIVATE"));

        let error = OAuthClient::new(oauth_options(bad))
            .map(|_| ())
            .unwrap_err();
        assert_eq!(oauth_status(&error), 0, "{bad:?}");
        assert!(!error.to_string().contains("PRIVATE"));
    }
    let client = oauth("http://localhost:3000/");
    assert!(client
        .build_authorize_url(None, None, None)
        .starts_with("http://localhost:3000/oauth/authorize?"));
}

#[test]
fn an_accepted_issuer_never_makes_build_authorize_url_panic() {
    let ends = [
        "", " ", "  ", "\n", "\t", "\u{0}", "/", " /", "/ ", "/base", "/base ", ":80", ":80 ",
        ":x", "%", "\\",
    ];
    for start in ["", " ", "\n"] {
        for end in ends {
            let issuer = format!("{start}https://x.example.com{end}");
            if let Ok(client) = OAuthClient::new(oauth_options(&issuer)) {
                client.build_authorize_url(Some("openid"), Some("state"), None);
            }
        }
    }
    // A space after the host is refused, for the merchant client too.
    for bad in [
        "https://x.example.com ",
        "https://x.example.com:80 ",
        " https://x.example.com ",
    ] {
        OAuthClient::new(oauth_options(bad))
            .map(|_| ())
            .unwrap_err();
        let mut options = WaysdropClientOptions::new(API_KEY);
        options.base_url = Some(bad.to_owned());
        WaysdropClient::new(options).map(|_| ()).unwrap_err();
    }
}

#[test]
fn a_wrong_client_id_is_not_repeated() {
    let error = validate_client_id("PRIVATE_secret_pasted_here").unwrap_err();
    assert!(matches!(&error, OAuthError::InvalidClientId(text) if !text.contains("PRIVATE")));
    let options = OAuthClientOptions {
        client_id: "PRIVATE".into(),
        ..oauth_options("https://x.example.com")
    };
    let error = OAuthClient::new(options).map(|_| ()).unwrap_err();
    assert!(!format!("{error:?} {error}").contains("PRIVATE"));
}

#[test]
fn printing_tokens_and_the_verifier_shows_neither() {
    let tokens: TokenResponse = serde_json::from_value(json!({
        "access_token": "PRIVATE_access", "token_type": "Bearer", "expires_in": 3600,
        "refresh_token": "PRIVATE_refresh", "scope": "openid"
    }))
    .unwrap();
    let printed = format!("{tokens:?} {tokens:#?}");
    assert!(
        !printed.contains("PRIVATE") && printed.contains("Bearer"),
        "{printed}"
    );

    // With the `plain` method the challenge is the verifier.
    for (challenge, method) in [("abc123-challenge", "S256"), ("PRIVATE_verifier", "plain")] {
        let pair = PkcePair {
            code_verifier: "PRIVATE_verifier".into(),
            code_challenge: challenge.into(),
            code_challenge_method: method.into(),
        };
        let printed = format!("{pair:?} {pair:#?}");
        assert!(
            !printed.contains("PRIVATE") && printed.contains(method),
            "{printed}"
        );
    }
}
