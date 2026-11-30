//! Minimal HTTP/1.1 plumbing for the bridge: header/body reading, the
//! JSON reply writer, and query-string parsing. Split out of bridge.rs
//! to keep both files small.

use std::io::{Read, Write};
use std::net::TcpStream;

const MAX_HEADER: usize = 16_384;

pub(super) struct Head {
    pub(super) head: Vec<u8>,
    pub(super) rest: Vec<u8>,
}

pub(super) fn read_headers(stream: &mut TcpStream) -> Option<Head> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    loop {
        if let Some(pos) = find(&buf, b"\r\n\r\n") {
            let rest = buf.split_off(pos + 4);
            return Some(Head { head: buf, rest });
        }
        if buf.len() > MAX_HEADER {
            return None;
        }
        match stream.read(&mut chunk) {
            Ok(0) => {
                return Some(Head {
                    head: buf,
                    rest: Vec::new(),
                })
            }
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(_) => return None,
        }
    }
}

pub(super) fn read_body(stream: &mut TcpStream, mut rest: Vec<u8>, want: usize) -> Vec<u8> {
    let mut chunk = [0u8; 4096];
    while rest.len() < want {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => rest.extend_from_slice(&chunk[..n]),
            Err(_) => break,
        }
    }
    rest.truncate(want);
    rest
}

/// Only browser extensions may talk to the bridge. A page on the open web that
/// fetches this port would otherwise be able to queue downloads and read the
/// queue; the extension itself is exempt from CORS because its manifest lists
/// this host, so no Access-Control-Allow-Origin header is needed here.
pub(super) fn extension_origin(origin: &str) -> bool {
    [
        "chrome-extension://",
        "moz-extension://",
        "safari-web-extension://",
    ]
    .iter()
    .any(|prefix| origin.starts_with(*prefix) && origin.len() > prefix.len())
}

thread_local! {
    static REPLY_ORIGIN: std::cell::RefCell<Option<String>> = std::cell::RefCell::new(None);
}

pub(super) fn set_reply_origin(origin: Option<&str>) {
    REPLY_ORIGIN.with(|slot| *slot.borrow_mut() = origin.map(|value| value.to_string()));
}

pub(super) fn respond(stream: &mut TcpStream, status: u16, body: &str) {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        503 => "Service Unavailable",
        _ => "OK",
    };
    let payload = body.as_bytes();
    let length = if status == 204 { 0 } else { payload.len() };
    let cors = REPLY_ORIGIN.with(|slot| match slot.borrow().as_deref() {
        Some(origin) => format!("Access-Control-Allow-Origin: {origin}\r\n"),
        None => String::new(),
    });
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: application/json\r\n\
         Content-Length: {length}\r\n\
         {cors}\
         Cache-Control: no-store\r\n\
         Connection: close\r\n\r\n"
    );
    let _ = stream.write_all(head.as_bytes());
    if status != 204 {
        let _ = stream.write_all(payload);
    }
    let _ = stream.flush();
}

pub(super) fn query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        if name == key {
            return Some(percent_decode(value));
        }
    }
    None
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        out.push(byte);
                        i += 3;
                    }
                    Err(_) => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
