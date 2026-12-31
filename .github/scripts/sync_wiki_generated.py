"""Generate the automation-owned wiki pages and lint a wiki folder.

Two pages come from Rust contract sources and three from ``memory/events/``.
``.github/wiki/manifest.json`` names the pages, the memory records that they
may publish and the text that no page may contain. Every check fails closed.
"""

from pathlib import Path
import argparse
import json
import re
import sys

import wiki_lint

ROOT = Path(__file__).resolve().parents[2]
MANIFEST = Path(".github/wiki/manifest.json")
EVENTS = Path("memory/events")
ERROR_CODES = Path("crates/modn-core/src/error/code.rs")
THEME_HOOKS = Path("crates/modn-core/src/themes/hooks.rs")

PAGES = (
    "Architecture-Decisions.md",
    "Release-History.md",
    "Milestone-Ledger.md",
    "CLI-Error-Codes.md",
    "Theme-API-Hooks.md",
)
DOMAINS = (
    "Buckets & Signing",
    "Game Modules",
    "Transactions & Ownership",
    "Desktop & Themes",
    "Profiles, MCP & CLI",
    "Sources & Seeding",
)
MARKER = "<!-- generated-by: sync_wiki_generated.py -->"

RECORD_ID = re.compile(r"PM-\d{8}-[0-9a-f]{8}")
ANY_RECORD_ID = re.compile(r"\bPM-\d{8}-\w+")
CITATION = r"[\w./-]+(?::\d+(?:-\d+)?)?@[0-9a-f]{7,40}\b"
CITATION_ASIDE = re.compile(rf"\s*\([^()]*{CITATION}[^()]*\)")
CITATION_PIN = re.compile(r"(?<=[\w./-])(?::\d+(?:-\d+)?)?@[0-9a-f]{7,40}\b")
HOOK_FORM_ASIDE = re.compile(r", without (?:the leading `\.`|(?:the )?brackets)")
CODE_SPAN = re.compile(r"(```.*?```|`[^`\n]*`)", re.S)

HOOK_SECTIONS = (
    ("STABLE_CLASSES", "Stable classes", ".{}"),
    ("STABLE_DATA_ATTRIBUTES", "Stable data attributes", "[{}]"),
    ("STABLE_CUSTOM_PROPERTIES", "Stable custom properties", "{}"),
    ("PROTECTED_CLASS_PREFIXES", "Protected class prefixes", ".{}"),
    ("PROTECTED_REGION_ATTRIBUTE", "Protected region attribute", "[{}]"),
    ("PROTECTED_REACHABLE_ATTRIBUTES", "Protected reachable attributes", "[{}]"),
    ("PROTECTED_CONTEXT_CLASSES", "Protected context classes", ".{}"),
)


class SyncError(Exception):
    """A source, the manifest or a page breaks a rule."""


def read_text(path):
    return path.read_bytes().decode("utf-8").replace("\r\n", "\n")


def braced_block(text, header):
    """Return the lines between ``header`` and the closing line at its indent."""
    match = re.search(rf"^([ \t]*){header}[^\n]*\n(.*?)^\1[}}\]]", text, re.M | re.S)
    if not match:
        raise SyncError(f"cannot find `{header}`")
    return match[2]


def documented_variants(block):
    """Return ``{variant: doc text}`` in declaration order."""
    variants, doc = {}, []
    for line in map(str.strip, block.splitlines()):
        variant = re.fullmatch(r"([A-Z]\w*),", line)
        if line.startswith("///"):
            doc.append(line[3:].strip())
        elif variant:
            if not doc:
                raise SyncError(f"ErrorCode::{variant[1]} has no doc comment")
            variants[variant[1]] = " ".join(part for part in doc if part)
            doc = []
        elif line and not line.startswith("#["):
            raise SyncError(f"unexpected line in ErrorCode: {line}")
    return variants


