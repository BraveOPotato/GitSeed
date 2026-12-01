---
title: "CLI reference"
description: "Every gitseed command, subcommand, flag and environment variable, with defaults, examples and exit codes, for publishing, verifying and seeding git repos."
sidebar:
  order: 1
---

## Global behaviour

```sh
gitseed [COMMAND] [OPTIONS]
gitseed --version
gitseed --help
gitseed <command> --help
```

There are no global flags beyond `--help` and `--version`. Everything else is per command.

Errors print `error: <message>` to stderr and exit with code 1. Only `verify` and `verify-file` use the verdict codes below.

| Code | Meaning |
| --- | --- |
| 0 | Success (for verify: all checks passed, key known) |
| 1 | Any other error |
| 2 | Verification failed |
| 3 | Valid, but the publisher key is unproven (unknown) |

See [exit codes](/GitSeed/guide/reference/exit-codes/) for details.

`--json` exists only on [`verify`](#verify). Commands that read from the network also read `config.toml` in the data directory (see [files](/GitSeed/guide/reference/files/)).

### Environment variables

| Variable | Effect |
| --- | --- |
| `GITSEED_HOME` | Data directory. Default: `$XDG_DATA_HOME/gitseed`, else `~/.local/share/gitseed` |
| `GITSEED_KEY_FILE` | Use this key file instead of a named key (for CI) |
| `GITSEED_BOOTSTRAP` | Comma list of DHT bootstrap nodes (replaces config) |
| `GITSEED_MIRRORS` | Comma list of mirror URLs (added to config) |
| `GITSEED_PEERS` | Comma list of peer addresses (added to config) |
| `GITSEED_NO_DHT` | If set, disable the DHT |
| `GITSEED_SWARM_TIMEOUT` | Seconds to wait for a download. Default `120` |
| `GITSEED_TRUST_NEW_KEY` | Remote helper: accept an unknown key |
| `GITSEED_ACCEPT_WARNINGS` | Remote helper: accept updates with warnings or rewritten history |
| `GITSEED_YES_FOREVER` | Remote helper: confirm a first publish on push |
| `GITHUB_TOKEN` | `import-github`: GitHub API token, to avoid the anonymous rate limit |
| `GITSEED_BUILD_INFO` | `attest`: build description to record (default: `rustc -V` and the source commit) |
| `GITSEED_CRAWL_EXTRA` | Indexer: comma list of infohashes to check as if the DHT crawl had sampled them (testing) |
| `GITSEED_FUZZ_ITERS`, `GITSEED_FUZZ_SEED` | `cargo test`: iterations per fuzz target (default 3000) and the generator seed |

:::note
The git config key `gitseed.delay` (hours) sets the waiting period for [`pull`](#pull). `gitseed.address` is written by `init --address`.
:::

## git-remote-gitseed

The same binary acts as a git remote helper when invoked under a name starting with `git-remote-gitseed` (a symlink or copy on your `PATH`). This makes `gitseed://` URLs work in plain git.

```sh
git clone gitseed://<key>/<name>
git push gitseed://<key>/<name> main
```

- Fetch resolves and verifies the project, then serves the verified local cache to `git upload-pack`. Unknown keys, failed refs and warnings abort with a message unless the `GITSEED_*` variables above are set. Run `gitseed clone` or `gitseed pull` to review interactively.
- Push stages the result, publishes only refs matched by `include` in `.gitseed`, and records deleted refs as removed from the newest snapshot. Rewritten history is allowed on push.
- Stdout carries the git protocol, so all messages go to stderr.

See [clone and pull](/GitSeed/guide/verify/clone-and-pull/) and [publishing](/GitSeed/guide/publish/publishing/).

## keygen

Create your publishing key and a separate recovery key. See [keys](/GitSeed/guide/publish/keys/).

```sh
gitseed keygen [--name NAME] [--recovery-out PATH]
```

| Flag | Value | Default | Description |
| --- | --- | --- | --- |
| `--name` | name | `default` | Key name |
| `--recovery-out` | path | in home | Write the recovery key here (e.g. USB) |

```sh
gitseed keygen --recovery-out /media/usb/gitseed.next.key
```

## whoami

Show your key, fingerprint, home directory and whether the recovery key is still on this machine. Also prints the line to serve for an [identity proof](/GitSeed/guide/publish/identity-proof/).

```sh
gitseed whoami [--name NAME]
```

| Flag | Value | Default | Description |
| --- | --- | --- | --- |
| `--name` | name | `default` | Key name |

## init

Write a `.gitseed` file in the current repository. See [init](/GitSeed/guide/publish/init/).

```sh
gitseed init [OPTIONS]
```

| Flag | Value | Default | Description |
| --- | --- | --- | --- |
| `--name` | name | dir name | Project name |
| `--address` | gitseed:// | none | Join an existing project as co-maintainer |
| `--include` | glob | all refs | Refs to publish. Repeatable |
| `--proof` | URL | none | URL that will serve your key. Repeatable |
| `--require-signed` | mode | `none` | `none`, `tags` or `all` |
| `--git-signer` | who=path | none | SSH public key of a signer. Repeatable |
| `--description` | text | empty | Project description |
| `--license` | text | empty | License identifier |

```sh
gitseed init --name hello --include main --include 'v*' \
  --proof https://example.org/.well-known/gitseed
```

If `.gitseed` already exists, only `--address` is accepted: it records the address in git config so this checkout publishes there. Existing unsigned refs are added to `unsigned_ok` when `--require-signed` is set.

## publish

Publish or update this repository. Safe to repeat: only new history is uploaded. See [publishing](/GitSeed/guide/publish/publishing/) and [forks](/GitSeed/guide/verify/forks/).

```sh
gitseed publish [OPTIONS]
```

| Flag | Value | Default | Description |
| --- | --- | --- | --- |
| `--dry-run` | flag | off | Show what would happen, publish nothing |
| `--yes-forever` | flag | off | Confirm the first publish (permanent) |
| `--allow-secrets` | flag | off | Publish despite secret-scan hits |
| `--force` | flag | off | Allow rewritten branch history |
| `--wait-seeders` | N | `0` | Keep seeding until N peers fetched the data |
| `--fork` | flag | off | Publish this clone as a new project under your key |

```sh
gitseed publish --yes-forever --wait-seeders 1
```

## release

Publish a release: a signed tag plus files, all pinned by hash in the signed snapshot. See [releases](/GitSeed/guide/publish/releases/).

```sh
gitseed release <TAG> [FILES...] [--yes-forever]
```

| Arg / flag | Value | Default | Description |
| --- | --- | --- | --- |
| `TAG` | name | required | Tag to publish. Created if missing |
| `FILES` | paths | none | Release files, hashed into the tag message |
| `--yes-forever` | flag | off | Confirm the first publish |

```sh
gitseed release v1.0 dist/app-linux.tar.gz dist/app-macos.tar.gz
```

The tag is created signed (`git tag -s`). If signing is not configured the tag is created unsigned with a warning, unless the project requires signatures, in which case it fails.

## retract

Ask mirrors to stop listing an earlier snapshot. Advisory only: data may already be copied. See [publishing](/GitSeed/guide/publish/publishing/).

```sh
gitseed retract <SNAPSHOT>
```

| Arg | Value | Default | Description |
| --- | --- | --- | --- |
| `SNAPSHOT` | id | required | Snapshot to retract |

:::caution
If a secret is still reachable from a published branch, new clones still get it. Rotate the secret, remove it from history, then `gitseed publish --force`.
:::

## maintainer

Add or remove a maintainer key. Requires the root key. Updates `.gitseed` and publishes. See [init](/GitSeed/guide/publish/init/).

### maintainer add

```sh
gitseed maintainer add <KEY> [OPTIONS]
```

| Flag | Value | Default | Description |
| --- | --- | --- | --- |
| `KEY` | hex key | required | Maintainer public key |
| `--label` | text | empty | Human label |
| `--scope` | glob | all refs | Limit to matching refs, e.g. `refs/tags/v*` |
| `--expires-days` | N | never | Expire the key after N days |

```sh
gitseed maintainer add 3fa9... --label ci --scope 'refs/tags/v*' --expires-days 90
```

### maintainer remove

```sh
gitseed maintainer remove <KEY>
```

| Arg | Value | Default | Description |
| --- | --- | --- | --- |
| `KEY` | hex or prefix | required | Key to remove |

## rotate

Rotate the root key to the pre-committed recovery key. Run from a repo checkout. See [rotate](/GitSeed/guide/publish/rotate/).

```sh
gitseed rotate [OPTIONS]
```

| Flag | Value | Default | Description |
| --- | --- | --- | --- |
| `--key` | name | `default` | Key name to replace |
| `--recovery-key` | path | in home | Your offline recovery key file |
| `--address` | gitseed:// | from repo | Project address |

```sh
gitseed rotate --recovery-key /media/usb/gitseed.next.key
```

The old key is revoked, the newest snapshot is re-signed, and a new recovery key is written (next to the given file with a `.new` suffix when `--recovery-key` is used). The address does not change.

## clone

Download and verify a project. See [clone and pull](/GitSeed/guide/verify/clone-and-pull/).

```sh
gitseed clone <ADDRESS> [DIR] [OPTIONS]
```

| Arg / flag | Value | Default | Description |
| --- | --- | --- | --- |
| `ADDRESS` | gitseed:// | required | Project address |
| `DIR` | path | project name | Target directory |
| `--ref` | name/glob | all | Only these refs. Repeatable |
| `--trust-new-key` | flag | off | Trust an unknown key without prompting |

```sh
gitseed clone gitseed://<key>/hello --ref v1.0
```

## pull

Update a clone, showing what changed and who signed it first. Run inside a clone.

```sh
gitseed pull [--yes] [--now]
```

| Flag | Value | Default | Description |
| --- | --- | --- | --- |
| `--yes` | flag | off | Accept without prompting |
| `--now` | flag | off | Ignore the waiting period (`gitseed.delay`, hours) |

```sh
git config gitseed.delay 24
gitseed pull
```

## verify

Show every branch, tag and release with who signed it, and check authorship. Alias: `refs`. See [verify](/GitSeed/guide/verify/verify/) and [verdicts](/GitSeed/guide/verify/verdicts/).

```sh
gitseed verify [ADDRESS] [--ref REF]... [--json]
```

| Arg / flag | Value | Default | Description |
| --- | --- | --- | --- |
| `ADDRESS` | gitseed:// | from clone | Project address |
| `--ref` | name/glob | all | Limit to these refs. Repeatable |
| `--json` | flag | off | Machine-readable output |

```sh
gitseed verify gitseed://<key>/hello --ref v1.0 --json
```

Exit codes: `0` ok, `2` failed, `3` unproven key.

## verify-file

Check that a downloaded file (e.g. a release binary) is a signed release file of the project. See [verify](/GitSeed/guide/verify/verify/).

```sh
gitseed verify-file <ADDRESS> <FILE>
```

| Arg | Value | Default | Description |
| --- | --- | --- | --- |
| `ADDRESS` | gitseed:// | required | Project address |
| `FILE` | path | required | File to check |

```sh
gitseed verify-file gitseed://<key>/hello ./app-linux.tar.gz
```

Exit codes as for `verify`.

## search

Search projects this machine knows about (clones, seeds, imported indexes). Local only, no network.

```sh
gitseed search <QUERY...>
```

| Arg | Value | Default | Description |
| --- | --- | --- | --- |
| `QUERY` | words | none | Search terms, joined by spaces |

```sh
gitseed search static site generator
```

Results flag `[trusted]` keys and show how many publishers share the same code. Use [`import`](#import) or [`index follow`](#index-follow) to learn more projects.

## seed

Host projects. Bare `gitseed seed` runs the seeding daemon. See [seeding](/GitSeed/guide/seed/seeding/), [seed config](/GitSeed/guide/seed/seed-config/) and [unattended](/GitSeed/guide/seed/unattended/).

```sh
gitseed seed
gitseed seed <SUBCOMMAND>
```

No flags. Quota and defaults live in the seed config.

### seed add

Follow a project, optionally only some refs.

```sh
gitseed seed add <ADDRESS> [OPTIONS]
```

| Flag | Value | Default | Description |
| --- | --- | --- | --- |
| `ADDRESS` | gitseed:// | required | Project to follow |
| `--refs` | glob | config default | Branch patterns. Repeatable |
| `--tags` | rule | config default | `all`, `none`, `latest:N` or a glob |
| `--no-assets` | flag | off | Skip release files |

```sh
gitseed seed add gitseed://<key>/hello --refs main --tags latest:3
```

### seed approve

Let a quarantined publisher's projects be hosted by `[[rule]]` entries and `adopt`.

```sh
gitseed seed approve <KEY-PREFIX | ADDRESS>
```

### seed follow-host

Follow another gitseed host: seed every project it lists and keep each other's signed records current. Adds `[[rule]] match = "host:<url>"`. See [Following another host](/GitSeed/guide/seed/seed-config/#following-another-host).

```sh
gitseed seed follow-host <URL>
gitseed seed unfollow-host <URL>
```

### seed rm

Stop following a project. Run `gitseed gc` to free the space.

```sh
gitseed seed rm <ADDRESS>
```

### seed list

Show followed projects, rules, quota, store size, last sync status and blocked projects.

```sh
gitseed seed list
```

### seed dry-run

Show what a sync would fetch, without fetching.

```sh
gitseed seed dry-run
```

### seed once

Fetch everything once with no daemon, then run gc and republish DHT records. Good for cron. See [unattended](/GitSeed/guide/seed/unattended/).

```sh
gitseed seed once
```

### seed adopt

Follow the least-seeded known projects within a disk budget. See [capacity](/GitSeed/guide/seed/capacity/).

```sh
gitseed seed adopt <BUDGET>
```

| Arg | Value | Default | Description |
| --- | --- | --- | --- |
| `BUDGET` | size | required | Disk budget, e.g. `5GB` |

```sh
gitseed seed adopt 20GB
```

### seed rss

Print an RSS feed of magnet links for plain BitTorrent clients. See [torrent clients](/GitSeed/guide/seed/torrent-clients/).

```sh
gitseed seed rss > gitseed.xml
```

### seed systemd

Print a systemd user unit that runs `gitseed seed` with the current binary and home. See [unattended](/GitSeed/guide/seed/unattended/).

```sh
gitseed seed systemd > ~/.config/systemd/user/gitseed.service
```

### seed import-blobs

Adopt files downloaded by a plain BitTorrent client (named by their sha256) into the store. Files that do not match their name are rejected.

```sh
gitseed seed import-blobs <DIR>
```

| Arg | Value | Default | Description |
| --- | --- | --- | --- |
| `DIR` | path | required | Directory of sha256-named files |

## health

Show how many peers hold each project's critical data, least-seeded first. Needs the network. See [network](/GitSeed/guide/seed/network/).

```sh
gitseed health [--needs-me]
```

| Flag | Value | Default | Description |
| --- | --- | --- | --- |
| `--needs-me` | flag | off | Only projects with 3 or fewer peers |

## gc

Delete stored data no rule needs any more. See [capacity](/GitSeed/guide/seed/capacity/).

```sh
gitseed gc [--dry-run] [--to-quota]
```

| Flag | Value | Default | Description |
| --- | --- | --- | --- |
| `--dry-run` | flag | off | Report what would be freed |
| `--to-quota` | flag | off | While over `disk_quota`, also evict automatic follows (rules, `adopt`) that are not pinned: first their rule data, then their survival floor. Pinned projects keep their floor. |

## block

Stop hosting a project and delete its data (e.g. after a takedown request). The project is no longer seeded, served or listed on this machine.

```sh
gitseed block <ADDRESS>
```

## unblock

Undo `block`. Does not restore deleted data: re-add with `seed add`.

```sh
gitseed unblock <ADDRESS>
```

## export

Write a self-contained mirror (static website plus data) to a directory. See [mirrors](/GitSeed/guide/seed/mirrors/).

```sh
gitseed export <DIR> [ADDRESS...] [--site <true|false>] [--all] [--archive SIZE]
```

| Arg / flag | Value | Default | Description |
| --- | --- | --- | --- |
| `DIR` | path | required | Output directory |
| `ADDRESS` | gitseed:// | none | Projects to include. Repeatable |
| `--site` | true/false | `true` | Include the static website |
| `--all` | flag | off | Also list projects only known from imported or followed indexes |
| `--archive` | size | none | Embed the latest default-branch data of each project up to this size, e.g. `50MiB` |

Every export also writes `index.sqlite`, a full-text database the search page queries in place. See [indexes](/GitSeed/guide/seed/indexes/).

```sh
gitseed export /media/usb/mirror --site false
```

:::note
`--site` takes an explicit value: use `--site false`, not `--no-site`.
:::

## import

Learn every project a mirror lists. The source can be a directory, USB stick or URL. Nothing becomes trusted.

```sh
gitseed import <SOURCE>
```

| Arg | Value | Default | Description |
| --- | --- | --- | --- |
| `SOURCE` | dir or URL | required | Mirror to read |

```sh
gitseed import https://mirror.example.org/gitseed
```

## serve

Run the local web UI and HTTP mirror without seeding. See [web UI](/GitSeed/guide/verify/web-ui/).

```sh
gitseed serve [--listen ADDR]
```

| Flag | Value | Default | Description |
| --- | --- | --- | --- |
| `--listen` | host:port | `127.0.0.1:7878` | Address to bind |

```sh
gitseed serve --listen 127.0.0.1:9000
```

## index

Follow, update and mirror other people's indexes. See [indexes](/GitSeed/guide/seed/indexes/).

### index follow

```sh
gitseed index follow <KEY | URL | DIR> [--from URL|DIR]... [--archive]
```

| Arg / flag | Value | Default | Description |
| --- | --- | --- | --- |
| `KEY` | hex | required | The index's key, or a URL or folder serving its dump (the key is then read from the signed `dump.json`) |
| `--from` | URL or dir | none | Where the dump is served. Optional when the DHT record and the swarm are reachable. Repeatable |
| `--archive` | flag | off | Also seed every project whose latest data the dump carries |

### index unfollow, index list, index update

`unfollow <KEY>` stops following and deletes the local copy. `list` shows followed indexes and their dump dates. `update` updates them all now (`gitseed seed` also does this every cycle).

### index search

```sh
gitseed index search <QUERY...>
```

Full-text search over the followed indexes' `index.sqlite`. Local only.

### index mirror

```sh
gitseed index mirror <KEY | URL> [--from URL|DIR]... [--listen ADDR] [--archive]
```

Follow an index, keep it current, seed its torrent, and serve it as a public static mirror. `--listen` defaults to `0.0.0.0:7881`.

## indexer

Run an indexer. It collects projects from announces, other indexes, this machine's seeds and an optional DHT crawl, verifies each one, and publishes a signed dump. Settings live in `indexer.toml`. See [indexes](/GitSeed/guide/seed/indexes/#run-an-indexer).

```sh
gitseed indexer [--once]
```

| Flag | Value | Default | Description |
| --- | --- | --- | --- |
| `--once` | flag | off | One pass, no server |

## announce

Tell indexers about a project. `publish` does this by itself when `announce` is set in `config.toml`.

```sh
gitseed announce [ADDRESS] [--to URL]...
```

## attest

Sign that release files are exactly what you built. The `.attest` files are written next to the inputs. Publish them with `gitseed release <TAG> <files>`. See [the gitseed release pipeline](/GitSeed/guide/reference/supply-chain/).

```sh
gitseed attest <TAG> <FILES...> [--address ADDR] [--key NAME]
```

## self-update

Replace this binary with the newest signed release of the gitseed project, after showing who attested it. Refuses unless at least `release_threshold` maintainers attested the file. Never runs by itself.

```sh
gitseed self-update [--from ADDRESS] [--yes]
```

`--from` is remembered as `self_update` in `config.toml`.

## issue

Issues on the project's `gitseed/issues` branch and on every known fork's. See [collaboration](/GitSeed/guide/publish/collaboration/).

```sh
gitseed issue new <TITLE> [-m BODY]
gitseed issue list [ADDRESS] [--all]
gitseed issue show <ID> [ADDRESS]
gitseed issue comment <ID> -m TEXT
gitseed issue close <ID> [-m TEXT]
gitseed issue reopen <ID> [-m TEXT]
```

## patch

```sh
gitseed patch send <RANGE> [--title T] [-m TEXT]
gitseed patch list [ADDRESS] [--all]
gitseed patch apply <ID> [ADDRESS]
```

`send` records the commits in `RANGE` (for example `main..my-fix`) on your branch. `apply` runs `git am`.

## forks

List other publishers of the same history, ranked by key continuity (trust, first seen, snapshot chain length), never by recency or seeders.

```sh
gitseed forks [ADDRESS]
```

## pull-from

Fetch a branch of another publisher into `refs/remotes/<key-prefix>/<branch>` for review.

```sh
gitseed pull-from <ADDRESS> <BRANCH>
```

## import-github

Copy a GitHub repository's issues and pull requests, with comments, onto the `gitseed/issues` branch.

```sh
gitseed import-github <OWNER/REPO>
```
