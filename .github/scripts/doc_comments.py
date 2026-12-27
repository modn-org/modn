"""Refuse Rust doc comments on items that are not public API.

Run with `python3 .github/scripts/doc_comments.py`. A doc comment may stay on
an item that a library crate exports, or on a `clap` argument type, where it is
the help text. Any other reason worth keeping is a plain `//` comment.

The check reads source text and does not expand macros. It does not know items
in `extern` blocks, `macro_rules!` or grouped glob re-exports such as
`pub use crate::{a::*}`. It compares exported names without their paths.
"""

from pathlib import Path
import re
import subprocess
import sys

RAW_STRING = re.compile(r'(?:b|c)?r(#*)"')
CHAR = re.compile(r"'(?:\\(?:x..|u\{[^}]*\}|.)|[^\\'])'", re.S)
ATTRIBUTES = re.compile(r"\s*(?:#\[(?:[^\[\]]|\[[^\[\]]*\])*\]\s*)*")
MODULE = re.compile(
    r"(?P<attrs>(?:#\[[^\]]*\]\s*)*)\b(?P<vis>pub(?:\([^)]*\))?\s+)?mod\s+(?P<name>\w+)\s*;"
)
INLINE_MODULE = re.compile(r"(?:^|\s)(?P<vis>pub(?:\([^)]*\))?\s+)?mod\s+(?P<name>\w+)$")
DOC_ATTRIBUTE = re.compile(r"#(!?)\[\s*doc\s*=")
MODULE_PATH = re.compile(r'#\[path\s*=\s*"([^"]+)"\]')
REEXPORT = re.compile(r"\bpub\s+use\s+([^;]+);")
CLAP = re.compile(r"derive\([^)]*\b(?:Parser|Args|Subcommand|ValueEnum)\b")
TYPE = re.compile(r"\bpub\s+(?:unsafe\s+)?(?:struct|enum|union|trait)\s+(\w+)")
OPEN_TYPE = re.compile(r"\bpub\s+(?:unsafe\s+)?(?:enum|trait)\s")
IMPL = re.compile(r"\bimpl\b\s*(?:<(?:[^<>]|<[^<>]*>)*>)?\s*(?:\w+::)*(\w+)")
ITEM = re.compile(
    r"pub\s+(?:(?:const|async|unsafe|extern)\s+)*"
    r"(?:fn|struct|enum|union|trait|type|const|static|mod)\s+(\w+)"
)


def lex(text):
    """Return the code with comments and literals blanked, and the doc comments."""
    code, docs, index = [], [], 0
    while index < len(text):
        start = index
        if text.startswith("//", index):
            end = text.find("\n", index)
            index = len(text) if end < 0 else end
            comment = text[start:index]
            if comment.startswith("//!"):
                docs.append((start, index, "inner"))
            elif comment.startswith("///") and not comment.startswith("////"):
                docs.append((start, index, "outer"))
        elif text.startswith("/*", index):
            index = block_end(text, index)
            if text.startswith("/*!", start):
                docs.append((start, index, "inner"))
            elif text.startswith("/**", start) and text[start + 3 : start + 4] not in ("*", "/"):
                docs.append((start, index, "outer"))
        elif (raw := RAW_STRING.match(text, index)) and not follows_word(text, index):
            end = text.find('"' + raw[1], raw.end())
            index = len(text) if end < 0 else end + 1 + len(raw[1])
        elif text[index] == '"':
            index += 1
            while index < len(text) and text[index] != '"':
                index += 2 if text[index] == "\\" else 1
            index = min(index + 1, len(text))
        elif char := CHAR.match(text, index):
            index = char.end()
        else:
            code.append(text[index])
            index += 1
            continue
        code.append(re.sub(r"[^\n]", " ", text[start:index]))
    code = "".join(code)
    for attribute in DOC_ATTRIBUTE.finditer(code):
        kind = "inner" if attribute[1] else "outer"
        docs.append((attribute.start(), code.find("]", attribute.end()) + 1, kind))
    return code, sorted(docs)


def follows_word(text, index):
    """Whether the character before `index` belongs to a word."""
    return index > 0 and (text[index - 1].isalnum() or text[index - 1] == "_")


def block_end(text, index):
    """Return the end of the nested block comment that starts at `index`."""
    depth, index = 1, index + 2
    while depth and index < len(text):
        if text.startswith("/*", index):
            depth, index = depth + 1, index + 2
        elif text.startswith("*/", index):
            depth, index = depth - 1, index + 2
        else:
            index += 1
    return index


def joined(text, docs):
    """Merge doc comments of one kind on consecutive lines."""
    merged = []
    for start, end, kind in docs:
        if merged and merged[-1][2] == kind:
            between = text[merged[-1][1] : start]
            if not between.strip() and between.count("\n") == 1:
                merged[-1][1] = end
                continue
        merged.append([start, end, kind])
    return merged


def enclosing(code, offset):
    """Return the headers of the brackets around `offset`, and the open statement."""
    stack, last = [], 0
    for bracket in re.finditer(r"[(){};]", code[:offset]):
        if bracket[0] in "({":
            stack.append((last, code[last : bracket.start()].strip()))
        elif bracket[0] in ")}" and stack:
            opened, _ = stack.pop()
            if bracket[0] == ")":
                last = opened
                continue
        last = bracket.end()
    return [header for _, header in stack], code[last:offset]


