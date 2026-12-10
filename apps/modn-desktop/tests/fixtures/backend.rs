use serde_json::json;
use std::ffi::OsString;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

fn main() -> anyhow::Result<()> {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--fixture-grandchild")
    {
        let state = std::env::args_os()
            .nth(2)
            .expect("fixture game state argument");
        return fixture_game(Path::new(&state));
    }
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--fixture-hold-pipes")
    {
        let state = std::env::args_os()
            .nth(2)
            .expect("fixture pipe holder state argument");
        return hold_pipes(Path::new(&state));
    }
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    anyhow::ensure!(
        args.first().is_some_and(|arg| arg == "--json"),
        "JSON required"
    );
    anyhow::ensure!(
        args.get(1).is_some_and(|arg| arg == "--state-dir"),
        "State required"
    );
    let state = PathBuf::from(args.get(2).expect("fixed backend state argument"));
    anyhow::ensure!(
        state.join("test-backend.marker").is_file(),
        "Disposable state marker required"
    );
    let mode = fs::read_to_string(state.join("mode")).unwrap_or_default();
    if mode == "inventory-failure" && state.join("write.json").exists() {
        eprintln!("fixture inventory unavailable after completed write");
        std::process::exit(42);
    }
    fs::write(
        state.join("last-args.json"),
        serde_json::to_vec(
            &args
                .iter()
                .map(|arg| arg.to_string_lossy())
                .collect::<Vec<_>>(),
        )?,
    )?;
    fs::write(state.join("child-pid"), std::process::id().to_string())?;
    if mode == "pipe-holder" {
        spawn_short_pipe_holder(&state)?;
    }
    if args.iter().any(|arg| arg == "--record-env") {
        let names = [
            "SystemRoot",
            "SystemDrive",
            "TEMP",
            "TMP",
            "LOCALAPPDATA",
            "APPDATA",
            "PROGRAMDATA",
            "PROGRAMFILES",
            "PROGRAMFILES(X86)",
            "USERPROFILE",
            "PATH",
            "MODN_CACHE",
            "MODN_STORE_LIBRARIES",
            "MODN_APPDATA",
            "MODN_GAME_MODULES_DIR",
            "MODN_NEXUS_API_KEY",
            "COMPUTERNAME",
        ];
        let record: serde_json::Map<String, serde_json::Value> = names
            .iter()
            .map(|name| ((*name).to_owned(), json!(std::env::var_os(name).is_some())))
            .collect();
        fs::write(state.join("environment.json"), serde_json::to_vec(&record)?)?;
    }
    if args.iter().any(|arg| arg == "--progress") {
        return progress(&args, &state);
    }
    if let Some(scenario) = fixture_scenario(&args) {
        return registration_scenario(scenario, &state);
    }
    match mode.as_str() {
        "overflow" => {
            io::stdout().write_all(&vec![b'x'; 2 * 1024 * 1024])?;
            return Ok(());
        }
        "failure" => {
            eprintln!("fixture refusal");
            std::process::exit(41);
        }
        "invalid-json" => {
            println!("invalid fixture response");
            return Ok(());
        }
        "timeout" => std::thread::sleep(Duration::from_secs(120)),
        _ => {}
    }
    let tail: Vec<_> = args[3..].iter().map(|s| s.to_string_lossy()).collect();
    let game = json!({"game_id":"fixture", "path":state.join("game")});
    let result = if tail == ["game", "list"] {
        if mode == "registration-changed" {
            json!([])
        } else {
            json!([game])
        }
    } else if tail.first().is_some_and(|first| first == "theme") {
        theme_answer(&tail, &state)
    } else if tail.starts_with(&["fomod".into(), "show".into()]) {
        serde_json::Value::Null
    } else if tail.iter().any(|s| s == "--dry-run") {
        let blocked = mode == "blocked";
        let digest = match dry_run_archive(&args) {
            Some(archive) => blake3_hex(archive)?,
            None => "0".repeat(64),
        };
        json!({"archive_blake3":digest, "status":if blocked {"blocked"} else {"reviewable"},
            "metadata_only":true,
            "operations":[{"source":"plugins/demo.plugin", "destination":"addons/demo.plugin"}],
            "blockers":if blocked {json!([{"code":"BLOCKED","message":"blocked"}])} else {json!([])},
            "review_identity":review_identity(&digest, blocked)})
    } else if tail.iter().any(|s| s == "inspect") {
        json!({"metadata_only":true})
    } else if tail.iter().any(|s| s == "list") {
        if mode == "slow" {
            std::thread::sleep(Duration::from_secs(12));
        }
        json!([{"id":"owned-package", "files":["addons/demo.plugin"]}])
    } else if tail.iter().any(|s| s == "--yes") {
        record_write(&args, &state)?;
        json!({"id":"owned-package"})
    } else {
        json!({})
    };
    println!("{result}");
    Ok(())
}

