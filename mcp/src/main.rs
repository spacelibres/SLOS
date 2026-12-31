//! Local, bounded stdio MCP server. No file names, devices or subprocesses.
mod c6;
mod evidence;
mod tools;
use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};

const VERSION: &str = "2025-11-25";
const MAX: u64 = 16384;

#[derive(PartialEq, Default)]
enum State {
    #[default]
    New,
    Negotiated,
    Ready,
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

fn handle(state: &mut State, r: &Value) -> Option<Value> {
    let id = &r["id"];
    let method = r["method"].as_str().unwrap_or("");
    let p = &r["params"];
    if r["jsonrpc"] != "2.0"
        || method.is_empty()
        || (r.get("id").is_some() && !id.is_string() && !id.is_i64() && !id.is_u64())
    {
        return Some(error(&Value::Null, -32600, "invalid request"));
    }
    if r.get("id").is_none() {
        if method == "notifications/initialized" && *state == State::Negotiated {
            *state = State::Ready;
        }
        return None;
    }
    let bad = || Some(error(id, -32602, "invalid parameters"));
    if r.get("params").is_some() && !p.is_object() {
        return bad();
    }
    let result = match method {
        "ping" => json!({}),
        "initialize" if *state == State::New => {
            let Some(v) = p["protocolVersion"].as_str() else {
                return bad();
            };
            if !p["capabilities"].is_object()
                || !p["clientInfo"]["name"].is_string()
                || !p["clientInfo"]["version"].is_string()
            {
                return bad();
            }
            let agreed = match v {
                "2025-06-18" | "2025-03-26" | "2024-11-05" => v,
                _ => VERSION,
            };
            *state = State::Negotiated;
            json!({"protocolVersion":agreed,"capabilities":{"tools":{"listChanged":false}},
            "serverInfo":{"name":"slos-mcp","version":env!("CARGO_PKG_VERSION")}})
        }
        "initialize" => return Some(error(id, -32600, "already initialized")),
        _ if *state != State::Ready => return Some(error(id, -32002, "initialize first")),
        "tools/list" => {
            if p.get("cursor").is_some() {
                return bad();
            }
            json!({"tools":tools::list()})
        }
        "tools/call" => {
            let Some(name) = p["name"].as_str() else {
                return bad();
            };
            let empty = json!({});
            let args = p.get("arguments").unwrap_or(&empty);
            if !args.is_object() {
                return bad();
            }
            match tools::call(name, args) {
                Ok(value) => {
                    json!({"content":[{"type":"text","text":value.to_string()}],"isError":false})
                }
                Err("unknown tool") => return Some(error(id, -32602, "unknown tool")),
                Err(msg) => json!({"content":[{"type":"text","text":msg}],"isError":true}),
            }
        }
        _ => return Some(error(id, -32601, "method not found")),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}
fn main() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    let mut state = State::New;
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if input.by_ref().take(MAX + 1).read_until(b'\n', &mut buf)? == 0 {
            break;
        }
        let reply = if buf.len() as u64 > MAX {
            if !buf.ends_with(b"\n") {
                input.skip_until(b'\n')?;
            }
            Some(error(&Value::Null, -32600, "message too large"))
        } else {
            match serde_json::from_slice(&buf) {
                Ok(v) => handle(&mut state, &v),
                Err(_) => Some(error(&Value::Null, -32700, "parse error")),
            }
        };
        if let Some(value) = reply {
            writeln!(out, "{value}")?;
            out.flush()?;
        }
    }
    Ok(())
}
