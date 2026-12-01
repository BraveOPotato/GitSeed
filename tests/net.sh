#!/usr/bin/env bash
# Transport tests: BitTorrent swarm, HTTP mirror of a running seeder, git remote helper,
# and (with INTERNET=1) the public Mainline DHT. Run: tests/net.sh [path/to/gitseed]
source "$(dirname "$0")/lib.sh" "$@"
export GITSEED_SWARM_TIMEOUT=60
PORT=$(free_block 60); WEB=$((PORT + 1))

echo "== developer publishes and starts seeding (BitTorrent :$PORT, HTTP :$WEB)"
mkdir -p "$T/dev"
printf 'port = %s\ndht = false\n' "$PORT" >"$T/dev/config.toml"
printf 'listen = "127.0.0.1:%s"\ninterval_minutes = 60\n' "$WEB" >"$T/dev/seed.toml"
export GITSEED_HOME=$T/dev
"$BIN" keygen >/dev/null
mkdir "$T/proj" && cd "$T/proj" && git init -q -b main
head -c 3000000 /dev/urandom | base64 >big.txt && echo hi >README.md && git add . && git commit -qm init
"$BIN" init --name nettest --description "transport test" >/dev/null
"$BIN" publish --yes-forever >"$T/pub" 2>&1 || { cat "$T/pub"; fail publish; }
ADDR=$(grep -o 'gitseed://[0-9a-f]*/nettest' "$T/pub" | head -1)
"$BIN" seed >"$T/seed.log" 2>&1 &
PIDS+=($!)
for i in $(seq 1 40); do curl -sf "http://127.0.0.1:$WEB/index.json" >/dev/null && break; sleep 0.5; done
curl -sf "http://127.0.0.1:$WEB/index.json" >/dev/null && ok "seeder up"
sleep 2
unset GITSEED_HOME

echo "== user over HTTP mirror (the seeder doubles as a webseed)"
GITSEED_HOME=$T/u1 GITSEED_NO_DHT=1 GITSEED_MIRRORS=http://127.0.0.1:$WEB "$BIN" clone "$ADDR" "$T/c1" --trust-new-key >"$T/c1.out" 2>&1 || { cat "$T/c1.out"; fail "http clone"; }
cmp -s "$T/proj/big.txt" "$T/c1/big.txt" && ok "cloned over HTTP"

echo "== user over the BitTorrent swarm (only signed docs from a mirror, data from peers)"
mkdir -p "$T/docs/blobs"
curl -sf "http://127.0.0.1:$WEB/index.json" >"$T/docs/index.json"
python3 - "$T/docs/index.json" "$T/dev/blobs" "$T/docs/blobs" <<'EOF'
import json, shutil, sys
idx = json.load(open(sys.argv[1]))
for p in idx["projects"]:
    for d in [p["policy"], p["manifest"]]:
        shutil.copy(f"{sys.argv[2]}/{d}", f"{sys.argv[3]}/{d}")
EOF
GITSEED_HOME=$T/u2 GITSEED_NO_DHT=1 GITSEED_MIRRORS=$T/docs GITSEED_PEERS=127.0.0.1:$PORT "$BIN" clone "$ADDR" "$T/c2" --trust-new-key >"$T/c2.out" 2>&1 || { cat "$T/c2.out"; tail -20 "$T/seed.log"; fail "swarm clone"; }
cmp -s "$T/proj/big.txt" "$T/c2/big.txt" && ok "cloned over BitTorrent"

echo "== git remote helper: plain 'git clone' and 'git push'"
mkdir -p "$T/bin" && ln -sf "$BIN" "$T/bin/git-remote-gitseed"
PATH=$T/bin:$PATH GITSEED_HOME=$T/u1 GITSEED_NO_DHT=1 GITSEED_MIRRORS=http://127.0.0.1:$WEB git clone -q "$ADDR" "$T/c3" 2>"$T/c3.err" || { cat "$T/c3.err"; fail "git clone"; }
[ -f "$T/c3/README.md" ] && ok "git clone gitseed://… works"
cd "$T/proj" && echo pushed >>README.md && git commit -qam pushed
PATH=$T/bin:$PATH GITSEED_HOME=$T/dev GITSEED_NO_DHT=1 git push -q "$ADDR" main 2>"$T/push.err" || { cat "$T/push.err"; fail "git push"; }
grep -q "published" "$T/push.err" && ok "git push gitseed://… publishes"
cd "$T/c3" && PATH=$T/bin:$PATH GITSEED_HOME=$T/u1 GITSEED_NO_DHT=1 GITSEED_MIRRORS=http://127.0.0.1:$WEB git pull -q 2>"$T/pull.err" || { cat "$T/pull.err"; fail "git pull"; }
[ "$(git log -1 --format=%s)" = pushed ] && ok "git pull sees the pushed commit"

