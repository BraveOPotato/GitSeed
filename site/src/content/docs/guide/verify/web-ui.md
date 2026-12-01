---
title: "Local web UI"
description: "Run gitseed serve to browse and verify projects in your browser at 127.0.0.1:7878, see which pages exist, and learn why not to expose it publicly by accident."
sidebar:
  order: 5
---

If you prefer a browser to a terminal, `gitseed serve` shows the same verification view as a web page.

```sh
gitseed serve
```

```text
gitseed web UI on http://127.0.0.1:7878
```

Open that address. The server runs until you stop it with Ctrl-C. It listens on your machine only by default.

## Why this one is trustworthy

The web UI runs inside your own gitseed client. It resolves projects, fetches data and checks signatures itself, exactly like `gitseed verify`. That is different from a public mirror website, which only shows what the mirror owner wants you to see. See [Forks and impostors](/GitSeed/guide/verify/forks/).

## Pages

| Path | What it shows |
|---|---|
| `/` | Home page with a search box for the projects your machine knows. |
| `/p/<key>.<name>` | One project, laid out like a GitHub repository: verdict, files, README and an About column. |
| `/p/<key>.<name>/releases` | Every release, tag and branch with its verdict and release files, and other publishers of the same history. |
| `/index.json` | The index of projects your machine knows, as JSON. |
| `/rss.xml` | RSS feed of magnet links for BitTorrent clients. |
| `/health` | Seeder status from the last daemon run, as JSON (`{}` if there is none). |
| `/blobs/<sha>` | A stored file by its sha256, so peers and webseeds can download it. |
| `/p/<key>.<name>/tree?ref=…&path=…` | Files of a published branch or tag, from the verified local copy, folders first. Also `blob` (with line numbers you can link to, e.g. `#L12`), `log` (commits grouped by day) and `commit` (the diff, file by file) pages. A folder's README is rendered under its file list, and `.md` files render in `blob` (add `&view=source` for the text). |
| `/p/<key>.<name>/raw?ref=…&path=…` | The exact bytes of one file, served as plain text (never HTML), with `nosniff` and a sandboxing CSP. |
| `/records/<key>.<name>` | Signed records for that project, for gossip with other hosts. |
| `/api/records` | POST: other hosts hand over signed records. Kept only if valid, newer, and about a known project. |

The browser pages show only refs the signed snapshot lists, and only what this machine has downloaded. Switch between branches and tags with the branch menu above the file list. `/index.json`, `/rss.xml`, `/health`, `/blobs/`, `/records/` and `/api/records` are for tools and mirrors.

### The home page

It lists projects from your clones, seed rules and any index you imported. You can search by name or description, offline. To add more, run `gitseed import <mirror>`.

### The project page

The pages follow GitHub's layout, so things are where you expect them. The header reads `key / name`: the publisher key plays the owner, and its glyph is the avatar. Under it are three tabs: **Code**, **Commits** and **Releases and tags**.

The **Code** tab shows:

- The verdict band (below).
- A branch menu, the branch and tag counts, and a **Code** button with the clone commands.
- The file list of the default branch, headed by its latest commit and commit count, with the README under it. If the project is not downloaded yet, you get the clone command and the README from the signed snapshot instead.
- An **About** column: description, the publisher key with its glyph, license, last update, the newest release, the `verify` and `verify-file` commands, and the "Seed this project" button.

The **Releases and tags** tab has the full table and the other publishers. Together, the tabs show:

- The publisher's seed-head glyph: a drawing made from every byte of the key. Two keys that share their first characters look nothing alike, so a lookalike key stands out. It is a visual aid, not proof.
- A one-sentence verdict on a coloured band: mint "Published by the owner of …", orange "Same publisher you trusted before" or "Unknown publisher", or red "Verification failed. Do not use this code."
- The key fingerprint, the maintainers and the signature requirement, plus each identity proof and whether it checked out.
- Failures and warnings, as in the terminal.
- A table of releases, tags and branches with the same verdicts as the terminal (Verified, Signed, Unsigned, Signed by an unlisted key, Failed), links to its files and commits, and a button that copies `gitseed clone … --ref …` for that row. Release files are listed under their tag with their hashes.
- Other publishers of the same history, each with its own glyph to compare, and lookalike flags.
- `verify` and `verify-file` commands, each with a copy button.
- A "Seed this project" button that adds the project to your seed list. It only works from your own machine, and it needs a secret token that gitseed stores in its data directory.
- The README excerpt, rendered as markdown. Raw HTML in it is shown as text, images are not fetched, and only `http(s)`, `mailto` and relative links stay clickable.

Per-ref status shows only for refs your machine has already downloaded. Otherwise the row says "not downloaded yet". Run `gitseed verify <address>` or `gitseed clone` to fetch and check them.

:::note
The web UI does not ask you to trust an unknown key and does not pin anything. For first contact, use `gitseed clone`.
:::

## Changing the address

```sh
gitseed serve --listen 127.0.0.1:9000
```

The default is `127.0.0.1:7878`.

## Do not expose it by accident

Keep it on `127.0.0.1` unless you want others to reach it.

- On `127.0.0.1`, only your machine can connect. This is the safe default.
- If you set `--listen 0.0.0.0:7878`, anyone who can reach your machine can browse the pages and download blobs.
- Requests that do not come to `127.0.0.1`, `localhost` or `[::1]` get the "public mirror" view. That view does not offer the "Seed this project" button, and its verdict band says the page comes from a mirror that could have edited it. The follow action is refused for them.

Exposing the server on purpose is how you run a public HTTP mirror and webseed. That is what `gitseed seed` does when its `listen` setting is `0.0.0.0:7878`. See [Mirrors](/GitSeed/guide/seed/mirrors/) and [Seed configuration](/GitSeed/guide/seed/seed-config/). If you do that, put it behind a firewall rule or a reverse proxy you control, and remember that what you serve is publicly visible.

:::caution
When you expose the UI publicly, your visitors see a page generated by your machine. They still must verify with their own client. Tell them so.
:::

`gitseed seed` also serves this web UI, so you do not need to run both.
