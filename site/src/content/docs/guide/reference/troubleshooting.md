---
title: "Troubleshooting"
description: "Fixes for common gitseed problems, including no peers or blocked DHT, port 6881, old git, missing remote helper, UNKNOWN keys, moved-tag FAIL, slow downloads and Tor."
sidebar:
  order: 6
---

Find your symptom below. If you are not sure what a verdict means, see [Verdicts](/GitSeed/guide/verify/verdicts/).

## "could not find project … (no DHT record and no mirror has it)"

gitseed looks up the project in the BitTorrent Mainline DHT, and in any mirror you configured. Neither answered.

Check, in order:

1. **Is the address exact?** Copy it again from the author. A single wrong character is a different key.
2. **Is the DHT reachable?** The DHT uses UDP. A firewall, a corporate network or some VPNs block it. Try again from another network.
3. **Is the DHT turned off?** Check `~/.local/share/gitseed/config.toml` for `dht = false`, and your environment for `GITSEED_NO_DHT`.
4. **Try a mirror.** If the author or a friend gave you a mirror URL or folder, use it:

```sh
GITSEED_MIRRORS=https://mirror.example/ gitseed verify gitseed://<key>/<name>
```

You can also put `mirrors = ["https://mirror.example/"]` in `config.toml`, or run `gitseed import <mirror>` once.

DHT lookups time out after 20 seconds. A slow first lookup on a new machine is common while it joins the network. Try again.

## No peers, or "no peers delivered …"

Downloads can fail with `no peers delivered <hash> within 2m0s` or `could not fetch …`. It means nobody online has the data, or you cannot reach them.

- **Nobody is seeding.** The data lives only where someone hosts it. Ask the author, or a host, to run `gitseed seed`. A host may seed only some refs. The error then suggests trying `--ref <tag or branch>` or another mirror.
- **Wait longer.** The default timeout is 120 seconds. Raise it:

```sh
GITSEED_SWARM_TIMEOUT=600 gitseed clone gitseed://<key>/<name>
```

- **Add a known peer.** If you know a host's address:

```sh
GITSEED_PEERS=203.0.113.5:6881 gitseed clone gitseed://<key>/<name>
```

- **Use an HTTP mirror.** Mirrors serve data over plain HTTP too, which works behind strict firewalls.
- **Fetch less.** `gitseed clone --ref v1.2` downloads only what that release needs.

If you disabled the DHT and set no peers, you get `no swarm sources (DHT off and no peers configured)`. Turn the DHT on or set `peers`.

## Firewall and port 6881

Incoming connections help you both download and seed. gitseed uses one TCP port for BitTorrent. The default is a random port. To use a fixed one, set it in `~/.local/share/gitseed/config.toml`:

```toml
port = 6881
```

Then open that TCP port in your firewall and forward it on your router if you are behind NAT. The DHT also uses UDP, and outgoing UDP must be allowed.

You can still download without any open port, because you connect out to peers. It is slower, and it makes you less useful as a seeder. Hosts should open the port. See [Network and privacy](/GitSeed/guide/seed/network/).

## git is too old

gitseed needs git 2.34 or newer, because it checks SSH signatures. Check:

```sh
git --version
```

Symptoms of an old git are signatures that show as unsigned or invalid when the author says they are fine, or an error when creating signed tags during `gitseed release`. Upgrade git from your package manager, or build a newer one. Then run `gitseed verify` again.

When creating signed tags, git must be set up for SSH signing, with `gpg.format=ssh` and `user.signingkey`.

## "git: 'remote-gitseed' is not a git command"

Or: `git clone gitseed://…` says it does not know the protocol.

Git finds the helper by name. It must be called `git-remote-gitseed` and be on your PATH. The gitseed program also acts as the helper when run under that name. Link it:

```sh
ln -s "$(command -v gitseed)" ~/.local/bin/git-remote-gitseed
```

Make sure `~/.local/bin` is on your PATH, then check:

```sh
command -v git-remote-gitseed
```

You can always use `gitseed clone` instead, which needs no helper. See [Install](/GitSeed/guide/start/install/).

## The identity is UNKNOWN

