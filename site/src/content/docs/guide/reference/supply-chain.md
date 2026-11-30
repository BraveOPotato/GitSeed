---
title: "The gitseed release pipeline"
description: "How gitseed's own binary is protected: reproducible builds, m-of-n maintainer attestations, gitseed itself as the distribution channel, and a self-update that shows who vouches and asks first."
sidebar:
  order: 7
---

If someone could swap the gitseed binary, every other check would be worthless. So a gitseed release is only accepted when several maintainers independently built the same bytes.

## 1. Build reproducibly

```sh
scripts/build-release.sh
```

```text
built dist/gitseed-x86_64-linux from 3e68e2b with rustc 1.96.0
7b32f457…  dist/gitseed-x86_64-linux
```

The script builds from a clean commit with `--locked` dependencies, one codegen unit, stripped symbols, a fixed `SOURCE_DATE_EPOCH`, no build id, and source paths remapped. The same commit and the same toolchain give byte-identical output, whatever directory you build in.

## 2. Attest

Each builder signs what they got:

```sh
gitseed attest v0.2.0 dist/gitseed-x86_64-linux
```

That writes `dist/gitseed-x86_64-linux.<key>.attest`: the project, tag, file name, sha256 and how it was built, signed with your maintainer key.

## 3. Publish

The first builder releases the binary with their attestation. The others add theirs later:

```sh
gitseed release v0.2.0 dist/gitseed-x86_64-linux dist/*.attest
gitseed release v0.2.0 dist/*.attest      # a second builder
```

A builder can be a maintainer whose key may only touch tags: `gitseed maintainer add <key> --label builder-bob --scope 'refs/tags/v*'`.

Set how many attestations a release needs in `.gitseed`:

```toml
release_threshold = 2
```

It becomes part of the signed policy. Users see attestations arrive without the usual "release file added later" warning, because each one is signed on its own.

## 4. Update

```sh
gitseed self-update --from gitseed://<key>/gitseed
```

```text
gitseed v0.2.0 for this platform: gitseed-x86_64-linux  sha256 7b32f457…
project: ✔ VERIFIED — the owner of gitseed.org publishes this key
attested by 2 of the 2 required maintainer(s): alice (k4f0-…), bob (9c1e-…)
release tag v0.2.0: signed, and it lists this file
Replace /usr/local/bin/gitseed with v0.2.0? [y/N]
```

It refuses if the project fails verification, if its key is unknown on this machine, or if fewer than `release_threshold` maintainers attested the file. It never runs on its own. `gitseed verify-file` shows the same attestation count for a binary you downloaded some other way.

## Distribution

gitseed is a gitseed project, so its releases travel like any other project: the DHT, the swarm, mirrors, USB sticks. An indexer with `self_project` set also puts the newest release in every dump's `bin/` folder, so a ban on any one website does not matter.

## Not covered

Dependencies are pinned by `Cargo.lock` and the build uses `--locked`, but they are not yet vendored or audited with `cargo vet`.