def parse_error_codes(text):
    """Return ``[(code, meaning)]`` in the order of ``ErrorCode::ALL``."""
    variants = documented_variants(braced_block(text, "pub enum ErrorCode"))
    listed = re.findall(r"Self::(\w+)", braced_block(text, r"pub const ALL\b"))
    names_block = braced_block(text, r"pub const fn as_str\b")
    names = re.findall(r'Self::(\w+)\s*=>\s*(?:\{\s*)?"([A-Z][A-Z0-9_]*)"', names_block)
    named = dict(names)
    if len(listed) != len(set(listed)) or len(names) != len(set(named.values())):
        raise SyncError("ErrorCode lists a variant or a code string twice")
    if not set(variants) == set(listed) == set(named):
        odd = (set(variants) | set(listed) | set(named)) - (
            set(variants) & set(listed) & set(named)
        )
        raise SyncError(f"ErrorCode variants, ALL and as_str() differ: {', '.join(sorted(odd))}")
    return [(named[name], variants[name]) for name in listed]


def parse_theme_hooks(text):
    """Return ``{constant: (doc paragraphs, values)}``."""
    pattern = re.compile(
        r'((?:^///[^\n]*\n)+)^pub const (\w+): (?:&\[&str\] = &\[(.*?)\]|&str = ("[^"]*"));',
        re.M | re.S,
    )
    hooks = {}
    for doc, name, array, single in pattern.findall(text):
        lines = [line[3:].strip() for line in doc.splitlines()]
        paragraphs = [p.replace("\n", " ") for p in "\n".join(lines).split("\n\n")]
        source = array or single
        values = re.findall(r'"([^"]+)"', source)
        if re.sub(r'"[^"]+"|[\s,]', "", source) or not values or len(values) != len(set(values)):
            raise SyncError(f"{name} is empty, repeats a value or holds unknown syntax")
        hooks[name] = (paragraphs, values)
    declared = re.findall(r"^pub const (\w+):", text, re.M)
    expected = [name for name, _, _ in HOOK_SECTIONS]
    if sorted(declared) != sorted(expected) or set(hooks) != set(expected):
        raise SyncError(f"theme hook constants changed: found {', '.join(declared)}")
    return hooks


def parse_record(name, text):
    match = re.fullmatch(r"---\n(.*?)\n---\n(.*)", text, re.S)
    if not match:
        raise SyncError(f"{name}: no frontmatter")
    fields = {}
    for line in match[1].splitlines():
        key, separator, value = line.partition(": ")
        if not separator:
            raise SyncError(f"{name}: malformed frontmatter line: {line}")
        fields.setdefault(key, []).append(value.strip())
    for key in ("id", "kind", "title", "created_at"):
        if len(fields.get(key, [])) != 1:
            raise SyncError(f"{name}: needs exactly one `{key}`")
    record = {key: fields[key][0] for key in ("id", "kind", "title", "created_at")}
    record["supersedes"] = fields.get("supersedes", [])
    record["body"] = match[2].strip()
    for record_id in (record["id"], *record["supersedes"]):
        if not RECORD_ID.fullmatch(record_id):
            raise SyncError(f"{name}: invalid record ID {record_id}")
    if not name.endswith(f"-{record['id']}.md"):
        raise SyncError(f"{name}: file name does not match {record['id']}")
    if not re.fullmatch(r"\d{4}-\d{2}-\d{2}T[\d:]+Z", record["created_at"]):
        raise SyncError(f"{name}: invalid created_at {record['created_at']}")
    return record


def load_records(files):
    """Return ``(records by ID, superseded IDs)`` from ``(name, text)`` pairs."""
    records = {}
    for name, text in files:
        record = parse_record(name, text)
        if record["id"] in records:
            raise SyncError(f"{name}: duplicate record ID {record['id']}")
        records[record["id"]] = record
    superseded = {old for record in records.values() for old in record["supersedes"]}
    if superseded - set(records):
        raise SyncError(f"superseded records are missing: {', '.join(sorted(superseded - set(records)))}")
    return records, superseded


