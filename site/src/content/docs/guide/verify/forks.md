---
title: "Forks and impostors"
description: "How gitseed labels other publishers of the same code, flags lookalike keys and impostor domains, and why mirror websites are only for discovery."
sidebar:
  order: 4
---

On GitHub, a fork lives under a name you can read, and the site tells you which is the original. In gitseed there is no central site, so the client does this work. It uses keys, not names.

## Same code, different key

A project address contains the publisher's key: `gitseed://<key>/<name>`. Two projects with the same name and the same history are still different projects if the keys differ.

gitseed never merges them. If you verify one, and your machine knows of others with the same root commits, you see a separate block:

```text
  OTHER PUBLISHERS of this history — different keys, NOT this author:
    03a1-77c2-…  demo             claims (unchecked): no identity          last update 2026-11-20 14:03 UTC
    9f20-31ab-…  demo             claims (unchecked): example.org          last update 2026-11-21 10:41 UTC  ⚠ LOOKALIKE KEY
```

The web view shows the same list under "Other publishers of the same history".

"Claims (unchecked)" matters. gitseed knows what domain the other publisher says it owns, but did not check it for you. Do not read that column as proof.

:::note
gitseed only lists other publishers it already knows about: projects from your clones, your seed list and indexes you imported. It does not search the whole network for forks.
:::

## Forks you make

A clone of someone else's project never turns into a new project by accident. If you run `gitseed publish` in a clone:

- if you are a maintainer of the original, it publishes there,
- otherwise it refuses.

To publish your own copy, say so with `gitseed publish --fork`. Your copy gets your key in the address, so people can tell it apart from the original.

## Lookalike keys

An attacker can generate keys until one starts with the same characters as a real author's key. People often compare only the first few characters. gitseed flags this: two different keys whose first four hex characters match show `⚠ LOOKALIKE KEY` ("Lookalike key" in the web view, where each publisher's seed-head glyph also makes the difference visible).

When you see it, compare the whole fingerprint, not the start. Always copy the address from the author's own site or README.

## Impostors

An impostor claims to be the author. The strongest check gitseed does is a domain proof. If you verified the real author at `example.org`, and another publisher of the same history lists `example.org` as its proof domain but the page at that domain names a different key, gitseed shows:

```text
✖ claims the SAME domain as the verified author, whose page lists a different key: IMPOSTOR
```

This works because the real author controls the page and the impostor does not. If the real author has no identity proof, gitseed cannot tell which one is genuine. It shows both as different publishers and leaves the decision to you.

How to decide which publisher to trust:

1. Ask where the address came from. Prefer the author's own website, release announcement or README.
2. Look for `VERIFIED` identity from a domain you recognise.
3. If the identity is `UNKNOWN`, compare the full fingerprint through a second channel.
4. Treat a lookalike key as hostile until you have proved otherwise.

## Mirror websites are discovery only

A mirror is a static website or folder that lists projects. Mirrors are useful for finding projects and for downloading data when no peers are online. They cannot make a project trusted.

- A mirror can hide a project. It cannot forge one, because every document is signed and gitseed checks the signatures on your machine.
- A mirror page can still say anything in its HTML, including "verified". gitseed's exported pages carry a banner saying they are for discovery only, and show the publisher key as "CLAIMED".
- The commands on a mirror page, like `gitseed clone …`, come from the mirror too. Copy the address from the author's own site.

Only your own client's verdict counts. The local web UI at `127.0.0.1:7878` is part of your client, so it does verify. See [Web UI](/GitSeed/guide/verify/web-ui/).

Importing from several mirrors helps against censorship, because one mirror hiding a project does not matter if another lists it. `gitseed import` marks everything it learns as not trusted until you verify it.
