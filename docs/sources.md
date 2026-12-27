# Community catalogs and artifact providers

These core APIs and explicit CLI commands form the first MVP.
They do not change the official `main` release source.

## Git catalogs

Use `modn_core::buckets::{BucketStore, CatalogHost, CatalogSyncRequest, CatalogSyncSource}`.
Call `BucketStore::sync(name, &request, open_zip)` for Git and ZIP catalogs.
Construct the request with `CatalogSyncRequest::new(source, expected, followed)`.
Use `CatalogSyncSource::Host(&host)` as its source to register a community catalog.
Construct a Git host with `CatalogHost::git(remote, revision)`.
`open_zip` opens the body of a ZIP host; a Git catalog never calls it.
Use an HTTPS remote or an absolute local Git repository path.
Use a branch, tag, or commit reference. Remote branch names can use `origin/<branch>`.
Use `CatalogSyncSource::Registered` only after an explicit update request.
Call `catalog_revision(name)` to read the selected source without fetching.
The revision also holds the full commit of a Git catalog, or the digest of a ZIP catalog.

CLI commands:

```text
modn bucket sync community --source https://example.org/catalog.git --revision main
modn bucket sync community
modn bucket list --json
```

Keep existing `bucket add <name> <path>` mapped to `BucketStore::add`.
Keep unnamed `bucket update` mapped to the official main release updater.
Show the Git source, commit and pinned key ID in the named catalog's output.
Do not call `sync` from search, resolution, installation, or listing.

Sync clones into a private staging directory without shell interpolation.
It checks out the selected revision and removes Git administrative files.
It rejects links, non-regular entries, and invalid catalog metadata.
It imports game modules only from a catalog that the user trusts for modules; it ignores them in other catalogs (see [buckets](buckets.md)).
Publication atomically replaces the catalog registration file.
The registration contains the validated tree path, its source revision and the pinned signer key.
Fetch, checkout, and validation failures preserve the previous usable registration.
Readers that retained an older tree can continue using it.
A sync that replaces a registration records the superseded tree in
`.retired-catalogs`. It keeps the tree for at least one hour, so a reader that
loaded the previous registration can finish. A later sync that publishes a
revision removes the tree after that hour. It holds the sync lock and keeps a
tree that a registration names. `bucket remove` deletes the live catalog tree
and the retired trees that the record lists for that bucket.

