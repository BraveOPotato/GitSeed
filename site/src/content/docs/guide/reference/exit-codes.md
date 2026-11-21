---
title: "Exit codes"
description: "Exit codes for gitseed verify and verify-file (0, 2, 3) and for other commands, with shell and CI examples that fail the build on unverified code."
sidebar:
  order: 2
---

gitseed uses exit codes so scripts and CI can act on a verification result without parsing text.

## Codes

| Code | Name | Meaning |
|---|---|---|
| `0` | OK | Verification passed. |
| `1` | Error | The command could not finish: bad address, nothing found, network problem, refusal. |
| `2` | Failed | Verification ran and found a problem. Do not use the code. |
| `3` | Unproven | Signatures are fine, but nothing proves who owns the key. |

`0`, `2` and `3` are only used by `gitseed verify` and `gitseed verify-file`. Every other command returns `0` on success and `1` on any error. On an error gitseed prints `error: <reason>` to stderr.

## verify and verify-file

### 0: OK

The project passed. The publisher identity is `VERIFIED` or `PINNED`, and nothing failed. Warnings can still be present. The text output says `RESULT: OK — but read the ⚠ lines above`, and `--json` lists them in `warnings`. If your policy is strict, check that array.

### 2: failed

At least one of these is true:

- a requested ref has status `FAIL`,
- the project has a failure: a moved tag, a changed release file, a rollback, an invalid policy update,
- for `verify-file`, the file is not a release file of the project, or its release failed verification.

See [Verdicts](/GitSeed/guide/verify/verdicts/) for the full list.

### 3: unproven

Nothing failed, but the identity is `UNKNOWN`: the key has never been seen on this machine and has no identity proof. The code is signed, but you do not know by whom.

This is why `3` is separate from `2`. It lets a pipeline decide: reject unproven code, or accept it for a key you have checked yourself and pinned. After you accept the key with `gitseed clone`, the identity becomes `PINNED` and `verify` returns `0`.

### 1: could not verify

Exit code `1` means gitseed did not reach a verdict. Typical causes:

- `could not find project … (no DHT record and no mirror has it)`
- the address is malformed,
- no ref matches `--ref`,
- peers did not deliver data in time.

Treat `1` as "not verified". Do not treat it as pass or fail of the code itself. Retrying may help. See [Troubleshooting](/GitSeed/guide/reference/troubleshooting/).

## Other commands

Most other commands use `0` and `1` only. Some details:

- `gitseed clone` fails with `1` when verification fails, when you decline an unknown key, or when run without a terminal and without `--trust-new-key`.
- `gitseed pull` fails with `1` when the update is rejected or not accepted. Your checkout is unchanged.
- `git-remote-gitseed` (used by `git clone`, `git pull` and `git push` on a `gitseed://` URL) returns `1` for failures. A failed publish prints `gitseed: PUBLISH FAILED: …` and exits with `1`. Otherwise git sees the exit status of the underlying `git upload-pack` or `receive-pack`.

## Examples

### Gate a script on a release

```sh
#!/bin/sh
ADDR=gitseed://d7df…f3/demo

gitseed verify "$ADDR" --ref v1.2
case $? in
  0) echo "verified" ;;
  2) echo "verification FAILED, stopping" >&2; exit 1 ;;
  3) echo "signatures ok but the publisher is unproven" >&2; exit 1 ;;
  *) echo "could not verify" >&2; exit 1 ;;
esac
```

### CI: fail the build on anything but OK

Because any nonzero code is a failure, a plain call is enough:

```sh
set -e
gitseed verify "$ADDR" --ref "$TAG"
gitseed clone "$ADDR" --ref "$TAG" src
```

In a CI job there is no terminal. `clone` refuses an unknown key unless you pass `--trust-new-key`. Do not add that flag. Instead pin the key first on a trusted machine, or require that the author has an identity proof, so `verify` returns `0`.

### CI: allow unproven only for a known key

```sh
gitseed verify "$ADDR" --ref "$TAG"
rc=$?
if [ "$rc" -eq 3 ] && [ "$GITSEED_EXPECTED_KEY" = "d7df…" ]; then
  rc=0   # you have checked this key yourself
fi
exit "$rc"
```

`GITSEED_EXPECTED_KEY` is your own variable, not a gitseed feature. Prefer pinning the key.

### Verify a downloaded file

```sh
gitseed verify-file gitseed://d7df…f3/demo ./demo-linux.tar.gz
echo $?
```

```text
./demo-linux.tar.gz  sha256 4fa1…
author: ✔ VERIFIED — the owner of example.org publishes this key
✔ MATCHES demo-linux.tar.gz of release v1.1 (snapshot signed by root (d7df-145e) on 2026-11-20 09:12 UTC)
✔ the signed tag v1.1 lists this file (dev@x)
```

A file that is not in the release gives:

```text
✖ NOT a release file of gitseed://d7df…f3/demo — do not trust this download
```

and exit code `2`. If the identity is unknown, you also get a `⚠ the publisher's identity is UNPROVEN` line and exit code `3`.

### Use JSON with the exit code

```sh
out=$(gitseed verify "$ADDR" --json); rc=$?
echo "$out" | jq '.warnings'
[ "$rc" -eq 0 ] || exit "$rc"
```

`result` in the JSON is `ok`, `failed` or `unproven`, matching `0`, `2` and `3`.
