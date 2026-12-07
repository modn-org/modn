# Seeding archives to peers

A release archive can disappear from its HTTP origin. When a catalog record
sets `redistributable: true`, other Modn users can keep that archive available
from their own PCs. This is **seeding**. Seeding is off by default.

```sh
modn seed <mod> [--file <archive>] [--yes]
modn seed <mod> --stop
modn seed list
modn seed config [--enabled true|false] [--max-upload-rate <bytes>] [--retain-days <days>] [--quota <bytes>]
modn serve
```

## What peers can see

Read this before you turn seeding on. Modn shows the same text before the
first seed.

- Peers and DHT nodes can see your PC's IP address and its seeding endpoint ID.
- Anyone who knows an archive's BLAKE3 pin can see that your PC seeds it.
- Modn makes no claim of anonymity.
- Modn seeds only archives whose catalog record sets `redistributable: true`.
- Seeding uses its own endpoint key. Downloads from peers use a new key each
  time.

## Seed an archive

`modn seed <mod>` resolves the mod like `modn install` and copies its release
archive into the profile folder at `seed/archives/<blake3>`. Without `--file`,
Modn takes the archive from the verified cache, or downloads it. With
`--file <archive>`, Modn copies that file. Modn computes the BLAKE3 digest of
the copy and refuses a difference from the release's pin with
`DIGEST_MISMATCH`.

- The first `modn seed` turns seeding on. It shows the text above and asks for
  confirmation. `--yes` accepts it without a prompt. Without a terminal and
  without `--yes`, the command fails and seeding stays off. Modn turns seeding
  on only after the archive is seeded, so a failed `modn seed` leaves it off.
- A record without `redistributable: true` fails with `NOT_REDISTRIBUTABLE`.
- A copy that would exceed `seed.quota` fails with `SEED_QUOTA_EXCEEDED`.
- `modn seed <mod> --stop` deletes the seeded copies of that mod.

`modn seed list` prints each seeded archive, its size and its last upload, and
the total size. It also deletes the copies whose retention ended.

## Settings

`modn seed config` prints the settings. Its options change them:

| Setting | Default | Meaning |
| --- | --- | --- |
| `seed.disclosure_accepted` | `false` | You accepted what peers can see. Only `modn seed <mod>` sets it, and it stays true after you turn seeding off. |
| `seed.enabled` | `false` | Seeding is on. `--enabled false` turns it off, and `--enabled true` turns it on again once the disclosure is accepted. |
| `seed.max_upload_rate` | none | The upload limit in bytes per second, for all peers together. `0` removes the limit. |
| `seed.retain_days` | `30` | A seeded copy stays for this many days after its last upload, or after it was added. `0` keeps it until you stop it. |
| `seed.quota` | none | The most bytes that seeded copies may use. `0` removes the limit. |

## Serve

`modn serve` serves the seeded archives in the foreground until you press
Ctrl-C or send `SIGTERM`. It fails with `SEEDING_DISABLED` when seeding is off.

- The endpoint key is `seed/seed-secret.key` in the profile folder. The
  endpoint ID stays the same after a restart. The key is separate from
  `peer-secret.key`, which `modn pack share` uses.
- The server serves only whole seeded archives. It refuses any other request.
- Each upload updates the archive's last upload time.
- At start and every 30 minutes, the server deletes expired copies and reloads
  the seeded list. It withdraws the copies that are gone, loads the copies that
  appeared, and refreshes the announcements of the copies it keeps.
- When it stops, the server withdraws its announcements.

Under `--json`, `serve` prints one line `{"endpoint", "archives"}` when it is
ready.

### Run it as a service

On Linux, a systemd user unit keeps the server running:

```ini
# ~/.config/systemd/user/modn-serve.service
[Unit]
Description=Modn archive seeding
After=network-online.target

[Service]
ExecStart=%h/.local/bin/modn serve
Restart=on-failure

[Install]
WantedBy=default.target
```

```sh
systemctl --user daemon-reload
systemctl --user enable --now modn-serve
```

systemd stops the unit with `SIGTERM`, so the server withdraws its
announcements.

On Windows, a scheduled task that starts at logon keeps the server running in
your user session, with your profile folder:

```powershell
$action = New-ScheduledTaskAction -Execute "$env:LOCALAPPDATA\Programs\modn\modn.exe" -Argument "serve"
$trigger = New-ScheduledTaskTrigger -AtLogOn
Register-ScheduledTask -TaskName "Modn seeding" -Action $action -Trigger $trigger
```

Change the path to where `modn.exe` is. A Windows service wrapper, such as
NSSM, also works. Give it your user account, so that Modn uses your profile
folder.

## How a peer finds a seeder

Modn finds seeders on the Mainline DHT, the same DHT that BitTorrent uses.

- Each BLAKE3 pin has one seeder list, a BEP 44 mutable item. Its key is
  derived from the pin, so anyone who knows the pin can read and change the
  list.
- An entry holds the endpoint ID, the time of the last announcement and one
  IPv4 address with its port. A list holds at most 20 entries.
- An entry older than one hour does not count. The server refreshes its
  entries every 30 minutes.
- A list entry is only a hint. Modn verifies every downloaded chunk against
  the pin, so a false entry costs one failed connection.

## Install from peers

Peers are the last source of a redistributable release with a BLAKE3 pin.
Modn asks peers only after every source in the record failed.

- A dry-run plan lists `peers by BLAKE3 <pin>` after the record's sources.
- Modn tries each live seeder in list order, for at most 120 seconds each.
  A download attempt names the seeder as `peer <endpoint-id>`.
- The seeder lookup and each download are bounded by that 120-second limit.
- Before any transfer, Modn asks the seeder for the archive size and refuses a
  blob larger than the 4 GiB archive limit.
- iroh-blobs verifies the bytes while they stream. A seeder that sends other
  bytes fails its attempt, and Modn tries the next one.
- Modn stores the archive in the verified cache under the same digest check
  as a download.
- When no seeder announced the archive, the attempt fails with `no seeder
  announced this archive`.

A download from peers uses a new endpoint key, and the default n0 relays when
a direct connection fails. It does not use `seed/seed-secret.key`.
