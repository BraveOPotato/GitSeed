---
title: "Keys"
description: "Create your gitseed publishing key and an offline recovery key, check them with gitseed whoami, and learn where they live and how to back them up."
sidebar:
  order: 1
---

gitseed has no accounts. Your identity is a signing key. The address of your project contains the public half of it, so whoever holds the private half can publish as you. Treat it like an SSH key for a server you cannot reset.

## Two keys, two jobs

`gitseed keygen` makes two keys:

| Key | Job | Where it should live |
| --- | --- | --- |
| **Publishing key** | Signs every snapshot you publish. Its public half is the `<key>` in `gitseed://<key>/<name>`. | On the machine you publish from. |
| **Recovery key** | Does nothing day to day. It can take over the project if the publishing key is lost or stolen. | Offline: a USB stick, or paper. |

The public half of the recovery key is committed in advance, inside your project's signed policy. That is why it works as a recovery: nobody can add a recovery key after a thief has your laptop. See [Rotate your key](/GitSeed/guide/publish/rotate/).

## Create the keys

Write the recovery key straight to removable storage:

```sh
gitseed keygen --recovery-out /media/usb/recovery.key
```

```text
publishing key  d7df145e4e616c0ffd0b...  (fingerprint d7df-145e-4e61-6c0f-fd0b)
recovery key    /media/usb/recovery.key
If this machine is lost or stolen, run `gitseed rotate --recovery-key <file>` from a new machine.
```

If you leave out `--recovery-out`, the recovery key is written next to the publishing key on this machine, and gitseed tells you to move it:

```text
IMPORTANT: move the recovery key to offline storage (USB stick, paper) and delete it from this machine.
A thief who gets both keys can take your projects; with only the publishing key they cannot.
```

Do that. If both keys sit on one disk, the recovery key protects you from nothing.

`gitseed keygen` refuses to overwrite an existing key file. To keep several identities, give each a name:

```sh
gitseed keygen --name work --recovery-out /media/usb/work-recovery.key
```

The default name is `default`. The `key` field in `.gitseed` selects which named key a repository uses, and it defaults to `default`.

## Check what you have

```sh
gitseed whoami
```

```text
key          d7df145e4e616c0ffd0b...
fingerprint  d7df-145e-4e61-6c0f-fd0b
home         /home/you/.local/share/gitseed
recovery key not on this machine (good)

To prove this key is yours, serve this line at https://<your-domain>/.well-known/gitseed :
  gitseed key: d7df145e4e616c0ffd0b...
```

The `recovery key` line is a safety check. If it says `ON THIS MACHINE — move it offline`, you still have work to do. Use `--name` to inspect a named key.

The last line is what you serve for [identity proof](/GitSeed/guide/publish/identity-proof/).

## Where keys are stored

- Keys live in `keys/` under the gitseed home directory. The default is `~/.local/share/gitseed`, or `$XDG_DATA_HOME/gitseed` if set. Set `GITSEED_HOME` to put it somewhere else.
- The publishing key is `keys/<name>.key`. A key file is 32 bytes written as hex, and gitseed creates it with mode `0600` on Unix.
- The recovery key, when you do not use `--recovery-out`, is `keys/<name>.next.key`. Its public half is saved as `keys/<name>.next.pub`.
- In CI, set `GITSEED_KEY_FILE=/path/to/key` and gitseed uses that file instead of a named key. Give CI its own key, scoped to the refs it needs, and not your personal one. See [Unattended publishing](/GitSeed/guide/seed/unattended/) for hosting, and the `maintainer add --scope` option in the [CLI reference](/GitSeed/guide/reference/cli/).

## Back up

Back up in this order of importance:

1. **The recovery key.** Keep at least two copies offline in different places. If you lose the recovery key and your laptop together, nobody can ever move your project to a new key. The project stays readable and verifiable, but you cannot publish to it again.
2. **The publishing key.** An encrypted copy in a password manager or on a second offline drive is reasonable. If you lose it but still have the recovery key, you can [rotate](/GitSeed/guide/publish/rotate/). A copy is also one more place for it to leak, so keep the number of copies small.
3. **`.gitseed`.** It holds no secrets and is committed with your repository.

:::danger
Never put either key in a git repository, a cloud-synced folder or a chat. A published repository is permanent and public. A key that leaks there cannot be removed.
:::

:::caution
Rotating gives you a fresh recovery key and the old recovery key stops working. After every rotation, replace your backup with the new one.
:::

## Next

[Initialize a repository](/GitSeed/guide/publish/init/).
