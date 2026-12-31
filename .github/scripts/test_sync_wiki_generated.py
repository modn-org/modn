"""Tests for sync_wiki_generated.py and wiki_lint.py.

Run with `python3 .github/scripts/test_sync_wiki_generated.py`.
"""

from contextlib import redirect_stderr, redirect_stdout
from fnmatch import fnmatchcase
from pathlib import Path
import io
import json
import re
import tempfile
import unittest
from unittest import mock

import sync_wiki_generated as sync

ERROR_CODES = '''//! Codes.
#[derive(Debug)]
pub enum ErrorCode {
    /// A write needs `--yes` | a prompt.
    ApprovalRequired,
    /// The first line
    /// and the second.
    IoError,
}

impl ErrorCode {
    /// Every code.
    pub const ALL: &'static [Self] = &[
        Self::IoError,
        Self::ApprovalRequired,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ApprovalRequired => "APPROVAL_REQUIRED",
            Self::IoError => {
                "IO_ERROR"
            }
        }
    }
}
'''
HOOKS = '''/// Stable classes, without the leading `.`.
pub const STABLE_CLASSES: &[&str] = &[
    "modn-app",
    "modn-card",
];

/// Stable attributes.
///
/// A second paragraph.
pub const STABLE_DATA_ATTRIBUTES: &[&str] = &["data-busy"];

/// Stable properties.
pub const STABLE_CUSTOM_PROPERTIES: &[&str] = &["--modn-space-m"];

/// Protected prefixes.
pub const PROTECTED_CLASS_PREFIXES: &[&str] = &["modn-review"];

/// The region attribute.
pub const PROTECTED_REGION_ATTRIBUTE: &str = "data-modn-protected";

/// Reachable attributes.
pub const PROTECTED_REACHABLE_ATTRIBUTES: &[&str] = &["data-code"];

/// Context classes.
pub const PROTECTED_CONTEXT_CLASSES: &[&str] = &["modn-prompt"];

pub fn is_stable_class(name: &str) -> bool {
    STABLE_CLASSES.contains(&name)
}
'''
OLD, NEW = "PM-20260101-00000001", "PM-20260102-00000002"
RELEASE, MILESTONE = "PM-20260103-00000003", "PM-20260104-00000004"
DECISIONS = [f"PM-20260201-0000001{n}" for n in range(6)]
GENERATED_LINKS = " ".join(f"[[{name[:-3]}]]" for name in sync.PAGES)
WORKFLOW = sync.ROOT / ".github/workflows/wiki-sync.yml"


def record(record_id, title="Title", body="Body.", kind="decision", supersedes=None):
    day = f"{record_id[3:7]}-{record_id[7:9]}-{record_id[9:11]}"
    lines = [f"id: {record_id}", f"kind: {kind}", f"title: {title}", f"created_at: {day}T10:00:00Z",
             "source: https://example.com"]
    if supersedes:
        lines.append(f"supersedes: {supersedes}")
    return "---\n" + "\n".join(lines) + f"\n---\n\n{body}\n"


class SyncCase(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name) / "repo"
        self.out = Path(folder.name) / "out"
        self.manifest = {
            "generated_pages": list(sync.PAGES),
            "architecture_decisions": {
                domain: [DECISIONS[i]] for i, domain in enumerate(sync.DOMAINS)
            },
            "release_history": [RELEASE],
            "milestone_ledger": [MILESTONE],
            "forbidden_patterns": [
                r"(?i)\b[a-z]:[\\/]+users[\\/]", r"(?i)\b(?:runs?|jobs?)(?:[ _-]ids?)?\W{1,3}\d{9,}", "MINISIGN_SECRET_KEY",
            ],
        }
        self.write(sync.ERROR_CODES, ERROR_CODES)
        self.write(sync.THEME_HOOKS, HOOKS)
        self.add(OLD)
        self.add(NEW, supersedes=OLD)
        self.add(RELEASE, title="Modn v1.0.0 | shipped", body="RELEASE-BODY", kind="finding")
        self.add(MILESTONE, title="Milestone 1 closed", body="LEDGER-BODY", kind="finding")
        for number, record_id in enumerate(DECISIONS):
            self.add(record_id, title=f"Decision {number}")

    def write(self, path, text):
        target = self.root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(text.encode("utf-8"))

    def add(self, record_id, **fields):
        self.write(sync.EVENTS / f"20260101T100000Z-{record_id}.md", record(record_id, **fields))

    def run_main(self, *arguments):
        self.write(sync.MANIFEST, json.dumps(self.manifest))
        stdout, stderr = io.StringIO(), io.StringIO()
        with redirect_stdout(stdout), redirect_stderr(stderr):
            code = sync.main([str(a) for a in arguments], root=self.root)
        return code, stderr.getvalue()

    def pages(self):
        code, stderr = self.run_main("--out", self.out)
        self.assertEqual(code, 0, stderr)
        return {name: (self.out / name).read_bytes().decode("utf-8") for name in sync.PAGES}

    def assert_refused(self, message):
        code, stderr = self.run_main("--check")
        self.assertEqual(code, 1)
        self.assertIn(message, stderr)


