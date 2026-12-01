#![allow(
    dead_code,
    reason = "shared fixture exposes helpers for different test crates"
)]

use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};
use tempfile::TempDir;

/// Registered game ID of the disposable fixture installation.
pub const GAME: &str = "deploy-fixture-game";
/// The single declared deploy output, relative to the game root.
pub const OUTPUT: &str = "r6/cache/modded";
const TOOL: &str = "tools/redmod/bin/redMod.exe";
const PRE_RUN: [(&str, &[u8]); 3] = [
    ("keep.txt", b"keep-before"),
    ("replace.txt", b"replace-before"),
    ("obsolete.txt", b"obsolete-before"),
];

const POLICY: &str = r#"local fs = mods_host.fs
local directory = mods_host.directory

local policy = {
    game_id = "GAME_ID",
    api_version = mods_host.api_version,
    marker = "bin/TestGame.exe",
}

function policy.validate()
    local ok, item = pcall(fs.metadata, 1, policy.marker)
    return ok and item ~= nil and item.kind == "file"
end

function policy.scan(limit)
    local found = {}
    local incomplete = false
    local stack = { "r6/cache/modded" }
    local visited = 0
    while #stack > 0 do
        local folder = table.remove(stack)
        local ok, result = pcall(directory.list, 1, folder)
        if ok then
            if result.incomplete then incomplete = true end
            for _, entry in ipairs(result.items) do
                visited = visited + 1
                if visited > limit then
                    incomplete = true
                    break
                end
                local relative = folder .. "/" .. entry.name
                if entry.kind == "directory" then
                    table.insert(stack, relative)
                elseif entry.kind == "file" then
                    table.insert(found, { relative_path = relative, kind = "deploy-output" })
                end
            end
        elseif folder ~= "r6/cache/modded" then
            incomplete = true
        end
        if incomplete then break end
    end
    table.sort(found, function(a, b) return a.relative_path < b.relative_path end)
    return { mods = found, framework_signals = {}, incomplete = incomplete,
        scan_issues = {}, redmod_available = true }
end

function policy.doctor(report)
    return {}
end

return policy
"#;

/// What the fixture deploy script does.
pub enum Tool {
    /// Create two files, replace one and delete one.
    Success,
    /// Create only the named files.
    Create(Vec<String>),
    /// Create one file, then exit with code 3.
    Fail,
    /// Create one file, then sleep past a 1-second deadline.
    Hang,
    /// Create a sentinel, then sleep until the test cancels the run.
    Cancel,
}

/// A disposable game installation, state directory and development module.
pub struct Fixture {
    root: TempDir,
    game: PathBuf,
    state: PathBuf,
    module: PathBuf,
}

impl Fixture {
    /// Create the fixture; `declare_deploy` controls the module's `deploy` object.
    pub fn new(declare_deploy: bool) -> Self {
        let root = tempfile::tempdir().expect("fixture root");
        let game = root.path().join("game");
        let state = root.path().join("state");
        let module = root.path().join("module");
        let main = state.join("buckets").join("main");
        fs::create_dir_all(&main).expect("main bucket");
        fs::write(
            main.join("bucket.json"),
            r#"{"schema_version":2,"name":"main","title":"Main"}"#,
        )
        .expect("main bucket metadata");
        fs::create_dir_all(game.join("bin")).expect("game bin");
        fs::write(game.join("bin").join("TestGame.exe"), b"marker").expect("game marker");
        let outputs = game.join(OUTPUT);
        fs::create_dir_all(&outputs).expect("output directory");
        for (name, bytes) in PRE_RUN {
            fs::write(outputs.join(name), bytes).expect("pre-run output");
        }
        fs::create_dir_all(&module).expect("module directory");
        let mut manifest = json!({
            "game_id": GAME,
            "version": "0.1.0",
            "api_version": 3,
            "entrypoint": "module.lua",
        });
        if declare_deploy {
            manifest["deploy"] = json!({
                "tool": TOOL,
                "args": tool_args(),
                "outputs": [OUTPUT],
                "timeout_seconds": 30,
            });
        }
        fs::write(
            module.join("module.json"),
            serde_json::to_vec(&manifest).expect("module manifest"),
        )
        .expect("write module manifest");
        fs::write(module.join("module.lua"), POLICY.replace("GAME_ID", GAME))
            .expect("write module policy");
        let fixture = Self {
            root,
            game,
            state,
            module,
        };
        fixture.install_tool();
        fixture
    }

    /// The disposable installation root.
    pub fn game(&self) -> &Path {
        &self.game
    }

    /// The manager state database of this fixture.
    pub fn state_database(&self) -> PathBuf {
        self.state.join("state.sqlite")
    }

    /// One file inside the declared deploy output.
    pub fn output_path(&self, name: &str) -> PathBuf {
        self.game.join(OUTPUT).join(name)
    }

    /// One deploy snapshot directory.
    pub fn snapshot(&self, id: &str) -> PathBuf {
        self.state.join(id)
    }