```text
? UNKNOWN — never seen before and no proof: this could be anyone
```

This is not an error. gitseed has never seen this key and the author published no proof.

- Compare the full fingerprint with one from the author's own site or another channel you trust.
- If you trust it, run `gitseed clone <address>` and answer `y`. That pins the key.
- For plain `git clone`, you get `untrusted key`. Run `gitseed clone` once, or set `GITSEED_TRUST_NEW_KEY=1` for that command.
- In scripts, `verify` exits with `3`. See [Exit codes](/GitSeed/guide/reference/exit-codes/).

If the author does publish a proof URL and it shows `✖`, read the reason next to it. Common ones: the page does not list the key, the page lists a different key, or the author rotated keys and has not updated the page.

## "gitseed clone" refuses without a terminal

`confirm` prompts read from your terminal. In a script, CI job or pipe, gitseed answers no. Either pin the key interactively first, or pass `--trust-new-key` after checking the fingerprint yourself. For `pull`, use `--yes`.

## FAIL: TAG MOVED

```text
✖ TAG MOVED: refs/tags/v1.2 was 65c652c507 and is now 9ab01f3c21 — tags are immutable
```

Your machine remembers where every tag pointed when you first saw it. The tag now points somewhere else. Either the author made a mistake and retagged, or someone is trying to swap a release.

What to do:

1. **Do not use the new commit.** gitseed will not check it out.
2. Contact the author through another channel and ask what happened.
3. A fix that gitseed accepts is a new tag, such as `v1.2.1`. Legitimate authors publish a new version and do not move old tags. gitseed also refuses to publish a moved tag on the author's side.

Related failures have the same logic: `RELEASE FILE CHANGED` and `newest available snapshot is OLDER than one already seen`. The second can also mean you only reached a stale mirror. Try again later or use another mirror.

## "update not accepted" on git pull

```text
gitseed: this update needs your review. Run `gitseed pull` to see it and accept, or set GITSEED_ACCEPT_WARNINGS=1.
```

The update contains a warning: new signer, new maintainer, weaker signing rules, rewritten history or a long silence. Run `gitseed pull`, read what it shows, and answer the prompt.

## "could not fast-forward" after pull

Upstream rewrote a branch. gitseed fetched the data, then your local branch could not follow. If you have no local work to keep:

```sh
git reset --hard origin/<branch>
```

Your old commits stay in the reflog.

## Downloads are slow

- **Few seeders.** BitTorrent speed depends on who is hosting. Check how well-hosted a project is with `gitseed health`.
- **Download only what you need** with `--ref <tag>`.
- **Open the port** (see above), or add a peer or mirror.
- **Rate limits.** If you set `down_kbps` or `up_kbps` in `config.toml`, remove or raise them.
- **A VPN or proxy** slows peer connections. Try without it, if your situation allows it.

## Using Tor or a proxy

Set a SOCKS proxy in `~/.local/share/gitseed/config.toml`:

```toml
proxy = "socks5://127.0.0.1:9050"
dht = false
```

The proxy carries all TCP traffic: HTTP, proof checks and BitTorrent. The DHT uses UDP, and UDP cannot go through SOCKS. So with `dht = false`, nothing leaks outside the proxy, but you can no longer look up projects in the DHT. You must then find projects through mirrors:

```sh
GITSEED_MIRRORS=http://yourmirror.onion/ gitseed clone gitseed://<key>/<name>
```

and may need `peers` for the swarm. With the DHT on and a proxy set, your DHT traffic is not anonymous.

This can be slow. Raise `GITSEED_SWARM_TIMEOUT` if downloads time out. To bind BitTorrent to a VPN interface instead, use `bind_interface = "wg0"`.

Remember that BitTorrent peers can see your IP address. See [Network and privacy](/GitSeed/guide/seed/network/).

## "<dir> already exists" on clone

`gitseed clone` refuses to write into a directory that already exists. Pick another name:

```sh
gitseed clone gitseed://<key>/<name> demo-verified
```

## Still stuck

Run `gitseed verify <address> --json` and read `failures` and `warnings`. They contain the exact reason in words. Include them if you ask for help.
