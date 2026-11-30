#!/usr/bin/env bash
# Collaboration and supply chain: a contributor files an issue and a patch on their fork, the
# maintainer sees both (and the fork) and applies the patch; a release needs 2-of-n maintainer
# attestations before `self-update` accepts it; hosting rules quarantine new publishers until
# approved. Offline (no DHT). Run: tests/collab.sh [path/to/gitseed]
source "$(dirname "$0")/lib.sh" "$@"
export GITSEED_NO_DHT=1
M="$T/mirror"
mnt() { GITSEED_HOME=$T/mnt GITSEED_MIRRORS=$M "$BIN" "$@"; }
con() { GITSEED_HOME=$T/con GITSEED_MIRRORS=$M "$BIN" "$@"; }

echo "== maintainer publishes"
mnt keygen >/dev/null
mkdir "$T/proj" && cd "$T/proj" && git init -q -b main && echo "v1" >app.txt && git add . && git commit -qm init
mnt init --name tool --description "a tool" >/dev/null
mnt publish --yes-forever >"$T/pub" 2>&1 || { cat "$T/pub"; fail publish; }
ADDR=$(grep -o 'gitseed://[0-9a-f]*/tool' "$T/pub" | head -1)
mnt export "$M" >/dev/null

echo "== contributor: issue + patch on a fork"
con keygen >/dev/null
con clone "$ADDR" "$T/c" --trust-new-key >/dev/null 2>&1
cd "$T/c" && git config user.name Carol && git config user.email carol@x
con issue new "crashes on empty input" -m "steps: run with no args" >"$T/i1" 2>&1 || { cat "$T/i1"; fail "issue new"; }
git checkout -qb fix && echo "v1 fixed" >app.txt && git commit -qam "handle empty input" && git checkout -q main
con patch send main..fix -m "fixes the crash" >"$T/p1" 2>&1 || { cat "$T/p1"; fail "patch send"; }
con publish --fork --yes-forever >"$T/fork" 2>&1 || { cat "$T/fork"; fail fork; }
FORK=$(grep -o 'gitseed://[0-9a-f]*/tool' "$T/fork" | grep -v "$ADDR" | head -1)
con export "$M" >/dev/null && ok "issue and patch published on the contributor's fork"

echo "== maintainer: sees the fork, its issue and patch; applies it"
mnt import "$M" >/dev/null
cd "$T/proj"
mnt forks >"$T/forks"; grep -q "$FORK" "$T/forks" && grep -q "has issues/patches" "$T/forks" && ok "fork listed (same history: the issues branch does not change the project id)"
mnt issue list >"$T/il" 2>&1 || { cat "$T/il"; fail "issue list"; }
grep -q "crashes on empty input" "$T/il" && grep -q "from fork" "$T/il" && ok "contributor's issue gathered from the fork, labelled as such"
PID=$(mnt patch list 2>/dev/null | grep -o '^[0-9a-f]\{8\}' | head -1)
[ -n "$PID" ] || fail "patch not listed"
mnt patch apply "$PID" >"$T/pa" 2>&1 || { cat "$T/pa"; fail "patch apply"; }
[ "$(cat app.txt)" = "v1 fixed" ] && [ "$(git log -1 --format=%an)" = dev ] && ok "patch applied with git am"
IID=$(grep -o '^[0-9a-f]\{8\}' "$T/il" | head -1)
mnt issue close "$IID" -m "fixed by the patch" >/dev/null 2>&1
mnt issue list --all | grep -q "issue, closed" && ok "maintainer closes it on the project's own branch (copies merge)"
git checkout -q -b review
mnt pull-from "$FORK" fix >"$T/pf" 2>&1 || { cat "$T/pf"; fail pull-from; }
git rev-parse -q --verify "refs/remotes/$(echo "$FORK" | sed 's#gitseed://##' | cut -c1-8)/fix" >/dev/null && ok "pull-from fetched the fork's branch for review"
git checkout -q main

