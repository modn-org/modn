#![allow(
    dead_code,
    reason = "shared fixture exposes helpers for different test modules"
)]
use minisign::KeyPair;
use std::ffi::OsStr;
use std::fs;
use std::io::Cursor;
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use tempfile::TempDir;

/// Whether `path` is the diagnostics log, or one of its rotated files, directly
/// inside `profile`. A failed command may append to it, so a check that a
/// refusal writes no manager state leaves it out.
pub fn is_diagnostics_log(profile: &Path, path: &Path) -> bool {
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        profile.join(path)
    };
    let Some(name) = path.file_name().and_then(OsStr::to_str) else {
        return false;
    };
    let rotated = name
        .strip_prefix("log.")
        .and_then(|rest| rest.strip_suffix(".txt"))
        .is_some_and(|index| index.parse::<u8>().is_ok());
    path.parent() == Some(profile) && (name == "log.txt" || rotated)
}

pub fn modn_binary() -> PathBuf {
    let source = Path::new(env!("CARGO_BIN_EXE_modn"));
    if !cfg!(windows) {
        return source.to_owned();
    }
    static COPY: OnceLock<PathBuf> = OnceLock::new();
    COPY.get_or_init(|| crate_copy(source)).clone()
}

fn crate_copy(source: &Path) -> PathBuf {
    let test_crate = std::env::current_exe().expect("test executable");
    let folder = source
        .parent()
        .expect("binary folder")
        .join("test-binaries")
        .join(test_crate.file_stem().expect("test executable name"));
    let copy = folder.join(source.file_name().expect("binary name"));
    if same_build(source, &copy) {
        return copy;
    }
    fs::create_dir_all(&folder).expect("binary copy folder");
    let staged = folder.join(format!(
        "{}-{}-{:?}.partial",
        source.file_name().expect("binary name").to_string_lossy(),
        std::process::id(),
        std::thread::current().id()
    ));
    fs::copy(source, &staged).expect("copy of the modn binary");
    if let Err(error) = fs::rename(&staged, &copy) {
        let _ = fs::remove_file(&staged);
        assert!(
            same_build(source, &copy),
            "rename of the staged modn binary failed ({error}) and the destination is not the current build"
        );
    }
    copy
}

fn same_build(source: &Path, copy: &Path) -> bool {
    let (Ok(source), Ok(copy)) = (fs::metadata(source), fs::metadata(copy)) else {
        return false;
    };
    source.len() == copy.len() && source.modified().ok() == copy.modified().ok()
}

fn program(binary: &OsStr) -> PathBuf {
    if Path::new(binary) == Path::new(env!("CARGO_BIN_EXE_modn")) {
        modn_binary()
    } else {
        PathBuf::from(binary)
    }
}

fn keypair() -> &'static KeyPair {
    static KEY: OnceLock<KeyPair> = OnceLock::new();
    KEY.get_or_init(|| KeyPair::generate_unencrypted_keypair().expect("fixture signing key"))
}

pub fn test_public_key() -> String {
    keypair()
        .pk
        .to_box()
        .expect("fixture public key")
        .into_string()
}

fn sign(pair: &KeyPair, root: &Path) -> String {
    let statement = modn_core::buckets::catalog_statement(root).expect("fixture catalog statement");
    minisign::sign(
        Some(&pair.pk),
        &pair.sk,
        Cursor::new(statement.as_bytes()),
        Some("main bucket fixture"),
        Some("main bucket fixture signature"),
    )
    .expect("fixture signature")
    .into_string()
}

pub fn write_signature(root: &Path, zip: &Path) {
    fs::write(format!("{}.minisig", zip.display()), sign(keypair(), root))
        .expect("fixture signature file");
}

pub fn write_foreign_signature(root: &Path, zip: &Path) {
    let pair = KeyPair::generate_unencrypted_keypair().expect("foreign fixture signing key");
    fs::write(format!("{}.minisig", zip.display()), sign(&pair, root))
        .expect("fixture signature file");
}

fn copy_tree(source: &Path, target: &Path) {
    fs::create_dir_all(target).expect("bucket directory");
    for entry in fs::read_dir(source).expect("bucket entries") {
        let entry = entry.expect("bucket entry");
        if entry.file_name() == ".git" {
            continue;
        }
        let target = target.join(entry.file_name());
        if entry.file_type().expect("entry type").is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).expect("bucket file");
        }
    }
}

pub fn copy_main_module(source: &Path, target: &Path) {
    copy_tree(source, target);
    let manifest_path = target.join("module.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(&manifest_path).expect("fixture module"))
            .expect("module JSON");
    manifest["api_version"] = serde_json::json!(3);
    fs::write(&manifest_path, serde_json::to_vec(&manifest).expect("JSON"))
        .expect("fixture module");
}

/// The official `main` bucket submodule that every fixture copies from.
pub fn main_bucket_source() -> PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../buckets/main");
    assert!(
        source.join("bucket.json").is_file(),
        "buckets/main submodule is not initialized; run: git submodule update --init buckets/main"
    );
    source
}

pub fn seed(data: &Path) {
    let main = data.join("modn/buckets/main");
    copy_tree(&main_bucket_source(), &main);
}

/// Seed one valid official `main` bucket inside a selected `--state-dir`.
pub fn seed_state(state: &Path) {
    let main = state.join("buckets/main");
    if main.exists() {
        return;
    }
    copy_tree(&main_bucket_source(), &main);
}

/// Seed the official `main` copy and return the profile path for chaining.
pub fn seeded_state(state: &Path) -> PathBuf {
    seed_state(state);
    state.to_path_buf()
}

/// Seed an official `main` bucket with no packages, games or themes.
pub fn seed_state_minimal(state: &Path) {
    let main = state.join("buckets/main");
    if main.exists() {
        return;
    }
    fs::create_dir_all(&main).expect("main bucket directory");
    fs::write(
        main.join("bucket.json"),
        r#"{"schema_version":2,"name":"main","title":"Main"}"#,
    )
    .expect("main bucket metadata");
}

pub struct SeededCommand {
    command: Command,
    _data: TempDir,
}

impl Deref for SeededCommand {
    type Target = Command;
    fn deref(&self) -> &Command {
        &self.command
    }
}

impl DerefMut for SeededCommand {
    fn deref_mut(&mut self) -> &mut Command {
        &mut self.command
    }
}

pub fn command(binary: impl AsRef<OsStr>) -> SeededCommand {
    let data = tempfile::tempdir().expect("data directory");
    seed(data.path());
    let mut command = Command::new(program(binary.as_ref()));
    command
        .env("LOCALAPPDATA", data.path())
        .env("MODN_TEST_MAIN_BUCKET_PUBLIC_KEY", test_public_key());
    SeededCommand {
        command,
        _data: data,
    }
}