def load_manifest(text):
    manifest = json.loads(text)
    keys = {"generated_pages", "architecture_decisions", "release_history",
            "milestone_ledger", "forbidden_patterns"}
    if set(manifest) != keys:
        raise SyncError(f"manifest needs exactly these keys: {', '.join(sorted(keys))}")
    if tuple(manifest["generated_pages"]) != PAGES:
        raise SyncError(f"generated_pages must be: {', '.join(PAGES)}")
    if tuple(manifest["architecture_decisions"]) != DOMAINS:
        raise SyncError(f"architecture_decisions must have these domains: {', '.join(DOMAINS)}")
    if not manifest["forbidden_patterns"]:
        raise SyncError("forbidden_patterns is empty")
    try:
        manifest["forbidden_patterns"] = [re.compile(p) for p in manifest["forbidden_patterns"]]
    except re.error as error:
        raise SyncError(f"invalid forbidden pattern: {error}") from error
    return manifest


def select(records, superseded, ids, section):
    """Return the allowlisted records, oldest first."""
    if not ids or len(ids) != len(set(ids)):
        raise SyncError(f"{section}: the allowlist is empty or repeats an ID")
    for record_id in ids:
        if not RECORD_ID.fullmatch(record_id):
            raise SyncError(f"{section}: invalid record ID {record_id}")
        if record_id not in records:
            raise SyncError(f"{section}: {record_id} is not in {EVENTS.as_posix()}")
        if record_id in superseded:
            new = sorted(r["id"] for r in records.values() if record_id in r["supersedes"])
            raise SyncError(
                f"{section}: {record_id} is superseded by {', '.join(new)}; "
                f"replace or remove it in {MANIFEST.as_posix()}"
            )
    return sorted((records[i] for i in ids), key=lambda r: (r["created_at"], r["id"]))


def outside_code(text, change):
    """Apply ``change`` to the parts of Markdown text that are not code."""
    parts = CODE_SPAN.split(text)
    return "".join(part if i % 2 else change(part) for i, part in enumerate(parts))


def prose(text):
    """Escape HTML and headings so record text renders literally."""
    escaped = outside_code(text, lambda part: part.replace("&", "&amp;").replace("<", "&lt;"))
    return re.sub(r"^(#+\s)", r"\\\1", escaped, flags=re.M)


def cell(text):
    return prose(text).replace("|", "\\|")


def strip_citations(body):
    """Remove `path:line@sha` asides, and the pin of a path inside a sentence."""
    return CITATION_PIN.sub("", CITATION_ASIDE.sub("", body))


def page(title, source, intro, sections):
    note = f"> [!NOTE]\n> Generated from {source}. Do not edit this page: the next sync replaces it."
    return "\n\n".join([MARKER, f"# {title}", note, intro, *sections]) + "\n"


def table(header, rows):
    lines = [f"| {' | '.join(header)} |", f"|{' --- |' * len(header)}"]
    return "\n".join(lines + [f"| {' | '.join(row)} |" for row in rows])


def ledger(title, intro, records):
    rows = [(r["created_at"][:10], f"`{r['id']}`", cell(r["title"])) for r in reversed(records)]
    return page(title, "the project memory records", intro, [table(("Recorded", "Record", "Title"), rows)])


def architecture_page(manifest, records, superseded):
    sections, used = [], set()
    for domain, ids in manifest["architecture_decisions"].items():
        chosen = select(records, superseded, ids, domain)
        if used & set(ids):
            raise SyncError(f"{domain}: repeats {', '.join(sorted(used & set(ids)))}")
        used |= set(ids)
        sections.append(f"## {domain}")
        for record in chosen:
            if record["kind"] not in ("decision", "constraint"):
                raise SyncError(f"{domain}: {record['id']} is a {record['kind']}, not a decision")
            sections += [
                f"### {prose(record['title'])}",
                f"`{record['id']}` · {record['created_at'][:10]}",
                prose(strip_citations(record["body"])),
            ]
    intro = (
        "These are the active architecture decisions of Modn. "
        "Each entry states what was true on its date; later releases can differ in detail."
    )
    return page("Architecture decisions", "the project memory records", intro, sections)


