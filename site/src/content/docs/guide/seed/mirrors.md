---
title: "Mirrors and search"
description: "Export a self-contained gitseed mirror, import one from a URL, folder or USB stick, search offline, and host a mirror on a static site or onion service."
sidebar:
  order: 6
---

A mirror is a folder of static files. It holds signed documents and data for the projects you choose. You can put it on any web host, an onion service or a USB stick. It needs no running software.

Mirrors give people a second way to find projects when the DHT is blocked or empty.

## Export a mirror

```sh
gitseed export /srv/www/gitseed
```

This writes your known projects into the folder. To limit it, list addresses:

```sh
gitseed export /srv/www/gitseed gitseed://<key>/demo gitseed://<key>/other
```

The folder contains:

| Path | What it is |
|---|---|
| `index.json` | The list of projects, their signed documents and DHT records. |
| `blobs/<sha256>` | Every file the listed projects need, named by hash. |
| `p/` and `index.html` | A searchable static website (disable with `--site false`). |

Details:

- Only projects this machine holds (cloned, followed or published) are included. Projects you only know from an imported index are not.
- Blocked projects are left out.
- Files are hard-linked when possible, so an export costs little extra disk.
- Exporting into a folder that already has a mirror merges with it. Newer snapshots replace older ones. Several people can feed one mirror.

Run the command again, for example from cron, to keep a mirror fresh.

## Host it

Copy the folder to any static host: nginx, S3-style storage, GitHub Pages-like hosting or a cheap VPS. Nothing else is needed.

```sh
gitseed export ./mirror
rsync -a ./mirror/ you@host:/var/www/gitseed/
```

For an onion service, serve the folder with any web server and point a Tor hidden service at it. Share the `.onion` address.

The site shows a banner that it is a public mirror for discovery only. Visitors must check what they download with the gitseed client.

:::note
The seeder daemon is also a live mirror. With `listen = "0.0.0.0:7878"` it serves `/index.json` and `/blobs/<sha256>` in the same layout. See [seed.toml reference](/GitSeed/guide/seed/seed-config/).
:::

## Import a mirror

```sh
gitseed import https://mirror.example/
gitseed import /media/usb/gitseed
gitseed import http://abcdef...onion/       # needs proxy = "socks5://..." in config.toml
```

```text
learned 24 projects from https://mirror.example/. They are NOT trusted until you verify them.
```

`import` reads `index.json`, stores the signed DHT records, and downloads each project's policy and manifest. It does not download the code. Projects go into your local catalog. Nothing becomes trusted. Verify a project before you rely on it. See [Verifying a project](/GitSeed/guide/verify/verify/).

Entries are checked on the way in. An entry is skipped, with a message, if its signatures are wrong or its address does not belong to the key that signed it.

## Use mirrors to clone

To fetch data from a mirror, add it to `config.toml`:

```toml
mirrors = ["https://mirror.example/", "/media/usb/gitseed"]
```

Or set `GITSEED_MIRRORS=https://mirror.example/` for one command. gitseed tries local files, mirrors and the swarm, and checks every file against its hash. See [Network settings](/GitSeed/guide/seed/network/).

## Search

```sh
gitseed search rust http
```

```text
rusty-http  d7df-145e-4e61  [trusted]
    A small HTTP client
    gitseed://d7df.../rusty-http
```

Search is offline. It looks at projects you have cloned, followed or imported, and at [indexes you follow](/GitSeed/guide/seed/indexes/). Every word must appear in the name, description, topics or README.

Results are ordered by trust, then by which key your machine saw first. Never by date or by claims, because both are free to fake. If several publishers share the same code, the line says how many.

## Why a mirror can hide but not forge

A mirror owner controls what the mirror lists. So a mirror can leave a project out, or serve an old copy. It cannot make up a project, because:

- every policy and manifest is signed by the project's key,
- every file is named by its sha256 and is re-hashed when downloaded,
- `import` rejects an entry whose address does not belong to the signing key,
- your client refuses a rollback to an older snapshot than one it has seen.

So hiding is the worst a mirror can do. Import from several mirrors and the hider loses. See [Threat model](/GitSeed/guide/reference/threat-model/).
