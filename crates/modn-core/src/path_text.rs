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

/// Remove the Windows verbatim prefixes from text that names paths.
///
/// A prefix inside a Debug-escaped path, such as `"\\\\?\\C:\\Games"`, is left
/// alone: its backslashes are escaped and the text is not a path.
#[must_use]
pub fn simplify(text: &str) -> Cow<'_, str> {
    if !cfg!(windows) || !text.contains(VERBATIM) {
        return Cow::Borrowed(text);
    }
    let bytes = text.as_bytes();
    let mut simplified = String::with_capacity(text.len());
    let mut copied = 0;
    let mut search = 0;
    while let Some(found) = text[search..].find(VERBATIM) {
        let start = search + found;
        if start > 0 && bytes[start - 1] == b'\\' {
            search = start + VERBATIM.len();
            continue;
        }
        simplified.push_str(&text[copied..start]);
        if text[start..].starts_with(VERBATIM_UNC) {
            simplified.push_str(r"\\");
            copied = start + VERBATIM_UNC.len();
        } else {
            copied = start + VERBATIM.len();
        }
        search = copied;
    }
    if copied == 0 {
        return Cow::Borrowed(text);
    }
    simplified.push_str(&text[copied..]);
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
    fn simplify_rewrites_plain_paths_in_text() {
        let text = r"cannot move \\?\C:\Games\Balatro\a.lua to \\?\UNC\server\share\b.lua";
        assert_eq!(
            simplify(text),
            r"cannot move C:\Games\Balatro\a.lua to \\server\share\b.lua"
        );
        assert_eq!(simplify("no path here"), "no path here");
    }

    #[cfg(windows)]
    #[test]
    fn simplify_leaves_debug_escaped_paths_alone() {
        let escaped = r#"installation "\\\\?\\C:\\Games\\X" has no recorded content root"#;
        assert_eq!(simplify(escaped), escaped);
        let mixed = r#"first "\\\\?\\C:\\Games\\X", then \\?\C:\Games\Y"#;
        assert_eq!(
            simplify(mixed),
            r#"first "\\\\?\\C:\\Games\\X", then C:\Games\Y"#
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn other_platforms_keep_backslashes_in_file_names() {
        let path = r"\\?\C:\Games\Balatro";
        assert_eq!(display(Path::new(path)).to_string(), path);
        assert_eq!(simplify(path), path);
    }
}