def split_modules(headers):
    """Split leading inline modules from headers: names, all public, the rest."""
    names, public = [], True
    for header in headers:
        module = INLINE_MODULE.search(header)
        if not module:
            break
        names.append(module["name"])
        public = public and (module["vis"] or "").strip() == "pub"
    return names, public, headers[len(names) :]


class Library:
    """The public surface of one library crate, read from its source text."""

    def __init__(self, root):
        self.visible, self.exported = {}, set()
        self._walk(root.resolve(), True)

    def _walk(self, source, visible):
        if self.visible.get(source, False) or self.visible.get(source) == visible:
            return
        self.visible[source] = visible
        text = source.read_text(encoding="utf-8")
        code, _ = lex(text)
        reexports = REEXPORT.findall(code)
        if visible:
            self.exported.update(re.findall(r"\w+", " ".join(reexports)))
            self.exported.update(
                item[1]
                for item in TYPE.finditer(code)
                if split_modules(enclosing(code, item.start())[0])[1]
            )
        globs = {path.split("::")[-2].strip() for path in reexports if path.endswith("::*")}
        for module in MODULE.finditer(code):
            declared = (module["vis"] or "").strip() == "pub" or module["name"] in globs
            inline, open_modules, _ = split_modules(enclosing(code, module.start("name"))[0])
            public = visible and declared and open_modules
            attributes = text[module.start("attrs") : module.end("attrs")]
            for file in module_files(source, inline, module["name"], attributes):
                if file.is_file():
                    self._walk(file.resolve(), public)



def module_files(source, inline, name, attributes):
    """Return the files that a `mod name;` declaration can load."""
    path = MODULE_PATH.search(attributes)
    if path and not inline:
        return [source.parent / path[1]]
    base = source.parent
    if source.name not in ("lib.rs", "mod.rs"):
        base = base / source.stem
    base = base.joinpath(*inline)
    if path:
        return [base / path[1]]
    return [base / f"{name}.rs", base / name / "mod.rs"]


def is_public(library, source, headers, item):
    """Whether one documented item belongs to the exported API."""
    if library is None:
        return False
    _, open_modules, headers = split_modules(headers)
    visible = library.visible[source] and open_modules
    if not headers:
        named = ITEM.match(item)
        if named:
            return visible or named[1] in library.exported
        return visible and bool(re.match(r"pub\s+use\b", item))
    if OPEN_TYPE.search(headers[0]):
        owner = TYPE.search(headers[0])
        in_body = re.search(r"\btrait\s", headers[0]) and len(headers) > 1
        return not in_body and (visible or owner[1] in library.exported)
    if not re.match(r"pub\s", item):
        return False
    owner = TYPE.search(headers[-1])
    if not owner and not re.search(r"\bfor\s", headers[-1]):
        owner = IMPL.search(headers[-1])
    return bool(owner) and (visible or owner[1] in library.exported)


def check(source, library):
    """Return the line and text of each doc comment that is not public API."""
    text = source.read_text(encoding="utf-8")
    code, docs = lex(text)
    resolved, refused = source.resolve(), []
    for start, end, kind in joined(text, docs):
        headers, statement = enclosing(code, start)
        if kind == "inner":
            _, open_modules, inside = split_modules(headers)
            allowed = library is not None and library.visible[resolved]
            allowed = allowed and open_modules and not inside
        else:
            attributes = ATTRIBUTES.match(code, end)
            allowed = (
                any(CLAP.search(owner) for owner in [statement, attributes[0], *headers[-2:]])
                or is_public(library, resolved, headers, code[attributes.end() :][:200])
            )
        if not allowed:
            line = text.count("\n", 0, start) + 1
            refused.append((line, text[start:end].splitlines()[0].strip()))
    return refused


def refusals(root):
    """Return every refused doc comment of the tracked Rust files."""
    listed = subprocess.run(
        ["git", "ls-files", "-z", "*.rs"],
        cwd=root, check=True, capture_output=True, encoding="utf-8",
    ).stdout.split("\0")
    files = [root / name for name in listed if name and (root / name).is_file()]
    libraries = [Library(file) for file in files if file.parts[-2:] == ("src", "lib.rs")]
    found = []
    for file in files:
        owner = next((lib for lib in libraries if file.resolve() in lib.visible), None)
        name = file.relative_to(root).as_posix()
        found += [f"{name}:{line}: {text}" for line, text in check(file, owner)]
    return found


def main(root=Path(__file__).resolve().parents[2]):
    """Print each refused comment and return the exit status."""
    found = refusals(root)
    if not found:
        print("Every Rust doc comment documents public API or CLI help.")
        return 0
    print("\n".join(found))
    print(
        f"{len(found)} doc comments are on items that no library exports. Delete each one. "
        "If it records behaviour that another system forces, make it a `//` comment. "
        "If a library does export the item, fix this check instead.",
        file=sys.stderr,
    )
    return 1


if __name__ == "__main__":
    sys.exit(main())
