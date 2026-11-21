---
title: "Seeding with a torrent client"
description: "Seed gitseed projects with qBittorrent or Transmission using the RSS feed or magnet links, use webseeds, and adopt downloaded files with seed import-blobs."
sidebar:
  order: 5
---

gitseed publishes ordinary BitTorrent files. Any torrent client can download and seed them. You do not have to run the gitseed daemon to help.

The difference: a plain client only moves bytes. It does not verify signatures, track updates or free space for you. The gitseed daemon does.

## How the files are shaped

- Each history segment, release file and signed document is its own single-file torrent.
- The file is named by its sha256 hash.
- The torrent is deterministic, so the same file always has the same infohash. Unchanged files are shared across snapshots.

This is why a plain client can seed a project. It only needs the file and its magnet link.

## Follow updates with RSS

If you run a gitseed seeder, it can list its files as an RSS feed of magnet links. Point your client's RSS downloader at it.

```sh
gitseed seed rss > feed.xml        # print the feed
```

The running daemon also serves it:

```text
http://127.0.0.1:7878/rss.xml
```

The feed has one item per file your rules select: `<project> history part N` and `<project> release <tag> <file>`. Each item is a magnet link:

```text
magnet:?xt=urn:btih:<infohash>&dn=<sha256>&ws=http://127.0.0.1:7878/blobs/<sha256>
```

`dn` is the file name, the sha256. `ws` is a webseed pointing at the seeder.

### qBittorrent

1. Open View, RSS Reader, then New subscription. Enter the feed URL.
2. Open RSS downloader rules and add a rule for that feed. A rule with no filter downloads everything.
3. Pick a save folder, for example `~/Downloads/gitseed`.

### Transmission

Transmission has no built-in RSS. Use a watcher such as a small script that reads `rss.xml` and calls `transmission-remote -a <magnet>`, or add the magnet links by hand.

## Webseeds

Each item's `ws=` URL is a webseed. A client that supports webseeds fetches the file over plain HTTP from `/blobs/<sha256>` on the seeder, and also joins the swarm.

The URL in the feed is built from your `listen` setting, with `0.0.0.0` replaced by `127.0.0.1`. That works for a client on the same machine. For a client elsewhere, either serve the feed at a public name and edit the host in the links, or rely on the swarm.

:::note
Webseeds help most when a project has few peers. A publisher can also list webseed URLs in `.gitseed` (the `webseeds` key). Clients fall back to those if the swarm is empty. See [Publishing](/GitSeed/guide/publish/publishing/).
:::

## Bring downloaded files into gitseed

Files a plain client downloads sit in a normal folder. Tell gitseed about them with `import-blobs`:

```sh
gitseed seed import-blobs ~/Downloads/gitseed
```

```text
imported 12 files, 0 rejected (content does not match the sha256 name), 3 ignored (not named by a sha256). Run `gitseed seed` to seed them.
```

For each file whose name is a 64-character sha256, gitseed checks that the content hashes to that name. Matching files are copied into the store. Files that do not match are rejected. Other files are ignored. Files you already have are skipped.

:::tip
Because every file is checked against its hash, a bad or tampered download cannot get in. A client you do not trust can be your downloader.
:::

Importing a file does not follow the project. It sits in the store until a rule needs it or gc removes it. To keep it, follow the project: `gitseed seed add <address>`. See [Seeding projects](/GitSeed/guide/seed/seeding/) and [Capacity and takedowns](/GitSeed/guide/seed/capacity/).

## Seeding with only a torrent client

To help without gitseed at all, download the magnet links and leave them seeding. Keep the original file name (the sha256) and do not edit the file. The torrent client then serves it to everyone, and gitseed users find it through the DHT.

A client does not republish the signed DHT records that let people find a project. Run the gitseed daemon if you want to host that part too.
