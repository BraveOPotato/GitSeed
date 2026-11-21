---
title: "Verdicts explained"
description: "What VERIFIED, PINNED, UNKNOWN, SIGNED, UNSIGNED, UNVERIFIED and FAIL mean in gitseed, what triggers each one, and which warnings only ask you to look."
sidebar:
  order: 2
---

gitseed gives two separate verdicts. Keep them apart, because they answer different questions.

- **Identity** is about the publisher: who owns the key?
- **Ref status** is about one branch or tag: was it signed, and is it safe to check out?

A ref only reaches `VERIFIED` when both are good.

## Identity verdicts

Shown on the `AUTHOR` line of `gitseed verify`.

| Verdict | Meaning | Exit code |
|---|---|---|
| `VERIFIED` | A domain the author controls lists this key | 0 |
| `PINNED` | The same key you accepted before | 0 |
| `UNKNOWN` | Never seen, no proof | 3 |

### VERIFIED

```text
✔ VERIFIED — the owner of example.org publishes this key
```

At least one URL in the project policy served a line `gitseed key: <key>` (or just the key) when your client fetched it a moment ago. The proof URL must be exactly `https://<domain>/.well-known/gitseed`. gitseed does not follow redirects, and it rejects pages that anyone can edit or comment on.

This is as strong as the author's control of that domain. It does not say the author is a good person. It says the domain owner and the key holder are the same.

If the author rotated their key and the page still lists the old one, the proof fails with a message saying the page lists the old key.

### PINNED

```text
● PINNED — same key you trusted before on this machine (no public proof)
```

You accepted this key before, so this is trust on first use. Nothing proves who it belongs to. What you do get is consistency: it is the same key as last time, and any change to maintainers or signing rules is flagged.

### UNKNOWN

```text
? UNKNOWN — never seen before and no proof: this could be anyone
```

gitseed has no reason to trust this key. `clone` asks before accepting. Compare the fingerprint with one published somewhere the author controls. See [Verify a project](/GitSeed/guide/verify/verify/#first-contact-with-an-unknown-key).

## Ref status

Shown in the `STATUS` column for each branch and tag.

| Status | Meaning |
|---|---|
| `VERIFIED` | Valid signature from a listed signer, and identity proven |
| `SIGNED` | Valid signature from a listed signer, identity not proven |
| `UNSIGNED` | No git signature |
| `UNVERIFIED` | Signed, but not by a key the project lists |
| `FAIL` | gitseed refuses to check it out |

### VERIFIED

The git signature comes from a signer in the project's signed policy, and the author is `VERIFIED`. This is the status to look for before running a release.

### SIGNED

The signature is valid and the signer is listed in the policy, but the author's identity is only `PINNED` or `UNKNOWN`. The code came from whoever holds the key. You do not know who that is.

### UNSIGNED

The ref has no signature.

- On a **tag**, this shows `⚠ UNSIGNED`. If the project requires signatures, it is a `FAIL` instead, not an `UNSIGNED`.
- On a **branch**, it shows `○ branch, not signed`. This is normal. Use a signed tag.
- A tag the author marked as legacy shows the note `legacy tag, exempt from signing`. These are old tags from before the project turned on signing.

### UNVERIFIED

```text
⚠ signed by a key the project does not list
```

There is a signature, but it is not by anyone in the project's `git_signers`. gitseed cannot tell if the signer is legitimate. If the project requires signatures on this ref, this becomes `FAIL`.

### FAIL

gitseed will not check this ref out. `clone` and `pull` stop, and `verify` exits with code 2.

## What makes a ref FAIL

| Cause | Message you will see |
|---|---|
| Bad signature on a required ref | `signature not valid for this project: …` |
| No signature on a required ref | `unsigned, but the project requires signatures` |
| A tag was moved | `TAG MOVED: <tag> was <old> and is now <new> — tags are immutable` |
| A release file changed | `RELEASE FILE CHANGED: <tag>/<file> was <old> and is now <new>` |
| Rollback to an older snapshot | `newest available snapshot is OLDER than one already seen (rollback / freeze attack)` |
| Signed by a non-maintainer | The snapshot is ignored with a warning, or the policy update is rejected |
| A signed tag re-published under another name | `this is the signed tag … re-published under another name (downgrade attempt)` |
| Invalid policy update | `INVALID policy update from the current root key: …` |

A few notes on why:

- **Moved tags.** gitseed remembers every tag it has seen. A tag that points somewhere new on a later update is treated as an attack, not a release. Tags are immutable on your machine.
- **Rollback.** If the newest snapshot you can find is older than one you already saw, someone may be hiding an update. gitseed will not go backwards.
- **Changed release files.** A file you saw once cannot change under the same name.

Failures that concern the whole project (moved tag, changed file, rollback) appear as `✖` lines under the table and the overall result is `RESULT: FAILED — do not use this code`.

## Warnings are not failures

A warning means "look at this", and the project still verifies. `gitseed pull` stops and asks you to confirm. Plain `git pull` refuses. These are the warnings:

- a new signing key, or the first snapshot ever signed by a key on this machine,
- a maintainer was added or removed,
- the signature requirement was weakened (for example `all` to `tags`),
- a tag was newly exempted from signature checks,
- the list of git signing keys changed,
- identity proof URLs changed,
- the root key was rotated (authorised by the recovery key committed in advance),
- history was rewritten on a branch,
- the project was silent for over 6 months,
- a tag disappeared from the newest snapshot (your local copy is kept),
- a mirror or the DHT offered an older policy, which was ignored.

If you see an unexpected one, check with the author through another channel before accepting.

## Release-file warnings and failures

Release files are checked in two places.

| Situation | Result |
|---|---|
| A file you saw before has a different hash | `FAIL`: `RELEASE FILE CHANGED` |
| A new file was added to a release you already saw | Warning: `release file … was ADDED to <tag> after you first saw that release` |
| A file is not covered by the tag signature | Warning on the file line |
| A file belongs to no published tag | Warning: `release file … belongs to no published tag` |

Changing a published file is a failure because it is how a tampered download would be delivered. Adding a file is only a warning, because maintainers legitimately add builds later. You should still ask yourself why.

For a downloaded file, `gitseed verify-file <address> <file>` prints one of these:

- `✔ MATCHES <file> of release <tag>` and, if the tag lists it, `✔ the signed tag … lists this file`.
- `⚠ the release's signed tag does not list this file`.
- `✖ NOT a release file of <address> — do not trust this download`.

The last one exits with code 2.

## Quick decision guide

| You see | Do this |
|---|---|
| Identity `VERIFIED`, tag `VERIFIED` | Use it |
| Identity `PINNED`, tag `SIGNED` | Use it if you chose to trust this key |
| Identity `UNKNOWN` | Find the author's fingerprint elsewhere first |
| Tag `UNVERIFIED` or `UNSIGNED` | Do not treat it as the author's release |
| Any `FAIL` | Do not use the code |
| A `⚠` line you did not expect | Ask the author before accepting |
