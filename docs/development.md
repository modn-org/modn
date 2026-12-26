# Development

Requires a current stable Rust toolchain. The tests use the real main bucket,
pinned as the `buckets/main` submodule of `modn-org/main`.

```sh
git submodule update --init
cargo test --workspace
# Milestone 3 gate with the real archives, in a disposable fake game directory:
MODN_GATE_ARCHIVES=~/Downloads/CP77 cargo test -p modn-cli --test integration milestone_gate -- --ignored
cargo run --bin modn -- game add cyberpunk-2077 --path "/path/to/Cyberpunk 2077"
cargo run --bin modn -- game list
cargo run --bin modn -- scan --json
cargo run --bin modn -- doctor --json
cargo run --bin modn -- inspect "./downloaded-mod.zip" --json
cargo run --bin modn -- install "./downloaded-mod.zip" --dry-run --path "/path/to/Cyberpunk 2077" --json
```

## Verification

The fictional `tests/fixtures/test-game/` Lua module uses `bin/TestGame.exe`,
`package/plugins/*.plugin` and `addons/*.plugin`, independently of Cyberpunk.
`verify-modn` proves its actual CLI install, scan, ownership, diagnostics and
uninstall behavior as well as Cyberpunk coexistence, with disposable fixtures.
Run `python .agents/skills/verify-modn/scripts/verify.py --build` from the
repository root (use `python3` on Linux). Do not grant sensitive roots to
untrusted modules: confinement is not atomic against external concurrent path
replacement, and the Lua VM is not a formal security boundary.

## Generated wiki pages

`.github/scripts/sync_wiki_generated.py` generates five wiki pages: architecture decisions, release history, milestone ledger, CLI error codes and theme hooks.
The sources are `memory/events/`, `crates/modn-core/src/error/code.rs` and `crates/modn-core/src/themes/hooks.rs`.
CI runs the first two commands:

```sh
python3 .github/scripts/test_sync_wiki_generated.py
python3 .github/scripts/sync_wiki_generated.py --check
python3 .github/scripts/sync_wiki_generated.py --out <folder>
python3 .github/scripts/sync_wiki_generated.py --lint-wiki <wiki-folder>
```

`--out` writes only the five generated pages. `--lint-wiki` checks the links, anchors and reachability of every page, and that no page holds private text.

`.github/wiki/manifest.json` lists each memory record that a page may publish.
Add a release or milestone record there to publish its title and date. An architecture decision publishes its full body, so read it first.
When you supersede a listed record, replace its ID in the manifest in the same commit. Otherwise `--check` fails.

## Cyberpunk archive benchmark

For an optional, **read-only** local benchmark of downloaded ZIP archives,
build `modn` then run `python .agents/skills/verify-modn/scripts/benchmark_cp77.py "<archives-folder>"`
(`python3` on Linux). It previews eligible local ZIPs only against a disposable
game marker and synthetic redscript/ArchiveXL/TweakXL framework markers; it never extracts, executes, installs, copies or alters archives,
and does not create manager state. The source archives stay outside the repo;
benchmark results are terminal output only. Use `--max-archive-mib` to change
the default 64 MiB per-file cap. The benchmark also skips ZIPs advertising over
2,048 entries, over 2 MiB of central-directory metadata, or ZIP64 directory
records before loading entry metadata.
