#!/usr/bin/env bash
# Indexes (PLAN §3.6): an indexer collects projects from announces and other mirrors, writes a signed
# dump (index.sqlite + static site + data), serves it with range requests and seeds it as a torrent.
# Users follow it (offline search, offline clone from an archive dump), mirrors re-serve it, a
# tampered copy is rejected, and the dump also arrives over BitTorrent alone. Run: tests/index.sh [bin]
source "$(dirname "$0")/lib.sh" "$@"
export GITSEED_NO_DHT=1 GITSEED_SWARM_TIMEOUT=60
PORT=$(free_block 4); IDX=$((PORT + 1)); MIR=$((PORT + 2)); BT=$((PORT + 3))

echo "== two developers publish"
for who in alice bob; do
  mkdir -p "$T/$who-proj" && cd "$T/$who-proj" && git init -q -b main
  echo "# $who's tool" >README.md && head -c 20000 /dev/urandom | base64 >data.txt && git add . && git commit -qm init
  GITSEED_HOME=$T/$who "$BIN" keygen >/dev/null
  GITSEED_HOME=$T/$who "$BIN" init --name "$who-tool" --description "$who's compression tool" >/dev/null
  GITSEED_HOME=$T/$who "$BIN" publish --yes-forever >"$T/$who.pub" 2>&1 || { cat "$T/$who.pub"; fail "publish $who"; }
  GITSEED_HOME=$T/$who "$BIN" export "$T/$who-mirror" >/dev/null
done
ALICE=$(grep -o 'gitseed://[0-9a-f]*/alice-tool' "$T/alice.pub" | head -1)
BOB=$(grep -o 'gitseed://[0-9a-f]*/bob-tool' "$T/bob.pub" | head -1)

echo "== indexer: bob arrives through a mirror it merges, alice by announce"
mkdir -p "$T/idx"
printf 'port = %s\ndht = false\n' "$BT" >"$T/idx/config.toml"
printf 'listen = "127.0.0.1:%s"\nsources = ["%s"]\narchive_max_repo = "10MiB"\ninterval_minutes = 60\n' "$IDX" "$T/bob-mirror" >"$T/idx/indexer.toml"
GITSEED_HOME=$T/idx GITSEED_MIRRORS=$T/alice-mirror "$BIN" indexer >"$T/idx.log" 2>&1 &
PIDS+=($!)
waitfor "curl -sf http://127.0.0.1:$IDX/dump.json" || { cat "$T/idx.log"; fail "indexer up"; }
grep -q "bob-tool" "$T/idx/indexer/site/index.json" && ok "first dump merges the other mirror (bob)"
GITSEED_HOME=$T/alice "$BIN" announce "$ALICE" --to "http://127.0.0.1:$IDX" | grep -q queued && ok "announce accepted"
GITSEED_HOME=$T/alice "$BIN" announce "$ALICE" --to "http://127.0.0.1:$IDX" >"$T/ann2" 2>&1 && fail "second announce not rate limited"
grep -q "rate limited" "$T/ann2" && ok "repeated announce is rate limited"
waitfor "grep -q alice-tool $T/idx/indexer/site/index.json" || { cat "$T/idx.log"; fail "alice indexed"; }
ok "announced project is in the next dump"
python3 -c "import json,sys; e=[p for p in json.load(open('$T/idx/indexer/site/index.json'))['projects'] if p['address']=='$ALICE'][0]; sys.exit(0 if e.get('roots_verified') else 1)" && ok "archive data let the indexer verify the claimed root commits"
code=$(curl -s -o /dev/null -w '%{http_code}' -H 'Range: bytes=0-99' "http://127.0.0.1:$IDX/index.sqlite")
[ "$code" = 206 ] && ok "index.sqlite is served with range requests (in-browser SQLite search)"
curl -sf "http://127.0.0.1:$IDX/" | grep -q "gitseed index" && curl -sf "http://127.0.0.1:$IDX/sqljs/sql-wasm.wasm" -o /dev/null && ok "static search site and vendored sql.js served"

echo "== a user follows the index"
GITSEED_HOME=$T/usr "$BIN" index follow "http://127.0.0.1:$IDX" >"$T/follow" 2>&1 || { cat "$T/follow"; fail follow; }
grep -q "following index" "$T/follow" && ok "followed by URL (key learned from the signed dump)"
GITSEED_HOME=$T/usr "$BIN" index search compression >"$T/s1"
grep -q alice-tool "$T/s1" && grep -q bob-tool "$T/s1" && ok "full-text search over the local index.sqlite"
GITSEED_HOME=$T/usr "$BIN" search alice | grep -q alice-tool && ok "gitseed search knows the followed projects"
GITSEED_HOME=$T/usr "$BIN" clone "$ALICE" "$T/c1" --trust-new-key >"$T/c1.out" 2>&1 || { cat "$T/c1.out"; fail "offline clone"; }
cmp -s "$T/alice-proj/data.txt" "$T/c1/data.txt" && ok "cloned with no mirror configured: the archive dump carried the data"

echo "== a tampered copy of the dump is rejected"
cp -r "$T/idx/indexer/site" "$T/evil" && sed -i 's/compression/c0mpression/' "$T/evil/search-data.js"
KEY=$(python3 -c "import json;print(json.load(open('$T/idx/indexer/site/dump.json'))['key'])")
if GITSEED_HOME=$T/usr2 "$BIN" index follow "$KEY" --from "$T/evil" >"$T/evil.out" 2>&1; then fail "tampered dump accepted"; fi
grep -q "does not match the signed dump\|corrupt" "$T/evil.out" && ok "file that differs from dump.json refused"

echo "== a mirror re-serves the index"
GITSEED_HOME=$T/mir "$BIN" index mirror "$KEY" --from "http://127.0.0.1:$IDX" --listen "127.0.0.1:$MIR" >"$T/mir.log" 2>&1 &
PIDS+=($!)
waitfor "curl -sf http://127.0.0.1:$MIR/dump.json" || { cat "$T/mir.log"; fail "mirror up"; }
cmp -s <(curl -sf "http://127.0.0.1:$MIR/dump.json") "$T/idx/indexer/site/dump.json" && ok "mirror serves the same signed dump"

echo "== the dump over BitTorrent alone"
mkdir -p "$T/only" && cp "$T/idx/indexer/site/dump.json" "$T/only/"
GITSEED_HOME=$T/usr3 GITSEED_PEERS=127.0.0.1:$BT "$BIN" index follow "$KEY" --from "$T/only" >"$T/bt.out" 2>&1 || { cat "$T/bt.out"; tail -5 "$T/idx.log"; fail "swarm follow"; }
GITSEED_HOME=$T/usr3 "$BIN" index search bob | grep -q bob-tool && ok "dump downloaded from the indexer's torrent (only dump.json came from elsewhere)"
echo "ALL PASSED"
