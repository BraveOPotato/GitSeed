---
title: "Threat model"
description: "The adversaries gitseed is designed against, the guarantees it gives, what it cannot protect such as seeder IP exposure, and its known limitations."
sidebar:
  order: 4
---

This page says what gitseed protects, what it does not, and what is still missing. Read it before relying on gitseed for something that matters.

## The guarantee

Once a project is published and one other person holds the data, no single party can make it disappear or silently replace it. "Single party" covers the author, a host, a registrar, an ISP, a court, and a thief holding the author's publishing key.

"Silently" matters. gitseed cannot stop a legitimate key from publishing a bad update. It makes sure you are told, and that older versions stay available.

## Adversaries considered

- **A state or legal adversary** that can seize domains and hosts, pressure companies, block traffic, or ask for takedowns.
- **A thief with the publishing key**, who wants to push a backdoor or freeze the project.
- **A hostile or malicious mirror** that serves wrong data or a wrong clone command.
- **A malicious maintainer**, or a key that was added by mistake.
- **An impostor** with a lookalike key, a typosquat or a fork posing as the original.
- **A network attacker** who eclipses the DHT or rolls records back.

## What gitseed defends against

| Attack | Result |
|---|---|
| A host or mirror domain is seized | No central host exists. Other mirrors, onion mirrors and local copies keep working. |
| Every mirror is shut down | You can still clone by address. A local copy can be exported again. |
| A stolen key publishes an empty or rewritten update | Old snapshots stay fetchable, a rewrite warning fires, and tags are immutable. |
| A stolen key publishes a fast-forward backdoor | With `require_signed`, new tags need a git signature from a listed signer, so the stolen key alone is not enough. Otherwise `gitseed pull` shows new commits, the signer and unusual changes before updating a checkout. |
| A stolen key sets a huge sequence number to freeze the project | Rejected. Sequence numbers are timestamps and future values are refused. |
| A rolled-back record | The client remembers the highest sequence number per key and warns on a rollback. |
| A manifest paired with a different bundle | The manifest pins the sha256 of every segment, and the ref sets must match exactly. |
| `refs/replace` tricks or malicious git objects | Rejected. `transfer.fsckObjects` is always on. |
| A moved tag | Fails loudly. The last good state stays. |
| A snapshot signed by a non-maintainer, or a revoked key | Fails. |
| A modified release file | A changed file that was already published counts as a failure. A new file in an existing release gives a warning. |
| A lookalike key or fork | Shown as FORK. Lookalike keys are flagged. A key you pinned must match. |
| A malicious web mirror | Web mirrors are untrusted UI. Only your client decides what is verified. |
| A blocked BitTorrent protocol | Webseeds, HTTPS, onion services and USB copies carry the same signed files. |
| A takedown request to a hoster | `gitseed block` stops hosting one project and frees its space. |

## What gitseed does not protect

### Seeders' IP addresses

This is the main limitation. As with any BitTorrent client, peers in the swarm can see your IP address when you download or seed. gitseed does not hide it.

You can send all TCP traffic through a SOCKS5 proxy such as Tor, bind BitTorrent to a VPN interface, or run a seedbox. See [Network and privacy](/GitSeed/guide/seed/network/). Legal pressure on individual seeders is not solved by the design.

### Secrets you publish

Publishing is public and permanent. `gitseed publish` scans for keys and tokens, but a scan misses things. `gitseed retract` is advisory: it asks mirrors to stop listing a snapshot, but copies may already exist. If a secret is published, treat it as leaked and rotate it.

### Bad code from a trusted signer

gitseed proves who signed a ref, not that the code is safe. A maintainer you trust can still publish harmful code. Signature checks make this attributable and visible, not impossible.

### Unsigned branches

A branch has no signature, so it is never `VERIFIED`. Verify a signed tag instead.

### Compromise of both keys

If a thief gets the publishing key and the recovery key, they can take the project. Keep the recovery key offline.

### Availability with no seeders

Data lives only where someone holds it. If every holder disappears, the project is gone. The `health`, `adopt` and webseed features exist to help, but they need people to run them.

### The local machine

If an attacker controls your computer, they control your keys and your client's verdicts.

## Known limitations

Built since the first release of this guide: the [BEP51 crawl](/GitSeed/guide/seed/indexes/#run-an-indexer), record gossip between hosts, [archive dumps](/GitSeed/guide/seed/indexes/#archive-dumps), the [reproducible, threshold-attested release pipeline](/GitSeed/guide/reference/supply-chain/), fuzzing of every parser, and [issues and patches](/GitSeed/guide/publish/collaboration/).

How some of them differ from the design:

- **Gossip** does not use a BEP10 message inside BitTorrent connections (the BitTorrent library has no hook for one). Public hosts announce their HTTP port on a per-project DHT rendezvous, in a different part of the keyspace than the records, and clients swap signed records with them. An attacker who eclipses a record's DHT lookup must also eclipse the rendezvous, every mirror and every index dump.
- **The index record** is a BEP44 item pointing at the signed `dump.json`. Its value is gitseed's JSON pointer, not BEP46's bencoded infohash, so generic BEP46 clients cannot follow it. Any BitTorrent client can still download `dump.torrent`.
- **Dependencies** are pinned and built `--locked`, but not vendored or audited with `cargo vet`.

Other limits to know:

- Identity proofs must be `https://<domain>/.well-known/gitseed` or a `dns:<domain>` TXT record. Pages that anyone can comment on are not accepted.
- Issues and patches from forks are signed only by the fork's key. Their author names are claims.
- Retraction is advisory.
- An index can hide projects. Follow several, and keep the crawl as a fallback.

## Practical advice

- Set `--require-signed tags` and list your git signers.
- Keep the recovery key offline, and commit `.gitseed`.
- Add a `--proof` URL so users see `VERIFIED`.
- As a user, verify a signed tag, not a branch.
- As a hoster, use a VPN or proxy if your IP matters.

## Related pages

- [Core concepts](/GitSeed/guide/start/concepts/)
- [Verdicts](/GitSeed/guide/verify/verdicts/)
- [Rotating keys](/GitSeed/guide/publish/rotate/)
