use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use super::bridge_http::{extension_origin, read_body, read_headers, respond, set_reply_origin};
use super::bridge_routes;
use super::skip::SharedFilter;

pub const DEFAULT_PORT: u16 = 8460;

const MAX_BODY: usize = 65_536;

#[derive(Debug)]
pub struct AddRequest {
    pub url: String,
    pub filename: Option<String>,
    pub quality: Option<String>,
}

pub fn start(
    preferred_port: u16,
    tx: Sender<AddRequest>,
    cmd_tx: Sender<BridgeCmd>,
    filter: SharedFilter,
    wake: Arc<dyn Fn() + Send + Sync + 'static>,
) -> Option<u16> {
    for offset in 0..10u16 {
        let port = preferred_port.max(1024).saturating_add(offset);
        let Ok(listener) = TcpListener::bind(("127.0.0.1", port)) else {
            continue;
        };
        let tx = tx.clone();
        let cmd_tx = cmd_tx.clone();
        let filter = Arc::clone(&filter);
        let wake = Arc::clone(&wake);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let tx = tx.clone();
                let cmd_tx = cmd_tx.clone();
                let filter = Arc::clone(&filter);
                let wake = Arc::clone(&wake);
                thread::spawn(move || {
                    if serve(stream, &tx, &cmd_tx, &filter) {
                        (wake)();
                    }
                });
            }
        });
        return Some(port);
    }
    None
}

#[derive(serde::Serialize)]
pub struct BridgeJob {
    pub id: String,
    pub url: String,
    pub filename: String,
    pub status: String,
    pub received: u64,
    pub total: u64,
    pub speed: u64,
}

pub enum BridgeCmd {
    List { reply: Sender<Vec<BridgeJob>> },
    Pause { id: String, reply: Sender<bool> },
    Resume { id: String, reply: Sender<bool> },
    Cancel { id: String, reply: Sender<bool> },
}

fn serve(
    mut stream: TcpStream,
    tx: &Sender<AddRequest>,
    cmd_tx: &Sender<BridgeCmd>,
    filter: &SharedFilter,
) -> bool {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let Some(head) = read_headers(&mut stream) else {
        return false;
    };

    let text = String::from_utf8_lossy(&head.head).into_owned();
    let mut lines = text.split("\r\n");
    let Some(request_line) = lines.next() else {
        respond(&mut stream, 400, "{\"ok\":false}");
        return false;
    };
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_uppercase();
    let target = parts.next().unwrap_or("/").to_string();

    let mut content_length = 0usize;
    let mut origin: Option<String> = None;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim();
        let value = value.trim();
        if name.eq_ignore_ascii_case("content-length") {
            content_length = value.parse().unwrap_or(0);
        } else if name.eq_ignore_ascii_case("origin") {
            origin = Some(value.to_ascii_lowercase());
        }
    }
    if let Some(origin) = origin.as_deref() {
        if !extension_origin(origin) {
            respond(
                &mut stream,
                403,
                "{\"ok\":false,\"error\":\"origin not allowed\"}",
            );
            return false;
        }
    }
    set_reply_origin(origin.as_deref());
    if content_length > MAX_BODY {
        respond(
            &mut stream,
            413,
            "{\"ok\":false,\"error\":\"body too large\"}",
        );
        return false;
    }

    let body = read_body(&mut stream, head.rest, content_length);

    if method == "OPTIONS" {
        respond(&mut stream, 204, "");
        return false;
    }

    let (path, query) = match target.split_once('?') {
        Some((path, query)) => (path, query),
        None => (target.as_str(), ""),
    };

    bridge_routes::dispatch(
        method.as_str(),
        path,
        query,
        &body,
        &mut stream,
        tx,
        cmd_tx,
        filter,
    )
}

pub(super) fn queue_one(
    stream: &mut TcpStream,
    tx: &Sender<AddRequest>,
    url: String,
    filename: Option<String>,
    quality: Option<String>,
    filter: &SharedFilter,
) -> bool {
    let url = url.trim().to_string();
    let lower = url.to_ascii_lowercase();
    let ok = (url.starts_with("http://")
        || url.starts_with("https://")
        || lower.starts_with("ftp://")
        || lower.starts_with("ftps://")
        || lower.starts_with("magnet:?"))
        && url.len() <= 8192;
    if !ok {
        respond(
            stream,
            400,
            "{\"ok\":false,\"error\":\"needs an http(s), ftp(s) or magnet link\"}",
        );
        return false;
    }
    let filename = filename
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty() && name.len() <= 200);
    // Reject before the app ever sees it: a non-2xx answer makes the
    // extension resume the browser's own copy, so nothing is lost.
    let skipped = filter
        .read()
        .map(|guard| guard.is_skipped(&url, filename.as_deref().unwrap_or("")))
        .unwrap_or(false);
    if skipped {
        respond(
            stream,
            400,
            "{\"ok\":false,\"error\":\"skipped by the Lotus skip filter\"}",
        );
        return false;
    }
    let quality = quality
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty() && name.len() <= 20);
    if tx
        .send(AddRequest {
            url,
            filename,
            quality,
        })
        .is_err()
    {
        respond(stream, 503, "{\"ok\":false,\"error\":\"window closed\"}");
        return false;
    }
    respond(stream, 200, "{\"ok\":true}");
    true
}
