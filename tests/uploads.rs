//! `client.upload_images`: what is sent, and what is refused before sending, against a local
//! stub (no network).

#![cfg(feature = "async")]

mod support;

use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};

use serde_json::{json, Value};
use support::{in_turn, ok, text, Stub};
use tokio::io::{AsyncRead, ReadBuf};
use waysdrop::{ImageFile, WaysdropClient, WaysdropClientOptions, WaysdropError};

const API_KEY: &str =
    "wsp_staging_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const MB: usize = 1024 * 1024;
const JPG: &[u8] = b"\xff\xd8\xff\xe0 a photo";

fn client(server: &Stub) -> WaysdropClient {
    let mut options = WaysdropClientOptions::new(API_KEY);
    options.base_url = Some(server.base_url.clone());
    options.display_currency = Some("NGN".into());
    WaysdropClient::new(options).unwrap()
}

async fn taken() -> Stub {
    in_turn(vec![ok(json!({"urls": ["https://cdn.example/1"]}))]).await
}

fn with_tail(head: &[u8], tail: &str) -> Vec<u8> {
    [head, tail.as_bytes()].concat()
}

/// An `ftyp` box: size, `ftyp`, brand, version, then the compatible brands.
fn ftyp(brand: &str, compatible: &[&str]) -> Vec<u8> {
    let mut out = (16 + 4 * compatible.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(format!("ftyp{brand}\0\0\0\0{}", compatible.concat()).as_bytes());
    out.extend_from_slice(b"rest of the file");
    out
}

fn refusal(error: WaysdropError) -> String {
    match error {
        WaysdropError::InvalidInput(why) => why,
        other => panic!("not refused before sending: {other:?}"),
    }
}

#[tokio::test]
async fn takes_bytes_a_path_and_a_stream_in_order_and_without_names() {
    let path = std::env::temp_dir().join(format!(
        "waysdrop-{}-ada-obi-passport.jpg",
        std::process::id()
    ));
    std::fs::write(&path, with_tail(JPG, "2")).unwrap();
    let server = in_turn(vec![ok(json!({
        "urls": ["https://cdn.example/1", {"error": "UPLOAD_FAILED"}, "https://cdn.example/3"]
    }))])
    .await;
    // The type is only known after the second part.
    let (start, rest) = JPG.split_at(2);
    let stream = tokio::io::AsyncReadExt::chain(start, std::io::Cursor::new(with_tail(rest, "3")));

    let answer = client(&server)
        .upload_images(vec![
            ImageFile::bytes(with_tail(JPG, "1")),
            ImageFile::path(&path),
            ImageFile::reader(stream),
        ])
        .await
        .unwrap();
    std::fs::remove_file(path).unwrap();

    let entries: Vec<_> = answer
        .urls
        .iter()
        .map(|u| (u.url.as_deref(), u.error.as_deref()))
        .collect();
    assert_eq!(
        entries,
        [
            (Some("https://cdn.example/1"), None),
            (None, Some("UPLOAD_FAILED")),
            (Some("https://cdn.example/3"), None),
        ]
    );
    let seen = server.requests();
    let sent = &seen[0];
    assert_eq!(
        (sent.method.as_str(), sent.path.as_str()),
        ("POST", "/file/bulk-upload")
    );
    assert_eq!(sent.query, [("use".to_string(), "delivery".to_string())]);
    assert_eq!(sent.header("api-key"), Some(API_KEY));
    assert_eq!(sent.header("idempotency-key"), None);
    assert!(sent
        .header("content-type")
        .unwrap()
        .starts_with("multipart/form-data; boundary="));
    let part = |n: &str| {
        (
            "files".to_string(),
            Some("image".to_string()),
            with_tail(JPG, n),
        )
    };
    assert_eq!(sent.form(), [part("1"), part("2"), part("3")]);
    assert!(!String::from_utf8_lossy(&sent.body).contains("ada-obi"));
}

#[tokio::test]
async fn takes_every_type_the_api_takes() {
    let server = taken().await;
    let files = [
        JPG.to_vec(),
        b"\x89PNG\r\n\x1a\n rest".to_vec(),
        b"GIF87a rest".to_vec(),
        b"GIF89a rest".to_vec(),
        b"RIFF\0\0\0\0WEBPVP8 ".to_vec(),
        ftyp("avif", &[]),
        ftyp("mif1", &["miaf", "avif"]),
    ];
    client(&server)
        .upload_images(files.into_iter().map(ImageFile::bytes).collect())
        .await
        .unwrap();
    assert_eq!(server.requests()[0].form().len(), 7);
}

#[tokio::test]
async fn nine_mb_is_taken_and_one_byte_more_is_not() {
    let server = taken().await;
    let client = client(&server);
    let mut big = JPG.to_vec();
    big.resize(9 * MB + 1, 0);
    client
        .upload_images(vec![ImageFile::bytes(&big[..9 * MB])])
        .await
        .unwrap();
    let error = client
        .upload_images(vec![ImageFile::bytes(JPG), ImageFile::bytes(big)])
        .await
        .unwrap_err();
    assert_eq!(
        refusal(error),
        "Image 2 is over 9 MB. Make it smaller. Nothing was sent."
    );
    assert_eq!(server.requests().len(), 1);
}

/// A stream that never ends, and counts what was taken from it.
struct Endless(Arc<AtomicUsize>);

impl AsyncRead for Endless {
    fn poll_read(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let room = buffer.remaining();
        self.0.fetch_add(room, Ordering::Relaxed);
        buffer.put_slice(&vec![0; room]);
        Poll::Ready(Ok(()))
    }
}

#[tokio::test]
async fn an_endless_stream_is_not_read_to_its_end() {
    let server = taken().await;
    let given = Arc::new(AtomicUsize::new(0));
    let stream = ImageFile::reader(Endless(given.clone()));
    assert!(client(&server).upload_images(vec![stream]).await.is_err());
    assert_eq!(given.load(Ordering::Relaxed), 9 * MB + 1);
    assert!(server.requests().is_empty());
}

#[tokio::test]
async fn what_the_api_refuses_is_refused_before_sending() {
    const HEIC: &str =
        "Image 1 is a HEIC photo (the iPhone format). Turn it into a JPG or PNG. Nothing was sent.";
    const NOT_IMAGE: &str = "Image 1 is not a JPG, PNG, WebP, GIF or AVIF image. Nothing was sent.";
    const COUNT: &str = "files must be a list of 1 to 7 images. Nothing was sent.";
    let server = taken().await;
    let client = client(&server);
    let one = |bytes: Vec<u8>| vec![ImageFile::bytes(bytes)];
    for (files, message) in [
        (one(ftyp("heic", &[])), HEIC),
        (one(ftyp("mif1", &["heic"])), HEIC),
        (one(ftyp("mif1", &[])), HEIC),
        (one(ftyp("isom", &[])), NOT_IMAGE),
        (one(b"%PDF-1.7 a paper".to_vec()), NOT_IMAGE),
        (one(b"<svg></svg>".to_vec()), NOT_IMAGE),
        (one(b"RIFF\0\0\0\0WAVE".to_vec()), NOT_IMAGE),
        (one(Vec::new()), NOT_IMAGE),
        (Vec::new(), COUNT),
        ((0..8).map(|_| ImageFile::bytes(JPG)).collect(), COUNT),
    ] {
        assert_eq!(
            refusal(client.upload_images(files).await.unwrap_err()),
            message
        );
    }
    let missing = ImageFile::path(std::path::Path::new("/no/such/private-name.jpg"));
    assert_eq!(
        refusal(client.upload_images(vec![missing]).await.unwrap_err()),
        "Image 1 could not be read (NotFound). Nothing was sent."
    );
    assert!(server.requests().is_empty());
}

#[tokio::test]
async fn the_apis_own_refusals_are_an_api_error_with_or_without_a_code() {
    for (status, body, code) in [
        (
            413,
            json!({"statusCode": 413, "message": "File too large"}),
            None,
        ),
        (
            415,
            json!({"statusCode": 415, "message": "HEIC", "details": {"code": "UPLOAD_HEIC_UNSUPPORTED"}}),
            Some("UPLOAD_HEIC_UNSUPPORTED"),
        ),
    ] {
        let server = in_turn(vec![text(status, &Value::to_string(&body))]).await;
        let error = client(&server)
            .upload_images(vec![ImageFile::bytes(JPG)])
            .await
            .unwrap_err();
        assert_eq!(error.code(), code);
        assert!(matches!(error, WaysdropError::Api { status_code, .. } if status_code == status));
        assert_eq!(server.requests().len(), 1);
    }
}
