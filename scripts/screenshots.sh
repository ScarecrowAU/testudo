#!/usr/bin/env bash
# Retakes the README screenshots in docs/screenshots from examples/acme-shop.
#
#   scripts/screenshots.sh [shot...]      # shots: focus compare history live unit-tests
#
# Each shot uses Blood's native headless window. No compositor or screen
# recording permission is needed.
#
# Everything runs under a throwaway HOME that holds a copy of the example at
# ~/projects/acme-shop. The shots show no real paths, history or git branch.
# The example needs its packages first:
#   cd examples/acme-shop && npm install && npx playwright install chromium-headless-shell
#
# Environment:
#   TESTUDO_BIN, TESTUDO_CLI   binaries to use, a release build by default
#   LIVE_WAIT, UNIT_WAIT       milliseconds before the live and unit-tests
#                              captures, 3150 and 2500 by default. Raise them on
#                              slower machines.
#   OUT                        where the PNGs go, docs/screenshots by default
#   KEEP=1                     keep the throwaway HOME and logs afterwards
set -euo pipefail

repo=$(cd "$(dirname "$0")/.." && pwd)
example=$repo/examples/acme-shop
out=${OUT:-$repo/docs/screenshots}
shots=("$@")
[ ${#shots[@]} -gt 0 ] || shots=(focus compare history live unit-tests)

[ -d "$example/node_modules" ] || { echo "screenshots: run npm install in examples/acme-shop first" >&2; exit 1; }

if [ -z "${TESTUDO_BIN:-}" ] || [ -z "${TESTUDO_CLI:-}" ]; then
  make -C "$repo" build
fi
TESTUDO_BIN=${TESTUDO_BIN:-$repo/target/release/testudo}
TESTUDO_CLI=${TESTUDO_CLI:-$repo/target/release/testudo-cli}

# Browsers stay in the real cache; everything else lives in the throwaway home.
cache=${XDG_CACHE_HOME:-$HOME/.cache}
if [ "$(uname -s)" = Darwin ]; then cache="$HOME/Library/Caches"; fi
export PLAYWRIGHT_BROWSERS_PATH=${PLAYWRIGHT_BROWSERS_PATH:-$cache/ms-playwright}
case "$PLAYWRIGHT_BROWSERS_PATH" in 0|/*) ;; *) PLAYWRIGHT_BROWSERS_PATH=$PWD/$PLAYWRIGHT_BROWSERS_PATH ;; esac
mkdir -p "$out"
out=$(cd "$out" && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/testudo-shots.XXXXXX")
if [ "${KEEP:-}" = 1 ]; then
  echo "screenshots: keeping $work"
else
  trap 'rm -rf "$work"' EXIT
fi
export HOME=$work/home TESTUDO_NO_SHELL_ENV=1
unset TESTUDO_DATA_DIR TESTUDO_CONFIG_DIR XDG_DATA_HOME XDG_CONFIG_HOME XDG_CACHE_HOME TESTUDO_OTLP_ENDPOINT TESTUDO_LOG_FILE
mkdir -p "$HOME/projects"
cp -a "$example" "$HOME/projects/"
rm -rf "$HOME/projects/acme-shop/test-results"
cd "$HOME/projects"

capture() {
  local name=$1 wait=$2
  shift 2
  local png=$work/$name.png
  if "$TESTUDO_BIN" "$@" --screenshot "$png" --wait-ms "$wait" >"$png.log" 2>&1 && [ -s "$png" ]; then
    cp "$png" "$out/$name.png"
    echo "screenshots: $name.png"
  else
    cat "$png.log" >&2
    echo "screenshots: $name failed (rerun with KEEP=1 to keep $work)" >&2
    return 1
  fi
}

needs_history=0
for s in "${shots[@]}"; do
  case $s in focus | compare | history) needs_history=1 ;; esac
done

# Record the replay fixtures before capturing a live (interrupted) run.
if [ $needs_history = 1 ]; then
  echo "screenshots: recording 4 runs of acme-shop"
  for _ in 1 2 3 4; do
    "$TESTUDO_CLI" run "$HOME/projects/acme-shop" --quiet >"$work/run.log" 2>&1 || { cat "$work/run.log" >&2; exit 1; }
  done
  run=$("$TESTUDO_CLI" history | awk '/Playwright/ { print $1; exit }')
  # The checkout test's page records the most frames.
  page=$("$TESTUDO_CLI" show "$run" | awk '/frames=/ { split($3, f, "="); if (f[2] + 0 > max) { max = f[2] + 0; id = $1 } } END { print id }')
fi

dir='~/projects/acme-shop' # shown as typed, so keep the tilde
status=0
for s in "${shots[@]}"; do
  case $s in
    focus) capture focus 0 "$dir" --replay "$run" --at 5 --focus "$page" || status=1 ;;
    compare)
      TESTUDO_DEBUG_COMPARE=step TESTUDO_DEBUG_COMPARE_COUNT=3 \
        capture compare 0 "$dir" --replay "$run" --at 5 --focus "$page" || status=1
      ;;
    history) capture history 0 "$dir" --replay "$run" --at 3.1 || status=1 ;;
    live) capture live "${LIVE_WAIT:-3150}" "$dir" --run all || status=1 ;;
    unit-tests) capture unit-tests "${UNIT_WAIT:-2500}" "$dir" --run vitest || status=1 ;;
    *) echo "screenshots: unknown shot $s" >&2; status=1 ;;
  esac
done
exit $status
