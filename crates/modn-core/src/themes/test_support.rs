use crate::themes::ThemeRegistry;
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) const GAME: &str = "cyberpunk-2077";
pub(crate) const OTHER_GAME: &str = "balatro";

pub(crate) fn write(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent directory");
    }
    fs::write(path, bytes).expect("write file");
}

pub(crate) fn manifest(game: &str, id: &str, name: &str, variants: &[&str]) -> String {
    let variants = variants
        .iter()
        .map(|variant| format!("\"{variant}\""))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        r#"{{"schema_version":1,"id":"{id}","game":"{game}","name":"{name}","theme_api":1,"variants":[{variants}]}}"#
    )
}

pub(crate) const BASE_CSS: &str = ".modn-app {\n  color: #fff;\n}\n";
pub(crate) const VARIANT_CSS: &str = ".modn-app {\n  color: #f0f;\n}\n";
pub(crate) const BROKEN_CSS: &str = ".modn-app {\n  transform: scale(2);\n}\n";

pub(crate) fn theme_dir(root: &Path, game: &str, id: &str) -> PathBuf {
    root.join("themes").join(game).join(id)
}

pub(crate) fn make_theme(
    root: &Path,
    game: &str,
    id: &str,
    name: &str,
    variants: &[&str],
) -> PathBuf {
    make_theme_with_css(root, game, id, name, variants, BASE_CSS)
}

pub(crate) fn make_theme_with_css(
    root: &Path,
    game: &str,
    id: &str,
    name: &str,
    variants: &[&str],
    css: &str,
) -> PathBuf {
    let dir = theme_dir(root, game, id);
    write(
        &dir.join("theme.json"),
        manifest(game, id, name, variants).as_bytes(),
    );
    write(&dir.join("theme.css"), css.as_bytes());
    for variant in variants {
        write(
            &dir.join(format!("theme.{variant}.css")),
            VARIANT_CSS.as_bytes(),
        );
    }
    dir
}

pub(crate) fn register_local(
    temp: &Path,
    game: &str,
    id: &str,
    name: &str,
    variants: &[&str],
) -> ThemeRegistry {
    let source_root = temp.join("sources");
    let source = make_theme_with_css(&source_root, game, id, name, variants, BASE_CSS);
    let registry = ThemeRegistry::new(&temp.join("data"));
    registry
        .register(&source)
        .expect("register the local theme");
    registry
}

#[cfg(unix)]
pub(crate) fn try_symlink_dir(target: &Path, link: &Path) -> bool {
    std::os::unix::fs::symlink(target, link).is_ok()
}

#[cfg(windows)]
pub(crate) fn try_symlink_dir(target: &Path, link: &Path) -> bool {
    std::os::windows::fs::symlink_dir(target, link).is_ok()
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn try_symlink_dir(_target: &Path, _link: &Path) -> bool {
    false
}