    /// A `modn` command isolated to this fixture.
    pub fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_modn"));
        command
            .env("LOCALAPPDATA", self.root.path())
            .env("APPDATA", self.root.path())
            .env("MODN_APPDATA", self.root.path())
            .env("HOME", self.root.path())
            .env("XDG_STATE_HOME", self.root.path().join("xdg"))
            .env_remove("MODN_CACHE")
            .env_remove("MODN_GAME_MODULES_DIR")
            .arg("--state-dir")
            .arg(&self.state)
            .arg("--module-src")
            .arg(&self.module);
        command
    }

    /// Run `modn` with `args`.
    pub fn output(&self, args: &[&str]) -> Output {
        self.command().args(args).output().expect("run modn")
    }

    /// Register the installation through the development module.
    pub fn register(&self) -> Output {
        let mut command = self.command();
        command
            .args(["game", "add", GAME, "--path"])
            .arg(&self.game);
        command.output().expect("run modn game add")
    }

    /// Replace the deploy tool script with `tool`.
    pub fn write_tool(&self, tool: Tool) {
        let script = script_text(tool);
        #[cfg(windows)]
        {
            fs::write(self.game.join("deploy.cmd"), script).expect("write deploy script");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let path = self.game.join(TOOL);
            fs::write(&path, format!("#!/bin/sh\n{script}")).expect("write deploy tool");
            let mut permissions = fs::metadata(&path).expect("tool metadata").permissions();
            permissions.set_mode(0o755);
            fs::set_permissions(&path, permissions).expect("tool permissions");
        }
    }

    /// Run one confirmed deploy and return its JSON result.
    pub fn deploy(&self) -> Value {
        success(&self.output(&["--json", "deploy", GAME, "--yes"]))
    }

    /// Return `modn history --json`.
    pub fn history(&self) -> Value {
        success(&self.output(&["--json", "history"]))
    }

    /// Run one deploy that waits for a sentinel, then cancel it through stdin.
    pub fn cancel_deploy(&self) -> Output {
        let mut child = self
            .command()
            .args(["--progress", "json", "deploy", GAME, "--yes"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn modn deploy");
        self.wait_for("r6/cache/modded/cancel-sentinel.txt");
        cancel(&mut child);
        child.wait_with_output().expect("wait for cancelled deploy")
    }

    /// Wait until the running tool created `relative` inside the game.
    pub fn wait_for(&self, relative: &str) {
        let path = self.game.join(relative);
        let deadline = Instant::now() + Duration::from_secs(20);
        while !path.is_file() {
            assert!(
                Instant::now() < deadline,
                "deploy tool did not create {}",
                path.display()
            );
            sleep(Duration::from_millis(50));
        }
    }

    /// Assert the declared outputs still hold their pre-run bytes.
    pub fn assert_pre_state(&self) {
        for (name, bytes) in PRE_RUN {
            assert_eq!(
                fs::read(self.output_path(name)).expect("pre-run file"),
                bytes,
                "{name} was not restored"
            );
        }
        assert!(!self.output_path("one.txt").exists());
        assert!(!self.output_path("two.txt").exists());
    }

    /// Assert the outputs hold the bytes the successful tool wrote.
    pub fn assert_post_state(&self) {
        assert_eq!(
            fs::read_to_string(self.output_path("one.txt"))
                .expect("one.txt")
                .trim(),
            "deployed-one"
        );
        assert_eq!(
            fs::read_to_string(self.output_path("two.txt"))
                .expect("two.txt")
                .trim(),
            "deployed-two"
        );
        assert_eq!(
            fs::read_to_string(self.output_path("replace.txt"))
                .expect("replace.txt")
                .trim(),
            "replace-after"
        );
        assert_eq!(
            fs::read(self.output_path("keep.txt")).expect("keep.txt"),
            b"keep-before"
        );
        assert!(!self.output_path("obsolete.txt").exists());
    }

    /// Count the rows that `sql` selects.
    pub fn count(&self, sql: &str) -> i64 {
        let connection =
            rusqlite::Connection::open(self.state_database()).expect("open state database");
        connection
            .query_row(sql, [], |row| row.get(0))
            .expect("count rows")
    }

    /// Record a pending deploy that references an existing snapshot.
    pub fn simulate_pending_deploy(&self, snapshot: &str) {
        let connection =
            rusqlite::Connection::open(self.state_database()).expect("open state database");
        let game = self.game.canonicalize().expect("canonical game root");
        connection
            .execute(
                "INSERT INTO pending_transactions
                     (id, action, status, game_path, package_id, archive_blake3)
                 VALUES (?1, 'deploy', 'pending', ?2, 'deploy', NULL)",
                rusqlite::params![snapshot, game.to_string_lossy()],
            )
            .expect("insert pending transaction");
        connection
            .execute(
                "INSERT INTO pending_deploys
                     (transaction_id, snapshot, tool, args, outputs)
                 VALUES (?1, ?1, ?2, '[]', ?3)",
                rusqlite::params![snapshot, TOOL, format!("[\"{OUTPUT}\"]")],
            )
            .expect("insert pending deploy");
    }

    fn install_tool(&self) {
        let tool = self.game.join(TOOL);
        fs::create_dir_all(tool.parent().expect("tool parent")).expect("tool directory");
        if cfg!(windows) {
            let system_root = std::env::var_os("SystemRoot").expect("SystemRoot");
            let source = Path::new(&system_root).join("System32").join("cmd.exe");
            fs::copy(source, &tool).expect("copy cmd.exe");
        } else {
            fs::write(&tool, b"#!/bin/sh\n").expect("write deploy tool");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mut permissions = fs::metadata(&tool).expect("tool metadata").permissions();
                permissions.set_mode(0o755);
                fs::set_permissions(&tool, permissions).expect("tool permissions");
            }
        }
        self.write_tool(Tool::Success);
    }
}

