---
title: "Rotate your key"
description: "Recover from a lost or stolen laptop with gitseed rotate --recovery-key: how the pre-committed recovery key takes over, how clients follow, and what a thief can do."
sidebar:
  order: 6
---

If your laptop is lost or stolen, or you think your publishing key leaked, you move the project to your recovery key. The address does not change, and clients follow the move automatically.

## Rotate

From any clone of the project, on any machine, with the recovery key to hand:

```sh
gitseed rotate --recovery-key /media/usb/recovery.key
```

If the clone does not record the project address, add it:

```sh
gitseed rotate --recovery-key /media/usb/recovery.key --address gitseed://d7df145e.../myproject
```

The address comes from `address` in `.gitseed` or from the clone itself. That is one reason to [commit `.gitseed`](/GitSeed/guide/publish/init/) after the first publish. If you have several named keys, add `--key <name>`.

```text
rotated gitseed://d7df145e.../myproject: root d7df-145e-... -> a1b2-c3d4-... (old key revoked; newest snapshot re-signed).
Update https://<your-domain>/.well-known/gitseed to:  gitseed key: a1b2c3d4...
Your address is unchanged; clients follow the rotation automatically.
A NEW recovery key is at /media/usb/recovery.key.new — move it offline and destroy the old recovery key file.
```

Then:

1. **Update your identity proof.** Change the line at `/.well-known/gitseed` to the new key. See [Identity proof](/GitSeed/guide/publish/identity-proof/).
2. **Secure the new recovery key.** Rotation makes a fresh one, because the old one is now your publishing key. With `--recovery-key` it is written next to the old file, with `.new` added. Without the flag it is `keys/default.next.key`. Move it offline.
3. **Commit `.gitseed`.** Rotation rewrites it with the address.
4. **Keep seeding** from the new machine.
5. **Replace the stolen key's uses.** Check CI and anything else that used the old key. Maintainers keyed to the old root are dropped, so add them back if they were separate keys you want to keep. Co-maintainer keys are not affected.

## What happens under the hood

When you ran `gitseed keygen`, the public half of the recovery key went into your project's signed policy as the *next* root. Rotation does this:

1. It checks that your recovery key is the one the project committed to. If it is not, it stops with `this recovery key is not the one this project pre-committed to`.
2. It publishes a new policy signed by the recovery key, which names the old root as previous, makes the recovery key the new root, commits to a brand-new next key, and records the old root as revoked as of now.
3. It replaces your local publishing key with the recovery key.
4. It re-signs the newest snapshot with the new key, so the current state is signed by a key that is not revoked.
5. It publishes both records to the DHT. If that fails, mirrors and `gitseed seed` republish them.

## How clients follow

A client that already knows your project holds your old root key. When it sees a policy signed by a different key, it accepts it only if that key is the next root the old policy committed to, and the new policy names the old root as previous. Anything else is rejected.

So a rotation done with the real recovery key is accepted without a prompt. Nobody has to learn a new address, and old releases and tags stay valid. Snapshots from the old key made before the revocation stay valid, because history does not change. Snapshots from the old key after the revocation are rejected.

## What a thief can and cannot do

Suppose someone has your publishing key but not your recovery key.

**They cannot:**

- Take over the project permanently. They cannot change the pre-committed recovery key, because only a rotation can, and a rotation needs the recovery key. A policy from the old root that tries it is rejected.
- Rotate to a key of their own.
- Sign git tags, if you require signed tags and your git signing key was not on the same stolen machine. The tag signer is separate from the gitseed key.
- Alter or remove anything already published. Tags are immutable on clients, history rewrites trigger warnings, and a rollback to an older snapshot is a FAIL.

**They can, until you rotate:**

- Publish new snapshots as you: new branch commits, and new tags if no signature is required.
- Push unsigned branch commits, which clients show as [unsigned](/GitSeed/guide/verify/verdicts/).

That is why you rotate as soon as you notice. After rotation, the old key is revoked and its new snapshots are rejected. If a thief published before you rotated, clients that fetched that snapshot may flag things. Read it, and publish the correct state from the new key.

Someone who has *both* keys, for example because the recovery key sat on the same laptop, can rotate themselves and lock you out. Keep the recovery key offline. See [Keys](/GitSeed/guide/publish/keys/).

## If you lose the recovery key too

Nothing can move the project. Existing clones keep verifying. You can create a new key and publish a **new project** under it, and tell people the new address in your README and on your domain. It will show as a different publisher, so users will have to accept your new key.

## Next

[Migrate an existing GitHub project](/GitSeed/guide/publish/migrate-from-github/).
