"""Check the links, reachability and content of a GitHub wiki folder.

``sync_wiki_generated.py --lint-wiki DIR`` runs these checks.
"""

from collections import Counter, deque
from pathlib import Path
import html
import re
import urllib.parse

ENTRY_PAGES = ("Home.md", "_Sidebar.md")
FENCE = re.compile(r"^\s*(?:>\s*)*(?:[-*+]\s+|\d+[.)]\s+)?(`{3,}|~{3,})(.*)$")
HTML_COMMENT = re.compile(r"<!--.*?-->", re.S)
INLINE_CODE = re.compile(r"(?<!`)(`+)(?!`)((?:(?!\n\s*\n).)+?)(?<!`)\1(?!`)", re.S)
WIKI_LINK = re.compile(r"\[\[([^\[\]\n]+)\]\]")
INLINE_LINK = re.compile(r"\]\(\s*(?:<([^<>\n]*)>|([^\s()]*(?:\([^\s()]*\)[^\s()]*)*))")
REFERENCE_LINK = re.compile(r"^ {0,3}\[(?!\^)[^\]\n]+\]:\s*<?([^\s>]+)>?", re.M)
ATX_HEADING = re.compile(r"^ {0,3}#{1,6}[ \t]+(.*?)(?:[ \t]+#+)?[ \t]*$")
SETEXT_UNDERLINE = re.compile(r"^ {0,3}(?:=+|-{2,})\s*$")
HTML_ANCHOR = re.compile(r"<[a-z]\w*\b[^>]*?\b(?:id|name)=[\"']([^\"']+)[\"']", re.I)
HTML_LINK = re.compile(r"<(?:a|img)\b[^>]*?\s(?:href|src)=[\"']([^\"']+)[\"']", re.I)
ESCAPED = re.compile(r"\\\\|\\\[[^\]\n]*\]|\\[\[\]()!]")
LIST_ITEM = re.compile(r"^\s*(?:[-*+]|\d+[.)])\s")
OWN_URL = re.compile(r"^https?://github\.com/modn-org/modn/wiki(?:/|(?=#)|$)", re.I)
SCHEME = re.compile(r"^(?:[a-z][a-z0-9+.-]*:|//)", re.I)


def strip_fences(text):
    """Return the text with fenced code blocks and HTML comments blanked."""
    kept, fence = [], None
    for line in text.splitlines():
        match = FENCE.match(line)
        if fence:
            if match and match[1][0] == fence[0] and len(match[1]) >= len(fence):
                if not match[2].strip():
                    fence = None
            kept.append("")
        elif match and not (match[1][0] == "`" and "`" in match[2]):
            fence = match[1]
            kept.append("")
        else:
            kept.append(line)
    return HTML_COMMENT.sub("", "\n".join(kept))


def strip_indented_code(text):
    """Return the text with indented code blocks blanked, except inside lists."""
    kept, in_list, after_blank = [], False, True
    for line in text.splitlines():
        indented = re.match(r"(?: {4}|\t)\s*\S", line)
        if indented and after_blank and not in_list:
            kept.append("")
            continue
        kept.append(line)
        after_blank = not line.strip()
        if LIST_ITEM.match(line):
            in_list = True
        elif line.strip() and not line[0].isspace():
            in_list = False
    return "\n".join(kept)


def slug(heading):
    """Return the anchor that GitHub gives a heading."""
    parts = re.split(r"(`[^`]*`)", re.sub(r"!?\[([^\]]*)\]\([^)]*\)", r"\1", heading))
    for index in range(0, len(parts), 2):
        text = html.unescape(re.sub(r"<[^>]+>", "", parts[index]))
        parts[index] = re.sub(r"(?<!\w)(_{1,2})(?=\S)(.+?)(?<=\S)\1(?!\w)", r"\2", text)
    return re.sub(r"[^\w\- ]", "", "".join(parts).strip().lower()).replace(" ", "-")


