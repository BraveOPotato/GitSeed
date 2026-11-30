# Shared by the test suites. Use as the first line after the header comment:
#   source "$(dirname "$0")/lib.sh" "$@"
# Sets BIN (the gitseed binary, $1 or target/debug/gitseed), T (a temp dir, kept with KEEP=1) and
# PIDS (background processes, killed on exit), and isolates git from the user's config.
set -euo pipefail
BIN=$(realpath "${1:-target/debug/gitseed}")
T=$(mktemp -d)
PIDS=()
trap 'for p in "${PIDS[@]}"; do kill "$p" 2>/dev/null || true; done; [ -n "${KEEP:-}" ] || rm -rf "$T"' EXIT
echo "tmp: $T"
export GIT_AUTHOR_NAME=dev GIT_AUTHOR_EMAIL=dev@x GIT_COMMITTER_NAME=dev GIT_COMMITTER_EMAIL=dev@x GIT_CONFIG_GLOBAL=/dev/null

ok() { echo "  ✔ $*"; }
fail() { echo "  ✖ $*"; exit 1; }

# waitfor 'command': retry for up to 30 seconds until it succeeds.
waitfor() { for _ in $(seq 1 60); do eval "$1" >/dev/null 2>&1 && return 0; sleep 0.5; done; return 1; }

# free_block N: the first of N consecutive ports, all free for TCP and UDP right now (so a suite can
# use fixed offsets from it without landing on something already listening).
free_block() {
  python3 - "$1" <<'PY'
import random, socket, sys
n = int(sys.argv[1])
for _ in range(500):
    base, socks = random.randint(20000, 60000 - n), []
    try:
        for p in range(base, base + n):
            for kind in (socket.SOCK_STREAM, socket.SOCK_DGRAM):
                s = socket.socket(socket.AF_INET, kind)
                socks.append(s)
                s.bind(("0.0.0.0", p))
        print(base)
        break
    except OSError:
        pass
    finally:
        for s in socks:
            s.close()
else:
    sys.exit("no free block of ports")
PY
}
