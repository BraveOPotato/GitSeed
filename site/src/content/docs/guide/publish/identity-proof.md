---
title: "Identity proof"
description: "Prove a gitseed key belongs to you by serving one line at https://your-domain/.well-known/gitseed, including on GitHub Pages, so clients show VERIFIED identity."
sidebar:
  order: 5
---

A gitseed address is a long key. Nobody can tell from it who you are. An identity proof links the key to a domain you control, so clients show "published by the owner of example.org".

Without a proof, users see UNKNOWN identity for your key on first contact and gitseed asks them to accept it. They can still verify signatures, but nothing says the key is yours.

## Serve one line

Get the exact line from your key:

```sh
gitseed whoami
```

```text
To prove this key is yours, serve this line at https://<your-domain>/.well-known/gitseed :
  gitseed key: d7df145e4e616c0ffd0b...
```

Serve that line at `https://<your-domain>/.well-known/gitseed`. It must be on a line by itself. Other lines on the page are fine, but the key line must match your key exactly. A bare key on its own line also works.

```text
gitseed key: d7df145e4e616c0ffd0b...
```

Then list the URL in `.gitseed`, or pass it to `init`:

```sh
gitseed init --proof https://example.org/.well-known/gitseed
```

```toml
proofs = ["https://example.org/.well-known/gitseed"]
```

## Or a DNS record

Instead of a web page, you can publish the same line as a TXT record at `_gitseed.<your-domain>` and list it as `dns:<your-domain>`:

```text
_gitseed.example.org.  3600  IN  TXT  "gitseed key: d7df145e4e616c0ffd0b..."
```

```sh
gitseed init --proof dns:example.org
```

Only the domain's owner can set that record. Clients ask their system resolver directly. Behind a SOCKS proxy (for example Tor) DNS proofs are not checked, because the lookup would bypass the proxy. Use the web proof there.

Publish again so the policy carries the URL.

## The URL rules

The URL must be exactly `https://<domain>/.well-known/gitseed` (or `dns:<domain>`). A plain, lowercase domain is required.

- Plain `http://` is rejected.
- Any other path is rejected.
- Redirects are not followed. The page must respond directly at that URL.

## GitHub Pages

If you do not have your own domain, a GitHub Pages site works. For a user site at `you.github.io`:

1. Create the repository `you.github.io` and enable Pages.
2. Add a file `.well-known/gitseed` containing the line. Jekyll skips dot-folders by default, so also add an empty `.nojekyll` file at the root.
3. Wait for the deploy and check it:

   ```sh
   curl -s https://you.github.io/.well-known/gitseed
   ```

4. Use `--proof https://you.github.io/.well-known/gitseed`.

Users then see the identity as owned by `you.github.io`. Only you can write to that repository, and that is the whole proof.

## Why pages anyone can comment on are rejected

The check works because only the domain owner can put a line on that page. A forum thread, a GitHub issue, a gist comment or a social media post lets anyone add text. An attacker could post their own key there.

gitseed only accepts the fixed `/.well-known/gitseed` path, which sites do not hand out to ordinary users. A page that lists a different key gives a clear error: `the page lists a DIFFERENT key (...) — this publisher is not the owner of that domain`.

## What users see

Every client fetches the page itself. Mirrors and seeders do not vouch for you. A successful check shows:

```text
identity       [VERIFIED] the key is published at https://example.org/.well-known/gitseed
```

- **VERIFIED** means a URL you control names this key.
- **PINNED** means the user trusted the same key before.
- **UNKNOWN** means no proof and never seen.

A ref's status can be VERIFIED only when the identity is proven too. Otherwise it caps at SIGNED. See [Verdicts](/GitSeed/guide/verify/verdicts/).

## Things to remember

- **Changing proof URLs is a loud event.** Clients warn when `proofs` changes, because an attacker who wanted to disguise a key might do the same.
- **The proof is checked live, every time.** If your domain lapses or someone else takes it over, the proof stops working or points to them. Keep the domain renewed.
- **After a rotation, update the page** to the new key. gitseed prints the new line. See [Rotate your key](/GitSeed/guide/publish/rotate/). Clients accept the old key for a rotated project too, so users are not locked out in the gap.
- **A broken proof does not break the project.** It drops the identity to UNKNOWN or PINNED.

## Next

[Rotate keys](/GitSeed/guide/publish/rotate/) if you ever lose one.