echo "== web UI"
curl -sf "http://127.0.0.1:$WEB/" | grep -q nettest && ok "search page lists project"
curl -sf -H "Host: 127.0.0.1:$WEB" "http://127.0.0.1:$WEB/p/$(echo "$ADDR" | sed 's#gitseed://##; s#/#.#').html" | grep -q "Releases and tags" && ok "project page renders"
code=$(curl -s -o /dev/null -w '%{http_code}' -X POST -H "Host: evil.example:$WEB" -H "x-gitseed-token: x" --data "$ADDR" "http://127.0.0.1:$WEB/api/follow")
[ "$code" = 403 ] && ok "cross-site / DNS-rebinding request refused"
UI=$((PORT + 50)); ID=$(echo "$ADDR" | sed 's#gitseed://##; s#/#.#')
GITSEED_HOME=$T/u1 GITSEED_NO_DHT=1 "$BIN" serve --listen 127.0.0.1:$UI >/dev/null 2>&1 & PIDS+=($!)
for i in $(seq 1 40); do curl -sf "http://127.0.0.1:$UI/" >/dev/null && break; sleep 0.5; done
curl -sf "http://127.0.0.1:$UI/p/$ID/tree?ref=main" | grep -q "big.txt" && curl -sf "http://127.0.0.1:$UI/p/$ID/blob?ref=main&path=README.md" | grep -q "pushed" && ok "file browser over the verified local copy"
curl -sf "http://127.0.0.1:$UI/p/$ID/log?ref=main" | grep -q ">pushed<" && ok "commit history page"
code=$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$UI/p/$ID/blob?ref=main&path=../../etc/passwd")
[ "$code" = 404 ] && ok "path traversal refused"

