---
title: "Running unattended"
description: "Run the gitseed seeder as a systemd user service, read its logs with journalctl, and monitor it through the GET /health endpoint and health.json."
sidebar:
  order: 3
---

A seeder is only useful while it is running. Use systemd so it starts at boot and restarts after a crash.

## Install the unit

`gitseed seed systemd` prints a unit file. It does not install anything. The unit points at the binary you ran it from and at your current data directory.

```sh
mkdir -p ~/.config/systemd/user
gitseed seed systemd > ~/.config/systemd/user/gitseed.service
systemctl --user daemon-reload
systemctl --user enable --now gitseed
loginctl enable-linger $USER
```

`enable-linger` keeps the service running when you log out and starts it at boot.

:::caution
The unit uses the path of the running binary. Run `gitseed seed systemd` from a release build (`cargo build --release`), or from the installed copy. Do not generate it from a throwaway debug build.
:::

The generated file also begins with comment lines repeating these steps. The service section looks like this:

```ini
[Unit]
Description=gitseed seeder
Wants=network-online.target

[Service]
ExecStart=/home/you/.local/bin/gitseed seed
Restart=always
RestartSec=30
TimeoutStopSec=20
Nice=10
IOSchedulingClass=idle
IOWeight=20
CPUQuota=50%
MemoryMax=1G
Environment=GITSEED_HOME=/home/you/.local/share/gitseed

[Install]
WantedBy=default.target
```

The limits keep a seeder from hurting a machine you also use. Raise `CPUQuota` and `MemoryMax` on a dedicated box.

`GITSEED_HOME` is fixed to the directory in use when you generated the file. To use another directory, edit that line. See [Files and directories](/GitSeed/guide/reference/files/).

## Logs

```sh
journalctl --user -u gitseed -f          # follow
journalctl --user -u gitseed --since today
systemctl --user status gitseed
```

The daemon writes to stderr, which systemd sends to the journal. Each line has a timestamp. It prints a project's status only when that status changes, so a quiet log is a healthy log. Every pass ends with a summary line:

```text
2026-11-21 09:14:40 seeding 14 files · 31.5 MiB · gc freed 2.0 MiB · DHT records republished 2 (failed 0)
```

Lines to watch for:

- `✖ NOT updating (keeping what we have)`: the latest snapshot failed verification. You still host the last good copy.
- `store ... is over disk_quota`: see [Capacity and takedowns](/GitSeed/guide/seed/capacity/).
- `config/sync error (will retry)`: usually a broken `seed.toml`.

## Restart after config changes

Changes to `seed.toml` apply on their own. Changes to `config.toml` or to `listen` need a restart:

```sh
systemctl --user restart gitseed
```

## The /health endpoint

The daemon serves `GET /health` on its `listen` address. It returns the contents of `health.json` from the data directory, as JSON. The daemon rewrites it at the end of every pass.

```sh
curl -s http://127.0.0.1:7878/health
```

```json
{
  "ok": true,
  "last_ok": 1795252480000000,
  "at": 1795252480000000,
  "seeding": 14,
  "bytes": 33030144,
  "projects": {
    "demo": "✔ 3 refs, 4.2 MiB (updated 2h ago)",
    "other": "✖ skipped: selected data is 7.1 GiB but max_repo = 5GiB"
  }
}
```

| Field | Meaning |
|---|---|
| `ok` | `true` if every followed project synced cleanly in the last pass. |
| `last_ok` | Time of the last fully clean pass. `0` if none yet. |
| `at` | Time of the last pass. |
| `seeding` | Number of files being seeded. |
| `bytes` | Size of the store on disk. |
| `projects` | Project name to its one-line status. A leading `✔` is good, `✖` is a problem. |

Times are microseconds since the Unix epoch.

If the pass failed before it could sync (for example a bad `seed.toml`), the response has `"ok": false` and an `error` string. Before the first pass finishes, the body is `{}`.

## Monitoring

Alert when `ok` is false for a while, or when `last_ok` gets old. For example, a cron check that runs every 10 minutes:

```sh
#!/bin/sh
# fail if the last clean pass is older than 3 hours
now=$(date +%s)
last=$(curl -sf http://127.0.0.1:7878/health | jq -r '.last_ok // 0')
[ $(( now - last / 1000000 )) -lt 10800 ] || { echo "gitseed seeder stale"; exit 1; }
```

A single project failing (for example one over `max_repo`) makes `ok` false while the rest keep working. Read `projects` to see which one.

:::note
The `/health` and `/index.json` endpoints have no authentication. If you set `listen = "0.0.0.0:7878"`, anyone can read them. Put a reverse proxy in front if you want to hide `/health`.
:::
