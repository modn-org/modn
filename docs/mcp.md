# Local Modn MCP companion

`modn-mcp` exposes scoped Modn CLI operations over local standard input and output.
It opens no network listener. Build both binaries from the same revision:

```powershell
cargo build --locked -p modn-cli -p modn-mcp
```

Create a dedicated manager directory named `modn` outside every game directory.
Provision its official bucket and game registrations with the normal CLI first.
Use an existing game installation only after you review the approved filesystem roots.
Use disposable fixtures for verification.

The state directory name aligns the CLI's explicit state selection with its platform data-directory convention.
For example, `C:\ModnMcp\modn` uses `C:\ModnMcp` as the backend's `LOCALAPPDATA` and `XDG_STATE_HOME`.
Set this environment when you provision the dedicated CLI state.
The server clears inherited backend environment variables, including developer module overrides.
It passes `SystemRoot` on Windows for operating-system runtime support.

```powershell
$env:LOCALAPPDATA = 'C:\ModnMcp'
target/debug/modn.exe --state-dir C:\ModnMcp\modn bucket update
target/debug/modn.exe --state-dir C:\ModnMcp\modn game add cyberpunk-2077 --path C:\Games\Cyberpunk2077
target/debug/modn-mcp.exe --backend C:\src\modn\target\debug\modn.exe --state-dir C:\ModnMcp\modn --allow-root C:\Games --allow-root C:\ModArchives
```

Provisioning can download the official bucket. MCP preview tools never download.
The companion runs no registered third-party modules.
It refuses a nonempty `game-modules` directory.
Keep all registered game installations within the configured roots.
Use dedicated state that contains no unrelated registrations or sensitive data.

## Community buckets

Catalog tools always accept the official `main` bucket.
Name each community bucket they may also use with `--allow-bucket <name>`.
The option takes at most eight names.
Register and update the bucket with the normal CLI first; MCP tools cannot register, trust or update buckets.
At startup and before each call, the companion reads every file in `buckets/registrations`.
It refuses to start or run a tool in these cases:

- A registration names a bucket that `--allow-bucket` does not name.
- A registration is a local folder, not a signed Git or ZIP catalog.
- A registration has module trust from `modn bucket trust-modules`.

So a community bucket can supply package manifests, but never a game module.

## Client configuration

Configure a client that supports local MCP stdio servers:

```json
{
  "mcpServers": {
    "modn": {
      "command": "C:\\src\\modn\\target\\debug\\modn-mcp.exe",
      "args": [
        "--backend", "C:\\src\\modn\\target\\debug\\modn.exe",
        "--state-dir", "C:\\ModnMcp\\modn",
        "--allow-root", "C:\\Games",
        "--allow-root", "C:\\ModArchives"
      ]
    }
  }
}
```

Use absolute executable paths. The backend and manager directory remain fixed for the server lifetime.
Client tool arguments cannot replace either value.
Select one to eight existing directory roots at startup.
Archive and game arguments must be absolute existing paths beneath those canonical roots.
Parent traversal and redirected input components are refused.
Game directories must remain separate from the manager directory.
The manager root and its tree are checked for redirects before backend calls.
The tree has a 20,000-entry limit.
The CLI retains destination, ownership, transaction, rollback, and recovery checks.

## Tool contracts

All inputs are JSON objects. Unknown input fields fail validation.
All tools return MCP text content containing the CLI's JSON result.
Backend failures return `isError: true` with a bounded diagnostic category.
Argument and scope errors use JSON-RPC error `-32602`.

