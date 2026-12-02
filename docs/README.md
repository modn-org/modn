# Project documentation

Start with the document for your task. These pages describe shipped behavior.
Planned work is in GitHub milestones and issues. A plan does not override
shipped behavior.

## User guides

- [`../README.md`](../README.md): what Modn does, installation and a quick start.
- [`install.md`](install.md): install Modn on Windows and verify the download.
- [`getting-started.md`](getting-started.md): first-time setup, game discovery,
  the state directory and a clean manager state.
- [`cli.md`](cli.md): command reference for games, buckets, profiles, search,
  install, update, list, history, deploy and uninstall.
- [`installing.md`](installing.md): catalog and standalone installs, dependency
  plans, stacks and tool executable approval.
- [`updating.md`](updating.md): pin, unpin and update a managed package.
- [`cache.md`](cache.md): the verified download cache and `modn cache`.
- [`seeding.md`](seeding.md): `modn seed` and `modn serve`, what peers can see,
  and installs from peers after an origin is gone.
- [`inventory.md`](inventory.md): `scan` and `doctor`, ownership drift,
  generated files and framework signals.
- [`profiles.md`](profiles.md): profiles, conflict priority and profile switch.
- [`history.md`](history.md): durable operation history, its storage and
  `modn history` output.
- [`assets.md`](assets.md): read-only DDS and RDAR structure inspection.
- [`archives.md`](archives.md): `modn inspect` and `install --dry-run` planning.
- [`buckets.md`](buckets.md): the official `main` bucket, `modn bucket update`,
  local buckets and manifest rules.
- [`cyberpunk.md`](cyberpunk.md): Cyberpunk 2077 detection, supported package
  layouts, framework installation and REDmod deployment.
- [`balatro.md`](balatro.md): Balatro detection, mod folder, package layouts,
  Lovely and Steamodded installation.

## Engineering reference

- [`../AGENTS.md`](../AGENTS.md): development rules and required checks.
- [`vision.md`](vision.md): approved product direction and where planned work
  lives.
- [`glossary.md`](glossary.md): canonical names for bucket, module, mod,
  archive and ownership concepts.
- [`data-model.md`](data-model.md): entities, trust, selection and ownership
  boundaries, and their mapping to persistence.
- [`data-model/persistence.md`](data-model/persistence.md): `state.sqlite`
  tables, installation roots, the state schema and deploy snapshots.
- [`themes.md`](themes.md): Theme API v1 contract: theme folders, `theme.json`,
  CSS rules, protected regions, variants, sources, selection and the
  `modn theme` commands.
- [`game-modules.md`](game-modules.md): Lua game modules, module releases,
  pin, update and rollback, trusted sources, `modn module check`, host API
  version 3 only with older modules refused, and development overrides.
- [`transactions.md`](transactions.md): transactional install, exclusive
  folders, created directories, deploy snapshots and recovery.
- [`development.md`](development.md): build, test, `verify-modn` and the
  read-only Cyberpunk archive benchmark.
- [`releasing.md`](releasing.md): the `Release` workflow, the closed milestone
  gates and real-game validation.

## Buckets and verification

- [`buckets.md`](buckets.md): the official `main` bucket, `modn bucket update`,
  local buckets and manifest rules.
- [`catalog-authoring.md`](catalog-authoring.md): create a signing key, sign and
  verify a catalog, host it in Git and pin its archives.
- [`../buckets/README.md`](../buckets/README.md): bucket metadata contract v2.
- [`modn-org/main`](https://github.com/modn-org/main): the `main` bucket
  repository. Its `PROVENANCE.md` holds versions, checksums and dependency
  evidence. This repository pins it as the `buckets/main` submodule.
- [`../.agents/skills/verify-modn/SKILL.md`](../.agents/skills/verify-modn/SKILL.md):
  end-to-end CLI verification with disposable fixtures.
- [`../.agents/skills/verify-ownership/SKILL.md`](../.agents/skills/verify-ownership/SKILL.md):
  property checks for destination validation and ownership.
- [`../.agents/skills/verify-modn-desktop/SKILL.md`](../.agents/skills/verify-modn-desktop/SKILL.md):
  UI Automation verification of the Tauri desktop window.

When a page disagrees with the code, fix the page in the same change.

## Additional interfaces and lifecycle

- [sources.md](sources.md): Git catalogs, verified cache reuse and GitHub release and Nexus Mods sources.
- [lifecycle.md](lifecycle.md): REDmod content, explicit adoption and approved cleanup.
- [mcp.md](mcp.md): scoped stdio companion, approval and limits.
- [desktop.md](desktop.md): the Windows Tauri app, its screens, one-click
  operations and limits.
