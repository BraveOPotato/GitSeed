---
title: "Capacity and takedowns"
description: "Find projects that need seeders with gitseed health, adopt the scarcest within a disk budget, block a project, run gc safely and set disk_quota and max_repo."
sidebar:
  order: 4
---

Disk is the only real limit on a seeder. This page covers how to spend it where it helps most, how to free it, and how to stop hosting a project.

## Set limits

Two keys in `seed.toml` bound your usage. See [seed.toml reference](/GitSeed/guide/seed/seed-config/).

```toml
disk_quota = "400GiB"   # total store size you will allow
max_repo = "5GiB"       # skip any one project larger than this
```

- `max_repo` is checked against the data your rule selects, not the whole project. A project over the limit is skipped and reported as `✖ skipped: selected data is ... but max_repo = ...`.
- `disk_quota` is checked before each download. If the download would pass the quota, gc runs first. If it still does not fit, the project is not updated and the status says how short you are. What you already hold is kept.

`gitseed seed list` shows the quota, the current store size and the size stored for each project.

## Find projects that need you

```sh
gitseed health --needs-me
```

```text
tiny-lib                   0 peers  ✖ NO OTHER COPIES FOUND  (scarcest segment 3fa9c1d20b7e)
rusty-http                 2 peers  ⚠ at risk  (scarcest segment 81be04a7c9d3)
```

For each project this machine knows, `health` asks the DHT how many peers have its critical files and reports the scarcest one. Results are sorted fewest first.

| Peers | Label |
|---|---|
| 0 | `NO OTHER COPIES FOUND` |
| 1 to 2 | `at risk` |
| 3 or more | `ok` |

`--needs-me` hides projects with more than 3 peers. Without it you see every project. It needs the DHT, so it shows 0 peers if you turned the DHT off.

The check can take up to 15 seconds per file. A count of 0 can also mean the DHT could not find anyone, so run it again before you panic.

## Adopt the least-seeded projects

```sh
gitseed seed adopt 20GiB
```

This picks projects your machine knows about (from clones and [imported mirrors](/GitSeed/guide/seed/mirrors/)) that you do not follow yet. It ranks them by fewest peers, then smallest, and follows as many as fit in the budget.

Adopted projects use a small rule: the `main` or `master` branch, the latest tag, and no release files. They are added to `seed.toml`, and the daemon picks them up. Edit the rule afterwards if you want more.

```text
adopted tiny-lib (0 copies, 3.1 MiB)
adopted rusty-http (2 copies, 18.4 MiB)
```

If nothing is printed except a hint, every known project is already followed or too big. Run `gitseed import <mirror>` to learn about more.

The budget limits what adoption adds in one run. It does not replace `disk_quota`.

## Free space with gc

```sh
gitseed gc --dry-run   # show how much would be freed
gitseed gc
```

gc deletes stored files that no rule needs. The daemon runs it after every pass, so you rarely run it by hand. Run it after `seed rm` or after narrowing a rule.

### What gc never deletes

For every followed project gc keeps a survival floor, even if your rule keeps less:

- the latest snapshot of the default branch (`main`, or `master`),
- the first-ever snapshot of the project, with all its refs, so a forced "empty update" cannot erase history,
- every signed document (policies and manifests).

It also keeps anything your current rule selects, and small signed documents it has seen from imported mirrors. These documents are tiny and expensive to fetch again.

gc only touches files in the store. It never touches your keys, your own repositories or `seed.toml`.

:::note
If the store is over `disk_quota` even after gc, the floor is all that is left. The daemon warns you. Unfollow something or raise the quota.
:::

## Stop hosting a project

Use `block` when you must stop hosting one project, for example after a takedown request, and want its data gone.

```sh
gitseed block gitseed://<key>/<name>
```

This does all of the following:

- adds the project to `blocked.txt`,
- removes it from `seed.toml`,
- forgets your local pin, working cache and catalog entry,
- runs gc, which deletes its data (including its signed documents),
- stops seeding it, serving it, listing it in `/index.json` and exports, and republishing its DHT records.

`seed add` refuses a blocked project. To undo the block:

```sh
gitseed unblock gitseed://<key>/<name>
```

`unblock` does not bring the data back. Follow it again and the daemon fetches it.

`seed rm` is the gentler option. It stops following but does not add the project to the blocklist, so you can still search for it and clone it.

:::caution
Blocking affects only your machine. The project stays available from other seeders. That is by design: your choice does not take it offline for anyone else.
:::
