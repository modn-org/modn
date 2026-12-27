"""Tests for doc_comments.py.

Run with `python3 .github/scripts/test_doc_comments.py`.
"""

from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
import io
import subprocess
import tempfile
import unittest

import doc_comments


class DocCommentTests(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.root = Path(holder.name).resolve()
        subprocess.run(["git", "init", "-q"], cwd=self.root, check=True)

    def refused(self, **files):
        """Track files, named with `__` for `/`, and return the refused lines."""
        for name, text in files.items():
            path = self.root / (name.replace("__", "/") + ".rs")
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
        subprocess.run(["git", "add", "-A"], cwd=self.root, check=True, capture_output=True)
        return [line.rsplit(": ", 1)[-1] for line in doc_comments.refusals(self.root)]

    def test_docs_on_exported_items_and_their_members_pass(self):
        self.assertEqual(self.refused(src__lib='''//! Crate.
/// Function.
#[must_use]
pub const fn free() {}
/// Struct.
pub struct Thing {
    /// Field.
    pub field: u8,
}
impl<T: Into<u8>> Thing<T> {
    /// Method.
    pub fn method(&self) {}
}
/// Enum.
pub enum Choice {
    /// Variant.
    One {
        /// Member.
        value: u8,
    },
}
/// Trait.
pub trait Behaviour {
    /// Required.
    fn required(&self);
}
/// Re-export.
pub use std::fmt::Debug;
'''), [])

    def test_docs_on_internal_items_are_refused(self):
        self.assertEqual(self.refused(src__lib='''
/// Private.
fn private() {}
/// Crate.
pub(crate) struct Inner {
    /// Inner field.
    pub field: u8,
}
pub struct Outer {
    /// Private field.
    field: u8,
}
impl Outer {
    /// Private method.
    fn hidden(&self) {}
}
impl Clone for Outer {
    /// Trait method.
    fn clone(&self) -> Self { todo!() }
}
'''), ["/// Private.", "/// Crate.", "/// Inner field.", "/// Private field.",
            "/// Private method.", "/// Trait method."])

    def test_a_private_module_exports_only_what_the_crate_names(self):
        self.assertEqual(self.refused(
            src__lib="mod inner;\npub mod open;\npub use inner::Named;\n",
            src__inner='''//! Inner module.
/// Named.
pub struct Named;
/// Unnamed.
pub struct Unnamed;
impl crate::open::Shared {
    /// Method on an exported type.
    pub fn method(&self) {}
}
''',
            src__open="//! Open module.\n/// Shared.\npub struct Shared;\n",
        ), ["//! Inner module.", "/// Unnamed."])

    def test_glob_reexports_and_module_paths_are_followed(self):
        self.assertEqual(self.refused(
            src__lib='mod all;\npub use all::*;\n#[path = "other/place.rs"]\npub mod moved;\n',
            src__all="/// Item.\npub fn item() {}\n",
            src__other__place="//! Moved.\n",
        ), [])

    def test_binaries_and_tests_have_no_public_api_except_clap_help(self):
        self.assertEqual(self.refused(
            src__main='''//! Program.
/// Command line.
#[derive(Debug, clap::Parser)]
struct Options {
    /// Help text.
    #[arg(long)]
    flag: bool,
}
#[derive(Subcommand)]
enum Command {
    /// Subcommand help.
    Run {
        /// Argument help.
        target: String,
    },
}
/// Exported by nobody.
pub fn run() {}
''',
            tests__it="/// A test.\n#[test]\nfn works() {}\n",
        ), ["//! Program.", "/// Exported by nobody.", "/// A test."])

    def test_text_that_only_looks_like_a_doc_comment_passes(self):
        self.assertEqual(self.refused(src__lib='''
// A plain comment.
//// Four slashes.
/* A block. */
/***/
const TEXT: &str = "/// quoted \\" {";
const RAW: &str = r#"
/// raw " {
"#;
const BRACE: char = '{';
const QUOTE: char = '"';
fn lifetime<'a>(value: &'a str) -> &'a str { value }
/// After every trap.
pub fn visible() {}
'''), [])

    def test_block_doc_comments_are_checked_once(self):
        self.assertEqual(
            self.refused(src__lib="/** Block. */\nfn a() {}\n/// One.\n/// Two.\nfn b() {}\n"),
            ["/** Block. */", "/// One."],
        )

    def test_tuple_fields_inline_modules_and_late_derives_are_understood(self):
        self.assertEqual(self.refused(
            src__lib='''
pub struct Pair(
    /// Public field.
    pub u8,
    /// Private field.
    u8,
);
pub mod open {
    //! Open.
    /// Open item.
    pub fn item() {}
    pub mod file;
}
mod closed {
    //! Closed.
    /// Closed item.
    pub struct Hidden {
        /// Closed field.
        pub field: u8,
    }
}
''',
            src__open__file="//! File in an inline module.\n",
            src__main='''
#[derive(Parser)]
#[command(group(a; b))]
/// Help after the derive.
struct Options;
''',
        ), ["/// Private field.", "//! Closed.", "/// Closed item.", "/// Closed field."])

    def test_other_ways_to_document_internal_items_are_refused(self):
        self.assertEqual(self.refused(
            src__lib='''mod inner;
#[doc = "Attribute."]
fn private() {}
#[doc = "Public attribute."]
pub fn public() {}
pub trait Behaviour {
    /// Provided.
    fn provided(&self) {
        /// In a body.
        fn helper() {}
    }
}
''',
            src__inner="mod deep;\npub use deep::Item;\n",
            src__inner__deep="/// Not exported by the crate.\npub struct Item;\n",
        ), ["/// Not exported by the crate.", '#[doc = "Attribute."]', "/// In a body."])

    def test_the_command_reports_and_fails(self):
        self.refused(src__lib="/// Private.\nfn private() {}\n")
        out, err = io.StringIO(), io.StringIO()
        with redirect_stdout(out), redirect_stderr(err):
            self.assertEqual(doc_comments.main(self.root), 1)
        self.assertEqual(out.getvalue(), "src/lib.rs:1: /// Private.\n")
        self.assertIn("1 doc comments", err.getvalue())
        (self.root / "src/lib.rs").write_text("fn private() {}\n", encoding="utf-8")
        with redirect_stdout(io.StringIO()):
            self.assertEqual(doc_comments.main(self.root), 0)


if __name__ == "__main__":
    unittest.main()