| Tool | Required inputs | Behavior |
| --- | --- | --- |
| `catalog_search` | None; optional `query` | Searches the local official bucket. |
| `registered_games` | None | Lists registered game installations. |
| `list_buckets` | None | Runs `modn bucket list`. |
| `inspect_archive` | `archive` | Inspects ZIP, JAR, or 7z metadata through the CLI. |
| `preview_install` | `archive`, `game_path`, `game_id` | Runs local archive installation with `--dry-run`. |
| `preview_uninstall` | `package`, `game_path`, `game_id` | Runs managed package removal with `--dry-run`. |
| `preview_catalog_install` | `mod`, `game_path`, `game_id` | Runs catalog installation with `--dry-run` and without `--download`. |
| `preview_undo` | `game_path`, `game_id`; optional `operation` | Runs `modn undo` with `--dry-run`. |
| `doctor` | `game_path`, `game_id` | Runs `modn doctor`. |
| `scan` | `game_path`, `game_id`; optional `match` | Runs `modn scan`; each `match` archive becomes `--match`. |
| `list_packages` | `game_path`, `game_id` | Runs `modn list`. |
| `history` | None; optional `game_id` | Runs `modn history`. |
| `profile_list` | `game_path`, `game_id` | Runs `modn profile list`. |
| `conflicts` | `game_path`, `game_id`; optional `profile` | Runs `modn conflicts`, with `--profile` when given. |
| `preview_profile_switch` | `profile`, `game_path`, `game_id` | Runs `modn profile switch` with `--dry-run`. |
| `install_archive` | `archive`, `game_path`, `game_id`, `approved: true`; optional `review` | Available only with server `--allow-writes`; invokes CLI `--yes`, and `--review` when given. |
| `install_catalog` | `mod`, `game_path`, `game_id`, `approved: true` | Available only with server `--allow-writes`; invokes CLI `--yes`. The CLI can download the verified release. |
| `uninstall_package` | `package`, `game_path`, `game_id`, `approved: true` | Available only with server `--allow-writes`; invokes CLI `--yes`. |
| `undo_operation` | `game_path`, `game_id`, `approved: true`; optional `operation` | Available only with server `--allow-writes`; invokes CLI `--yes`. |
| `switch_profile` | `profile`, `game_path`, `game_id`, `approved: true` | Available only with server `--allow-writes`; invokes CLI `--yes`. The switch is one recoverable transaction. |

Read and preview tools refuse an `approved` field. Each tool refuses the optional fields of other tools.
`mod` is a qualified `bucket/game/mod` selector. Its game must equal `game_id`, and its bucket must be `main` or an allowed community bucket.
`operation` is one ID from `history`. `match` holds at most eight archives.
`profile` is one profile name from `profile_list`. It cannot hold `/` or `.`, or start with `-`.
Preview a switch with `preview_profile_switch`, then ask the user before `switch_profile`.
A switch that needs an archive outside the verified cache fails with `PROFILE_ARCHIVE_MISSING` and changes nothing.
`review` is the review identity that `preview_install` reports. With it, the CLI installs only an unchanged plan.
`game_id` is one game identifier. `package` is a managed package ID or qualified catalog selector.
Search queries have a 200-byte limit and cannot start with `-` or contain control characters.
Input paths have a 4,096-byte limit. Identifiers have a 200-byte limit.
The server passes literal process arguments and never starts a shell.
Clients cannot invoke arbitrary CLI commands, recovery, registration, adoption, bucket trust, or executable approvals.
Only an approved `install_catalog` can download, and only the verified release of an allowed bucket.
The CLI can refuse packages that need executable permission. This companion does not grant that permission.
The client must obtain user approval before setting `approved: true`.
The approval value authorizes that request. Pass `review` to `install_archive` to bind it to the previewed plan.
Review the archive and close other managers before an approved write.

Read-only tools advertise `readOnlyHint: true`, `destructiveHint: false`, and `idempotentHint: true`.
Write tools advertise `readOnlyHint: false`, `destructiveHint: true`, and `idempotentHint: false`.
Every tool advertises `openWorldHint: false` for the fixed local tool surface.
Annotations are hints, not an isolation boundary.

## Protocol and limits

The companion implements MCP `2025-06-18` over newline-delimited UTF-8 JSON-RPC 2.0.
Clients initialize, send `notifications/initialized`, then use `ping`, `tools/list`, and `tools/call`.
String and integer request IDs are preserved. Null and fractional IDs are refused.
The server responds with its supported protocol version during version negotiation.
Clients must disconnect if they cannot support that version.
Unknown notifications produce no response. Notifications never execute tools.
Unknown methods return `-32601`; malformed JSON returns `-32700`.
Malformed envelopes and oversized messages return `-32600` with a null ID.
Batches, resources, prompts, sampling, and pagination are outside this MVP.
Standard MCP shutdown closes stdin. There is no `shutdown` request.

## Progress and cancellation

A `tools/call` request may carry `params._meta.progressToken`, a string or an
integer. While the call runs, the server sends one
`notifications/progress` message for each CLI phase: resolve, each download,
extract, stage, commit, and result.
Each notification repeats the token and has a strictly increasing `progress`.
A download also carries `total` when the CLI states the expected size.
The `message` field is a short phase label, such as `committing <package>`.
A call without a token sends no progress notification and otherwise behaves as before.

