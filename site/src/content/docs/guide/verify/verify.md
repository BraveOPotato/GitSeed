---
title: "Verify a project"
description: "Run gitseed verify to check who published a project, which releases are signed, and whether to trust the code, with a line-by-line guide to the output."
sidebar:
  order: 1
---

`gitseed verify` shows you who published a project and how much of it you can trust. It checks every signature on your machine. It does not rely on any website, mirror or index.

```sh
gitseed verify gitseed://<key>/<name>
```

`gitseed refs` is an alias for the same command. If you run it inside a clone or a project you publish, you can leave the address out.

## Options

| Flag | What it does |
|---|---|
| `--ref <name>` | Only check this branch, tag or glob. Repeat it for several. |
| `--json` | Print machine-readable output instead of the table. |

Checking one release is the fastest way to get a clear answer, because gitseed downloads only what that release needs:

```sh
gitseed verify gitseed://d7df…f3/demo --ref v1.2
```

`--ref` fails with a list of the available refs if nothing matches.

:::note
`verify` never changes your trust list. It does not pin a key. Only `gitseed clone` and `gitseed pull` do that, after asking you.
:::

## Reading the output

Here is a real run. Every line is explained below.

```text
demo  ·  gitseed://d7df…f3/demo
  AUTHOR     ✔ VERIFIED — the owner of example.org publishes this key
             key d7df-145e-4e61-6c0f-fd0b
             ✔ https://example.org/.well-known/gitseed
  POLICY     signatures required on: tags · maintainers: root (d7df-145e)
  SNAPSHOT   9c1e4a7b02d35f81 signed by root (d7df-145e) on 2026-11-20 09:12 UTC

  RELEASE / REF          DATE        COMMIT     SIGNED BY                      STATUS
  -- releases & tags --
  v1.1 ★                 2026-11-18  65c652c507 dev@x                          ✔ VERIFIED
     └ demo-linux.tar.gz     2.1 MiB  sha256 4fa1…  ✔ listed in the signed tag
  v1.0                   2026-10-02  f97914f138 dev@x                          ✔ VERIFIED
  -- branches --
  main                   2026-11-19  4b664c2f98 —                              ○ branch, not signed — verify a signed tag instead  (= v1.1)
  ★ = newest signed release. Check a downloaded file with: gitseed verify-file gitseed://d7df…f3/demo <file>

RESULT: OK
```

Your exact column layout may differ a little. The sections are the same.

### AUTHOR

This is the identity verdict. It answers "who is the person behind this key?"

- `VERIFIED` means a web page on a domain the author controls lists this key. gitseed fetched that page just now.
- `PINNED` means you accepted this exact key on this machine before. Nothing proves who it is, but it is the same key.
- `UNKNOWN` means gitseed has never seen this key and there is no proof. It could be anyone.

The lines below it show each proof URL and whether it checked out. A failed proof shows `✖` and the reason, for example that the page lists a different key.

See [Verdicts](/GitSeed/guide/verify/verdicts/) for what each word means in detail.

### POLICY

Two facts from the project's signed policy:

- **signatures required on** is `none`, `tags` or `all`. When it is `tags`, an unsigned tag is a failure, not a warning.
- **maintainers** lists every key allowed to publish. A key with a limited scope shows `[only refs/tags/v*]`.

### SNAPSHOT

The newest valid snapshot gitseed found, who signed it, and when. If the newest one is more than 30 days old, the line says how many days. An old snapshot is not an error. It tells you the project may be quiet, or that you only reached a stale mirror.

### The ref table

Each row is a tag or branch.

- **SIGNED BY** is the git signature on the commit or tag, matched against the signers in the project's policy.
- **STATUS** is the ref verdict: `VERIFIED`, `SIGNED`, `UNSIGNED`, `UNVERIFIED` or `FAIL`.
- The text in brackets at the end is a note. On a branch it shows the nearest tag, such as `(= v1.1)` or `(3 commits past v1.1)`. It can also say `history rewritten` or `legacy tag, exempt from signing`.
- A star marks the newest release that is signed.

Branches are almost never signed. gitseed tells you to use a signed tag. If a branch has commits after the newest release, you get a line saying that only signed releases are covered by the author's signature.

### Release files

Files attached to a release appear under their tag with a size and a sha256 hash.

- `✔ listed in the signed tag` means the tag signature itself covers that file. This is the strongest case.
- `⚠ NOT in the tag signature` means only the snapshot signer vouches for the file.

Check a download against these hashes with `gitseed verify-file`.

### Other publishers

If your machine knows other projects with the same history under a different key, gitseed lists them as different publishers, not this author. See [Forks and impostors](/GitSeed/guide/verify/forks/).

### Warnings and failures

Lines starting with `⚠` are things to read before you update. Lines starting with `✖` stop a checkout. The last line is the result:

| Result line | Exit code |
|---|---|
| `RESULT: OK` | 0 |
| `RESULT: OK — but read the ⚠ lines above` | 0 |
| `RESULT: FAILED — do not use this code` | 2 |
| `RESULT: UNPROVEN — signatures check out, but nothing proves who this key belongs to` | 3 |

More on these in [Exit codes](/GitSeed/guide/reference/exit-codes/).

## First contact with an unknown key

When you clone a project whose key you have never seen, and it has no identity proof, gitseed stops:

```text
This key has never been seen on this machine and publishes no identity proof.
Compare the fingerprint d7df-145e-4e61-6c0f-fd0b with one the author published somewhere you trust.
Trust this key? [y/N]
```

This is trust on first use. Do not type `y` on a hunch. Get the fingerprint from somewhere the author controls, such as their website, a conference slide or a signed message, and compare it character by character.

If you answer `y`, gitseed pins the key. Next time the identity shows `PINNED`. The key is part of the address, so a different key means a different project, not a silent takeover of this one.

Answer anything else, or run without a terminal, and gitseed refuses. In scripts you can pass `--trust-new-key` to `gitseed clone`. Only do that after you have compared the fingerprint yourself.

`verify` on an unknown key never asks. It prints the result and exits with code 3.

## JSON output

`--json` prints one object. These are the fields:

```json
{
  "address": "gitseed://d7df…f3/demo",
  "result": "ok",
  "identity": "verified",
  "proven_by": ["example.org"],
  "root": "d7df…",
  "require_signed": "tags",
  "snapshot": "9c1e…",
  "signed_by": "d7df…",
  "failures": [],
  "warnings": [],
  "refs": [
    {
      "ref": "refs/tags/v1.1",
      "sha": "65c652c5…",
      "date": "2026-11-18",
      "verdict": "verified",
      "reason": "",
      "signature": { "status": "good", "signer": "dev@x" },
      "note": ""
    }
  ],
  "release_files": [
    { "tag": "v1.1", "file": "demo-linux.tar.gz", "sha256": "4fa1…", "size": 2201600 }
  ]
}
```

`result` is `ok`, `failed` or `unproven`. `verdict` is one of `verified`, `signed`, `unsigned`, `unverified` or `fail`. The process exit code is the same as in text mode, so you can use both.

```sh
gitseed verify "$ADDR" --ref v1.2 --json | jq -r '.refs[] | "\(.ref) \(.verdict)"'
```

## Next steps

- If the result is good, [clone the project](/GitSeed/guide/verify/clone-and-pull/).
- If you downloaded a binary, run `gitseed verify-file`.
- If you saw `FAIL` or a surprise, see [Verdicts](/GitSeed/guide/verify/verdicts/) and [Troubleshooting](/GitSeed/guide/reference/troubleshooting/).
