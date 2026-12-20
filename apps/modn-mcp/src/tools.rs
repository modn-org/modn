mod args;
mod registry;
mod schema;

use crate::backend;
use crate::config::Config;
pub use args::arguments;
use serde_json::{json, Value};
use std::ffi::OsString;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToolAccess {
    ReadOnly,
    Write,
}

impl ToolAccess {
    fn annotations(self) -> Value {
        match self {
            Self::ReadOnly => json!({
                "readOnlyHint": true,
                "destructiveHint": false,
                "idempotentHint": true,
                "openWorldHint": false
            }),
            Self::Write => json!({
                "readOnlyHint": false,
                "destructiveHint": true,
                "idempotentHint": false,
                "openWorldHint": false
            }),
        }
    }

    fn enabled(self, allow_writes: bool) -> bool {
        match self {
            Self::ReadOnly => true,
            Self::Write => allow_writes,
        }
    }
}

struct ToolSpec {
    name: &'static str,
    access: ToolAccess,
    description: &'static str,
    input: schema::InputSchema,
    arguments: fn(&Config, Value) -> anyhow::Result<Vec<OsString>>,
}

impl ToolSpec {
    fn definition(&self) -> Value {
        json!({
            "name": self.name,
            "description": self.description,
            "inputSchema": self.input.schema(),
            "annotations": self.access.annotations()
        })
    }
}

fn find(name: &str) -> Option<&'static ToolSpec> {
    registry::TOOLS.iter().find(|spec| spec.name == name)
}

pub fn list(allow_writes: bool) -> Value {
    let tools: Vec<Value> = registry::TOOLS
        .iter()
        .filter(|spec| spec.access.enabled(allow_writes))
        .map(ToolSpec::definition)
        .collect();
    json!({"tools": tools})
}

pub fn known(name: &str, writes: bool) -> bool {
    find(name).is_some_and(|spec| spec.access.enabled(writes))
}

pub enum Reply {
    Response(Value),
    Cancelled,
}

pub fn reply(completion: backend::Completion) -> Reply {
    if completion.cancelled && !completion.committed {
        return Reply::Cancelled;
    }
    Reply::Response(match completion.result {
        Ok(value) => json!({"content":[{"type":"text","text":value.to_string()}],"isError":false}),
        Err(error) => json!({"content":[{"type":"text","text":format!("{error}")}],"isError":true}),
    })
}

pub async fn call(
    config: &Config,
    args: &[OsString],
    token: Option<Value>,
    notifications: tokio::sync::mpsc::Sender<Value>,
    cancellation: tokio::sync::mpsc::Receiver<()>,
) -> Reply {
    let channels = backend::Channels {
        notifications,
        cancellation,
    };
    reply(backend::run(config, args, token, channels).await)
}
