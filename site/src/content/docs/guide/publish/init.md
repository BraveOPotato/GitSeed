---
title: "Initialize a repository"
description: "Use gitseed init to write the .gitseed file: choose which refs go out, require signed tags, list git signers, set identity proof URLs and handle legacy unsigned tags."
sidebar:
  order: 2
---

`gitseed init` writes a `.gitseed` file at the root of your repository. It is a TOML file that says what to publish and what rules clients should enforce. It holds no secrets, so you commit it.

```sh
cd myproject
gitseed init --include main --include 'v*' \
  --require-signed tags \
  --git-signer you@example.org=~/.ssh/id_ed25519.pub \
  --proof https://example.org/.well-known/gitseed
```

```text
wrote /home/you/myproject/.gitseed
address will be gitseed://d7df145e.../myproject
commit .gitseed so it stays with the repository (it holds no secrets).
make sure each proof URL serves the line:  gitseed key: d7df145e...
```

You need [a key](/GitSeed/guide/publish/keys/) first. Without one, init still writes the file but prints `<run gitseed keygen>` where your key should be.

`init` does not publish anything. It stops with an error if `.gitseed` already exists. Edit that file by hand instead.

## Flags

| Flag | Default | What it does |
| --- | --- | --- |
| `--name <name>` | the directory name | Project name, the last part of the address. Letters, digits and simple punctuation only. |
| `--include <glob>` | all branches and tags | Refs to publish. Repeat it. Matches ref names such as `main` or `v*`. |
| `--require-signed <none\|tags\|all>` | `none` | Which refs must carry a git signature. |
| `--git-signer <principal=path>` | none | An SSH public key allowed to sign. Repeat it. |
| `--proof <url>` | none | A URL that serves your key. Repeat it. |
| `--description <text>` | empty | Shown in search and mirrors. |
| `--license <text>` | empty | Shown in search and mirrors. |
| `--address <gitseed://...>` | none | Join someone else's project instead of creating one. |

### `--include`: what goes out

Without `--include`, gitseed publishes all branches and tags (`refs/heads/*` and `refs/tags/*`). Only branches and tags can ever be published. Stashes, remotes, notes and `refs/replace` stay local.

Use `--include` to publish less. This example publishes `main` and release tags and nothing else:

```sh
gitseed init --include main --include 'v*'
```

Run [`gitseed publish --dry-run`](/GitSeed/guide/publish/publishing/) to see exactly which refs match and which are excluded.

### `--require-signed`: the rule clients enforce

- `none` means refs need no signature.
- `tags` means every published tag must carry a git signature from one of your signers.
- `all` means branches too, so every branch tip must be a signed commit.

This rule is part of the project's signed policy. Clients refuse a ref that breaks it, and so does `gitseed publish`. Nobody who gets your snapshot has to take your word for which refs are trustworthy. The usual choice is `tags`: sign releases, leave day-to-day branches alone.

### `--git-signer`: who may sign

Git signatures are separate from your gitseed key. Use SSH signing in git, and list the public keys here as `principal=path`:

```sh
--git-signer alice@example.org=~/.ssh/id_ed25519.pub \
--git-signer bob@example.org=~/keys/bob.pub
```

`init` reads the key file and stores the principal and key in `.gitseed`. If you require signatures, configure git to sign:

```sh
git config gpg.format ssh
git config user.signingkey ~/.ssh/id_ed25519.pub
git tag -s v1.0 -m "v1.0"
```

A ref signed by a key you did not list shows as UNVERIFIED to users. See [Verdicts](/GitSeed/guide/verify/verdicts/).

### `--proof`: prove it is you

Each `--proof` URL must be exactly `https://<your-domain>/.well-known/gitseed`. Details are in [Identity proof](/GitSeed/guide/publish/identity-proof/). You can add the proof later by editing `proofs` in `.gitseed` and publishing again.

### Legacy unsigned tags and `unsigned_ok`

If you turn on `--require-signed` for a project that already has unsigned tags, `init` does not lock you out of them. It lists them in `unsigned_ok`:

```text
3 existing unsigned refs were added to unsigned_ok (shown to users as legacy): v0.1, v0.2, v0.3
```

Refs in `unsigned_ok` are exempt from the rule and shown to users as legacy. Every tag you create later must be signed. See [Migrate from GitHub](/GitSeed/guide/publish/migrate-from-github/).

## The `.gitseed` file

Here is a typical result:

```toml
name = "myproject"
key = "default"
include = ["main", "v*"]
description = ""
license = ""
topics = []
webseeds = []
require_signed = "tags"
git_signers = ["you@example.org ssh-ed25519 AAAAC3Nza..."]
unsigned_ok = []
proofs = ["https://example.org/.well-known/gitseed"]
maintainers = []
```

Notes:

- `key` names which of your local keys signs for this repository.
- `topics` and `webseeds` have no flags. Edit them by hand. `webseeds` lists HTTP URLs that also serve your files.
- After the first publish, gitseed adds `address = "gitseed://<key>/<name>"` to the file. Commit that change. It lets co-maintainers, and you on a new machine, find the project. It is also what [`gitseed rotate`](/GitSeed/guide/publish/rotate/) reads.
- Policy fields (`require_signed`, `git_signers`, `unsigned_ok`, `proofs`, `maintainers`) are applied when you publish while holding the root key. Edit the file, publish, and a new signed policy goes out. Clients warn their users when a policy is weakened, so expect a prompt for people who follow you.

## Maintainers

The root key holder adds co-maintainers. Each one is a separate key, so nobody shares a private key:

```sh
gitseed maintainer add <their-key> --label bob
```

For CI, restrict a key to release tags and set an expiry:

```sh
gitseed maintainer add <ci-key> --scope 'refs/tags/v*' --expires-days 365
```

A scoped key can only change refs that match its scope. `maintainer add` and `maintainer remove` rewrite `.gitseed` and publish a new policy, so commit the file afterwards.

The new maintainer joins with:

```sh
gitseed init --address gitseed://<key>/myproject
```

That records the address for this checkout and prints the key to hand to the root holder. If the repository already has a `.gitseed`, this is all `init` does.

:::note
A plain `gitseed clone` of the project also sets up a checkout that publishes to the original, if you are a maintainer there. If you are not, `gitseed publish` refuses, and `gitseed publish --fork` publishes your copy under your own key. See [Forks](/GitSeed/guide/verify/forks/).
:::

## Next

[Publish for the first time](/GitSeed/guide/publish/publishing/).