def anchors(text):
    """Return every anchor of a page whose fences are already stripped."""
    found, seen = set(HTML_ANCHOR.findall(text)), Counter()
    previous = ""
    for line in text.splitlines():
        match = ATX_HEADING.match(line)
        if match:
            heading = match[1]
        elif SETEXT_UNDERLINE.match(line) and previous.strip():
            heading = previous.strip()
        else:
            previous = line
            continue
        previous = ""
        base = slug(heading)
        found.add(f"{base}-{seen[base]}" if seen[base] else base)
        seen[base] += 1
    return found


def links(text):
    """Return ``(target, is_wiki_link)`` for each link outside code."""
    prose = ESCAPED.sub("", INLINE_CODE.sub("", strip_indented_code(text)))
    found = []
    for body in WIKI_LINK.findall(prose):
        parts = [part.strip() for part in body.split("|")]
        is_image = re.search(r"\.(?:png|jpe?g|gif|svg|webp)$", parts[0], re.I)
        found.append((parts[0] if is_image else parts[-1], True))
    found += [(a or b, False) for a, b in INLINE_LINK.findall(prose)]
    found += [(target, False) for target in REFERENCE_LINK.findall(prose)]
    found += [(target, False) for target in HTML_LINK.findall(prose)]
    return found


class Wiki:
    """The pages of one wiki folder and the problems found in them."""

    def __init__(self, root, generated):
        self.root = Path(root)
        self.problems = []
        self.raw, self.names = {}, {}
        for path in sorted(self.root.rglob("*.md")):
            relative = path.relative_to(self.root)
            if ".git" in relative.parts:
                continue
            name = relative.as_posix()
            if path.stem in self.names:
                self.problems.append(f"{name}: page name also used by {self.names[path.stem]}")
                continue
            self.names[path.stem] = name
            self.raw[name] = path.read_text(encoding="utf-8")
        for name, text in generated.items():
            self.names[Path(name).stem] = name
            self.raw[name] = text
        self.text = {name: strip_fences(text) for name, text in self.raw.items()}
        self.anchors = {name: anchors(text) for name, text in self.text.items()}

    def resolve(self, name, target, is_wiki_link):
        """Return the page that a link names, or None. Record a broken link."""
        if OWN_URL.match(target):
            target = OWN_URL.sub("", target)
            if target.startswith("_"):
                return None
            if not target or target.startswith("#"):
                target = f"Home{target}"
        if SCHEME.match(target):
            return None
        page, _, anchor = target.partition("#")
        page = urllib.parse.unquote(page)
        anchor = urllib.parse.unquote(anchor)
        if page.startswith("/") or ".." in re.split(r"[\\/]", page):
            self.problems.append(f"{name}: link leaves the wiki: {target}")
            return None
        if is_wiki_link:
            page = page.strip().replace(" ", "-")
        linked = self.names.get(page) if page else name
        if linked is None:
            if page.endswith(".md") or not (self.root / page).is_file():
                self.problems.append(f"{name}: broken link: {target}")
            return None
        if anchor and anchor not in self.anchors[linked]:
            self.problems.append(f"{name}: missing anchor: {target}")
        return linked

    def check_links(self):
        """Check every link, then that a reader can reach every page."""
        graph = {
            name: {self.resolve(name, *link) for link in links(text)} - {None}
            for name, text in self.text.items()
        }
        reached = {page for page in ENTRY_PAGES if page in graph}
        queue = deque(sorted(reached))
        while queue:
            for page in graph[queue.popleft()] - reached:
                reached.add(page)
                queue.append(page)
        for name in graph:
            if not Path(name).name.startswith("_") and name not in reached:
                self.problems.append(f"{name}: not reachable from Home.md or _Sidebar.md")


def lint(root, generated, scan):
    """Return the problems of a wiki after the next sync.

    ``generated`` holds the text of each generated page, which replaces the page
    in ``root``. ``scan(name, text)`` lists forbidden text.
    """
    if not Path(root).is_dir():
        return [f"{root}: not a folder"]
    wiki = Wiki(root, generated)
    for page in ENTRY_PAGES:
        if page not in wiki.text:
            wiki.problems.append(f"{page}: missing")
    wiki.check_links()
    for name, text in wiki.raw.items():
        wiki.problems += scan(name, text)
    return wiki.problems
