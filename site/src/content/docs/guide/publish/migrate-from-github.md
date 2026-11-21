---
title: "Migrate from GitHub"
description: "Move an existing GitHub project to gitseed without breaking users: run init before require-signed, mark legacy unsigned tags, publish the address, keep GitHub as a mirror."
sidebar:
  order: 7
---

You do not have to leave GitHub. gitseed publishes the same git repository to a second place that cannot be taken down. The two can run side by side.

## Steps

1. **Install gitseed and create keys.**

   ```sh
   gitseed keygen --recovery-out /media/usb/recovery.key
   ```

   See [Keys](/GitSeed/guide/publish/keys/).

2. **Clone your repository fresh**, or use your existing checkout. Make sure you have all the branches and tags you want to publish:

   ```sh
   git fetch --all --tags
   ```

3. **Run `init` before turning on signing rules.**

   ```sh
   gitseed init --include main --include 'v*' \
     --require-signed tags \
     --git-signer you@example.org=~/.ssh/id_ed25519.pub \
     --proof https://example.org/.well-known/gitseed
   ```

   If your old tags are unsigned, you would break your own project by requiring signatures retroactively. `init` handles it. It lists the existing unsigned refs in `unsigned_ok`:

   ```text
   14 existing unsigned refs were added to unsigned_ok (shown to users as legacy): v0.1, v0.2, ...
   ```

   Users see those as legacy tags. Every tag you create from now on must be signed. Run `init` with the signing flags in one go, so the legacy tags are detected at that moment.

4. **Preview, then publish.**

   ```sh
   gitseed publish --dry-run
   gitseed publish
   ```

   Read the refs list. GitHub-specific refs such as `refs/pull/*` are not branches or tags and are never published, and neither are remote-tracking branches, stashes or notes. Pull requests, issues and wikis stay on GitHub, and gitseed does not move them. Publishing is permanent, so read the secret scan output. If your history ever held a token, rotate it. See [Publishing](/GitSeed/guide/publish/publishing/).

5. **Commit `.gitseed`** (it now has your address) and push it to GitHub:

   ```sh
   git add .gitseed
   git commit -m "Add gitseed publishing config"
   git push origin main
   ```

6. **Prove your identity** by serving your key line on your site, or on GitHub Pages. See [Identity proof](/GitSeed/guide/publish/identity-proof/).

7. **Seed it.** Run `gitseed seed` on an always-on machine, and ask a few people to run `gitseed seed add <address>`. See [Seeding](/GitSeed/guide/seed/seeding/).

## Advertise the address

Users have to learn the address from somewhere they already trust. Put it in your GitHub README:

```text
Also published on gitseed, which survives takedowns:

    gitseed clone gitseed://d7df145e.../myproject

Check a release file with:

    gitseed verify-file gitseed://d7df145e.../myproject ./myproject-linux
```

Add it to your website, release notes and package metadata too. If someone compromised only your GitHub account, a user who learned the address earlier can still compare. The identity proof on your own domain adds a second channel an attacker needs to control.

## Keep GitHub as a mirror

Push to both. Publishing the same commits to each is safe, and git history is the same either way:

```sh
git push origin main
git push gitseed://<key>/myproject main
```

Or push to GitHub as usual and run `gitseed publish` as a separate step, for example from CI. Tags are the thing to watch: once a tag is published to gitseed, it cannot move. If you force-move a tag on GitHub, gitseed will not follow it.

Treat gitseed as the source of truth for releases. Use `gitseed release` for your binaries, and link GitHub's release page to the gitseed address. The reverse is also useful. If GitHub removes your repository, nothing changes for gitseed users.

## Contributors

Co-maintainers need their own key. They run `gitseed keygen`, then `gitseed init --address gitseed://...`, and you add them with `gitseed maintainer add <key> --label name`. See [Initialize a repository](/GitSeed/guide/publish/init/). Contributors without commit rights keep sending pull requests on GitHub as they do now.

## Common problems

- **`nothing to publish (no refs match include = ...)`.** Your `include` globs matched nothing. Check branch names.
- **A required tag is unsigned.** Either sign it (`git tag -s`), or list it in `unsigned_ok` in `.gitseed`. It will show as legacy.
- **Rewritten history.** If you ever force-pushed on GitHub, publishing needs `--force`, and clients show a warning. Old history stays public.
- **Large binaries in history** upload as part of the history. Publishing is permanent, so decide before the first publish.

## Next

[Verify a published project](/GitSeed/guide/verify/verify/) from a user's side to see what they will see.
