use super::*;
use crate::scan::DetectedMod;
use std::fs::{self, File};
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

const BASE: u64 = 1_700_000_000;

fn write(root: &Path, relative: &str, bytes: &[u8], offset: u64) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().expect("parent")).expect("folders");
    fs::write(&path, bytes).expect("file");
    File::options()
        .write(true)
        .open(&path)
        .expect("open")
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(BASE + offset))
        .expect("mtime");
}

fn entry(relative: &str, managed: bool) -> DetectedMod {
    DetectedMod {
        kind: "file".to_owned(),
        relative_path: PathBuf::from(relative),
        root: ScanRoot::Game,
        managed,
        generated: false,
        package_id: None,
        integrity: None,
    }
}

fn report(game: &Path, mods: Vec<DetectedMod>) -> ScanReport {
    ScanReport {
        incomplete: false,
        scan_issues: Vec::new(),
        game_id: "test-game".to_owned(),
        installation: game.to_path_buf(),
        content_root: None,
        redmod_available: false,
        mods,
        owned_files: Vec::new(),
        framework_signals: Vec::new(),
    }
}

fn paths(cluster: &FileCluster) -> Vec<&str> {
    cluster
        .files
        .iter()
        .map(|file| file.relative_path.as_str())
        .collect()
}

#[test]
fn files_written_together_cluster_across_folders_and_far_times_split() {
    let temp = tempfile::tempdir().expect("temp");
    let game = temp.path();
    write(game, "archive/pc/mod/alpha.archive", b"aaaa", 0);
    write(game, "r6/scripts/alpha/main.reds", b"rr", 30);
    write(game, "archive/pc/mod/beta.archive", b"b", 5_000);
    write(game, "archive/pc/mod/beta.xl", b"bx", 5_060);
    write(game, "archive/pc/mod/managed.archive", b"m", 10);
    fs::create_dir_all(game.join("bin/x64/plugins/empty")).expect("folder");
    let mods = vec![
        entry("archive/pc/mod/alpha.archive", false),
        entry("r6/scripts/alpha/main.reds", false),
        entry("archive/pc/mod/beta.archive", false),
        entry("archive/pc/mod/beta.xl", false),
        entry("archive/pc/mod/managed.archive", true),
        entry("bin/x64/plugins/empty", false),
        entry("archive/pc/mod/vanished.archive", false),
    ];
    let clusters = unmanaged_clusters(&report(game, mods));
    assert_eq!(clusters.len(), 2, "{clusters:#?}");
    assert_eq!(
        paths(&clusters[0]),
        ["archive/pc/mod/alpha.archive", "r6/scripts/alpha/main.reds"]
    );
    assert_eq!(clusters[0].folders, ["archive/pc/mod", "r6/scripts/alpha"]);
    assert_eq!(clusters[0].bytes, 6);
    assert_eq!(
        (clusters[0].first_modified, clusters[0].last_modified),
        (BASE, BASE + 30)
    );
    assert_eq!(
        paths(&clusters[1]),
        ["archive/pc/mod/beta.archive", "archive/pc/mod/beta.xl"]
    );
}

#[test]
fn a_gap_longer_than_the_window_splits_one_folder() {
    let temp = tempfile::tempdir().expect("temp");
    let game = temp.path();
    write(game, "mods/a.txt", b"a", 0);
    write(game, "mods/b.txt", b"b", CLUSTER_WINDOW_SECONDS);
    write(game, "mods/c.txt", b"c", 2 * CLUSTER_WINDOW_SECONDS + 1);
    let mods = ["mods/a.txt", "mods/b.txt", "mods/c.txt"]
        .into_iter()
        .map(|path| entry(path, false))
        .collect();
    let clusters = unmanaged_clusters(&report(game, mods));
    assert_eq!(clusters.len(), 2);
    assert_eq!(paths(&clusters[0]), ["mods/a.txt", "mods/b.txt"]);
    assert_eq!(paths(&clusters[1]), ["mods/c.txt"]);
    assert!(unmanaged_clusters(&report(game, Vec::new())).is_empty());
}
