---
title: "Introduction"
description: "What gitseed is, the single goal it is built around, why it is not GitTorrent, Radicle or IPFS, and which parts are built today versus still planned."
sidebar:
  order: 1
---

gitseed is a command-line tool, written in Rust, for hosting git repositories without a host. A repository becomes a set of ordinary BitTorrent files plus a signed manifest. Anyone can find it through the BitTorrent Mainline DHT (millions of nodes, no owner) or through any mirror.

## The goal

> Once someone publishes a repository and one other person has it, no single party should be able to make it disappear or silently replace it.

"Single party" means the author, a host, a registrar, an ISP, a court, or a thief holding the author's key. Everything else in the design is secondary to that sentence.

gitseed is not an attempt to replace everything GitHub does. There are no accounts, stars, CI, web editor or private repositories. Publishing is public and permanent.

## How it looks in use

```sh
gitseed keygen --recovery-out /media/usb/recovery.key
cd myproject
gitseed init
gitseed publish
# prints: gitseed://<key>/myproject

gitseed clone gitseed://<key>/myproject --ref v1.0
```

Your project's address is `gitseed://<key>/<name>`. The key is yours. Nobody has to approve a name, and nobody can take it from you.

## Why not the alternatives

gitseed started from a review of existing designs.

- **GitTorrent** builds a custom packfile on demand for every request. Every download is unique bytes, so there is no swarm and ordinary torrent clients cannot help. Its name registry ran on Bitcoin (Blockname, now dead), it relied on its own bootstrap node, and it has been inactive since about 2020. gitseed keeps its good ideas: the Mainline DHT, signed mutable pointers (BEP44) and a `git clone <proto>://` remote helper.
- **Radicle** is a strong tool for collaboration. Its replication depends on its own small gossip network, though, and torrent clients and seedboxes cannot host its repositories.
- **IPFS** depends on pinning, and its gateways are choke points.
- **git-ssb and hypercore** have small or gone communities.

gitseed rides the existing Mainline DHT instead of growing a network, and its files are plain torrents. Anyone with qBittorrent, Transmission or a seedbox can help keep a project alive.

## What is built

These parts work and are covered by tests:

- keys, `.gitseed` config, `publish`, `release`, `retract`, maintainers and key rotation
- `clone`, `pull`, `verify`, `verify-file`, and the `git clone` / `git push` remote helper
- identity proofs, pinning on first use, and fork detection
- the seeding daemon, quotas, `gc`, `health`, `adopt`, `block`, and an RSS feed
- webseeds and HTTP mirrors, `export` and `import`, and SOCKS proxy support (for example through Tor)
- a local web UI (`gitseed serve`)

- [indexes](/GitSeed/guide/seed/indexes/): `gitseed indexer` with announces, a BEP51 DHT crawl and archive dumps; a full-text `index.sqlite` with a static search site that queries it in place; signed dumps published as torrents under the indexer's key; `index follow` and `index mirror`
- record gossip between hosts, so a DHT eclipse alone cannot hide updates
- [issues and patches](/GitSeed/guide/publish/collaboration/) on a `gitseed/issues` branch, gathered from forks; `forks`, `pull-from` and `import-github`
- a [reproducible, threshold-attested release pipeline](/GitSeed/guide/reference/supply-chain/) and `self-update`
- hosting rules by publisher or project with fork limits, quarantine of new publishers, `disk_reserve`, an upload schedule and a monthly cap
- DNS identity proofs, a file and commit browser in the web UI, and fuzzing of every parser

## Not built

- Dependencies are not vendored or audited with `cargo vet`.
- Gossip runs over HTTP between hosts found on the DHT, not as a BitTorrent extension message. The index record is not in BEP46's binary format. See the [threat model](/GitSeed/guide/reference/threat-model/#known-limitations).

:::caution
Seeding exposes your IP address to peers, as with any BitTorrent client. See the [threat model](/GitSeed/guide/reference/threat-model/).
:::

## Next steps

- [Install gitseed](/GitSeed/guide/start/install/)
- [Try the quick start](/GitSeed/guide/start/quickstart/)
- [Read how it works](/GitSeed/guide/start/concepts/)
