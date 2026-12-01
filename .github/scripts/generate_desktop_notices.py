"""Generate and audit ``apps/modn-desktop/THIRD_PARTY_NOTICES.md``.

Computes the non-dev transitive dependency closure of ``modn-desktop`` on
``x86_64-pc-windows-msvc`` from ``Cargo.lock``, validates every crate's SPDX
license expression against the approved allowlist, verifies any crate
``NOTICE*`` files on disk, and writes or checks the notices document.
"""

from collections import Counter
from pathlib import Path
import argparse
import json
import os
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
NOTICES_PATH = ROOT / "apps" / "modn-desktop" / "THIRD_PARTY_NOTICES.md"
LICENSES_DIR = Path(__file__).resolve().parent / "licenses"
TARGET_TRIPLE = "x86_64-pc-windows-msvc"

APPROVED_TOKENS = frozenset({
    "0BSD",
    "Apache-2.0",
    "Apache-2.0 WITH LLVM-exception",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "BSL-1.0",
    "CC0-1.0",
    "ISC",
    "MIT",
    "MIT-0",
    "MPL-2.0",
    "Unicode-3.0",
    "Unlicense",
    "Zlib",
})

LICENSE_FILES = [
    "Apache-2.0",
    "MPL-2.0",
    "BSD-3-Clause",
    "BSL-1.0",
    "Unicode-3.0",
    "MIT",
    "Zlib",
    "CC0-1.0",
    "ISC",
    "Unlicense",
]
SHIPPED_LICENSE_TOKENS = frozenset(LICENSE_FILES)

EXPECTED_NOTICES: dict[str, str] = {}
TOKEN_PATTERN = re.compile(r"\(|\)|\bAND\b|\bOR\b|/|[^()/\s]+")


def tokenize_spdx(expr: str) -> list[str]:
    raw = TOKEN_PATTERN.findall(expr)
    tokens: list[str] = []
    i = 0
    while i < len(raw):
        if (
            i + 2 < len(raw)
            and raw[i] == "Apache-2.0"
            and raw[i + 1] == "WITH"
            and raw[i + 2] == "LLVM-exception"
        ):
            tokens.append("Apache-2.0 WITH LLVM-exception")
            i += 3
            continue
        tokens.append(raw[i])
        i += 1
    return tokens


def validate_spdx(expr: str, crate_name: str) -> None:
    if not expr or expr.strip().upper() == "UNKNOWN":
        raise SystemExit(f"Crate {crate_name} has missing or UNKNOWN license: {expr!r}")
    tokens = tokenize_spdx(expr)
    pos = 0

    def parse_or() -> bool:
        nonlocal pos
        ok = parse_and()
        while pos < len(tokens) and tokens[pos] in ("OR", "/"):
            pos += 1
            right = parse_and()
            ok = ok or right
        return ok

    def parse_and() -> bool:
        nonlocal pos
        ok = parse_atom()
        while pos < len(tokens) and tokens[pos] == "AND":
            pos += 1
            right = parse_atom()
            ok = ok and right
        return ok

    def parse_atom() -> bool:
        nonlocal pos
        if pos >= len(tokens):
            raise SystemExit(f"Malformed SPDX expression for {crate_name}: {expr!r}")
        tok = tokens[pos]
        if tok == "(":
            pos += 1
            val = parse_or()
            if pos >= len(tokens) or tokens[pos] != ")":
                raise SystemExit(f"Unclosed '(' in SPDX expression for {crate_name}: {expr!r}")
            pos += 1
            return val
        pos += 1
        if tok not in APPROVED_TOKENS:
            raise SystemExit(
                f"Crate {crate_name} uses unapproved license token {tok!r} in {expr!r}"
            )
        return tok in SHIPPED_LICENSE_TOKENS

    has_shipped_text = parse_or()
    if pos != len(tokens):
        raise SystemExit(f"Unsupported SPDX expression for {crate_name}: {expr!r}")
    if not has_shipped_text:
        raise SystemExit(
            f"Crate {crate_name} requires license text not present in LICENSE_FILES: {expr!r}"
        )


def collect_windows_crates() -> tuple[str, list[dict]]:
    raw = subprocess.check_output(
        [
            "cargo",
            "metadata",
            "--format-version",
            "1",
            "--locked",
            "--filter-platform",
            TARGET_TRIPLE,
        ],
        cwd=ROOT,
        text=True,
        encoding="utf-8",
    )
    meta = json.loads(raw)
    pkgs = {pkg["id"]: pkg for pkg in meta["packages"]}
    nodes = {node["id"]: node for node in meta["resolve"]["nodes"]}
    root = next(pkg for pkg in meta["packages"] if pkg["name"] == "modn-desktop")

    visited: set[str] = set()
    stack = [root["id"]]
    while stack:
        current = stack.pop()
        if current in visited:
            continue
        visited.add(current)
        for dep in nodes[current]["deps"]:
            kinds = [dk["kind"] for dk in dep["dep_kinds"]]
            if kinds and all(kind == "dev" for kind in kinds):
                continue
            stack.append(dep["pkg"])

    crates = [pkgs[pid] for pid in visited if pid != root["id"]]
    crates.sort(key=lambda pkg: (pkg["name"], pkg["version"]))
    return root["version"], crates


