---
title: "seed.toml reference"
description: "Every seed.toml key for the gitseed daemon: disk_quota, max_repo, interval_minutes, listen, [defaults], [[follow]], tag selectors and hot reload."
sidebar:
  order: 2
---

`seed.toml` tells the daemon what to host and how much space to use. You can edit it by hand or let `gitseed seed add` write it.

The file lives in the gitseed data directory, by default `~/.local/share/gitseed/seed.toml`. See [Files and directories](/GitSeed/guide/reference/files/). If the file does not exist, the defaults below apply.

## Example

```toml
disk_quota = "400GiB"
max_repo = "5GiB"
interval_minutes = 30
listen = "127.0.0.1:7878"

[defaults]
refs = ["*"]
tags = "all"
assets = true

[[follow]]
address = "gitseed://<key>/demo"
refs = ["main"]
tags = "latest:3"
assets = false

[[follow]]
address = "gitseed://<key>/other"
```

## Top-level keys

| Key | Type | Default | Meaning |
|---|---|---|---|
| `disk_quota` | size | `"50GiB"` | Never fetch past this total store size. |
| `max_repo` | size | `"5GiB"` | Skip any project whose selected data is larger. |
| `interval_minutes` | integer | `30` | Minutes between passes. Minimum 1. |
| `listen` | host:port | `"127.0.0.1:7878"` | Web UI, HTTP mirror and webseed address. When it is public, the daemon also announces it on each followed project's gossip rendezvous. |
| `disk_reserve` | size | `"1GiB"` | Never fetch if that would leave less than this free on the disk. |
| `new_publishers` | string | `"quarantine"` | Projects followed by a `[[rule]]` or `adopt` from a publisher you have not approved keep only their signed documents. `"accept"` hosts them at once. |
| `approved` | list | `[]` | Publisher key prefixes approved for automatic following. `gitseed seed approve` adds to it. |
| `schedule` | string | none | Upload speed by UTC time of day, e.g. `"01:00-07:00 full; else 25%"`. Percentages are of `up_kbps` in `config.toml`. `off` pauses uploads. |
| `monthly_up` | size | none | Stop uploading for the rest of the calendar month after this much, e.g. `"2TiB"`. |

**Sizes** are a number plus a unit: `B`, `KiB`, `MiB`, `GiB`, `TiB` (powers of 1024) or `MB`, `GB`, `TB` (powers of 1000). Decimals work: `"1.5GiB"`.

**`listen`:** the default is only reachable from your machine. Use `"0.0.0.0:7878"` to also act as a public HTTP mirror and webseed. Only do that if you want the world to reach it. See [Network settings](/GitSeed/guide/seed/network/).

:::note
`listen` is read when the daemon starts. Changing it needs a restart. So do the settings in `config.toml`.
:::

## `[defaults]`

The rule used for projects that have no rule of their own.

| Key | Type | Default | Meaning |
|---|---|---|---|
| `refs` | list of strings | `["*"]` | Branch patterns to keep. `"*"` is every branch. |
| `tags` | string | `"all"` | Which tags to keep. See below. |
| `assets` | bool | `true` | Also keep release files. |

## `[[follow]]`

One table per project.

| Key | Type | Default | Meaning |
|---|---|---|---|
| `address` | string | required | The `gitseed://<key>/<name>` address. |
| `refs` | list of strings | from `[defaults]` | Branch patterns. |
| `tags` | string | from `[defaults]` | Tag rule. |
| `assets` | bool | from `[defaults]` | Keep release files. |

:::caution
If you change `[defaults]`, set `refs`, `tags` and `assets` explicitly on any follow where the result matters. Run `gitseed seed list` to confirm what each follow uses.
:::

## `[[rule]]`

Follow by publisher or by project instead of by address. Rules apply to every project this machine knows (from imports, followed indexes and pins), so they pick up new projects by themselves. Projects a rule matches are quarantined until approved, unless `new_publishers = "accept"`.

| Key | Type | Default | Meaning |
|---|---|---|---|
| `match` | string | required | `"publisher:<key prefix>"` or `"project:<project id prefix>"`, at least 8 hex characters, or `"host:<url>"` (see below). |
| `refs`, `tags`, `assets` | as above | from `[defaults]` | What to keep. |
| `forks` | bool or string | `false` | For `project:` rules. `false` keeps only the publisher you trust. `true` keeps every fork. `"top:N"` keeps N more, ranked by key continuity (trust, then first seen). |
| `max_repo` | size | top-level | Per-rule size cap. |
| `pin` | bool | `false` | Protect the survival floor from `gc --to-quota`. |

```toml
[[rule]]
match = "project:a1b2c3d4"
refs = ["main", "release/*"]
tags = "v2.*"
forks = "top:5"
pin = true

[[rule]]
match = "publisher:k4f0e9d2"
max_repo = "20GiB"
```

### Following another host

`match = "host:https://host.example"` follows another gitseed host the way PeerTube instances follow each other: this machine seeds every project that host lists at `/index.json`. `gitseed seed follow-host <url>` adds the rule, and `seed unfollow-host` removes it.

Each pass, before syncing, the daemon:

- imports the host's listing (signed documents and records, all re-verified here),
- fetches data from that host first, then from webseeds, mirrors and the swarm,
- posts to the host any signed record it holds that is newer than the host's copy, so an update either side sees first reaches the other at once.

Two hosts that follow each other converge on the same projects at the same versions. A chain (A follows B, B follows C) carries C's projects to A. If a host is unreachable, the last listing it gave is kept. A host can hide a project from you but cannot forge one, and quarantine still applies to its publishers.

```toml
[[rule]]
match = "host:https://host.example"
tags = "latest:3"
```

Branch patterns are globs matched against branch names, for example `main` or `release/*`. You can write them with or without the `refs/heads/` prefix.

## Tags syntax

| Value | Keeps |
|---|---|
| `"all"` | Every tag. |
| `"none"` | No tags. |
| `"latest:N"` | The newest N tags by version order. `latest:3` keeps v2.1, v2.0 and v1.10 from a project that also has v1.9. |
| any other string | Tags matching that glob, for example `"v2.*"`. |

Version order compares numbers, so `v1.10` is newer than `v1.9`. If N cannot be parsed, gitseed keeps one tag.

Release files follow the tag selection. A release file attached to a tag you skipped is not kept. Files not attached to any tag are kept when `assets = true`.

## What is always kept

Whatever your rule says, gc keeps a minimum for every followed project. See [Capacity and takedowns](/GitSeed/guide/seed/capacity/#what-gc-never-deletes). A tiny rule like `refs = ["main"]`, `tags = "none"` still leaves the project recoverable.

## Hot reload

The daemon checks the file's modification time every 10 seconds while it sleeps. When it changes, it logs `seed.toml changed — syncing now` and runs a pass immediately. Commands like `seed add`, `seed rm`, `block` and `seed adopt` all edit this file, so they take effect without a restart.

Each pass re-reads the file, so changes to quotas, rules and `interval_minutes` apply on the next pass.

If the file has a syntax error, the pass fails with `config/sync error (will retry)`. `/health` then reports `"ok": false` with the error. Fix the file and the next check recovers.

:::caution
`gitseed seed add`, `seed rm`, `block` and `seed adopt` rewrite the whole file. Comments you added by hand are lost. Keep notes elsewhere.
:::