class ContractTests(SyncCase):
    def test_error_codes_follow_the_order_of_all(self):
        page = self.pages()["CLI-Error-Codes.md"]
        rows = [line for line in page.splitlines() if line.startswith("| `")]
        self.assertEqual(rows, [
            "| `IO_ERROR` | The first line and the second. |",
            "| `APPROVAL_REQUIRED` | A write needs `--yes` \\| a prompt. |",
        ])

    def test_error_code_sets_must_agree(self):
        for old, new, message in (
            ("        Self::IoError,\n", "", "IoError"),
            ('"APPROVAL_REQUIRED"', '"IO_ERROR"', "twice"),
            ("    /// A write needs `--yes` | a prompt.\n", "", "no doc comment"),
            ("        Self::IoError,\n", "        Self::IoError,\n        Self::IoError,\n", "twice"),
            ("    IoError,\n}", "    IoError,\n    /// New.\n    New,\n}", "differ: New"),
            ("    IoError,\n}", "    IoError(u8),\n}", "unexpected line"),
        ):
            with self.subTest(message):
                self.write(sync.ERROR_CODES, ERROR_CODES.replace(old, new, 1))
                self.assert_refused(message)

    def test_theme_hooks_list_every_constant(self):
        page = self.pages()["Theme-API-Hooks.md"]
        for value in ("`.modn-app`", "`.modn-card`", "`[data-busy]`", "`--modn-space-m`",
                      "`.modn-review`", "`[data-modn-protected]`", "`[data-code]`", "`.modn-prompt`"):
            self.assertIn(f"- {value}\n", page)
        self.assertIn("\nStable classes.\n", page)
        self.assertIn("\nA second paragraph.\n", page)

    def test_a_changed_hook_constant_fails(self):
        for old, new, message in (
            ("STABLE_CLASSES:", "RENAMED:", "constants changed"),
            ("pub fn", '/// New.\npub const EXTRA: &[&str] = &["x"];\n\npub fn', "constants changed"),
            ('    "modn-card",\n', '    "modn-app",\n', "repeats a value"),
            ('&["data-busy"]', "&[OTHER]", "unknown syntax"),
        ):
            with self.subTest(new):
                self.write(sync.THEME_HOOKS, HOOKS.replace(old, new, 1))
                self.assert_refused(message)


