---
title: "Network settings"
description: "Reference for gitseed's config.toml (port, proxy, dht, bind_interface, bandwidth limits, mirrors, peers), plus Tor and VPN setups and what IP address peers see."
sidebar:
  order: 7
---

Network options live in `config.toml` in the gitseed data directory, by default `~/.local/share/gitseed/config.toml`. They apply to every command that uses the network, including the daemon.

The file is optional. Missing keys use the defaults. The daemon reads it at start, so restart after you edit it.

## Reference

```toml
port = 6881
proxy = "socks5://127.0.0.1:9050"
dht = false
bind_interface = "wg0"
up_kbps = 5000
down_kbps = 20000
mirrors = ["https://mirror.example/", "/media/usb/gitseed"]
peers = ["203.0.113.7:6881"]
bootstrap = ["198.51.100.4:6881"]
```

| Key | Type | Default | Meaning |
|---|---|---|---|
| `port` | integer | `0` | TCP port for BitTorrent. `0` picks a random one. |
| `proxy` | string | none | `socks5://host:port` for HTTP and BitTorrent connections. |
| `dht` | bool | `true` | Use the Mainline DHT. |
| `bind_interface` | string | none | Bind BitTorrent to this network interface. |
| `up_kbps` | integer | none | Upload limit in KiB/s. No limit if unset. |
| `down_kbps` | integer | none | Download limit in KiB/s. No limit if unset. |
| `mirrors` | list | `[]` | Mirrors to try: `http(s)://` URLs or local folders. |
| `peers` | list | `[]` | `ip:port` peers to always try. |
| `bootstrap` | list | public nodes | DHT bootstrap nodes as `host:port`. When unset, the public routers plus the nodes remembered in `dht-nodes.txt` (from earlier runs and from index dumps), so a seized router name does not matter. |
| `dht_port` | integer | random | UDP port for the DHT. Commands that run next to the daemon take a random port. |
| `dht_server` | bool | `false` | Answer DHT queries from the start. For always-on seeders and indexers. |
| `swarm_dht` | bool | `true` | Let the BitTorrent engine run its own DHT node. Turn off only on a small private DHT, where its nodes (which store no records) crowd out gitseed's. |
| `announce` | list | `[]` | Indexer URLs that `publish` tells about your projects. |
| `self_update` | string | none | Address of the gitseed project, for `gitseed self-update`. |

The `_kbps` values are multiplied by 1024, so they are KiB/s, not kilobits.

## Environment variables

These override or add to `config.toml` for one run.

| Variable | Effect |
|---|---|
| `GITSEED_MIRRORS` | Comma list added to `mirrors`. |
| `GITSEED_PEERS` | Comma list added to `peers`. |
| `GITSEED_BOOTSTRAP` | Comma list that replaces `bootstrap`. |
| `GITSEED_NO_DHT` | If set to anything, turns the DHT off. |
| `GITSEED_SWARM_TIMEOUT` | Seconds to wait for a swarm download. Default 120. |

## Open a port

Peers can connect to you only if the BitTorrent port is reachable. Pick a fixed `port`, forward it on your router and allow it in your firewall. A random port is fine for clients that only download.

The BitTorrent listener uses IPv4 only. Trackers are not used. Peers are found through the DHT, `peers` and `mirrors`.

## Limit bandwidth

```toml
up_kbps = 5000     # about 5 MiB/s up
down_kbps = 20000
```

## Tor

```toml
proxy = "socks5://127.0.0.1:9050"
dht = false
mirrors = ["http://youronionaddress.onion/"]
```

- `proxy` sends all HTTP requests and outgoing BitTorrent connections through Tor, including to `.onion` mirrors.
- The DHT uses UDP, and SOCKS cannot carry UDP. Set `dht = false` so nothing goes around the proxy.
- With the DHT off you find projects through `mirrors` and `peers`. Add a mirror you trust, or use `gitseed import`.
- You cannot accept incoming BitTorrent connections through Tor. Seeding this way works only as an HTTP mirror, for example an onion service pointing at your exported folder. See [Mirrors and search](/GitSeed/guide/seed/mirrors/).

:::caution
The BitTorrent listener still opens a port on your machine, and it is not proxied. With a proxy set, run only downloads and mirrors, and do not run a public seeder from the same host if hiding your address matters.
:::

## VPN

Bind BitTorrent to the VPN's interface:

```toml
bind_interface = "wg0"
```

Pair it with a kill-switch in your VPN or firewall. If the interface goes down, BitTorrent traffic should stop instead of leaving through your normal route.

:::note
`bind_interface` applies to the BitTorrent session. Check with `ss -u` or your firewall logs that DHT traffic also uses the VPN. If it does not, set `dht = false` or route gitseed's user through the VPN at the OS level.
:::

## Who sees your IP address

Seeding is public. As with any BitTorrent client:

- Peers you connect to see your IP address and port.
- The DHT stores your IP as a peer for the files you seed.
- Downloading only reveals the files you ask for.
- With `listen = "0.0.0.0:..."`, anyone can request your web UI and mirror.

If that matters where you live, use a VPN, a seedbox in another country, or a proxy. Do not rely on `dht = false` alone.

Your signing key is not tied to your IP. The key and DHT records are separate from the machine that seeds them. See [Threat model](/GitSeed/guide/reference/threat-model/).