echo "== private loopback DHT: gossip, index records, crawl"
D=$((PORT + 10))   # DHT ports D..D+2, BitTorrent D+10.., web D+20..
BOOT="\"127.0.0.1:$D\", \"127.0.0.1:$((D + 1))\", \"127.0.0.1:$((D + 2))\""
cfg() { printf 'dht_port = %s\ndht_server = true\nswarm_dht = false\nbootstrap = [%s]\nport = %s\n' "$1" "$BOOT" "$2" >"$3/config.toml"; }
for i in 0 1 2; do mkdir -p "$T/n$i"; cfg $((D + i)) $((D + 10 + i)) "$T/n$i"; done
printf 'listen = "0.0.0.0:%s"\ninterval_minutes = 60\n' $((D + 20)) >"$T/n0/seed.toml"
printf 'listen = "127.0.0.1:%s"\ninterval_minutes = 60\n' $((D + 21)) >"$T/n1/seed.toml"
printf 'listen = "127.0.0.1:%s"\ninterval_minutes = 60\nkey = "idx"\n' $((D + 22)) >"$T/n2/indexer.toml"
export GITSEED_HOME=$T/n0
"$BIN" keygen >/dev/null
mkdir "$T/dproj" && cd "$T/dproj" && git init -q -b main && echo one >f && git add . && git commit -qm one
"$BIN" init --name dhtproj --description "found on the DHT" >/dev/null
"$BIN" publish --yes-forever >"$T/d.pub" 2>&1 || { cat "$T/d.pub"; fail "dht publish"; }
DADDR=$(grep -o 'gitseed://[0-9a-f]*/dhtproj' "$T/d.pub" | head -1)
unset GITSEED_HOME
GITSEED_HOME=$T/n1 "$BIN" seed >"$T/n1.log" 2>&1 & PIDS+=($!)
GITSEED_HOME=$T/n0 "$BIN" seed >"$T/n0.log" 2>&1 & PIDS+=($!)
for i in $(seq 1 60); do grep -q "seeding [1-9]" "$T/n0.log" && break; sleep 1; done
grep -q "seeding [1-9]" "$T/n0.log" || { cat "$T/n0.log"; fail "dht seeder"; }
mkdir -p "$T/u5" && cfg $((D + 5)) $((D + 15)) "$T/u5"
GITSEED_HOME=$T/u5 GITSEED_PEERS=127.0.0.1:$((D + 10)) "$BIN" verify "$DADDR" --json >"$T/u5.json" 2>"$T/u5.err" || true
grep -q '"identity": "unknown"' "$T/u5.json" || { cat "$T/u5.err"; fail "resolve over the loopback DHT"; }
ok "fresh client resolved the project from the (private) DHT alone"
# an update whose record never reaches the DHT: only the publisher's host holds it
cd "$T/dproj" && echo two >f && git commit -qam two
GITSEED_HOME=$T/n0 GITSEED_NO_DHT=1 "$BIN" publish >/dev/null 2>&1
NEW=$(python3 -c "import json;print(json.load(open('$T/n0/projects/$(echo "$DADDR" | sed 's#gitseed://##; s#/#.#').json'))['manifest'])")
# data only: this mirror lists no projects and no records
mkdir -p "$T/docs2/blobs" && cp "$T"/n0/blobs/* "$T/docs2/blobs/" && echo '{"v":1,"projects":[],"records":[],"generated":0}' >"$T/docs2/index.json"
mkdir -p "$T/u6" && cfg $((D + 6)) $((D + 16)) "$T/u6"
GITSEED_HOME=$T/u6 GITSEED_MIRRORS=$T/docs2 GITSEED_PEERS=127.0.0.1:$((D + 10)) "$BIN" verify "$DADDR" --json >"$T/u6.json" 2>"$T/u6.err" || true
grep -q "\"snapshot\": \"$NEW\"" "$T/u6.json" || { cat "$T/u6.err" "$T/u6.json"; fail "gossip"; }
ok "record that never reached the DHT arrived by gossip from the project's host"
echo >>"$T/n0/seed.toml"   # the host re-syncs on config changes and seeds the new snapshot
for i in $(seq 1 60); do [ "$(grep -c 'seeding [0-9]* files' "$T/n0.log")" -ge 2 ] && break; sleep 1; done
# an indexer crawls (here: one sampled infohash, the first snapshot's) and publishes its dump record
# on the DHT; a follower then needs only the index key
FIRST_IH=$(python3 -c "
import json; from hashlib import sha1
h=json.load(open('$T/n0/projects/$(echo "$DADDR" | sed 's#gitseed://##; s#/#.#').json'))['history'][0]
b=open('$T/n0/blobs/'+h,'rb').read(); pl=16384
pieces=b''.join(sha1(b[i:i+pl]).digest() for i in range(0,len(b),pl))
info=b'd6:lengthi%de4:name64:%s12:piece lengthi%de6:pieces%d:%se' % (len(b), h.encode(), pl, len(pieces), pieces)
print(sha1(info).hexdigest())")
printf 'crawl = true\ncrawl_seconds = 4\n' >>"$T/n2/indexer.toml"
GITSEED_HOME=$T/n2 GITSEED_CRAWL_EXTRA=$FIRST_IH GITSEED_PEERS=127.0.0.1:$((D + 10)) "$BIN" indexer >"$T/n2.log" 2>&1 & PIDS+=($!)
for i in $(seq 1 90); do grep -q "dump [0-9a-f]" "$T/n2.log" 2>/dev/null && break; sleep 1; done
grep -q "dhtproj" "$T/n2/indexer/site/index.json" 2>/dev/null || { cat "$T/n2.log"; fail "crawl"; }
ok "crawler found the project from an infohash alone (no announce), verified via its signed manifest"
IKEY=$(python3 -c "import json;print(json.load(open('$T/n2/indexer/site/dump.json'))['key'])")
mkdir -p "$T/u7" && cfg $((D + 7)) $((D + 17)) "$T/u7"
GITSEED_HOME=$T/u7 GITSEED_PEERS=127.0.0.1:$((D + 12)) "$BIN" index follow "$IKEY" >"$T/u7.out" 2>&1 || { cat "$T/u7.out"; tail -5 "$T/n2.log"; fail "follow by key"; }
GITSEED_HOME=$T/u7 "$BIN" index search dht | grep -q dhtproj && ok "index followed by key alone: DHT record -> dump.json -> dump torrent"

if [ -n "${INTERNET:-}" ]; then
  echo "== public Mainline DHT (internet)"
  printf 'port = %s\n' "$PORT" >"$T/dev/config.toml"
  GITSEED_HOME=$T/dev "$BIN" seed once >"$T/dht.out" 2>&1 || { cat "$T/dht.out"; fail "republish"; }
  grep -q "republished: [1-9]" "$T/dht.out" || { cat "$T/dht.out"; fail "dht put"; }
  ok "$(grep republished "$T/dht.out")"
  GITSEED_HOME=$T/u4 GITSEED_PEERS=127.0.0.1:$PORT "$BIN" verify "$ADDR" >"$T/dht.v" 2>&1 || { cat "$T/dht.v"; fail "dht resolve"; }
  grep -q "RESULT: OK" "$T/dht.v" && ok "fresh client resolved the project from the DHT alone (no mirror)"
fi
echo "ALL PASSED"