class MemoryTests(SyncCase):
    def test_ledgers_hold_metadata_only(self):
        pages = self.pages()
        self.assertIn(f"| 2026-01-03 | `{RELEASE}` | Modn v1.0.0 \\| shipped |", pages["Release-History.md"])
        self.assertIn(f"| 2026-01-04 | `{MILESTONE}` | Milestone 1 closed |", pages["Milestone-Ledger.md"])
        self.assertNotIn("BODY", "".join(pages.values()))

    def test_ledgers_and_decisions_have_a_fixed_order(self):
        self.manifest["release_history"] = [RELEASE, MILESTONE, NEW]
        self.manifest["architecture_decisions"]["Game Modules"] = [DECISIONS[1], NEW]
        pages = self.pages()
        rows = re.findall(r"^\| 2026-\d\d-\d\d \| `([^`]+)`", pages["Release-History.md"], re.M)
        self.assertEqual(rows, [MILESTONE, RELEASE, NEW])
        page = pages["Architecture-Decisions.md"]
        self.assertLess(page.index(f"`{NEW}`"), page.index(f"`{DECISIONS[1]}`"))

    def test_check_compares_two_input_orders(self):
        built = iter([{"a": "1"}, {"a": "2"}])
        with mock.patch.object(sync, "build_pages", lambda *_: next(built)):
            self.assert_refused("depend on the order")

    def test_an_allowlist_cannot_repeat_a_record(self):
        self.manifest["release_history"] = [RELEASE, RELEASE]
        self.assert_refused("repeats an ID")

    def test_allowlists_fail_closed(self):
        for record_id, message in (
            (OLD, f"superseded by {NEW}"),
            ("PM-20260101-0000ffff", "is not in memory/events"),
            ("PM-20260101-v080rel0", "invalid record ID"),
        ):
            for section in ("release_history", "milestone_ledger"):
                with self.subTest(record_id, section=section):
                    kept, self.manifest[section] = self.manifest[section], [record_id]
                    self.assert_refused(message)
                    self.manifest[section] = kept

    def test_architecture_takes_decisions_once(self):
        self.manifest["architecture_decisions"]["Game Modules"] = [RELEASE]
        self.assert_refused("is a finding, not a decision")
        self.manifest["architecture_decisions"]["Game Modules"] = [DECISIONS[0]]
        self.assert_refused(f"repeats {DECISIONS[0]}")

    def test_invalid_stores_fail(self):
        name = sync.EVENTS / "20260101T100000Z-PM-20260101-v080rel0.md"
        for text, message in (
            (record("PM-20260101-v080rel0"), "invalid record ID"),
            (record(NEW), "file name does not match"),
            ("no frontmatter", "no frontmatter"),
            (record(NEW).replace("kind: decision\n", ""), "exactly one `kind`"),
            (record(NEW).replace("title: Title", "title: A\ntitle: B"), "exactly one `title`"),
        ):
            with self.subTest(message):
                self.write(name, text)
                self.assert_refused(message)
        (self.root / name).unlink()
        self.write(sync.EVENTS / f"copy-{NEW}.md", record(NEW))
        self.assert_refused("duplicate record ID")
        (self.root / sync.EVENTS / f"copy-{NEW}.md").unlink()
        self.write(sync.EVENTS / f"x-{NEW}.md", record(NEW).replace("T10:00:00Z", ""))
        self.assert_refused("invalid created_at")
        (self.root / sync.EVENTS / f"x-{NEW}.md").unlink()
        self.add(NEW, supersedes="PM-20260101-0000ffff")
        self.assert_refused("superseded records are missing")

    def test_manifest_shape_is_strict(self):
        for key, value, message in (
            ("generated_pages", ["Home.md"], "generated_pages must be"),
            ("architecture_decisions", {}, "must have these domains"),
            ("release_history", [], "empty"),
            ("forbidden_patterns", [], "forbidden_patterns is empty"),
            ("forbidden_patterns", ["("], "invalid forbidden pattern"),
            ("extra", 1, "exactly these keys"),
        ):
            with self.subTest(key, value=value):
                before = dict(self.manifest)
                self.manifest[key] = value
                self.assert_refused(message)
                self.manifest = before

    def test_bodies_lose_citations_and_keep_literal_text(self):
        self.add(DECISIONS[0], title="Use <game> `<id>`", body=(
            "Core plans (crates/a/plan.rs:77@e561b88). See `src/b.rs:9@3e5e697`.\n"
            "Run mods/<game> & `mods/<mod>`.\n# Not a heading"
        ))
        page = self.pages()["Architecture-Decisions.md"]
        self.assertIn("### Use &lt;game> `<id>`\n", page)
        self.assertIn(
            "Core plans. See `src/b.rs`.\nRun mods/&lt;game> &amp; `mods/<mod>`.\n\\# Not a heading\n", page
        )

    def test_forbidden_text_fails(self):
        for body, message in (
            (r"In C:\Users\me\x.", "forbidden text"),
            (r'"c:\\users\\me\\x"', "forbidden text"),
            ("Actions run `49699936409`.", "forbidden text"),
            ("See actions/runs/49699936409.", "forbidden text"),
            ("Actions run IDs 49699936409.", "forbidden text"),
            ("job run_id=49699936409", "forbidden text"),
            ("From run\n49699936409.", "Decisions.md:16: forbidden text"),
            ("Set MINISIGN_SECRET_KEY.", "forbidden text"),
            (f"Replaces {OLD}.", f"names superseded record {OLD}"),
            ("See PM-20260101-0000ffff.", "unknown record"),
        ):
            with self.subTest(body):
                self.add(DECISIONS[0], body=body)
                self.assert_refused(message)
                self.assertEqual(self.run_main("--out", self.out)[0], 1)
                self.assertFalse(self.out.exists())


