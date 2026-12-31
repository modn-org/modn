# modn development instructions

## Authority and scope

- Follow the project's architecture and behavior described in the wiki, mounted as the `wiki/` submodule ([Home](wiki/Home.md)).
- Use the [Google Rust Style Guide](https://google.github.io/styleguide/rustguide.html) and the Gate `google-rust-style` skill for new or changed Rust code, subject to this file and existing correctness, safety, and API contracts.
- Use the official Rust API Guidelines where neither project instructions nor Google give a rule. Keep established local conventions unless a change has a concrete benefit.
- Google rules specifically for Chromium, Fuchsia, and Android do not apply. This workspace uses stable Rust; nightly-only rustfmt options are review guidelines, not build requirements.

## Project domain documentation

The documentation is the GitHub wiki `modn-org/modn.wiki.git`, mounted at `wiki/`. If `wiki/` is empty, run `git submodule update --init wiki`, or read the pages at <https://github.com/modn-org/modn/wiki>.

Read these documents before substantive changes:

1. [wiki/Home.md](wiki/Home.md)  - index of the user guides that describe implemented features, commands, tested behavior and current limitations; read the guides for the area you change.
2. [wiki/Vision.md](wiki/Vision.md)  - approved bucket-first product direction and where planned work is tracked.
3. [wiki/Glossary.md](wiki/Glossary.md)  - canonical names for bucket, module, mod, archive and ownership concepts.
4. [wiki/Data-Model.md](wiki/Data-Model.md)  - conceptual entities, trust/selection/ownership boundaries and mapping to existing persistence.
5. [wiki/Game-Themes.md](wiki/Game-Themes.md)  - Theme API v1 contract: theme folder `themes/<game-id>/<theme-id>/`, CSS rules, stable hooks and protected regions; read it before you change themes, the desktop UI hooks or `crates/modn-core/src/themes/`.

Keep [README.md](README.md) short: what Modn does, installation, a quick start and a link to the wiki. Put shipped-behavior detail in the matching wiki page. A push to the wiki is public immediately and needs the user's authorization. Commit the new `wiki` submodule pointer in the same pull request as the code.

Do not push the generated wiki pages by hand; `.github/wiki/manifest.json` names them. The `Wiki sync` workflow publishes them when a merge to `main` changes one of their sources, and it replaces a page that differs from `main`. An authorization to merge such a change includes this publication.

Planned work lives in GitHub milestones and issues (`gh issue list`,
`gh api repos/modn-org/modn/milestones`); each milestone description holds its
exit gate, and the `deferred` label marks out-of-scope work. Close an issue
from its PR with `Fixes #n`. When a milestone closes, record its result and
evidence in project memory. The data model and issues describe **planned**
capabilities; when they differ from the code, inspect the current revision
and active PRs, and do not present planned behavior as implemented. Use glossary terms consistently in
code, documentation, CLI and reviews.

Project memory lives in `memory/events/`, one immutable record file per
durable decision, finding, failure or preference. Use the `project-memory` skill
to look up records at the start of substantive work, to add records, and to
supersede them. Commit each record with the change it describes. Push a
memory-only record directly to `main`; do not open a pull request for it. When memory
disagrees with the documents above or with the code, the documents and the
code win: supersede the stale record.

The bucket contract is v2. Package manifests live at `mods/<game-id>/<mod-id>.json` and `mods/<game-id>/<mod-id>@<version>.json`. First-party game modules live at `games/<game-id>/module.json` and `module.lua` in the official `main` bucket. `main` and the signed Git catalogs the user trusts for modules (`modn bucket trust-modules`) may contain game modules; Modn ignores modules from other buckets, and local folder buckets cannot be module sources. Modn embeds no bucket manifests or game modules. `modn bucket update` is the only command that fetches the local `main` copy; the install script runs it once. Standard Lua 5.4 via mlua is the game-module runtime; earlier releases used Luau.
A trusted module may be powerful, but Rust-owned managed transactions,
ownership and recoverability are separate correctness guarantees. No
milestone or issue authorizes modifying a user's real game or merging a PR.

Desktop screen designs live in one FigCraft file, `design/design.figcraft`,
one page per screen. The owner owns its design system. For any design request,
follow `.agents/skills/design-modn/SKILL.md`.

## Rust implementation

- Prefer the simplest correct design: unique ownership and borrowing before `Rc`/`Arc`; inherent methods before unnecessary traits, and functions before macros.
- For unclear boolean arguments, prefer meaningful enums. Use newtypes for semantically distinct identifiers. Favor named struct fields.
- Use `Option` for expected absence, `Result` for recoverable errors, and `expect("invariant")` rather than `unwrap()` when a true programmer invariant must be asserted. Never panic for ordinary malformed mod input or recoverable filesystem failures.
- Keep game-agnostic functionality in the core and game-specific behavior in game modules. Keep host APIs focused on stable capabilities, not implementation details; use Lua 5.4 via mlua, keeping game policy outside Rust.
- Preserve transactional installation, ownership tracking, rollback, and recovery guarantees. Do not make code prettier at the cost of recoverability.
- Theme CSS is low-trust content that Rust validates, and the desktop never validates or trusts it.
- Public libraries should apply Google's additional API/documentation guidelines; application-only code can prefer directness over general-purpose abstractions.
- Keep source files at or below 500 lines when creating or modifying them; split an existing oversized file before making substantive changes to it.
- Use `#[expect(clippy::lint_name, reason = "...")]` for a justified local exception rather than broadly disabling a lint.

## Review and verification

- Do not introduce unrelated refactors for style-only changes. Apply conventions to new or touched code without changing unrelated behavior.
- Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, and `cargo test --workspace --locked` for Rust changes.
- Run `python .github/scripts/doc_comments.py` for Rust changes. CI refuses a doc comment on an item that no library exports, unless it is `clap` help. Write any other reason worth keeping as a plain `//` comment.
- Before the final verification round, run the `coding` skill's `scripts/file_length.py --base <base>` check over changed source files and split any file it reports above 500 lines.
- When a change adds, renames, splits or removes a test target or test harness, update the milestone exit gates and docs that name it in the same change.
- For changes to destination validation, ownership keys, install, uninstall or `install --dry-run` (files listed in its coverage record), follow `.agents/skills/verify-ownership/SKILL.md`: run `cargo test -p modn-core --locked --lib destination_properties -- --include-ignored` and `cargo test -p modn-cli --locked --test integration ownership_properties -- --include-ignored`.
- Inspect the Git state before editing and use an isolated worktree for changes; preserve unrelated changes and other worktrees. Do not merge without authorization.
- Tests that run modn binaries, or library entry points that resolve app data, must point `LOCALAPPDATA`, `APPDATA` and `MODN_APPDATA` at a temporary directory. They must never use the user's real Modn state.
- In a fresh worktree, run `git submodule update --init buckets/main wiki`. The CLI tests copy their fixtures from `buckets/main`. No test needs `wiki/`.
- Check the raw `cargo clippy` output for `^warning:` lines as well; Cargo manifest lints are not covered by `-D warnings`. Verify `cfg(unix)` changes in Linux or WSL, or in CI.
- Give concurrent worktrees separate `CARGO_TARGET_DIR` values, and do not edit sources while a test suite compiles.
- Test-only hooks and features (all `modn-core` `test-*` features and `modn-desktop`'s `verification`) must stay out of release builds. Enable them only through dev-dependencies or test and verification builds, never in default features.