A Git catalog is signed. The first revision must have `catalog.pub` and
`catalog.sig` at its root. Modn verifies the revision with the key in
`catalog.pub` and pins that key. It prints
`Pinned signer key <key ID> for bucket <name>; compare this fingerprint with the catalog author.`
Later syncs verify the revision with the pinned key only. A later revision may
omit `catalog.pub`.
A `catalog.pub` with another key ID is refused unless the revision carries a
signed rotation or revocation statement. A rotation signed by the pinned key
moves the pin to the successor. A revocation signed by the pinned offline
revocation key retires the signer and clears module trust. See
[buckets](buckets.md#catalog-key-rotation-and-revocation). An unsigned or
invalid revision is refused, and there is no `--allow-unsigned` option.
A registration made before catalog signing fails with a request to remove the
bucket and sync it again.
`modn bucket list` shows the pinned key ID after the catalog title.

Git must be installed. Git operations keep no credentials and never prompt.
Every Git fetch and clone passes `http.lowSpeedLimit=1` and
`http.lowSpeedTime=90`, the documented inactivity limit. Git and libcurl
therefore abort a transfer that stays below one byte per second for 90 seconds.
That abort is classified as a `timeout` attempt, and ordered fallback tries the
next source or mirror. Git prints progress while it receives data, so a
transfer that keeps receiving data can run longer than 90 seconds. The limits
apply to HTTP and HTTPS transfers only; the `file` transport has no network
stall, and release builds accept only HTTPS remotes. A timed-out fetch removes
its temporary files before Modn tries the next source. A catalog mirror clone
uses the same limits. A stalled mirror is recorded as `timed out`, and sync
tries the next mirror. The catalog error text is
`GIT_CATALOG_FETCH_FAILED: ... timed out: ...`. Ctrl-C during a fetch or clone
is not forwarded to Git: Modn cancels its process-wide interrupt token and
stops the Git tree itself. Catalog sync serializes other Git sync calls: a second sync waits up to 2 seconds
for the first to finish, then fails with the already running error. It does not
coordinate concurrent local registration edits.
Catalog metadata does not approve executable installation or grant game writes.
Modn drains Git's standard output and standard error while Git runs and keeps only the last 64 KiB of each, so a remote that keeps sending messages cannot grow memory without a bound; a low-speed abort stays a `timeout` even when its output was truncated.
Every Git fetch and catalog clone runs in its own process tree: a Windows job object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, or a Unix process group that Git leads. On a hard deadline, a cancel, or any Git exit, Modn stops the whole tree, including a `git-remote-https` helper, and confirms that no process is still alive before it returns. A fetch or clone has a hard deadline of 15 minutes; an expiry keeps the `timeout` class and says "hard deadline". If Modn cannot confirm the stop, it returns `GIT_PROCESS_TREE_NOT_STOPPED`. Acquisition and mirror fallback then stop, and the staging directory is left in place for the error report.
A Ctrl-C, a `SIGTERM` or `SIGHUP` on Unix and a Ctrl-Break console event on Windows cancel one process-wide interrupt token. The Git runner treats that token like an operation cancel on both the install path and the catalog clone path, so the same tree stop runs and the command reports `CANCELLED`. A second interrupt changes nothing. The CLI handler ends the process 5 seconds after an interrupt that no Git runner consumes; see [cli](cli.md#progress-events-and-cancellation).

## Verified archive reuse

Use `modn_core::acquisition::{ArchiveCache, CacheKey, CacheUse, ArchiveDigest}` as before.
`ArchiveCache::cached` checks the keyed entry first and then searches verified entries by BLAKE3 digest.
`ArchiveCache::cached_by_digest` takes a typed `ArchiveDigest`.
`ArchiveCache::cached_by_pin` accepts the raw 64-character hex digest or the `blake3:` prefix.
A malformed pin matches no entry.
`ArchiveCache::cached_package_pin` uses the key's own digest when it has a key and otherwise searches by pin.
All of these lookups are read-only.
The cache root holds a digest index in `.digest-index.json`.
The index maps a `blake3:<hex>` archive pin to one cache entry file name.
Two package or source aliases can return the same verified payload path.
Every hit verifies the actual file bytes against the requested pinned digest.
A stale index entry, whose file is missing or changed, is never returned and is replaced only when a download writes the index.
A corrupt entry is never a hit. A subsequent download can supply verified bytes.
Refresh still fetches explicitly and verifies the pinned digest.
A missing, unreadable, or unknown-format index triggers a scan.
The scan finds the verified entry in memory and writes nothing.
Every archive store uses one bounded commit path: a unique partial file, the 4 GiB limit, the digest check, sync and atomic rename.
Only after the rename does an archive source record its pin in the digest index.
A Git source stores a packed `git-<commit>-blake3-<digest>.zip` entry and writes no index.
A cancelled or refused operation before a download leaves every cache file unchanged.
A download that completes and verifies publishes its entry file and digest index record first,
so a refusal or cancellation after that download keeps the verified entry.
A download that fails, mismatches its digest, or is cancelled before it completes leaves no entry.
A preflight changes the cache only when it downloads: `install --dry-run --download`, `update --dry-run --download`, and an undo that misses the cache.
The index is never authority: only re-verified bytes are returned.
Index writes use a temporary file in the cache root and an atomic rename.
A crash therefore leaves the previous index or none.
Modn is pre-alpha, so an index in an unknown format is corrupt and is never migrated.
An index that still holds `sha256:` entries is unknown, so Modn ignores it and does not rewrite it during a lookup.
The scan re-verifies every entry before it is used.

The existing package and URL filename layout remains compatible.
It creates no alias file when it reuses another package's payload.
Cache listing therefore names the original stored package.
The index file is not a cache entry and cache listing never shows it.
Removing that entry makes aliases download again when needed.
Existing duplicate or corrupt files remain until explicit cache removal.
This MVP deduplicates cache reuse only. It never hard-links cache bytes or mutable game files.

## GitHub release provider

Use `modn_core::acquisition::GithubReleaseAsset`.
Its fields are `repository`, `tag`, and `asset`.
Construct it with `GithubReleaseAsset::new(repository, tag, asset)`.
For example, select `owner/project`, `v1.2`, and `mod.zip`.
Call `metadata_url()` to validate the selector and obtain the GitHub API endpoint.
Call `resolve(fetch)` with an HTTP transport returning a readable metadata response body.
The transport must check HTTP status and reject unsafe redirects.
Send GitHub's normal unauthenticated API headers. No secret is required.

Resolution requires the exact repository, release tag, and asset name.
It rejects duplicate asset names and noncanonical download URLs.
It reads at most one MiB of JSON metadata.
The result is a canonical HTTPS GitHub release asset URL.
Build `CacheKey` with that URL and the package's existing BLAKE3 pin.
Call `ArchiveCache::acquire` to verify the downloaded bytes before use.
Provider metadata never replaces the artifact pin or executable approval.

Package manifests support this pinned source alongside existing manual and HTTPS sources:

```json
{"kind":"github-release","repository":"owner/project","tag":"v1.2","asset":"mod.zip"}
```

The package still requires its original archive BLAKE3 pin.
Install resolves provider metadata only after explicit download or installation consent.
`install --dry-run --download` permits metadata and archive acquisition without game writes.
Ordinary previews derive the canonical asset URL locally and make no network requests.
Verified cache hits, including digest aliases, need no provider metadata request.
Metadata transport sends GitHub API headers and refuses redirects.
Archive transport retains HTTPS-only retrieval and the existing byte verification path.
The CLI fixture transport exists only in test builds; production has no transport override.
Deterministic command tests cover metadata identity, URL and hash failures before game writes.
Tags and asset names accept ASCII letters, digits, dots, underscores, and hyphens.
`latest`, authentication, pagination, arbitrary providers, and release discovery remain unsupported.
Artifact retries and timeouts follow the artifact source fallback below.
That policy also covers the metadata request, including a timeout or reset while reading its body: one extra attempt, and never for an HTTP 404.
Metadata for a GitHub fallback is requested only when the ordered loop reaches that source.

## Artifact source fallback

A package record lists its `sources` in the order Modn tries them.
Modn tries each fetchable source in list order.
It moves to the next source after a timeout, a network failure, an HTTP failure or a BLAKE3 mismatch.
A `git` or `nexus` source is one attempt in that same order, with the same failure classes as a fetch.
A failed Git or Nexus attempt is reported and the next source runs.
The first source whose bytes match the record's `blake3` pin supplies the archive.
That source is the serving source, and it need not be the first source in the list.
Modn records the serving source in the install or update history record, so undo looks for the cached archive under that source.
Modn probes the cache key of every source, in list order, before any network or credential step.
A user-supplied `--file` archive is recorded with the release's first `https` or `github-release` source when its BLAKE3 digest equals the catalog pin, because Modn can fetch that source again.
A release with no such source keeps the `manual` source for a `--file` archive.
`modn update` reads that recorded serving source back: a Git release is current when it still lists that source with the installed commit. When the release no longer lists that source, Modn compares its primary source.
A cancellation stops the interrupted download at once, for every source kind. Modn tries no later source and retries nothing. A verified entry that the download already published stays in the cache. For a Git source, a cancel stops the Git process tree that fetches or clones, removes the staging directory and keeps no new cache entry. Existing cache entries stay unchanged.
Cancellation is checked before each source and after each failed attempt.
A `manual` source is never started automatically.
If only manual sources remain, Modn prints the manual step as before.
A verified cache entry for the pin is used before any network attempt.
`modn_core::acquisition::plan_sources` derives the ordered sources of a release.
`modn_core::acquisition::source_cache_url` derives one source's cache identity.
`ArchiveCache::acquire_release` applies that order, the verified cache-hit check and the fallback loop for one release.
`ReleaseResolver` supplies only the steps that need provider credentials, links, the Git process or GitHub metadata.
`RecordedArchive` names the identity, serving source and archive digest that history records, without rebuilding a manifest.
`ArchiveCache::cached_recorded` looks up its verified entry read-only and matches a Git entry's verified digest to the recorded digest.
`ArchiveCache::acquire_recorded` returns a cache hit with no network call or index write, refetches an `https` or `github-release` source through the same source loop, and refuses a missing `git` or `nexus` archive with `UNDO_FAILED`.
`modn undo` uses `cached_recorded` and `acquire_recorded`.
All of them are pure or shared core code, so install, update, stack install and undo share one order and one cache key per source.

| Setting | Default | Applies to |
| --- | --- | --- |
| Connect timeout | 30 s | Opening one HTTP or HTTPS archive source; not Git |
| Idle timeout | 60 s | Gap between body bytes |
| Retries per source | 1 extra attempt | Timeouts, connection errors and HTTP 5xx |

Modn never retries an HTTP 4xx answer or a BLAKE3 mismatch.
It adds no flag or environment variable for these values.
The constants are `CONNECT_TIMEOUT`, `READ_INACTIVITY_TIMEOUT` and `RETRIES_PER_SOURCE` in `modn_core::acquisition`.
The same connect and idle values set the Git low-speed time: 90 seconds.
Git prints progress to its error stream while it receives data, so a slow transfer that keeps receiving data is not stopped.
Git stops an HTTP or HTTPS transfer that stays below one byte per second for 90 seconds, and that abort keeps the same `timeout` class.
The low-speed limits do not apply to the `file` transport.
The Git connect phase is bounded by the same 15-minute hard deadline as the rest of the fetch or clone, including a TLS handshake that stalls after TCP connects. Git 2.56 documents no `http.connectTimeout` setting: `git help --config` lists only `http.lowSpeedLimit` and `http.lowSpeedTime` among its HTTP stall settings, so Modn passes no connect timeout. The operating system's TCP timeout is not a Modn bound.
Modn clears `GIT_HTTP_LOW_SPEED_LIMIT` and `GIT_HTTP_LOW_SPEED_TIME` from the Git environment, so the user's environment cannot disable the low-speed abort.
A timed-out fetch removes its temporary files and tries the next source.

An `--nxm` link is accepted when it names any Nexus source of a release that the command installs or updates, not only the first one.
A link that names no such source is refused.
The download consent prompt and the dry run name the first fetchable source, which can be a later source when the first one is `manual`.

Modn reports each source it tried and why it failed.
The failure classes are:

- `timeout`: the connect or idle timeout elapsed, or a Git fetch made no progress for its limit.
- `network`: the connection failed or the body stopped.
- `http <status>`: the server answered with that status.
- `digest mismatch`: the bytes differ from the pin; the report names the expected and actual BLAKE3 values.
- `refused: <reason>`: Modn did not attempt this source, and the reason says why.
- `manual`: the source needs a manual download.

When every source fails and the record sets `redistributable: true` with a
BLAKE3 pin, Modn asks peers that seed the archive. See [seeding.md](seeding.md).
When every source fails, one error lists every source and its failure.
A mismatched or partial download is never cached.
No cache entry, index record or `.download` file remains on any failure path, including a body that stops halfway.

A dry-run plan names the ordered sources that Modn would try.
`install --dry-run` without `--download` downloads nothing and writes nothing.
A real install names each attempt with its source, outcome and reason.
`modn update` reports the same `downloads` array, and its `installed` object
includes `source`. Its text output prints a `DOWNLOAD` line for each attempt,
including `update --dry-run --download`.

```json
"downloads": [
  {"source": "https://primary.invalid/mod.zip", "attempt": 1, "outcome": "failed", "reason": "timeout"},
  {"source": "https://mirror.invalid/mod.zip", "attempt": 1, "outcome": "ok", "reason": null}
]
```

## Nexus Mods provider

A package manifest can pin one Nexus Mods file:

```json
{"kind":"nexus","game_domain":"cyberpunk2077","mod_id":6945,"file_id":123456,"file_name":"Mod.zip"}
```

`game_domain` is the lowercase Nexus domain, such as `cyberpunk2077`.
`mod_id` and `file_id` are numbers from 1 to 9999999999.
`file_name` has no path separators, control characters or reserved characters.
The archive BLAKE3 pin and `archive_format` remain required.
`archive_format` must match the file name: `.zip` or `.7z`.
Modn refuses a `.rar` archive.
The source rejects credential fields such as `key`, `expires`, `user_id` and `apikey`.

### Credentials

Run `modn auth nexus set` and pipe the API key as the first line of stdin.
Or run `modn auth nexus login` to sign in with Nexus SSO in the browser; Modn stores the key that Nexus sends.
Modn stores the key in the operating system credential store, Windows Credential Manager on Windows.
`modn auth nexus status` reports whether a key is available and from which source.
`modn auth nexus clear` removes the stored key.
A non-empty `MODN_NEXUS_API_KEY` environment variable overrides the stored key.
Modn loads the key only when a Nexus download is needed.
A verified cache hit needs no Nexus request and no key.

Premium accounts need only the API key.
A free account also passes the link from the Nexus "Mod Manager Download" button:

```sh
modn install main/cyberpunk-2077/example --nxm "nxm://cyberpunk2077/mods/6945/files/123456?key=...&expires=..."
modn update example --nxm "nxm://cyberpunk2077/mods/6945/files/123457?key=...&expires=..."
```

`--nxm` is repeatable.
Modn matches each link to a package by game domain, mod ID and file ID.
An unmatched link is an error.
A link expires quickly, and the shell may keep it in history.
Modn does not register as the `nxm://` handler.

### Transport and safety

Modn sends the API key only to `api.nexusmods.com`.
It requests the download link with the `apikey` header and the nxm grant as query values.
The response must be JSON of at most 1 MiB and must name a Nexus CDN host.
The download comes from a validated `nexus-cdn.com` or `nexusmods.com` host without the key.
The file passes through the verified cache and must match its BLAKE3 pin.
Secrets never appear in output, state, journals or cache names.
The cache names the file by `nexus://<game_domain>/mods/<mod_id>/files/<file_id>/<file_name>`.
A failed Nexus attempt is one failed source in the ordered fallback.
Modn records why it failed and tries the record's next source.

Errors name the action:
- `400` means the nxm link is invalid or expired.
- `401` means Nexus rejected the API key.
- `403` means the account needs Premium, or a free account needs `--nxm`.
- `404` means the Nexus file does not exist.
- `410` means the download link expired.
- `429` means the Nexus rate limit is reached; Modn does not retry automatically.

Ordinary previews make no Nexus request.
`--dry-run --download` may acquire the archive without game writes.

### Uncataloged files

`modn-core` can fetch one Nexus file that no package manifest pins. Call
`NexusFileRef::new(game_domain, mod_id, file_id)` with the identity an
`nxm://` link carries. Then call `acquire` on an `ArchiveCache` with the
stored `NexusApiKey`. A free account also passes the link grant as a
`NexusDownloadGrant`.

Acquisition first asks the Nexus API for the file metadata:
`GET /v1/games/{domain}/mods/{mod_id}/files/{file_id}.json`. The response
must name the requested mod and file. Its `file_name` must be a `.zip` or
`.7z` archive. A `.rar` archive is refused before any download request.
Acquisition then resolves the download link as a pinned Nexus source does.
It downloads from the validated Nexus CDN host without the API key header.
The download is limited to 4 GiB. Modn hashes the bytes as they stream and
stores the archive in the verified cache under the credential-free
`nexus://<game_domain>/mods/<mod_id>/files/<file_id>/<file_name>` identity.
The result carries the file metadata, the cache path and the computed
BLAKE3 digest.

A grant whose `expires` value is not after the current time is refused
before any request. With `CacheUse::Reuse`, Modn returns the entry already
stored for the file when its bytes still match the digest recorded for it.
That path makes no download-link or CDN request.
A failed acquisition leaves no cache entry.

Secrets stay out of results, errors and cache paths. The API key goes only
to `api.nexusmods.com`. The grant values go only to the download-link
query. The signed CDN query string stays in the download request. The CLI
exposes this fetch as `modn install <nxm://...>`; no desktop surface does.
`modn nxm resolve` maps a link's domain to a game through the module's
`nexus_domain` declaration, without a request; see
[game-modules](game-modules.md#nexus-domains) and
[cli](cli.md#nexus-mods-credentials-and-downloads). A direct CLI install
records the file's provenance without the key, the grant values or the
signed CDN URL. Pinned Nexus package sources are unchanged.

## Git source

A package manifest can name one Git commit as its artifact source:

```json
{"kind":"git","repository":"owner/project","commit":"<40 lowercase hex characters>"}
```

The remote is `https://github.com/<owner>/<project>.git`.
The commit is the integrity pin, so the package has no archive `blake3` pin.
A `git` record lists Git sources only; Modn refuses a record that mixes a `git` source with archive sources.
A branch, tag, shortened commit, uppercase commit or extra field is refused.
`archive_format` may be `zip` when present; no other format is accepted.

Modn fetches into a private staging directory.
It runs `git init --bare` and then `git fetch --depth 1 --no-tags`.
Git runs as an argv-only child process, without system or global configuration.
The hooks directory is empty, and credential prompts are disabled.
Only HTTPS transport is allowed.
Git must be on PATH.
A fetch or tree-read failure returns `GIT_SOURCE_FETCH_FAILED`.
A commit that Git cannot resolve, or resolves to another object, returns `GIT_SOURCE_COMMIT_MISMATCH`.
A cancellation during the fetch or clone stops the Git process tree and returns `CANCELLED`, not `GIT_SOURCE_FETCH_FAILED`. The staging directory is removed and no cache entry is kept. A tree that Modn cannot confirm stopped returns `GIT_PROCESS_TREE_NOT_STOPPED`; staging is then kept, because a surviving helper may still write to it.

Modn reads the tree with `ls-tree` and `cat-file`.
It does not check out files and does not read attributes.
It refuses symbolic links, submodules and other non-regular entries with `GIT_SOURCE_UNSUPPORTED_ENTRY`.
It writes the regular files into a deterministic ZIP with each entry prefixed by `<repo>/` (the repository name from `owner/<repo>`, or a safe `repo-<name>` / `repo` wrapper if `<repo>` is a Windows-reserved device name or ends in `.`), matching GitHub's archive zipball layout.
The ZIP BLAKE3 digest is the archive digest.
The cache is keyed by the package release, commit and digest.
A later install of the same release reuses the cached ZIP and makes no Git call.

Modn fetches only after you approve a download or installation.
`install --dry-run` without `--download` makes no Git call.
It reports that a download is needed.
`install --dry-run --download` may fetch without game writes.
Branches, tags, authentication, Git LFS and submodules are unsupported.
