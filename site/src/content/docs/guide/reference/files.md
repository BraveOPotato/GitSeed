---
title: "Files and directories"
description: "Every file and directory gitseed reads or writes, including .gitseed in your repo, the data directory with keys, blobs and seed.toml, and its environment variables."
sidebar:
  order: 3
---

gitseed keeps its state in one data directory and one file in each project you publish. This page lists all of it.

## In your repository

### `.gitseed`

A TOML file at the root of the repo, written by `gitseed init` and updated by `publish` and `rotate`. Commit it. See [Initialising a repo](/GitSeed/guide/publish/init/).

| Key | Meaning |
|---|---|
| `name` | Project name. |
| `key` | Name of the key in `keys/` used to sign. Default `default`. |
| `address` | Set when you are a maintainer but not the root key holder. The first publish writes it. |
| `include` | Refs to publish. Default `refs/heads/*` and `refs/tags/*`. |
| `description`, `license`, `topics` | Metadata shown in search and the web UI. |
| `webseeds` | HTTP URLs that also serve the project's files. |
| `require_signed` | `none`, `tags` or `all`. |
| `git_signers` | SSH allowed-signer lines. |
| `unsigned_ok` | Refs exempt from `require_signed`. |
| `proofs` | Identity proof URLs. |
| `maintainers` | Co-maintainers, with optional scope and expiry. |

### Git config

gitseed stores a few values in the repo's own git config:

| Key | Meaning |
|---|---|
| `gitseed.address` | The project this clone belongs to. |
| `gitseed.refs` | Which refs a partial clone fetched. |
| `gitseed.delay` | Hours to wait before taking updates. You set this one. |

## The data directory

Everything else lives in one directory. gitseed chooses it in this order:

1. `$GITSEED_HOME`, if set.
2. `$XDG_DATA_HOME/gitseed`, if set.
3. `~/.local/share/gitseed`.

It creates `keys/`, `blobs/`, `projects/`, `records/` and `tmp/` on first use.

| Path | What it holds | Safe to delete? |
|---|---|---|
| `keys/<name>.key` | Your signing key, 32 bytes as hex, mode 0600. | **No.** Back it up. |
| `keys/<name>.next.key` | The recovery key, if you did not use `--recovery-out`. Move it offline. | **No.** |
| `keys/<name>.next.pub` | The recovery public key. | No. |
| `blobs/` | The file store: every segment, release file and signed document, named by sha256. | Use `gitseed gc`. |
| `projects/<id>.json` | Your trust state for each project: pinned key, history, last snapshot. | No. It holds your pins. |
| `records/<id>.json` | Newest signed DHT records seen, kept to republish and mirror. | Rebuilt over time. |
| `repos/<id>.git` | Bare git cache of each cloned or followed project. | Yes, rebuilt from `blobs/`. |
| `staging/` | Scratch repos used while publishing with `git push`. | Yes. |
| `tmp/` | Partial downloads and scratch files. | Yes, when nothing is running. |
| `seed.toml` | Seeder rules. See [seed.toml reference](/GitSeed/guide/seed/seed-config/). | You edit it. |
| `config.toml` | Network settings. See [Network settings](/GitSeed/guide/seed/network/). | You edit it. |
| `blocked.txt` | One blocked address per line. `#` starts a comment. | Deleting it unblocks. |
| `catalog.json` | Projects learned from imported mirrors, followed indexes, announces and crawls, not trusted. | Yes. |
| `indexes.toml`, `indexes/<key>/` | Followed indexes and a verified local copy of each dump. Each copy is also an offline mirror. | Yes (`gitseed index update` refetches). |
| `indexer.toml`, `indexer/site/` | Settings and output of `gitseed indexer`. | The site is rebuilt every pass. |
| `dht-nodes.txt` | DHT nodes remembered from earlier runs and from index dumps, used to bootstrap. | Yes. |
| `traffic.json` | Bytes uploaded this month, for `monthly_up`. | Yes. |
| `crawl-seen.txt` | Infohashes the crawler already checked. | Yes. |
| `health.json` | Last daemon pass, served at `/health`. | Yes. |

:::danger
Losing `keys/<name>.key` means you can no longer publish as that key. Without the recovery key you cannot rotate either. Back up both, offline. See [Keys](/GitSeed/guide/publish/keys/).
:::

Moving the data directory moves everything: copy it, then set `GITSEED_HOME`. The systemd unit from `gitseed seed systemd` sets `GITSEED_HOME` for you. See [Running unattended](/GitSeed/guide/seed/unattended/).

## Files you export

`gitseed export <dir>` writes a [mirror](/GitSeed/guide/seed/mirrors/):

```text
<dir>/index.json
<dir>/blobs/<sha256>
<dir>/index.sqlite                                (FTS5 full-text index, read in place by the search page)
<dir>/index.html, search.js, search-data.js, sqljs/ and p/<key>.<name>.html   (unless --site false)
<dir>/dump.json and dump.torrent                    (indexer dumps only: the signed file list and its torrent)
<dir>/bin/                                          (indexer dumps with self_project: the gitseed release files)
```

## Environment variables

| Variable | Used for |
|---|---|
| `GITSEED_HOME` | Data directory. |
| `XDG_DATA_HOME`, `HOME` | Default data directory location. |
| `GITSEED_KEY_FILE` | Use this key file instead of `keys/<name>.key`. For CI. |
| `GITSEED_YES_FOREVER` | Skip the first-publish permanence prompt (`git push` path). |
| `GITSEED_TRUST_NEW_KEY` | Accept an unknown key without asking (`git clone`/`pull` helper). |
| `GITSEED_ACCEPT_WARNINGS` | Accept updates that need review (`git pull` helper). |
| `GITSEED_MIRRORS` | Extra mirrors. |
| `GITSEED_PEERS` | Extra BitTorrent peers. |
| `GITSEED_BOOTSTRAP` | DHT bootstrap nodes. |
| `GITSEED_NO_DHT` | Turn the DHT off. |
| `GITSEED_SWARM_TIMEOUT` | Swarm download timeout in seconds. Default 120. |
| `GIT_DIR` | Set by git when it runs the `git-remote-gitseed` helper. |

The `GITSEED_TRUST_NEW_KEY` and `GITSEED_ACCEPT_WARNINGS` variables turn off safety prompts. Use them only in CI and scripts you control.

## Executables

The same binary acts as `git-remote-gitseed` when it is invoked under that name. Symlink it onto your `PATH` to enable `git clone gitseed://...`. See [Installation](/GitSeed/guide/start/install/).
