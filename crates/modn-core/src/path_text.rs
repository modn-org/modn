//! Text that names paths, for people.
//!
//! Windows canonical paths use the verbatim form `\\?\C:\...`. Modn stores
//! that form because it is the installation identity; text for people omits
//! the prefix. On other platforms the functions leave text unchanged, because
//! a leading `\\?\` there is part of an ordinary file name.

use std::borrow::Cow;
use std::fmt;
use std::path::Path;

const VERBATIM: &str = r"\\?\";
const VERBATIM_UNC: &str = r"\\?\UNC\";

/// Format `path` without the Windows verbatim prefix.
#[must_use]
pub fn display(path: &Path) -> impl fmt::Display + '_ {
    Display(path)
}

struct Display<'a>(&'a Path);

impl fmt::Display for Display<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&simplify(&self.0.to_string_lossy()))
    }
}

/// Remove every Windows verbatim prefix from text that names paths.
#[must_use]
pub fn simplify(text: &str) -> Cow<'_, str> {
    if !cfg!(windows) || !text.contains(VERBATIM) {
        return Cow::Borrowed(text);
    }
    let mut simplified = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(index) = rest.find(VERBATIM) {
        simplified.push_str(&rest[..index]);
        let path = &rest[index..];
        if let Some(unc) = path.strip_prefix(VERBATIM_UNC) {
            simplified.push_str(r"\\");
            rest = unc;
        } else {
            rest = &path[VERBATIM.len()..];
        }
    }
    simplified.push_str(rest);
    Cow::Owned(simplified)
}

#[cfg(test)]
mod tests {
    use super::{display, simplify};
    use std::path::Path;

    #[cfg(windows)]
    #[test]
    fn verbatim_paths_display_without_the_prefix() {
        for (path, expected) in [
            (
                r"\\?\C:\Program Files (x86)\Steam\steamapps\common\Balatro",
                r"C:\Program Files (x86)\Steam\steamapps\common\Balatro",
            ),
            (r"\\?\UNC\server\share\game", r"\\server\share\game"),
            (r"C:\Games\Balatro", r"C:\Games\Balatro"),
            (r"\\server\share\game", r"\\server\share\game"),
        ] {
            assert_eq!(display(Path::new(path)).to_string(), expected, "{path}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn simplify_rewrites_every_path_in_text() {
        let text = r"cannot move \\?\C:\Games\Balatro\a.lua to \\?\UNC\server\share\b.lua";
        assert_eq!(
            simplify(text),
            r"cannot move C:\Games\Balatro\a.lua to \\server\share\b.lua"
        );
        assert_eq!(simplify("no path here"), "no path here");
    }

    #[cfg(not(windows))]
    #[test]
    fn other_platforms_keep_backslashes_in_file_names() {
        let path = r"\\?\C:\Games\Balatro";
        assert_eq!(display(Path::new(path)).to_string(), path);
        assert_eq!(simplify(path), path);
    }
}
