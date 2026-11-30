---
title: "Issues, patches and forks"
description: "File issues and send patches without anyone's permission: they live on a gitseed/issues branch of your fork, and every client gathers them from the project and its forks. Plus forks, pull-from and importing GitHub issues."
sidebar:
  order: 8
---

Nobody can write to someone else's gitseed project. Collaboration works the way it does between git remotes: you publish your own copy, and the maintainer reads from it.

Issues and patches are ordinary files on an orphan branch, `gitseed/issues`. They are published, signed and seeded with the code, so they survive like the code does.

## File an issue

In a clone of the project:

```sh
gitseed issue new "crashes on empty input" -m "steps: run with no args"
gitseed publish --fork
```

`--fork` publishes your copy under your own key. Your issue now lives on your fork's `gitseed/issues` branch.

## Send a patch

```sh
git checkout -b fix && …commit… && git checkout main
gitseed patch send main..fix -m "fixes the crash"
gitseed publish --fork
```

The commits are stored as a `git format-patch` mbox next to a description.

## As a maintainer

```sh
gitseed issue list            # this checkout, the project, and every fork your machine knows
gitseed patch list
gitseed patch apply 3f2a9c1e  # git am --3way
gitseed issue close 3f2a9c1e -m "fixed in v1.4"
gitseed publish
```

```text
3f2a9c1e  [issue]  crashes on empty input
    by Carol <carol@x> [9c1e-…] · 2026-11-27 17:40 UTC · 0 comment(s) · from fork 9c1e-77a0-…
```

Each entry says where it came from. Forks are other keys: an issue from a fork is not from the maintainers, and its author name is only what the fork claims.

Comments and state changes are separate files named by time, so the copies on the project and on forks merge cleanly. The newest state wins.

:::note
The branch must be published. The default `include` (all branches) covers it. With a narrower list, add `"gitseed/*"`.
:::

The branch has its own root commit, but gitseed leaves it out of the project id, so forks with issues still group with the project.

## Forks and pull-from

```sh
gitseed forks
gitseed pull-from gitseed://<their key>/tool fix
git log -p HEAD..refs/remotes/<key prefix>/fix
git merge refs/remotes/<key prefix>/fix
```

`forks` ranks other publishers by key continuity: trusted first, then the one this machine saw first, then the longest snapshot chain. It never ranks by recency or seeders, which are free to fake. It flags lookalike keys.

## Move GitHub issues over

```sh
gitseed import-github owner/repo
```

This copies every issue and pull request with its comments onto `gitseed/issues` (set `GITHUB_TOKEN` for large projects), and prints a README line pointing to your gitseed address.
