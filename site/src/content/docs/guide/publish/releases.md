---
title: "Releases"
description: "Publish a release with gitseed release: a signed tag that pins each file by sha256, immutable once published, and how users check a download with gitseed verify-file."
sidebar:
  order: 4
---

A release is a tag plus files, such as binaries or tarballs. `gitseed release` ties them together so users can check that a download is exactly what you shipped.

```sh
gitseed release v1.2 dist/myproject-linux dist/myproject-macos
```

```text
created tag v1.2 listing 2 release file(s)
tag v1.2 signed by you@example.org
published gitseed://d7df145e.../myproject
  snapshot 41ab...  seq ...  segments 2  refs 4
```

## What it does

1. **Creates the tag.** If `v1.2` does not exist, gitseed creates a signed tag (`git tag -s`). Its message lists every file as `sha256 <hash>  <filename>`.
2. **Checks the signature** against `git_signers` in `.gitseed`.
3. **Stores each file** as its own torrent and adds it to the signed manifest under that tag.
4. **Publishes** the new snapshot. The first release of a new project asks for the same permanence confirmation as `publish`. Pass `--yes-forever` to skip it.

The hash is in the tag message, and the tag is signed by your git signer. A user who checks the file therefore trusts two things: your gitseed key (the manifest) and your git signer (the tag). A thief who steals only one of them cannot make a forged file pass both checks.

:::note
Release files are named by their file name, not their path. Two files with the same name in one release must have the same contents.
:::

## Requirements

You need git signing set up, because the tag is signed:

```sh
git config gpg.format ssh
git config user.signingkey ~/.ssh/id_ed25519.pub
```

If git cannot sign and the project has `require_signed = "none"`, gitseed creates an unsigned annotated tag and warns:

```text
warning: created an UNSIGNED tag v1.2 (git signing is not configured)
```

Users then see the release as UNSIGNED. If the project requires signatures, `release` stops with an error instead.

## Create the tag yourself

If you tag by hand first, `gitseed release` still works, but it cannot add hashes to a tag that already exists:

```text
warning: tag v1.2 already exists and does not list dist/myproject-linux — users will see it as "not in the tag signature".
```

Files not listed in the tag are vouched for only by the snapshot signer. For full protection, let `gitseed release` create the tag. Delete your local unpublished tag first.

## Immutability

Releases cannot be changed after publishing:

- **Tags are immutable.** Publishing a moved tag is refused: `tag v1.2 already published ... — tags are immutable; create a new tag instead`. Clients treat a moved tag as a FAIL.
- **Release files are immutable.** Re-running with a different file of the same name for the same tag is refused:
  `myproject-linux was already published for v1.2 with different contents — release files are immutable; use a new tag`.
- **Adding a file** to an existing release is allowed, but clients show a warning for it because the signed tag does not list it.

If you shipped a bad build, publish `v1.2.1`. You cannot repair `v1.2`, and that is deliberate. It means a download that matched once always matches.

## How users check a download

Users run `verify-file` against your address:

```sh
gitseed verify-file gitseed://d7df145e.../myproject ./myproject-linux
```

```text
./myproject-linux  sha256 6b3f...
author: [VERIFIED] the key is published at https://example.org/.well-known/gitseed
✔ MATCHES myproject-linux of release v1.2 (snapshot signed by root on 2026-11-20)
✔ the signed tag v1.2 lists this file (you@example.org)
```

Exit codes: `0` for success, `2` for a failure, and `3` when the file is genuine for this key but nothing proves who owns the key. A file that is not a release file of the project prints `NOT a release file ... do not trust this download` and exits `2`.

Put that command in your install instructions, along with your address. More in [Verify a project](/GitSeed/guide/verify/verify/).

## CI releases

Build releases in CI with a scoped key, so a leaked CI key cannot touch your branches:

```sh
gitseed maintainer add <ci-key> --scope 'refs/tags/v*' --expires-days 365
GITSEED_KEY_FILE=ci.key gitseed release v1.3 dist/*
```

The CI signer must still be listed in `git_signers` if the project requires signed tags.

## Next

[Prove your identity](/GitSeed/guide/publish/identity-proof/).
