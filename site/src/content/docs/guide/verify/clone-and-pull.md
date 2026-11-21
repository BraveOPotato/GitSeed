---
title: "Clone and pull"
description: "Clone a gitseed project with gitseed clone or plain git clone, update it with gitseed pull, and learn when updates stop to ask you for review."
sidebar:
  order: 3
---

You can get a project two ways. `gitseed clone` shows you the full verification report. Plain `git clone gitseed://…` works through a remote helper and is quieter.

## gitseed clone

```sh
gitseed clone gitseed://<key>/<name>
gitseed clone gitseed://<key>/<name> my-dir
gitseed clone gitseed://<key>/<name> --ref v1.2
```

What it does, in order:

1. Finds the project and checks the signed policy and snapshot. If verification fails, it stops with `refusing to clone: verification failed`.
2. If the key is `UNKNOWN`, it asks you to trust it. See [first contact](/GitSeed/guide/verify/verify/#first-contact-with-an-unknown-key).
3. Downloads the data for the refs you asked for and checks every ref.
4. If any requested ref fails, it stops with `refusing to check out: N ref(s) failed verification`. Nothing is created.
5. Creates the directory (it refuses if it already exists), prints the same table as `verify`, and pins the key.

The directory defaults to the project name.

### Cloning one release

`--ref` takes a branch, a tag or a glob. You can repeat it.

```sh
gitseed clone gitseed://<key>/<name> --ref v1.2
gitseed clone gitseed://<key>/<name> --ref main --ref 'v2.*'
```

gitseed downloads only what those refs need. This is much smaller than the whole project. If you give exactly one tag, the clone checks that tag out in a detached HEAD, so you are looking at the verified release and not a branch.

The refs you chose are saved in the clone as `gitseed.refs`, so `gitseed pull` keeps fetching only those.

If the name matches nothing, you get `no ref matches …` and a list of what exists.

### Non-interactive use

`gitseed clone` needs a terminal to ask about an unknown key. Without one, it refuses. For scripts, add `--trust-new-key`, but only if you have compared the fingerprint yourself:

```sh
gitseed clone gitseed://<key>/<name> --trust-new-key
```

## Plain git clone

If `git-remote-gitseed` is on your PATH (see [Install](/GitSeed/guide/start/install/)), git understands the address:

```sh
git clone gitseed://<key>/<name>
```

This runs the same checks, but it is stricter about asking, because git gives gitseed no terminal to ask on. It stops in these cases:

- **Unknown key.** It prints `gitseed: … is an UNKNOWN key (fingerprint …)` and fails with `untrusted key`. Run `gitseed clone <address>` once to review and pin it, or set `GITSEED_TRUST_NEW_KEY=1`.
- **Failure.** It prints the report and fails with `verification failed` or `ref … failed verification`.
- **Warnings.** If the update needs review, it fails with `update not accepted`. Run `gitseed pull`, or set `GITSEED_ACCEPT_WARNINGS=1` if you have already reviewed.

Environment variables bypass a safety prompt, so set them for one command, not in your shell profile:

```sh
GITSEED_TRUST_NEW_KEY=1 git clone gitseed://<key>/<name>
```

The helper fetches all refs, not a subset. Use `gitseed clone --ref` if you want to download less.

## gitseed pull

Run it inside a clone to update.

```sh
cd demo
gitseed pull
```

It resolves the newest valid snapshot and compares it to the one you last accepted.

- If nothing changed, it prints `up to date (<time>)`.
- Otherwise it prints `update for <name> (snapshot signed by … on …)` followed by what changed.

The change list looks like this:

```text
update for demo  (snapshot signed by root (d7df-145e) on 2026-11-22 08:00 UTC)
  + v1.2  a1b2c3d4e5
  ~ main  4b664c2f98..a1b2c3d4e5  3 files changed, 40 insertions(+), 2 deletions(-)
      a1b2c3d G dev: fix parser bug
      b2c3d4e G dev: add release script
  + release file v1.2/demo-linux.tar.gz  sha256 4fa1…
updated.
```

`+` is new, `~` is moved, and `-` is removed. The letter before each commit is git's signature status (`G` is a good signature).

### When pull stops and asks

`gitseed pull` shows you the changes and then asks `Accept this update? [y/N]` when it sees anything unusual:

- a new signing key,
- a maintainer was added,
- the signature requirement was weakened,
- history was rewritten,
- the project was silent for more than 6 months.

The same prompt covers the other warnings listed in [Verdicts](/GitSeed/guide/verify/verdicts/#warnings-are-not-failures). Read them. Answer `y` only if you expected the change.

Use `--yes` to accept without asking. That is for scripts where you reviewed the policy beforehand.

If verification fails, `pull` rejects the update with `update REJECTED: verification failed. Your checkout is unchanged.` You cannot override that with `--yes`.

After you accept, gitseed fetches into `refs/remotes/origin/*` and fast-forwards your current branch. If it cannot fast-forward, it tells you. When upstream rewrote history, the message suggests `git reset --hard origin/<branch>`. Your old commits stay in the reflog.

### Plain git pull

`git pull` goes through the same remote helper, so it applies the same rules. A clean update goes through. An update that needs review fails with:

```text
gitseed: this update needs your review. Run `gitseed pull` to see it and accept, or set GITSEED_ACCEPT_WARNINGS=1.
```

This is deliberate. Run `gitseed pull`, read it, and accept.

### Waiting before you take updates

You can make `gitseed pull` ignore snapshots that are too fresh. This gives the community time to spot a bad release.

```sh
git config gitseed.delay 72
```

The value is in hours. With a delay set, a new snapshot younger than that is not applied:

```text
a new snapshot exists but is only 5h old; your waiting period is 72h (gitseed.delay). Use --now to take it anyway.
```

Pass `--now` to skip the wait once:

```sh
gitseed pull --now
```

The delay applies to `gitseed pull`. It is set per clone, with `git config` inside that repo.

## Pushing back

If you are a maintainer, `git push gitseed://<key>/<name> main` publishes through the same helper. Refs that are not in `include` in `.gitseed` are not published, and the helper tells you. See [Publishing](/GitSeed/guide/publish/publishing/).