echo "== releases need 2 of n maintainer attestations"
GITSEED_HOME=$T/bob "$BIN" keygen >/dev/null
BOB=$(GITSEED_HOME=$T/bob "$BIN" whoami | awk '/^key/{print $2}')
sed -i 's/^release_threshold = .*/release_threshold = 2/' .gitseed; grep -q "^release_threshold" .gitseed || echo "release_threshold = 2" >>.gitseed
mnt maintainer add "$BOB" --label bob --scope 'refs/tags/v*' >/dev/null 2>&1
PLAT=gitseed-$(uname -m)-linux
mkdir -p "$T/dist" && printf '#!/bin/sh\necho new-gitseed\n' >"$T/dist/$PLAT"
mnt attest v9.0 "$T/dist/$PLAT" >/dev/null
mnt release v9.0 "$T/dist/$PLAT" "$T/dist/$PLAT".*.attest --yes-forever >"$T/rel" 2>&1 || { cat "$T/rel"; fail release; }
mnt export "$M" >/dev/null
mkdir -p "$T/ubin" && cp "$BIN" "$T/ubin/gitseed"
U() { GITSEED_HOME=$T/usr GITSEED_MIRRORS=$M "$T/ubin/gitseed" "$@"; }
U clone "$ADDR" "$T/uc" --trust-new-key >/dev/null 2>&1
if U self-update --from "$ADDR" --yes >"$T/su1" 2>&1; then fail "1-of-2 release accepted"; fi
grep -q "only 1 of 2 required attestations" "$T/su1" && ok "self-update refuses a release with 1 of 2 attestations"
git clone -q "$T/proj" "$T/bobproj" && cd "$T/bobproj" && cp "$T/proj/.gitseed" . && git fetch -q "$T/proj" 'refs/tags/*:refs/tags/*'
cp "$T/dist/$PLAT" "$T/bob-$PLAT" && mkdir -p "$T/bobdist" && cp "$T/dist/$PLAT" "$T/bobdist/$PLAT"
GITSEED_HOME=$T/bob GITSEED_MIRRORS=$M "$BIN" attest v9.0 "$T/bobdist/$PLAT" --address "$ADDR" >/dev/null
GITSEED_HOME=$T/bob GITSEED_MIRRORS=$M "$BIN" release v9.0 "$T/bobdist/$PLAT".*.attest >"$T/brel" 2>&1 || { cat "$T/brel"; fail "bob attests"; }
GITSEED_HOME=$T/bob GITSEED_MIRRORS=$M "$BIN" export "$M" >/dev/null
U self-update --yes >"$T/su2" 2>&1 || { cat "$T/su2"; fail "self-update"; }
grep -q "attested by 2 of the 2" "$T/su2" && [ "$("$T/ubin/gitseed")" = new-gitseed ] && ok "2-of-2 attested release installed (signers shown first)"
GITSEED_HOME=$T/usr GITSEED_MIRRORS=$M "$BIN" verify-file "$ADDR" "$T/dist/$PLAT" | grep -q "attested by 2 of 2" && ok "verify-file reports the attestations"

echo "== hosting rules: new publishers are quarantined until approved"
mkdir -p "$T/host" && FK=$(echo "$FORK" | sed 's#gitseed://##' | cut -c1-12)
printf 'new_publishers = "quarantine"\n\n[[rule]]\nmatch = "publisher:%s"\n' "$FK" >"$T/host/seed.toml"
GITSEED_HOME=$T/host GITSEED_MIRRORS=$M "$BIN" import "$M" >/dev/null
GITSEED_HOME=$T/host GITSEED_MIRRORS=$M "$BIN" seed once >"$T/h1" 2>&1 || true
grep -q "tool: ◌ quarantined" "$T/h1" && ok "rule-matched project from a new publisher: signed documents only"
GITSEED_HOME=$T/host "$BIN" seed approve "$FK" >/dev/null
GITSEED_HOME=$T/host GITSEED_MIRRORS=$M "$BIN" seed once >"$T/h2" 2>&1 || { cat "$T/h2"; fail "seed after approve"; }
grep -q "tool: ✔" "$T/h2" && ok "after approval the rule hosts it"
echo "ALL PASSED"