fn theme_answer(tail: &[std::borrow::Cow<'_, str>], state: &Path) -> serde_json::Value {
    let entry = json!({"id":"night-city","game":"fixture","name":"Night City","theme_api":1,
        "variants":["neon"],"icon":"assets/icon.png",
        "source":{"kind":"official","bucket":"main","label":"main bucket"},"selected":true});
    match tail.get(1).map(std::borrow::Cow::as_ref) {
        Some("list") => json!({"themes":[entry],"diagnostics":[]}),
        Some("resolve") => {
            let root = state.join("theme");
            fs::create_dir_all(root.join("assets")).expect("create the theme fixture");
            json!({"game":"fixture","theme":{"id":"night-city","name":"Night City",
                "source":{"kind":"official","bucket":"main","label":"main bucket"},
                "variant":null,"origin":"official","css":".modn-app{}","variant_css":null,
                "assets_dir":root},"fallback":null,"diagnostics":[]})
        }
        Some("select") => {
            json!({"selected":{"game":"fixture","theme":"night-city","variant":null}})
        }
        Some("reset") => json!({"reset":["fixture"]}),
        Some("register") => {
            json!({"registered":entry,"digest":"blake3:fixture"})
        }
        _ => json!({}),
    }
}

fn progress(args: &[OsString], state: &Path) -> anyhow::Result<()> {
    let scenario = scenario(args);
    let cancel = Arc::new(AtomicBool::new(false));
    let reader = Arc::clone(&cancel);
    thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if line.trim() == "cancel" {
                reader.store(true, Ordering::SeqCst);
            }
        }
    });
    emit(json!({"phase":"resolve"}));
    sleep_if_slow(scenario);
    emit(json!({"phase":"download","package":"fixture-package","bytes":512,"total":1024}));
    sleep_if_slow(scenario);
    emit(json!({"phase":"extract","package":"fixture-package"}));
    sleep_if_slow(scenario);
    emit(json!({"phase":"stage","package":"fixture-package"}));
    if scenario == "refuse" {
        eprintln!("fixture stderr noise that callers must never see");
        emit(json!({"error":"PLAN_BLOCKED","message":"fixture secret refusal text"}));
        std::process::exit(1);
    }
    if scenario == "approval-both" {
        emit(json!({
            "error":"NATIVE_INJECTOR_NOT_ALLOWED",
            "package":"main/fixture/mod",
            "uncovered":{
                "native_injector":true,
                "executables":["tools/native-helper.exe","engine/tools/inject.exe"]
            },
            "flags":["--allow-native-injector","--allow-executable"]
        }));
        std::process::exit(1);
    }
    if scenario == "hang-before-commit" {
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while !cancel.load(Ordering::SeqCst) {
            if std::time::Instant::now() >= deadline {
                emit(json!({"error":"FIXTURE_TIMEOUT","message":"no cancel received"}));
                std::process::exit(2);
            }
            thread::sleep(Duration::from_millis(10));
        }
        exit_cancelled();
    }
    if scenario == "stall-after-cancel" {
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        emit(json!({"error":"FIXTURE_TIMEOUT","message":"the stalled cancel was never killed"}));
        std::process::exit(2);
    }
    if scenario == "exit-after-timeout-cancel" {
        wait_for_cancel(&cancel, Duration::from_secs(30));
        println!(
            "{}",
            json!({"id":"owned-package", "operation_id":"fixture-operation"})
        );
        return Ok(());
    }
    sleep_if_slow(scenario);
    if scenario == "slow" && cancel.load(Ordering::SeqCst) {
        exit_cancelled();
    }
    emit(json!({"phase":"commit","package":"fixture-package"}));
    if scenario == "hang-after-commit" {
        thread::sleep(Duration::from_millis(1500));
        if cancel.load(Ordering::SeqCst) {
            fs::write(state.join("cancel-after-commit"), b"ignored")?;
        }
    }
    record_write(args, state)?;
    if scenario == "overflow-failure-after-commit" {
        let filler = vec![b'x'; 2 * 1024 * 1024];
        io::stdout().write_all(&filler)?;
        io::stdout().flush()?;
        emit(json!({"error":"INSTALL_FAILED","message":"fixture commit failed"}));
        std::process::exit(1);
    }
    emit(json!({"phase":"result","outcome":"succeeded"}));
    if scenario == "oversized-after-commit" {
        let filler = vec![b'x'; 2 * 1024 * 1024];
        io::stdout().write_all(&filler)?;
        io::stdout().flush()?;
        fs::write(state.join("survived-after-output"), b"not killed")?;
        return Ok(());
    }
    if scenario == "malformed-after-commit" {
        io::stdout().write_all(b"{\"id\": \"owned-package\"")?;
        io::stdout().flush()?;
        return Ok(());
    }
    if scenario == "descendant-holds-pipes" {
        spawn_short_pipe_holder(state)?;
    }
    println!(
        "{}",
        json!({"id":"owned-package", "operation_id":"fixture-operation"})
    );
    Ok(())
}

