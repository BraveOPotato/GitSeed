#!/usr/bin/env bash
# Reproducible release build (PLAN §6). Same commit + same toolchain (rust-toolchain / `rustc -V`)
# => byte-identical binary, so several builders can attest the same sha256:
#   scripts/build-release.sh && gitseed attest v<version> dist/gitseed-<arch>-<os>
# The binary and the .attest files are then published with `gitseed release v<version> ...`.
set -euo pipefail
cd "$(dirname "$0")/.."
git diff --quiet HEAD || { echo "refusing: uncommitted changes (a release must be built from a commit)" >&2; exit 1; }
TARGET=${TARGET:-$(rustc -vV | sed -n 's/^host: //p')}
ARCH=${TARGET%%-*}
case "$TARGET" in *linux*) OS=linux ;; *apple*) OS=macos ;; *windows*) OS=windows ;; *) OS=unknown ;; esac
export SOURCE_DATE_EPOCH=$(git log -1 --format=%ct)
export CARGO_INCREMENTAL=0 TZ=UTC LC_ALL=C
# paths of this checkout and of the cargo registry must not end up in the binary
export RUSTFLAGS="--remap-path-prefix=$PWD=/build --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo -C link-arg=-Wl,--build-id=none"
cargo build --release --locked --target "$TARGET" --target-dir target/repro
mkdir -p dist
OUT=dist/gitseed-$ARCH-$OS
cp "target/repro/$TARGET/release/gitseed" "$OUT"
echo "built $OUT from $(git rev-parse --short HEAD) with $(rustc -V)"
sha256sum "$OUT"
echo "next: gitseed attest v$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1) $OUT"
