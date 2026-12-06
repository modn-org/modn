mod args;

use crate::backend;
use crate::config::Config;
use serde_json::{json, Value};
use std::ffi::OsString;

pub use args::arguments;

/// Whether a tool can change game files or manager state.
#[derive(Clone, Copy)]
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
}

struct Tool {
    access: ToolAccess,
    name: &'static str,
    description: &'static str,
    input_schema: Value,
}

impl Tool {
    fn new(
        access: ToolAccess,
        name: &'static str,
        description: &'static str,
        input_schema: Value,
    ) -> Self {
        Self {
            access,
            name,
            description,
            input_schema,
        }
    }

    fn definition(&self) -> Value {
        json!({
            "name": self.name,
            "description": self.description,
            "inputSchema": self.input_schema,
            "annotations": self.access.annotations()
        })
    }
}

/// Tools that run the CLI without `--yes`; none of them writes game files.
pub(crate) const READ_TOOLS: [&str; 15] = [
    "catalog_search",
    "registered_games",
    "list_buckets",
    "inspect_archive",
    "preview_install",
    "preview_uninstall",
    "preview_catalog_install",
    "preview_undo",
    "doctor",
    "scan",
    "list_packages",
    "history",
    "profile_list",
    "conflicts",
    "preview_profile_switch",
];

/// Tools that change game files. They exist only with `--allow-writes`.
pub(crate) const WRITE_TOOLS: [&str; 5] = [
    "install_archive",
    "install_catalog",
    "uninstall_package",
    "undo_operation",
    "switch_profile",
];

fn schema(properties: Value, required: &[&str]) -> Value {
    json!({"type":"object","properties":properties,"required":required,"additionalProperties":false})
}

/// The schema of a tool that acts on one game installation.
fn game(extra: Value, required: &[&str]) -> Value {
    let string = json!({"type":"string","minLength":1,"maxLength":4096});
    let mut properties = json!({"game_path":string,"game_id":string});
    if let (Some(target), Some(extra)) = (properties.as_object_mut(), extra.as_object()) {
        target.extend(extra.clone());
    }
    let mut all = vec!["game_path", "game_id"];
    all.extend_from_slice(required);
    schema(properties, &all)
}

pub fn list(allow_writes: bool) -> Value {
    let string = json!({"type":"string","minLength":1,"maxLength":4096});
    let approved = json!({"type":"boolean","const":true});
    let archives = json!({"type":"array","items":string,"maxItems":8});
    let mut tools = vec![
        Tool::new(
            ToolAccess::ReadOnly,
            "catalog_search",
            "Search the local main catalog. No fetch.",
            schema(json!({"query":string}), &[]),
        ),
        Tool::new(
            ToolAccess::ReadOnly,
            "registered_games",
            "List registered game installations.",
            schema(json!({}), &[]),
        ),
        Tool::new(
            ToolAccess::ReadOnly,
            "list_buckets",
            "List the local main bucket and registered community buckets.",
            schema(json!({}), &[]),
        ),
        Tool::new(
            ToolAccess::ReadOnly,
            "inspect_archive",
            "Inspect archive metadata without extracting it.",
            schema(json!({"archive":string}), &["archive"]),
        ),
        Tool::new(
            ToolAccess::ReadOnly,
            "preview_install",
            "Preview a local archive. No downloads or game writes.",
            game(json!({"archive":string}), &["archive"]),
        ),
        Tool::new(
            ToolAccess::ReadOnly,
            "preview_uninstall",
            "Preview managed package removal.",
            game(json!({"package":string}), &["package"]),
        ),
        Tool::new(
            ToolAccess::ReadOnly,
            "preview_catalog_install",
            "Preview a bucket/game/mod release from main or an operator-allowed bucket. No downloads or game writes.",
            game(json!({"mod":string}), &["mod"]),
        ),
        Tool::new(
            ToolAccess::ReadOnly,
            "preview_undo",
            "Preview undoing one committed operation, or the newest one.",
            game(json!({"operation":string}), &[]),
        ),
        Tool::new(
            ToolAccess::ReadOnly,
            "doctor",
            "Run the game module's diagnostics and report managed-file drift.",
            game(json!({}), &[]),
        ),
        Tool::new(
            ToolAccess::ReadOnly,
            "scan",
            "Inspect mod directories; optionally match unmanaged files against local archives.",
            game(json!({"match":archives}), &[]),
        ),
        Tool::new(
            ToolAccess::ReadOnly,
            "list_packages",
            "List manager-owned packages.",
            game(json!({}), &[]),
        ),
        Tool::new(
            ToolAccess::ReadOnly,
            "history",
            "List committed operations, newest first.",
            schema(json!({"game_id":string}), &[]),
        ),
        Tool::new(
            ToolAccess::ReadOnly,
            "profile_list",
            "List the installation's profiles with each package's rank, priority and shadowed files.",
            game(json!({}), &[]),
        ),
        Tool::new(
            ToolAccess::ReadOnly,
            "conflicts",
            "List paths that two or more enabled packages claim, with the priority winner. Defaults to the active profile.",
            game(json!({"profile":string}), &[]),
        ),
        Tool::new(
            ToolAccess::ReadOnly,
            "preview_profile_switch",
            "Preview the files a profile switch removes and writes. No game writes.",
            game(json!({"profile":string}), &["profile"]),
        ),
    ];
    if allow_writes {
        tools.extend([
            Tool::new(
                ToolAccess::Write,
                "install_archive",
                "Install a local archive only with approved=true. CLI permissions still apply.",
                game(
                    json!({"archive":string,"review":string,"approved":approved}),
                    &["archive", "approved"],
                ),
            ),
            Tool::new(
                ToolAccess::Write,
                "install_catalog",
                "Install a bucket/game/mod release from main or an operator-allowed bucket only with approved=true. It can download the verified release.",
                game(json!({"mod":string,"approved":approved}), &["mod", "approved"]),
            ),
            Tool::new(
                ToolAccess::Write,
                "uninstall_package",
                "Remove a managed package only with approved=true. Ownership checks still apply.",
                game(
                    json!({"package":string,"approved":approved}),
                    &["package", "approved"],
                ),
            ),
            Tool::new(
                ToolAccess::Write,
                "undo_operation",
                "Undo one committed operation, or the newest one, only with approved=true.",
                game(
                    json!({"operation":string,"approved":approved}),
                    &["approved"],
                ),
            ),
            Tool::new(
                ToolAccess::Write,
                "switch_profile",
                "Switch to another profile in one recoverable transaction, only with approved=true.",
                game(
                    json!({"profile":string,"approved":approved}),
                    &["profile", "approved"],
                ),
            ),
        ]);
    }
    let tools: Vec<_> = tools.iter().map(Tool::definition).collect();
    json!({"tools":tools})
}

pub fn known(name: &str, writes: bool) -> bool {
    READ_TOOLS.contains(&name) || (writes && WRITE_TOOLS.contains(&name))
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
    notifications: tokio::sync::mpsc::UnboundedSender<Value>,
    cancellation: tokio::sync::mpsc::UnboundedReceiver<()>,
) -> Reply {
    let channels = backend::Channels {
        notifications,
        cancellation,
    };
    reply(backend::run(config, args, token, channels).await)
}
