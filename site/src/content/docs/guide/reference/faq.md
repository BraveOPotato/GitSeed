---
title: "FAQ"
description: "Answers to common gitseed questions about permanence, keys, secrets, forks, hosting, privacy, GitHub migration, and what is not built yet."
sidebar:
  order: 5
---

## General

### What is gitseed?

A CLI that publishes a git repository as BitTorrent files plus a signed manifest. People find it through the Mainline DHT or a mirror. See the [introduction](/GitSeed/guide/start/introduction/).

### Is it a GitHub replacement?

For hosting and distributing code, yes. It has no accounts, stars, CI, web editor or private repositories. A "pull request" is a patch on your fork: see [issues, patches and forks](/GitSeed/guide/publish/collaboration/).

### Do I need a server?

No. You need at least one machine, possibly your own, running `gitseed seed`, or a friend or seedbox that holds the data.

### Can I use plain git commands?

Yes, once `git-remote-gitseed` is linked. `git clone gitseed://<key>/<name>` and `git push gitseed://<key>/<name> main` work. If an update needs review, plain `git pull` refuses and points you to `gitseed pull`. See [Install](/GitSeed/guide/start/install/).

## Publishing

### Can I delete a project after publishing?

No. Publishing is public and permanent, which is why the first publish asks you to confirm. Once others hold the data, nobody can recall it.

### I published a secret. What now?

Treat it as leaked and rotate it. `gitseed retract <snapshot>` asks mirrors to stop listing that snapshot, but it is advisory and copies may exist. If the secret is still reachable from a published branch, new clones still get it. Remove it from history and run `gitseed publish --force`.

### What gets published?

Only refs matching `include` in `.gitseed`, which by default means branches and tags. Run `gitseed publish --dry-run` to see exactly what is in and out.

### How big is each update?

Only new history is uploaded, as one small segment. Every 20 segments are compacted into a new base.

### What if I lose my laptop?

Run `gitseed rotate --recovery-key /media/usb/recovery.key` from any clone. Add `--address gitseed://...` if the clone does not record the address. See [Rotating keys](/GitSeed/guide/publish/rotate/).

### What if I lose the recovery key too?

Then nobody can rotate the root. Keep the recovery key somewhere durable and offline, preferably in two places.

### Can I move my project from GitHub?

Yes. Run `gitseed init` first. If you turn on `--require-signed`, existing unsigned tags are listed in `unsigned_ok` and shown as legacy. Add the `gitseed://` address to your GitHub README. See [Migrate from GitHub](/GitSeed/guide/publish/migrate-from-github/).

## Verifying

### What does VERIFIED mean?

The git signature comes from a signer listed in the project's signed policy, and the author's identity is proven by a URL they control. Other statuses are SIGNED, UNSIGNED, UNVERIFIED and FAIL. See [Verdicts](/GitSeed/guide/verify/verdicts/).

### Why is my branch "unsigned"?

Branches are not signed. Verify a signed tag instead, such as `gitseed verify <address> --ref v1.2`.

### What do the exit codes mean?

For `verify` and `verify-file`: `0` OK, `2` failed, `3` signatures fine but nothing proves who owns the key. See [Exit codes](/GitSeed/guide/reference/exit-codes/).

### How is this different from a fork?

A project published under a different key is shown as FORK, even with the same name and history. gitseed never treats it as the original. See [Forks](/GitSeed/guide/verify/forks/).

### Can I trust a mirror website?

Only for discovery. Mirrors can hide projects but cannot forge them. Your own client's verdict is what counts.

## Seeding and privacy

### Can people see my IP address?

Yes. As with any BitTorrent seeding, peers see it. Use a VPN, a seedbox or a SOCKS5 proxy. See [Network and privacy](/GitSeed/guide/seed/network/).

### Can I use qBittorrent or Transmission?

Yes for the files. `gitseed seed rss` produces an RSS feed of magnet links with webseeds. Plain clients cannot apply rules or verify trust. `gitseed seed import-blobs` adopts files they downloaded. See [Torrent clients](/GitSeed/guide/seed/torrent-clients/).

### How do I stop hosting something?

`gitseed block <address>` stops hosting, serving and listing the project and frees its space. `gitseed unblock` reverses it. `gitseed seed rm` plus `gitseed gc` removes it without blocking.

### What does gc never delete?

For each followed project, gc keeps the latest default branch, the first-ever snapshot, and every signed document.

## Status

### Is the DHT crawler built?

Yes. An indexer with `crawl = true` finds projects on the DHT with no announce. Record gossip, archive dumps, the threshold-attested release pipeline and issues and patches are built too. See the [threat model](/GitSeed/guide/reference/threat-model/#known-limitations) for how they differ from the design.

### How do I search everything?

Follow one or more indexes: `gitseed index follow <key or URL>`. Search then works offline. See [indexes](/GitSeed/guide/seed/indexes/).