def check_notice_files(crates: list[dict]) -> None:
    for pkg in crates:
        manifest_dir = Path(pkg["manifest_path"]).parent
        if not manifest_dir.is_dir():
            raise SystemExit(f"Missing crate source directory on disk: {manifest_dir}")
        for entry in sorted(os.listdir(manifest_dir)):
            if entry.upper().startswith("NOTICE"):
                key = f"{pkg['name']}@{pkg['version']}/{entry}"
                if key not in EXPECTED_NOTICES:
                    raise SystemExit(f"Unexpected crate NOTICE file found on disk: {key}")


def render_notices(app_version: str, crates: list[dict]) -> str:
    for pkg in crates:
        if pkg.get("license_file") and not pkg.get("license"):
            raise SystemExit(
                f"Crate {pkg['name']} {pkg['version']} uses custom license_file without SPDX license"
            )
        validate_spdx(pkg.get("license") or "", f"{pkg['name']} {pkg['version']}")
    check_notice_files(crates)

    counts = Counter(pkg["license"] for pkg in crates)
    mpl_crates = [pkg for pkg in crates if "MPL-2.0" in pkg["license"]]

    lines = [
        "# Third-party notices",
        "",
        f"Audited binary dependency notices for Modn Desktop (`modn-desktop` v{app_version},",
        f"target `{TARGET_TRIPLE}`, generated from `Cargo.lock` by",
        "`.github/scripts/generate_desktop_notices.py`).",
        "",
        f"- **Audited Windows non-dev crate count:** {len(crates)}",
        "- **Scope:** Every direct, transitive, and build-time Rust crate linked or",
        "  executed when building `modn-desktop.exe` for Windows (`x86_64-pc-windows-msvc`).",
        "- **Note on WebView2:** `modn-desktop.exe` links `webview2-com` / `webview2-com-sys`",
        "  (MIT) and loads the Microsoft Edge WebView2 Runtime installed on Windows.",
        "",
        "## License-family summary",
        "",
        "| License expression | Crates |",
        "| --- | ---: |",
    ]
    for expr, count in sorted(counts.items()):
        lines.append(f"| `{expr}` | {count} |")

    lines.extend([
        "",
        "## MPL-2.0 source code availability",
        "",
        "Under Section 3.2(a) of the Mozilla Public License Version 2.0, recipients of",
        "Modn Desktop in executable form may obtain the Source Code Form of the",
        "following unmodified MPL-2.0 crates from their upstream repositories:",
        "",
        "| Crate | Version | Upstream repository |",
        "| --- | --- | --- |",
    ])
    for pkg in mpl_crates:
        repo = pkg.get("repository") or pkg.get("homepage") or "crates.io"
        lines.append(f"| `{pkg['name']}` | `{pkg['version']}` | {repo} |")

    lines.extend([
        "",
        f"## All audited Windows dependencies ({len(crates)} crates)",
        "",
        "| Crate | Version | License | Source |",
        "| --- | --- | --- | --- |",
    ])
    for pkg in crates:
        source = pkg.get("repository") or pkg.get("homepage") or "crates.io"
        lines.append(f"| `{pkg['name']}` | `{pkg['version']}` | `{pkg['license']}` | {source} |")

    lines.extend(["", "## License texts"])
    for name in LICENSE_FILES:
        text = (LICENSES_DIR / f"{name}.txt").read_text(encoding="utf-8").strip()
        lines.extend(["", f"### {name}", "", "```text", text, "```"])

    lines.append("")
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--write", action="store_true", help="write THIRD_PARTY_NOTICES.md")
    mode.add_argument("--check", action="store_true", help="verify THIRD_PARTY_NOTICES.md is current")
    args = parser.parse_args()

    app_version, crates = collect_windows_crates()
    rendered = render_notices(app_version, crates)

    if args.write:
        with NOTICES_PATH.open("w", encoding="utf-8", newline="\n") as handle:
            handle.write(rendered)
        print(f"Wrote {NOTICES_PATH} ({len(crates)} audited Windows crates).")
        return 0

    if not NOTICES_PATH.is_file():
        print(f"Missing {NOTICES_PATH}; run generate_desktop_notices.py --write", file=sys.stderr)
        return 1
    existing = NOTICES_PATH.read_text(encoding="utf-8").replace("\r\n", "\n")
    if existing != rendered:
        print(
            f"{NOTICES_PATH} is out of date; run python .github/scripts/generate_desktop_notices.py --write",
            file=sys.stderr,
        )
        return 1
    print(f"Audited {len(crates)} Windows crates for modn-desktop {app_version}; notices are up to date.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