class OutputTests(SyncCase):
    def test_out_is_deterministic_and_leaves_other_pages(self):
        self.out.mkdir()
        (self.out / "Home.md").write_bytes(b"human\r\n")
        first = self.pages()
        for path in [*(self.root / sync.EVENTS).iterdir(), self.root / sync.ERROR_CODES,
                     self.root / sync.THEME_HOOKS]:
            path.write_bytes(path.read_bytes().replace(b"\n", b"\r\n"))
        self.assertEqual(self.pages(), first)
        self.assertEqual((self.out / "Home.md").read_bytes(), b"human\r\n")
        self.assertEqual({p.name for p in self.out.iterdir()}, {"Home.md", *sync.PAGES})
        for text in first.values():
            self.assertNotIn("\r", text)
            self.assertTrue(text.startswith(sync.MARKER))
            self.assertIn("> [!NOTE]", text)

    def test_check_writes_nothing(self):
        self.write(sync.MANIFEST, json.dumps(self.manifest))
        before = sorted(self.root.rglob("*"))
        self.assertEqual(self.run_main("--check"), (0, ""))
        self.assertEqual(sorted(self.root.rglob("*")), before)

    def test_the_repository_sources_pass(self):
        with redirect_stdout(io.StringIO()):
            self.assertEqual(sync.main(["--out", str(self.out)]), 0)
        text = "".join((self.out / name).read_text(encoding="utf-8") for name in sync.PAGES)
        self.assertIsNone(re.search(r"C:\\Users\\|MINISIGN_|@[0-9a-f]{7,40}\b", text))


class LintTests(SyncCase):
    def lint(self, **pages):
        wiki = self.out
        wiki.mkdir(exist_ok=True)
        files = {"Home": "[[Getting Started]]", "_Sidebar": "[[Home]]", "Getting_Started": "# Setup"}
        files.update(pages)
        entry = "Home" if files["_Sidebar"] is None else "_Sidebar"
        files[entry] += f"\n\n{GENERATED_LINKS}"
        for old in wiki.rglob("*.md"):
            old.unlink()
        for name, text in files.items():
            if text is not None:
                path = wiki / f"{name.replace('Getting_', 'Getting-')}.md"
                path.parent.mkdir(exist_ok=True)
                path.write_text(text, encoding="utf-8")
        return self.run_main("--lint-wiki", wiki)

    def test_a_valid_wiki_passes(self):
        code, stderr = self.lint(
            Home=(
                "[[Install it|Getting Started]] [a](Getting-Started#first-run-1) [top](#home)\n"
                "[web](https://example.com/../x) ![art](art.png)\n\n# Home\n\n"
                "[^1]: A note\n\n\\[x](Missing)\n\n<!-- [[Hidden]] -->\n\n    [[Indented]]\n\n"
                "[u](https://github.com/modn-org/modn/wiki/Getting-Started#own) [e](#caf%C3%A9)\n"
                "[s](#some-words) [[art.png|alt=Art]]\n[i](#__init__-file) [n](#a--b) [l](https://github.com/modn-org/modn/wiki/_history)\n\n"
                "## `__init__` file\n\n## A &amp; B\n\n## Café\n\n## _Some_ words\n\n"
                "`[[Code]]` ``[x](Missing)``\n\n```md\n[[Fenced]]\n[x](../up)\n```\n\n[r]: Getting-Started\n"
            ),
            Getting_Started="# First run\n\nFirst run\n---\n\n<a id=\"own\"></a>\n\n[[Deep]]",
            Deep="Reached through another page.",
        )
        self.assertIn("broken link: art.png", stderr)
        (self.out / "art.png").write_bytes(b"png")
        self.assertEqual(self.run_main("--lint-wiki", self.out), (0, ""))

    def test_each_defect_is_reported(self):
        for pages, message in (
            ({"Home": None, "_Sidebar": "[[Getting Started]]"}, "Home.md: missing"),
            ({"_Sidebar": None}, "_Sidebar.md: missing"),
            ({"Orphan": "x"}, "Orphan.md: not reachable"),
            ({"Orphan": "[[Orphan]]"}, "Orphan.md: not reachable"),
            ({"_Footer": "[[Nowhere]]"}, "_Footer.md: broken link: Nowhere"),
            ({"_Footer": "[a](Nowhere)"}, "broken link: Nowhere"),
            ({"_Footer": "[a](Getting-Started.md)"}, "broken link: Getting-Started.md"),
            ({"_Footer": "[a](Getting-Started#gone)"}, "missing anchor: Getting-Started#gone"),
            ({"_Footer": "[a](#gone)"}, "missing anchor: #gone"),
            ({"_Footer": "[a](../README.md)"}, "link leaves the wiki"),
            ({"_Footer": "[a](%2e%2e/README.md)"}, "link leaves the wiki"),
            ({"_Footer": "[a]: Nowhere"}, "broken link: Nowhere"),
            ({"_Footer": '<a href="Nowhere">x</a>'}, "broken link: Nowhere"),
            ({"_Footer": '<img src="gone.png">'}, "broken link: gone.png"),
            ({"_Footer": "[a](https://github.com/modn-org/modn/wiki/Nowhere)"}, "broken link: Nowhere"),
            ({"_Footer": "- item\n\n    [[Nowhere]]"}, "broken link: Nowhere"),
            ({"_Footer": "[a](https://github.com/modn-org/modn/wiki#gone)"}, "missing anchor: Home#gone"),
            ({"_Footer": "\\\\[a](Nowhere)"}, "broken link: Nowhere"),
            ({"_Footer": "[a](/Home)"}, "link leaves the wiki"),
            ({"sub/Home": "x"}, "page name also used by"),
            ({"_Footer": "```\nC:\\Users\\me\n```"}, "_Footer.md:2: forbidden text"),
            ({"_Footer": f"See {OLD}."}, "names superseded record"),
        ):
            with self.subTest(message, pages=pages):
                code, stderr = self.lint(**pages)
                self.assertEqual(code, 1)
                self.assertIn(message, stderr)

    def test_the_generated_pages_lint(self):
        self.pages()
        (self.out / "Home.md").write_text(GENERATED_LINKS, encoding="utf-8")
        (self.out / "_Sidebar.md").write_text("[[Home]]", encoding="utf-8")
        self.assertEqual(self.run_main("--lint-wiki", self.out), (0, ""))

    def test_a_stale_generated_page_does_not_fail_a_wiki(self):
        stale = {"Architecture-Decisions": f"### Old\n\n`{OLD}` [[Nowhere]]"}
        link = "[a](Architecture-Decisions#game-modules)"
        self.assertEqual(self.lint(Getting_Started=link, **stale), (0, ""))
        self.assertIn(OLD, (self.out / "Architecture-Decisions.md").read_text(encoding="utf-8"))
        code, stderr = self.lint(Getting_Started="[a](Architecture-Decisions#old)", **stale)
        self.assertEqual(code, 1)
        self.assertIn("missing anchor: Architecture-Decisions#old", stderr)


