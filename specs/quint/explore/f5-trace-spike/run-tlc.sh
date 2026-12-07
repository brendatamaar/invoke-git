#!/usr/bin/env bash
# F5 Bagian 1 spike: validate NDJSON traces against mini.qnt with
# `quint compile --target tlaplus` + TLC, all traces in ONE TLC run.
#
# Usage: ./run-tlc.sh traces/*.ndjson
# Exit:  0 = every trace accepted, 1 = at least one trace rejected,
#        2 = tool or setup error.
#
# Tools (pinned; jars live in $F5_TOOLS, default ~/.cache/f5-trace-spike,
# never in the repo). Missing jars are downloaded and checked by SHA-256.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TOOLS="${F5_TOOLS:-$HOME/.cache/f5-trace-spike}"
QUINT_VERSION=0.25.1
APALACHE_JAR="$HOME/.quint/apalache-dist-0.47.2/apalache/lib/apalache.jar"
TLA2TOOLS="$TOOLS/tla2tools-1.8.0-20261206.jar"
TLA2TOOLS_URL=https://github.com/tlaplus/tlaplus/releases/download/v1.8.0/tla2tools.jar
TLA2TOOLS_SHA=28db9aefb82351b746c3d87cfab58a9c82ae704ebcc9ee7544b79e68462d6f1b
CM="$TOOLS/CommunityModules-deps-202611060952.jar"
CM_URL=https://github.com/tlaplus/CommunityModules/releases/download/202611060952/CommunityModules-deps-202611060952.jar
CM_SHA=a3b27c40f1fb5085f30c6ead37e918457f8cfc62c1e50a1dc668ef592ad2b5fb

die() { echo "run-tlc: $*" >&2; exit 2; }
fetch() { # path url sha
  if [[ ! -f "$1" ]]; then
    mkdir -p "$(dirname "$1")"
    timeout 120 curl -fsSL -o "$1.part" "$2" || die "download failed: $2"
    mv "$1.part" "$1"
  fi
  echo "$3  $1" | sha256sum -c --status || die "SHA-256 mismatch for $1 (expected $3)"
}

(( $# > 0 )) || die "usage: $0 <trace.ndjson>..."
[[ "$(quint --version)" == "$QUINT_VERSION" ]] || die "need quint $QUINT_VERSION"
[[ -f "$APALACHE_JAR" ]] || die "missing $APALACHE_JAR (run any quint verify once)"
java -version 2>&1 | grep -q '"17\.' || die "need OpenJDK 17"
fetch "$TLA2TOOLS" "$TLA2TOOLS_URL" "$TLA2TOOLS_SHA"
fetch "$CM" "$CM_URL" "$CM_SHA"

BUILD="$(mktemp -d)"
trap 'rm -rf "$BUILD"' EXIT

# 1. Model -> TLA+ (needs the Apalache server that quint starts itself).
t0=$(date +%s.%N)
(cd "$BUILD" && cp "$HERE/mini.qnt" . &&
  timeout 300 quint compile --target tlaplus mini.qnt > mini.tla 2> compile.log) ||
  { cat "$BUILD/compile.log" >&2; die "quint compile failed"; }
t1=$(date +%s.%N)

# 2. Apalache's TLA+ helper modules (Variants, folds, `:=`), from its jar.
unzip -q -j -o "$APALACHE_JAR" -d "$BUILD" \
  tla2sany/StandardModules/Apalache.tla tla2sany/StandardModules/Variants.tla \
  tla2sany/StandardModules/__apalache_folds.tla \
  tla2sany/StandardModules/__apalache_internal.tla
cp "$HERE/MiniTrace.tla" "$HERE/MiniTrace.cfg" "$BUILD/"

# 3. All traces into one JSON array (trace k = k-th argument).
for f in "$@"; do jq -s . "$f"; done | jq -s . > "$BUILD/traces.json"

# 4. One TLC run. -deadlock: a dead end is not an error here, the
#    postcondition decides (some branches of a partially observed trace die).
(cd "$BUILD" && TRACES="$BUILD/traces.json" timeout 600 java -XX:+UseParallelGC \
  -cp "$TLA2TOOLS:$CM" tlc2.TLC -deadlock -workers 1 -cleanup \
  -config MiniTrace.cfg MiniTrace > tlc.log 2>&1) && rc=0 || rc=$?
t2=$(date +%s.%N)

# 5. Verdicts, with trace numbers mapped back to file names.
names=("$@")
grep -E '^"TRACE [0-9]+ ' "$BUILD/tlc.log" | sed -E 's/^"(.*)"$/\1/; s/\\"/"/g' |
  while read -r _ k rest; do echo "${names[$((k - 1))]}: $rest"; done
printf 'timing: compile %.1fs, tlc %.1fs, traces %d\n' \
  "$(echo "$t1 - $t0" | bc)" "$(echo "$t2 - $t1" | bc)" $#

case $rc in
  0) exit 0 ;;
  10) grep -q '^"TRACE [0-9]* REJECTED' "$BUILD/tlc.log" && exit 1 ;;
esac
cat "$BUILD/tlc.log" >&2
die "TLC failed (exit $rc)"
