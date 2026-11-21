---
title: "Core concepts"
description: "How gitseed works, from the gitseed:// address and signed manifest to one-torrent-per-file snapshots, DHT records, maintainers, recovery keys and mirrors."
sidebar:
  order: 4
---

This page explains the pieces. You do not need it to use gitseed, but it explains why the safety checks exist.

## The address

A project is named by `gitseed://<key>/<name>`.

- `<key>` is the project's **root public key**, encoded as text. It identifies the project.
- `<name>` is the project name from `.gitseed`.

There is no registry. Nobody approves a name. The same name under a different key is a different project, and gitseed shows it as a fork or impostor, never as the original.

## Snapshots and files

Each publish creates a **snapshot**: a signed description of the repository at that moment, plus the files it needs. Every file is its own deterministic single-file torrent:

- **segments**, which are git bundle files
- **release files** (binaries, notes)
- **signed documents**: the manifest and the policy

Because the torrents are deterministic and per file, an unchanged file has the same hash in every snapshot. Hosters store it once.

### Segments and compaction

The first publish makes a base segment holding the full history. After that each publish adds one small incremental bundle with only the new commits. Every 20 segments are compacted into a new base.

Each ref in the manifest lists the minimal chain of segments it needs. That is why `gitseed clone --ref v1.2` downloads only part of the data.

### What is published

Only refs matching `include` in `.gitseed`. By default that is branches and tags. Stashes, remotes, notes and `refs/replace` are never published.

## The manifest

The **manifest** is the document that binds everything together. A maintainer signs it with their ed25519 key. It lists:

- the ref to commit map
- the sha256 and size of every segment
- the release files and their sha256 values
- the previous snapshot it follows
- the policy it was made under

A client checks that every file matches its sha256, that `git bundle verify` passes, and that the refs in the bundles match the manifest exactly. Swapping in a different bundle fails the check.

## DHT records

gitseed stores small signed records in the BitTorrent Mainline DHT using BEP44 (mutable items). There are two kinds.

- **Policy record.** Signed by the root key. It says who the maintainers are, which keys are revoked, and commits in advance to the next root key.
- **Snapshot pointer.** Signed by a maintainer. It points at the newest manifest.

To resolve an address, a client reads the policy, reads the pointers of the listed maintainers, and takes the newest snapshot that chains correctly.

The record sequence number is a unix timestamp in microseconds. Clients reject numbers far in the future, so an attacker cannot lock a project by setting a huge value. Each client also remembers the highest number it has seen per key and warns on a rollback.

Anyone can re-publish a signed record without being able to change it. Seeders do this, so records outlive their authors.

## Policy and maintainers

The root key signs only policy changes, which are rare. **Maintainer keys** sign snapshots. A solo developer's root key is also their maintainer key.

- `gitseed maintainer add <key>` adds a maintainer.
- `--scope 'refs/tags/v*'` limits a key to matching refs. Use this for CI.
- `--expires-days N` makes a key expire.

Signed policy also holds `require_signed` (`none`, `tags` or `all`) and the git signers, whose SSH public keys must sign tags or commits. This is a second layer. A stolen gitseed key alone cannot publish a signed tag.

## The recovery key

`gitseed keygen` makes two keys: the publishing key and a **recovery key**. The policy commits to the recovery key's hash in advance. If your machine is lost or stolen, `gitseed rotate --recovery-key <file>` makes the recovery key the new root and revokes the old one. Clients follow the rotation automatically, and your address does not change.

A thief with only the publishing key cannot do this, because the successor was fixed before the theft. Keep the recovery key offline.

## Identity and trust

A key proves nothing about who owns it. gitseed offers three ways to bind it to a person.

- **Proof URL.** The author serves `gitseed key: <key>` at `https://<domain>/.well-known/gitseed`. Every client fetches it and shows `VERIFIED`.
- **Pinning.** After you accept a key once, it is `PINNED`. A different key under the same address is a failure.
- **Git signatures.** Tags are signed with SSH keys listed in policy, so the signer is checked as well as the publisher.

All these checks run on your machine. See [Verdicts](/GitSeed/guide/verify/verdicts/).

## Tags and history

- Tags are immutable on your machine. A moved tag fails.
- A rollback to an older snapshot fails.
- A rewritten (non-fast-forward) branch triggers a warning and `gitseed pull` stops to ask.
- Mirrors keep every earlier snapshot, so history stays fetchable even after a forced "empty" update.

## Transports, webseeds and mirrors

A snapshot is just a signed manifest plus files with known hashes. The client can fetch the files from any source and verifies them the same way:

- BitTorrent swarm peers
- BEP19 webseeds and plain HTTPS
- onion services, through a SOCKS proxy
- an exported folder or USB stick (`gitseed export`, `gitseed import`)

Mirrors can hide a project but cannot forge one. Importing from several mirrors defeats censorship. A mirror website is for discovery only, and only your own client's verdict counts. See [Mirrors](/GitSeed/guide/seed/mirrors/) and [Network](/GitSeed/guide/seed/network/).

## Next steps

- [Threat model](/GitSeed/guide/reference/threat-model/)
- [Publishing guide](/GitSeed/guide/publish/publishing/)
