use crate::state::{RootKind, Store};
use anyhow::Result;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

// Wine prefers its own copy of these libraries to a file beside the game.
const PROXY_LIBRARIES: &[&str] = &[
    "d3d10",
    "d3d11",
    "d3d12",
    "d3d9",
    "dinput8",
    "dsound",
    "dwmapi",
    "dxgi",
    "version",
    "winhttp",
    "wininet",
    "winmm",
    "xinput1_3",
    "xinput1_4",
    "xinput9_1_0",
];

pub(super) fn override_warning(store: &Store, installation: &Path) -> Result<Option<String>> {
    let packages = store.installed(installation)?;
    let libraries: BTreeSet<String> = packages
        .iter()
        .flat_map(|package| &package.files)
        .filter(|file| file.root == RootKind::Game.label())
        .filter_map(|file| proxy_library(installation, &file.destination))
        .collect();
    if libraries.is_empty() {
        return Ok(None);
    }
    let overrides = libraries.into_iter().collect::<Vec<_>>().join(",");
    Ok(Some(format!(
        "LAUNCH_WINE_DLL_OVERRIDE: Proton ignores the installed {overrides} DLL unless you set the Steam launch options of the game to: WINEDLLOVERRIDES=\"{overrides}=n,b\" %command%"
    )))
}

fn proxy_library(installation: &Path, destination: &str) -> Option<String> {
    let path = installation.join(destination);
    let has_extension = |path: &Path, wanted: &str| {
        path.extension()
            .and_then(std::ffi::OsStr::to_str)
            .is_some_and(|extension| extension.eq_ignore_ascii_case(wanted))
    };
    let name = path.file_stem()?.to_str()?.to_ascii_lowercase();
    if !has_extension(&path, "dll") || !PROXY_LIBRARIES.contains(&name.as_str()) || !path.is_file()
    {
        return None;
    }
    fs::read_dir(path.parent()?)
        .ok()?
        .flatten()
        .any(|entry| has_extension(&entry.path(), "exe"))
        .then_some(name)
}

#[cfg(test)]
#[path = "wine_tests.rs"]
mod tests;
