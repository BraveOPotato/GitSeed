---
title: "Indexes and the search site"
description: "Follow an index for offline search, mirror one as a public site, run an indexer that verifies projects and publishes a signed dump as a torrent, announce projects, archive dumps and the DHT crawl."
sidebar:
  order: 8
---

An index is how people find projects without knowing an address. It is a [mirror](/GitSeed/guide/seed/mirrors/) folder plus two things:

- `index.sqlite`, a full-text (FTS5) database of every project's name, description, topics and README excerpt;
- a static search page that queries that database **in place** with HTTP range requests, so a visitor downloads only the few pages a search touches. It works on any static host, an onion service, or `file://` (there it falls back to a small embedded list).

Nothing in an index is trusted. Every entry is signed by its publisher, and your client re-verifies it. An index can hide a project, never forge one, so follow more than one.

## Follow an index

```sh
gitseed index follow https://index.example.org
```

```text
following index 040b-7e13-e197-be38-590b (040b7e13…)
note: the key came from https://index.example.org — compare its fingerprint with one the index operator published elsewhere
42 projects, dump of 2026-11-27 17:25 UTC
```

An index is known by its **key**. The operator signs every dump with it. After the first follow you can drop the URL: `gitseed index follow <key>` finds the newest dump through a DHT record under that key and downloads it over BitTorrent.

Following keeps a verified local copy in your data directory:

- `gitseed search` and `gitseed index search` work offline;
- the copy is an offline **source** for every signed document it holds (and, for archive dumps, the code itself): `gitseed clone` works with no network if the dump carries the project;
- `gitseed seed` updates followed indexes every pass and seeds them, so every follower is another copy of the index.

Every file is checked against the signed `dump.json` before the old copy is replaced. A mirror that changes one byte is refused.

```sh
gitseed index list
gitseed index update
gitseed index search static site generator
gitseed index unfollow <key>
```

## Archive dumps

An archive dump also embeds the latest default-branch data (and newest tag) of every small project. Follow one with `--archive` and you seed all of those projects, which keeps niche projects alive when their last seeder leaves:

```sh
gitseed index follow <key> --from https://index.example.org --archive
```

## Mirror an index

```sh
gitseed index mirror <key> --from https://index.example.org --listen 0.0.0.0:7881
```

This follows the index, keeps it current, seeds its torrent, and serves the folder as a public site. You can also download `dump.torrent` with any BitTorrent client and serve the folder with any web server that supports range requests.

## Run an indexer

```sh
gitseed indexer
```

```text
indexer key b4bb-3611-026d-91ec-8e04  (followers: gitseed index follow b4bb3611… --from http://<this host>)
serving the index on http://127.0.0.1:7880 · announces: POST /api/announce
2026-11-27 17:25 dump 83f1d9d2b6bb · 22 files · 3 added, 0 refused · record published on the DHT
```

Each pass, the indexer:

1. merges other indexes listed in `sources` (their entries are re-verified);
2. optionally crawls the DHT (`crawl = true`, BEP51): it samples infohashes from DHT nodes, keeps the ones whose torrent is a small single file named by its sha256 (how gitseed stores documents), downloads them, and keeps signed manifests and policies. No announce is needed;
3. verifies every announced, crawled or listed project with the same checks as `gitseed verify`;
4. for an archive, fetches the latest default-branch data of each project up to `archive_max_repo`, and checks that the root commits a manifest claims are really in its data. Entries whose claim is false are marked;
5. writes the dump next to the live one, signs it, swaps it in, points its DHT record at it, and seeds it.

It reads `indexer.toml` in the data directory:

| Key | Default | Meaning |
|---|---|---|
| `dir` | `<data>/indexer/site` | Where the dump is written. |
| `listen` | `127.0.0.1:7880` | Serves the dump and accepts announces. Use `0.0.0.0:7880` to be public. |
| `key` | `indexer` | Name of the indexer's own key (created on first run). |
| `interval_minutes` | `30` | Minutes between passes. An announce starts a pass early. |
| `sources` | `[]` | Other indexes: index keys, mirror URLs or folders. |
| `crawl`, `crawl_seconds` | `false`, `120` | BEP51 DHT crawl and its time budget per pass. Off under a proxy (UDP would bypass it). |
| `archive_max_repo` | `"0"` | Above 0, an archive dump with projects up to this size. |
| `announces_per_hour` | `30` | Per publisher key. One announce per project per minute. |
| `max_projects_per_key` | `50` | Stops one key from flooding the index with names. |
| `self_project` | none | The gitseed project's address: its newest signed release ships in `bin/`. |

**Moderation** uses the same `blocked.txt` as hosting (`gitseed block`). The blocklist is published in every dump's `index.json`, so anyone can see what an index leaves out.

## Announce a project

```sh
gitseed announce --to https://index.example.org
```

Or set `announce = ["https://index.example.org"]` in `config.toml`, and `gitseed publish` announces every time.

## What a dump contains

| File | What it is |
|---|---|
| `dump.json` | The signed root: every other file with its sha256, and the infohash of `dump.torrent` |
| `dump.torrent` | One torrent of the whole folder, for any BitTorrent client |
| `index.json` | Entries, signed records, the blocklist, and DHT bootstrap nodes |
| `index.sqlite` | The full-text database |
| `index.html`, `search.js`, `search-data.js`, `sqljs/` | The search site ([sql.js-httpvfs](https://github.com/phiresky/sql.js-httpvfs), Apache-2.0, vendored) |
| `p/*.html` | One discovery page per project |
| `blobs/` | Signed documents, and for archives the code |
| `bin/` | gitseed binaries, if `self_project` is set. Check them with `gitseed self-update`, never by trusting the page. |

The bootstrap nodes in a dump are remembered by followers, so new installs can join the DHT even if the public router names are seized.