def build_pages(manifest, records, superseded, error_text, hooks_text):
    """Return ``{file name: text}`` for every generated page."""
    codes = [(f"`{code}`", cell(meaning)) for code, meaning in parse_error_codes(error_text)]
    hooks, hook_sections = parse_theme_hooks(hooks_text), []
    for name, heading, form in HOOK_SECTIONS:
        doc, values = hooks[name]
        doc = [prose(HOOK_FORM_ASIDE.sub("", paragraph)) for paragraph in doc]
        hook_sections += [f"## {heading}", *doc]
        hook_sections.append("\n".join(f"- `{form.format(value)}`" for value in values))
    pages = {
        PAGES[0]: architecture_page(manifest, records, superseded),
        PAGES[1]: ledger(
            "Release history",
            "The recorded Modn releases, newest first.",
            select(records, superseded, manifest["release_history"], "release_history"),
        ),
        PAGES[2]: ledger(
            "Milestone ledger",
            "The recorded milestone exit gates and closures, newest first.",
            select(records, superseded, manifest["milestone_ledger"], "milestone_ledger"),
        ),
        PAGES[3]: page(
            "CLI error codes",
            f"`{ERROR_CODES.as_posix()}`",
            "With `--json`, a failed command reports one of these stable codes.",
            [table(("Code", "Meaning"), codes)],
        ),
        PAGES[4]: page(
            "Theme API hooks",
            f"`{THEME_HOOKS.as_posix()}`",
            "Theme CSS may use only these stable hooks. Protected regions have extra limits.",
            hook_sections,
        ),
    }
    problems = []
    for name, text in pages.items():
        problems += scan(name, text, manifest["forbidden_patterns"], superseded)
        unknown = set(ANY_RECORD_ID.findall(text)) - set(records)
        problems += [f"{name}: unknown record {record_id}" for record_id in sorted(unknown)]
    if problems:
        raise SyncError("\n".join(problems))
    return pages


def scan(name, text, patterns, superseded):
    """Return one problem for each line with forbidden text or a superseded ID."""
    found = []
    for pattern in patterns:
        found += [(m.start(), f"forbidden text matches {pattern.pattern}") for m in pattern.finditer(text)]
    for match in ANY_RECORD_ID.finditer(text):
        if match[0] in superseded:
            found.append((match.start(), f"names superseded record {match[0]}"))
    lines = {(text.count("\n", 0, start) + 1, problem) for start, problem in found}
    return [f"{name}:{number}: {problem}" for number, problem in sorted(lines)]


class Repository:
    """The sources that the pages come from."""

    def __init__(self, root):
        self.manifest = load_manifest(read_text(root / MANIFEST))
        self.files = [(p.name, read_text(p)) for p in sorted((root / EVENTS).glob("*.md"))]
        self.records, self.superseded = load_records(self.files)
        self.error_text = read_text(root / ERROR_CODES)
        self.hooks_text = read_text(root / THEME_HOOKS)

    def pages(self, files=None):
        records, superseded = load_records(self.files if files is None else files)
        return build_pages(self.manifest, records, superseded, self.error_text, self.hooks_text)

    def scan(self, name, text):
        return scan(name, text, self.manifest["forbidden_patterns"], self.superseded)


def write_pages(pages, out):
    out.mkdir(parents=True, exist_ok=True)
    for name, text in pages.items():
        (out / name).write_bytes(text.encode("utf-8"))


def main(arguments=None, root=ROOT):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--out", type=Path, metavar="DIR", help="write only the generated pages into DIR")
    mode.add_argument("--check", action="store_true", help="validate every source and write nothing")
    mode.add_argument("--lint-wiki", type=Path, metavar="DIR", help="check every page of a wiki, with the generated pages of this checkout")
    options = parser.parse_args(arguments)
    try:
        repository = Repository(root)
        pages = repository.pages()
        if options.lint_wiki:
            problems = wiki_lint.lint(options.lint_wiki, pages, repository.scan)
            if problems:
                raise SyncError("\n".join(problems))
            print(f"Wiki is clean: {options.lint_wiki}")
            return 0
        if options.check and pages != repository.pages(repository.files[::-1]):
            raise SyncError("the pages depend on the order of the memory files")
        if options.out:
            write_pages(pages, options.out)
    except (SyncError, OSError, UnicodeDecodeError, json.JSONDecodeError) as error:
        print(error, file=sys.stderr)
        return 1
    print(f"{'Checked' if options.check else 'Wrote'} {len(pages)} generated wiki pages.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