/// Assert success and parse standard output as JSON.
pub fn success(output: &Output) -> Value {
    assert!(
        output.status.success(),
        "modn failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("JSON output")
}

/// Return the `error` code of the last JSON error line on standard error.
pub fn error_code(output: &Output) -> String {
    for line in String::from_utf8_lossy(&output.stderr).lines() {
        if let Ok(value) = serde_json::from_str::<Value>(line) {
            if let Some(code) = value.get("error").and_then(Value::as_str) {
                return code.to_owned();
            }
        }
    }
    panic!(
        "no JSON error code in stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn cancel(child: &mut Child) {
    let mut stdin = child.stdin.take().expect("deploy stdin");
    stdin.write_all(b"cancel\n").expect("write cancel");
    drop(stdin);
}

fn tool_args() -> Vec<&'static str> {
    if cfg!(windows) {
        vec!["/C", ".\\deploy.cmd"]
    } else {
        Vec::new()
    }
}

fn script_text(tool: Tool) -> String {
    if cfg!(windows) {
        windows_script(tool)
    } else {
        unix_script(tool)
    }
}

fn windows_script(tool: Tool) -> String {
    let mut lines = vec![
        "@echo off".to_owned(),
        "if not exist \"r6\\cache\\modded\" mkdir \"r6\\cache\\modded\"".to_owned(),
    ];
    let mut success = 0;
    match tool {
        Tool::Success => {
            lines.push("echo deployed-one> \"r6\\cache\\modded\\one.txt\"".to_owned());
            lines.push("echo deployed-two> \"r6\\cache\\modded\\two.txt\"".to_owned());
            lines.push("echo replace-after> \"r6\\cache\\modded\\replace.txt\"".to_owned());
            lines.push("del \"r6\\cache\\modded\\obsolete.txt\" 2>nul".to_owned());
        }
        Tool::Create(names) => {
            for name in names {
                lines.push(format!(
                    "echo deployed-{name}> \"r6\\cache\\modded\\{name}\""
                ));
            }
        }
        Tool::Fail => {
            lines.push("echo interrupted> \"r6\\cache\\modded\\one.txt\"".to_owned());
            success = 3;
        }
        Tool::Hang => {
            lines.push("echo interrupted> \"r6\\cache\\modded\\one.txt\"".to_owned());
            lines.push("ping -n 16 127.0.0.1 >nul".to_owned());
        }
        Tool::Cancel => {
            lines.push("echo sentinel> \"r6\\cache\\modded\\cancel-sentinel.txt\"".to_owned());
            lines.push("ping -n 31 127.0.0.1 >nul".to_owned());
            lines.push("echo late> \"r6\\cache\\modded\\after-cancel.txt\"".to_owned());
        }
    }
    lines.push(format!("exit /b {success}"));
    lines.join("\r\n")
}

fn unix_script(tool: Tool) -> String {
    let mut lines = vec!["mkdir -p \"r6/cache/modded\"".to_owned()];
    let mut success = 0;
    match tool {
        Tool::Success => {
            lines.push("printf '%s\\n' deployed-one > \"r6/cache/modded/one.txt\"".to_owned());
            lines.push("printf '%s\\n' deployed-two > \"r6/cache/modded/two.txt\"".to_owned());
            lines.push("printf '%s\\n' replace-after > \"r6/cache/modded/replace.txt\"".to_owned());
            lines.push("rm -f \"r6/cache/modded/obsolete.txt\"".to_owned());
        }
        Tool::Create(names) => {
            for name in names {
                lines.push(format!(
                    "printf '%s\\n' deployed-{name} > \"r6/cache/modded/{name}\""
                ));
            }
        }
        Tool::Fail => {
            lines.push("printf '%s\\n' interrupted > \"r6/cache/modded/one.txt\"".to_owned());
            success = 3;
        }
        Tool::Hang => {
            lines.push("printf '%s\\n' interrupted > \"r6/cache/modded/one.txt\"".to_owned());
            lines.push("sleep 15".to_owned());
        }
        Tool::Cancel => {
            lines.push(
                "printf '%s\\n' sentinel > \"r6/cache/modded/cancel-sentinel.txt\"".to_owned(),
            );
            lines.push("sleep 30".to_owned());
            lines.push("printf '%s\\n' late > \"r6/cache/modded/after-cancel.txt\"".to_owned());
        }
    }
    lines.push(format!("exit {success}"));
    lines.join("\n")
}