A client cancels with `notifications/cancelled` and `params.requestId` set to
the running request ID.
The server writes one `cancel` line to the CLI and keeps serving later requests.
A cancellation for a request still waiting in the queue removes that request.
The removed request never starts and sends no response.
The server keeps reading input while a call runs, including when the bounded
queue is full, so a cancellation for the active call is never delayed by queued
requests.
The CLI's [commit point](transactions.md) decides the result.
Before it, the call stops and the server sends no response for that request;
game files, manager state and ownership stay unchanged.
After it, the CLI ignores the request and the call completes normally, with its
usual response.
The server tracks the commit phase from the CLI events, also when no progress
token was requested.
The server drains every queued progress notification before it writes the
matching `tools/call` response, so the final `result` notification always
precedes that response.
The client must read progress notifications before the matching response.
The companion shares the CLI wire format with Desktop through
`crates/modn-cli-protocol`. It keeps only its `tokio::process` transport and
its `notifications/progress` adaptation.

The CLI keeps its normal deadline, byte limits and serial execution.
Cancellation is cooperative; a backend that does not report events is only
stopped by its deadline.

Each input line is limited to 65,536 bytes, including its newline.
The server discards an oversized line and resumes at the next newline.
Backend standard output is limited to 262,144 bytes.
Before the commit point, a backend that exceeds it is killed at once and the
call fails with the output-limit error. Once the backend reports its commit
point, the companion never kills it on timeout or output overflow, waits for it
to exit, and reports `OUTPUT_AFTER_COMMIT` if the output could not be read.
Diagnostic stderr lines are limited to 262,144 bytes in total.
Valid `--progress json` event lines do not count toward that diagnostic limit,
so a large download does not exhaust it; forwarded intermediate progress
notifications per call are bounded while commit and result tracking stay exact.
Serialized responses are limited to 524,288 bytes before the newline.
Backend failures never echo complete stderr or environment variables.
The default backend deadline is 30 seconds. `--timeout-seconds` accepts 1 through 300.
Calls execute serially. A bounded queue holds four requests that arrive during a call.
The server keeps reading input while the queue is full.
An ordinary request above the limit receives JSON-RPC error `-32000` and does
not run; cancellation notifications are handled at any time, and other
notifications above the limit are dropped without bypassing the queue. Malformed
and oversized lines still receive their `-32700` and `-32600` replies while the
queue is full.
EOF processes a final unterminated line, then drains queued requests.
Before the commit point, it waits at most the configured deadline for each backend call,
and timed-out or oversized backend processes are killed and reaped.
No backend remains after normal server exit. Clients can terminate the server if its output consumer stalls.
stdout contains protocol responses and progress notifications only. Startup diagnostics use stderr.

## Implementation choice and limits

The official Rust SDK is `rmcp`: <https://github.com/modelcontextprotocol/rust-sdk>.
This MVP uses a small explicit dispatcher to keep framing, queue, error, and byte limits visible and testable.
It does not claim full SDK feature coverage.
The protocol follows the authoritative [stdio transport](https://modelcontextprotocol.io/specification/2025-06-18/basic/transports),
[lifecycle](https://modelcontextprotocol.io/specification/2025-06-18/basic/lifecycle),
and [tools](https://modelcontextprotocol.io/specification/2025-06-18/server/tools) contracts.
The retained verifier exercises real stdio messages and the real CLI.

This companion trusts the configured executable, official bucket, manager state, and first-party Lua modules.
It is not an operating-system sandbox for a malicious backend or trusted module.
The backend can inspect registered paths during state validation.
Keep those paths inside the operator-approved roots.
Path checks are not atomic against concurrent filesystem changes.
The backend can allocate memory before its output reaches the companion's stream limit.
A forced write termination can leave a recoverable CLI transaction.
Use the normal CLI recovery flow outside MCP before another write.
No live game verification or cross-platform verification is implied by fixture results.

## Verification

Follow [.agents/skills/verify-modn-mcp/SKILL.md](../.agents/skills/verify-modn-mcp/SKILL.md).
The Python driver creates disposable game, archive, bucket, and manager fixtures.
It preserves protocol transcripts and a nonzero check count outside the fixtures.
It verifies default write refusal, preview byte preservation, explicit approval, core drift protection, progress notifications, and cancellation before and after the commit point.
It also runs the diagnostic, scan, history, profile, conflict and undo preview tools against the real CLI, and checks bucket and root refusals.