fn fixture_scenario(args: &[OsString]) -> Option<&'static str> {
    let position = args.iter().position(|arg| arg == "--fixture-scenario")?;
    match args.get(position + 1)?.to_str()? {
        "heartbeat" => Some("heartbeat"),
        "silent" => Some("silent"),
        "committed-stall" => Some("committed-stall"),
        "game-launch" => Some("game-launch"),
        "refuse" => Some("refuse"),
        "approval-both" => Some("approval-both"),
        "overflow-failure" => Some("overflow-failure"),
        "overflow-stall-failure" => Some("overflow-stall-failure"),
        _ => None,
    }
}

fn fixture_game(state: &Path) -> anyhow::Result<()> {
    fs::write(state.join("game-started"), b"yes")?;
    for _ in 0..1500 {
        if state.join("game-release").is_file() {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    fs::write(state.join("game-exited"), b"yes")?;
    Ok(())
}

/// Spawn a descendant that inherits the current stdout and stderr handles and
/// holds them open until the test writes `holder-release`.
fn spawn_short_pipe_holder(state: &Path) -> anyhow::Result<()> {
    std::process::Command::new(std::env::current_exe()?)
        .arg("--fixture-hold-pipes")
        .arg(state)
        .spawn()?;
    Ok(())
}

fn hold_pipes(state: &Path) -> anyhow::Result<()> {
    fs::write(state.join("holder-started"), b"yes")?;
    for _ in 0..1000 {
        if state.join("holder-release").is_file() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    fs::write(state.join("holder-exited"), b"yes")?;
    Ok(())
}

/// Spawn a descendant that inherits the current stdout and stderr handles. It
/// holds them open until the test writes `game-release`.
fn spawn_pipe_holder(state: &Path) -> anyhow::Result<()> {
    std::process::Command::new(std::env::current_exe()?)
        .arg("--fixture-grandchild")
        .arg(state)
        .spawn()?;
    Ok(())
}

fn wait_for_cancel(cancel: &AtomicBool, limit: Duration) {
    let deadline = std::time::Instant::now() + limit;
    while !cancel.load(Ordering::SeqCst) {
        if std::time::Instant::now() >= deadline {
            emit(json!({"error":"FIXTURE_TIMEOUT","message":"no cancel received"}));
            std::process::exit(2);
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn registration_scenario(scenario: &str, state: &Path) -> anyhow::Result<()> {
    match scenario {
        "heartbeat" => {
            for _ in 0..10 {
                eprintln!("fixture heartbeat");
                thread::sleep(Duration::from_millis(100));
            }
        }
        "silent" => thread::sleep(Duration::from_millis(1500)),
        "committed-stall" => {
            println!("{}", json!({"game_id": "fixture"}));
            io::stdout().flush()?;
            fs::write(state.join("committed"), b"yes")?;
            thread::sleep(Duration::from_millis(1200));
            fs::write(state.join("survived-after-result"), b"yes")?;
            return Ok(());
        }
        "game-launch" => {
            spawn_pipe_holder(state)?;
        }
        "refuse" => {
            eprintln!(
                "{}",
                json!({"error":"PLAN_BLOCKED","message":"fixture secret refusal text"})
            );
            std::process::exit(1);
        }
        "approval-both" => {
            eprintln!(
                "{}",
                json!({
                    "error":"NATIVE_INJECTOR_NOT_ALLOWED",
                    "package":"main/fixture/mod",
                    "uncovered":{
                        "native_injector":true,
                        "executables":["tools/native-helper.exe","engine/tools/inject.exe"]
                    }
                })
            );
            std::process::exit(1);
        }
        "overflow-failure" => {
            overflow_stdout()?;
            exit_with_output_failure();
        }
        "overflow-stall-failure" => {
            overflow_stdout()?;
            thread::sleep(Duration::from_millis(1500));
            fs::write(state.join("survived-after-output"), b"not killed")?;
            exit_with_output_failure();
        }
        _ => {}
    }
    println!("{}", json!({"game_id": "fixture"}));
    Ok(())
}

fn overflow_stdout() -> anyhow::Result<()> {
    let filler = vec![b'x'; 2 * 1024 * 1024];
    io::stdout().write_all(&filler)?;
    io::stdout().flush()?;
    Ok(())
}

fn exit_with_output_failure() -> ! {
    eprintln!(
        "{}",
        json!({"error":"INSTALL_FAILED","message":"fixture output failure"})
    );
    std::process::exit(1);
}

fn dry_run_archive(args: &[OsString]) -> Option<&Path> {
    let dry_run = args.iter().position(|arg| arg == "--dry-run")?;
    let archive = Path::new(args.get(dry_run.checked_sub(1)?)?);
    let extension = archive.extension()?.to_str()?;
    (archive.is_file()
        && ["zip", "7z"]
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known)))
    .then_some(archive)
}

fn review_identity(digest: &str, blocked: bool) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(digest.as_bytes());
    hasher.update(&[u8::from(blocked)]);
    hasher.finalize().to_hex().to_string()
}

fn blake3_hex(path: &Path) -> anyhow::Result<String> {
    let mut hasher = blake3::Hasher::new();
    hasher.update_reader(fs::File::open(path)?)?;
    Ok(hasher.finalize().to_hex().to_string())
}

fn scenario(args: &[OsString]) -> &'static str {
    let tail = args.get(3..).unwrap_or_default();
    for name in [
        "hang-before-commit",
        "hang-after-commit",
        "stall-after-cancel",
        "oversized-after-commit",
        "malformed-after-commit",
        "overflow-failure-after-commit",
        "approval-both",
        "refuse",
        "slow",
        "exit-after-timeout-cancel",
        "descendant-holds-pipes",
    ] {
        if tail.iter().any(|arg| arg.to_string_lossy().contains(name)) {
            return name;
        }
    }
    "complete"
}

fn sleep_if_slow(scenario: &str) {
    if scenario == "slow" {
        thread::sleep(Duration::from_millis(250));
    }
}

fn exit_cancelled() -> ! {
    emit(json!({"phase":"result","outcome":"cancelled","error":"CANCELLED"}));
    emit(
        json!({"error":"CANCELLED","message":"operation cancelled before the commit point; nothing changed"}),
    );
    std::process::exit(1);
}

fn emit(value: serde_json::Value) {
    eprintln!("{value}");
}

fn record_write(args: &[OsString], state: &Path) -> anyhow::Result<()> {
    fs::write(
        state.join("write.json"),
        serde_json::to_vec(
            &args
                .iter()
                .map(|arg| arg.to_string_lossy())
                .collect::<Vec<_>>(),
        )?,
    )?;
    Ok(())
}
