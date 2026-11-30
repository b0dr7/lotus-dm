//! Route table for the bridge: /ping, /add, /list, /pause, /resume, /cancel.
//! One function so the socket plumbing in bridge.rs stays readable.

use std::net::TcpStream;
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use super::bridge::queue_one;
use super::bridge::{AddRequest, BridgeCmd};
use super::bridge_http::{query_param, respond};
use super::skip::SharedFilter;

#[derive(serde::Deserialize)]
struct AddBody {
    url: String,
    #[serde(default)]
    filename: Option<String>,
    #[serde(default)]
    quality: Option<String>,
}

pub(super) fn dispatch(
    method: &str,
    path: &str,
    query: &str,
    body: &[u8],
    stream: &mut TcpStream,
    tx: &Sender<AddRequest>,
    cmd_tx: &Sender<BridgeCmd>,
    filter: &SharedFilter,
) -> bool {
    match (method, path) {
        ("GET", "/ping") => {
            let payload = format!(
                "{{\"ok\":true,\"app\":\"lotus-dm\",\"version\":\"{}\"}}",
                env!("CARGO_PKG_VERSION")
            );
            respond(stream, 200, &payload);
            false
        }
        ("GET", "/add") => {
            let url = query_param(query, "url").unwrap_or_default();
            let filename = query_param(query, "filename");
            let quality = query_param(query, "quality");
            queue_one(stream, tx, url, filename, quality, filter)
        }
        ("POST", "/add") | ("POST", "/") => {
            let parsed: Option<AddBody> = serde_json::from_slice(body).ok();
            let Some(parsed) = parsed else {
                respond(
                    stream,
                    400,
                    "{\"ok\":false,\"error\":\"expected a JSON body\"}",
                );
                return false;
            };
            queue_one(
                stream,
                tx,
                parsed.url,
                parsed.filename,
                parsed.quality,
                filter,
            )
        }
        ("GET", "/list") | ("GET", "/status") => {
            let (reply_tx, reply_rx) = mpsc::channel();
            if cmd_tx.send(BridgeCmd::List { reply: reply_tx }).is_ok() {
                match reply_rx.recv_timeout(Duration::from_secs(5)) {
                    Ok(jobs) => {
                        let payload =
                            serde_json::to_string(&jobs).unwrap_or_else(|_| "[]".to_string());
                        respond(stream, 200, &payload);
                    }
                    Err(_) => respond(stream, 503, "{\"ok\":false,\"error\":\"timeout\"}"),
                }
            } else {
                respond(stream, 503, "{\"ok\":false,\"error\":\"window closed\"}");
            }
            false
        }
        ("POST", "/pause") => run_cmd(stream, cmd_tx, query, |id, reply| BridgeCmd::Pause {
            id,
            reply,
        }),
        ("POST", "/resume") => run_cmd(stream, cmd_tx, query, |id, reply| BridgeCmd::Resume {
            id,
            reply,
        }),
        ("POST", "/cancel") => run_cmd(stream, cmd_tx, query, |id, reply| BridgeCmd::Cancel {
            id,
            reply,
        }),
        _ => {
            respond(stream, 404, "{\"ok\":false,\"error\":\"unknown route\"}");
            false
        }
    }
}

/// Pause, resume and cancel all share the same shape: hand the id to the
/// app, wait for the yes/no, answer with it.
fn run_cmd(
    stream: &mut TcpStream,
    cmd_tx: &Sender<BridgeCmd>,
    query: &str,
    make: impl FnOnce(String, Sender<bool>) -> BridgeCmd,
) -> bool {
    let id = query_param(query, "id").unwrap_or_default();
    let (reply_tx, reply_rx) = mpsc::channel();
    if cmd_tx.send(make(id, reply_tx)).is_ok() {
        match reply_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(ok) => respond(stream, 200, &format!("{{\"ok\":{ok}}}")),
            Err(_) => respond(stream, 503, "{\"ok\":false,\"error\":\"timeout\"}"),
        }
    } else {
        respond(stream, 503, "{\"ok\":false,\"error\":\"window closed\"}");
    }
    false
}
