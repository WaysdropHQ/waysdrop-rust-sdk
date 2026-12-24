//! A real HTTP server on this computer that answers as a test says, and remembers what it got.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

pub const TEST_KEY: &str =
    "wsc_test_ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12";

#[derive(Debug, Clone)]
pub struct Seen {
    pub method: String,
    pub path: String,
    pub query: Vec<(String, String)>,
    /// Names in lower case.
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

impl Seen {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }

    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).expect("a JSON body")
    }

    /// The parts of a multipart body: name, file name, bytes.
    pub fn form(&self) -> Vec<(String, Option<String>, Vec<u8>)> {
        let content_type = self.header("content-type").expect("a content type");
        let boundary = content_type.split_once("boundary=").expect("a boundary").1;
        let delimiter = format!("--{boundary}");
        let mut parts = Vec::new();
        let mut rest = &self.body[..];
        while let Some(start) = find(rest, delimiter.as_bytes()) {
            rest = &rest[start + delimiter.len()..];
            let Some(end) = find(rest, format!("\r\n{delimiter}").as_bytes()) else {
                break;
            };
            let part = &rest[2..end];
            let head_end = find(part, b"\r\n\r\n").expect("part headers");
            let head = String::from_utf8_lossy(&part[..head_end]).into_owned();
            let quoted = |key: &str| {
                let (_, after) = head.split_once(&format!("{key}=\""))?;
                Some(after.split('"').next()?.to_owned())
            };
            let name = quoted("; name").expect("a part name");
            parts.push((name, quoted("filename"), part[head_end + 4..].to_vec()));
        }
        parts
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[derive(Clone)]
pub enum Reply {
    Answer {
        status: u16,
        headers: Vec<(String, String)>,
        body: String,
    },
    /// The connection is cut without an answer.
    Drop,
    /// Nothing is ever said.
    Hang,
}

impl Reply {
    pub fn header(mut self, name: &str, value: &str) -> Self {
        if let Reply::Answer { headers, .. } = &mut self {
            headers.push((name.to_owned(), value.to_owned()));
        }
        self
    }
}

pub fn text(status: u16, body: &str) -> Reply {
    Reply::Answer {
        status,
        headers: Vec::new(),
        body: body.to_owned(),
    }
}

pub fn ok(data: Value) -> Reply {
    text(
        200,
        &json!({ "success": true, "message": "OK", "data": data }).to_string(),
    )
}

/// An error body of the courier API.
pub fn api_error(status: u16, code: &str, details: Value) -> Reply {
    let mut all = json!({ "code": code, "nextStep": format!("What to do about {code}.") });
    if let (Value::Object(all), Value::Object(more)) = (&mut all, details) {
        all.extend(more);
    }
    let body = json!({
        "statusCode": status,
        "correlationId": "0f9a6c1e-7b8d-4c2a-9e51-3d2f1a7b6c90",
        "method": "POST",
        "timestamp": "2026-12-24T10:20:00.000Z",
        "path": "/api/courier/x",
        "message": format!("Words about {code}."),
        "details": all,
    });
    text(status, &body.to_string())
}

pub struct Stub {
    pub base_url: String,
    seen: Arc<Mutex<Vec<Seen>>>,
}

impl Stub {
    pub fn requests(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}

async fn read_request(socket: &mut TcpStream) -> Option<Seen> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    let head_end = loop {
        if let Some(i) = find(&buffer, b"\r\n\r\n") {
            break i + 4;
        }
        let n = socket.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        buffer.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buffer[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut request_line = lines.next()?.split_whitespace();
    let method = request_line.next()?.to_owned();
    let target = request_line.next()?.to_owned();
    let headers: BTreeMap<String, String> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(k, v)| (k.to_ascii_lowercase(), v.trim().to_owned()))
        .collect();
    let length: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut body = buffer[head_end..].to_vec();
    while body.len() < length {
        let n = socket.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let query = url::form_urlencoded::parse(query.as_bytes())
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    Some(Seen {
        method,
        path: path.to_owned(),
        query,
        headers,
        body,
    })
}

/// Answers each request with `answer(request, how many came before)`.
pub async fn stub(answer: impl Fn(&Seen, usize) -> Reply + Send + Sync + 'static) -> Stub {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base_url = format!("http://{}", listener.local_addr().unwrap());
    let seen: Arc<Mutex<Vec<Seen>>> = Arc::default();
    let log = seen.clone();
    let answer = Arc::new(answer);
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let (log, answer) = (log.clone(), answer.clone());
            tokio::spawn(async move {
                let Some(request) = read_request(&mut socket).await else {
                    return;
                };
                let index = {
                    let mut log = log.lock().unwrap();
                    log.push(request.clone());
                    log.len() - 1
                };
                match answer(&request, index) {
                    Reply::Drop => {}
                    Reply::Hang => std::future::pending().await,
                    Reply::Answer {
                        status,
                        headers,
                        body,
                    } => {
                        let extra: String = headers
                            .iter()
                            .map(|(k, v)| format!("{k}: {v}\r\n"))
                            .collect();
                        let head = format!(
                            "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\n\
                             Content-Length: {}\r\nConnection: close\r\n{extra}\r\n",
                            body.len()
                        );
                        let _ = socket.write_all(head.as_bytes()).await;
                        let _ = socket.write_all(body.as_bytes()).await;
                        let _ = socket.shutdown().await;
                    }
                }
            });
        }
    });
    Stub { base_url, seen }
}

/// Answers with each of `replies` in turn, then keeps giving the last.
pub async fn in_turn(replies: Vec<Reply>) -> Stub {
    stub(move |_, index| replies[index.min(replies.len() - 1)].clone()).await
}
