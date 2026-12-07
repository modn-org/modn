use crate::config::Config;
use crate::tools;
use serde_json::{json, Value};
use std::ffi::OsString;

pub const VERSION: &str = "2025-06-18";
pub const MESSAGE_LIMIT: usize = 64 * 1024;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Session {
    #[default]
    Uninitialized,
    Initializing,
    Ready,
}

pub enum Action {
    Reply(Value),
    Silent,
    Call {
        id: Value,
        args: Vec<OsString>,
        progress_token: Option<Value>,
    },
}

pub fn error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

pub fn cancelled_id(bytes: &[u8]) -> Option<Value> {
    let request: Value = serde_json::from_slice(bytes).ok()?;
    if request["jsonrpc"] != "2.0"
        || request["method"] != "notifications/cancelled"
        || request.get("id").is_some()
    {
        return None;
    }
    request.get("params")?.get("requestId").cloned()
}

fn is_valid_id(id: &Value) -> bool {
    id.is_string() || id.as_i64().is_some() || id.as_u64().is_some()
}

pub fn request_id(bytes: &[u8]) -> Option<Value> {
    let request: Value = serde_json::from_slice(bytes).ok()?;
    let id = request.get("id")?;
    is_valid_id(id).then(|| id.clone())
}

fn parse_envelope(bytes: &[u8]) -> Result<Value, Value> {
    let request: Value =
        serde_json::from_slice(bytes).map_err(|_| error(Value::Null, -32700, "Invalid JSON"))?;
    let valid_id = request.get("id").is_none_or(is_valid_id);
    if !request.is_object()
        || request["jsonrpc"] != "2.0"
        || request.get("method").and_then(Value::as_str).is_none()
        || !valid_id
    {
        return Err(error(Value::Null, -32600, "Invalid request"));
    }
    Ok(request)
}

pub fn overflow_reply(bytes: &[u8]) -> Option<Value> {
    match parse_envelope(bytes) {
        Err(reply) => Some(reply),
        Ok(request) => request
            .get("id")
            .cloned()
            .map(|id| error(id, -32000, "Pending request limit reached")),
    }
}

impl Session {
    pub async fn handle(&mut self, config: &Config, bytes: &[u8]) -> Action {
        let request = match parse_envelope(bytes) {
            Ok(value) => value,
            Err(reply) => return Action::Reply(reply),
        };
        let id = request.get("id").cloned();
        let method = request["method"].as_str().unwrap_or_default();
        if request
            .get("params")
            .is_some_and(|params| !params.is_object())
        {
            return id.map_or(Action::Silent, |id| {
                Action::Reply(error(id, -32602, "Parameters must be an object"))
            });
        }
        let Some(id) = id else {
            if method == "notifications/initialized" && *self == Self::Initializing {
                *self = Self::Ready;
            }
            return Action::Silent;
        };
        let params = request.get("params").cloned().unwrap_or_else(|| json!({}));
        let result = match method {
            "initialize" => {
                if *self != Self::Uninitialized {
                    return Action::Reply(error(id, -32600, "Already initialized"));
                }
                if !params["protocolVersion"].is_string()
                    || !params["capabilities"].is_object()
                    || !params["clientInfo"]["name"].is_string()
                    || !params["clientInfo"]["version"].is_string()
                {
                    return Action::Reply(error(id, -32602, "Invalid initialize parameters"));
                }
                *self = Self::Initializing;
                json!({"protocolVersion":VERSION,"capabilities":{"tools":{"listChanged":false}},"serverInfo":{"name":"modn-mcp","version":env!("CARGO_PKG_VERSION")},"instructions":"Local scoped Modn CLI tools. Writes need server opt-in and explicit request approval. Previews never download. Progress uses _meta.progressToken; notifications/cancelled stops a call before its commit point."})
            }
            "ping" => json!({}),
            _ if *self != Self::Ready => {
                return Action::Reply(error(id, -32600, "Initialization must complete first"))
            }
            "tools/list" => {
                if !params.as_object().is_some_and(|object| object.is_empty()) {
                    return Action::Reply(error(id, -32602, "No pagination cursor is supported"));
                }
                tools::list(config.allow_writes)
            }
            "tools/call" => {
                let Some(name) = params["name"].as_str() else {
                    return Action::Reply(error(id, -32602, "Tool name is required"));
                };
                if !tools::known(name, config.allow_writes) {
                    return Action::Reply(error(id, -32602, "Unknown or disabled tool"));
                }
                if params.as_object().is_none_or(|object| {
                    object
                        .keys()
                        .any(|key| !matches!(key.as_str(), "name" | "arguments" | "_meta"))
                }) {
                    return Action::Reply(error(id, -32602, "Unknown call parameter"));
                }
                let progress_token = match params.get("_meta") {
                    None => None,
                    Some(meta) if !meta.is_object() => {
                        return Action::Reply(error(id, -32602, "_meta must be an object"))
                    }
                    Some(meta) => match meta.get("progressToken") {
                        None => None,
                        Some(token)
                            if token.is_string()
                                || token.as_i64().is_some()
                                || token.as_u64().is_some() =>
                        {
                            Some(token.clone())
                        }
                        Some(_) => {
                            return Action::Reply(error(id, -32602, "Invalid progress token"))
                        }
                    },
                };
                let input = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let args = match tools::arguments(config, name, input) {
                    Ok(args) => args,
                    Err(_) => {
                        return Action::Reply(error(
                            id,
                            -32602,
                            "Invalid tool arguments or disallowed path",
                        ))
                    }
                };
                return Action::Call {
                    id,
                    args,
                    progress_token,
                };
            }
            _ => return Action::Reply(error(id, -32601, "Method not found")),
        };
        Action::Reply(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }
}
