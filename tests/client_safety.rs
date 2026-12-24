//! The merchant, storefront and sign-in clients: a redirect would carry the key along, an
//! answer that is not ours must not be repeated, every call has a time limit, and a token
//! with a space or line break is never sent.

mod support;

use std::time::Duration;

use serde_json::json;
use support::{in_turn, ok, text, Reply};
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