class WorkflowTests(unittest.TestCase):
    def test_a_merge_that_changes_an_input_starts_the_sync(self):
        push = re.search(r"^  push:\n((?:    .*\n)+)", sync.read_text(WORKFLOW), re.M)
        self.assertIsNotNone(push)
        self.assertIn("    branches: [main]\n", push[1])
        filters = re.findall(r"^      - (\S+)$", push[1], re.M)
        with mock.patch.object(sync, "read_text", wraps=sync.read_text) as read:
            sync.Repository(sync.ROOT).pages()
        sources = {call.args[0].relative_to(sync.ROOT).as_posix() for call in read.call_args_list}
        self.assertGreater(len(sources), 3)
        run = re.findall(r"python3 (\.github/scripts/(?!test_)\S+\.py)", sync.read_text(WORKFLOW))
        needed = sources | set(run) | {
            WORKFLOW.relative_to(sync.ROOT).as_posix(),
            Path(sync.wiki_lint.__file__).relative_to(sync.ROOT).as_posix(),
        }
        for path in needed:
            self.assertTrue(any(fnmatchcase(path, name) for name in filters), path)
        for name in filters:
            self.assertTrue(any(fnmatchcase(path, name) for path in needed), name)

    def test_a_sync_uses_the_tip_and_a_dry_run_cancels_no_sync(self):
        workflow = sync.read_text(WORKFLOW)
        self.assertIn("          ref: ${{ github.ref }}\n", workflow)
        dry = "inputs.dry_run || github.ref != 'refs/heads/main'"
        self.assertIn(f"  group: wiki-sync${{{{ ({dry}) && '-dry-run' || '' }}}}\n", workflow)
        self.assertIn(f"DRY_RUN: ${{{{ {dry} }}}}\n", workflow)


if __name__ == "__main__":
    unittest.main()
