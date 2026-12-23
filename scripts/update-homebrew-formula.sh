#!/usr/bin/env bash
# Point Formula/cship.rb at a cship release: set the release tag in each
# download URL and the sha256 of each prebuilt binary the formula installs.
#
# Usage: scripts/update-homebrew-formula.sh <version> [asset-dir]
#
#   <version>    release tag, with or without the leading "v" (v2.2.0 or 2.2.0)
#   [asset-dir]  directory that already holds the cship-<target> binaries.
#                Without it, the script downloads them from the GitHub release
#                into a new temporary directory.
#
# FORMULA overrides the formula path (default: Formula/cship.rb next to this
# script's parent directory). CSHIP_RELEASE_BASE_URL overrides the download
# base URL (default: https://github.com/stephenleo/cship/releases/download).
#
# The script only reads the downloaded files to hash them; it never runs them.
set -euo pipefail

TARGETS=(
  aarch64-apple-darwin
  x86_64-apple-darwin
  aarch64-unknown-linux-musl
  x86_64-unknown-linux-musl
)

die() {
  echo "update-homebrew-formula: $*" >&2
  exit 1
}

[ $# -ge 1 ] && [ $# -le 2 ] || die "usage: $0 <version> [asset-dir]"

VERSION="${1#v}"
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "version must look like v1.2.3, got '$1'"
TAG="v$VERSION"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
FORMULA="${FORMULA:-$ROOT/Formula/cship.rb}"
[ -f "$FORMULA" ] || die "formula not found: $FORMULA"
BASE_URL="${CSHIP_RELEASE_BASE_URL:-https://github.com/stephenleo/cship/releases/download}"

if [ $# -eq 2 ]; then
  ASSET_DIR="$2"
  [ -d "$ASSET_DIR" ] || die "asset directory not found: $ASSET_DIR"
else
  ASSET_DIR="$(mktemp -d)"
  trap 'rm -rf "$ASSET_DIR"' EXIT
  for target in "${TARGETS[@]}"; do
    echo "Downloading cship-$target ($TAG)" >&2
    curl -fsSL --retry 3 -o "$ASSET_DIR/cship-$target" "$BASE_URL/$TAG/cship-$target"
  done
fi

sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | cut -d' ' -f1
  else
    shasum -a 256 "$1" | cut -d' ' -f1
  fi
}

# Build "target=sha" pairs for awk.
PAIRS=()
for target in "${TARGETS[@]}"; do
  file="$ASSET_DIR/cship-$target"
  [ -s "$file" ] || die "missing or empty asset: $file"
  PAIRS+=("$target=$(sha256_of "$file")")
done

# Each sha256 line follows the url line of its asset, so the url line says
# which checksum goes on the next sha256 line. The url line also gets the new
# tag in place of the old one.
tmp="$(mktemp "$FORMULA.XXXXXX")"
if ! awk -v version="$VERSION" -v pairs="${PAIRS[*]}" '
  BEGIN {
    n = split(pairs, list, " ")
    for (i = 1; i <= n; i++) {
      split(list[i], kv, "=")
      sha[kv[1]] = kv[2]
    }
  }
  /^ *url "/ {
    target = ""
    if (match($0, /\/cship-[A-Za-z0-9_.-]+"/)) {
      target = substr($0, RSTART + 7, RLENGTH - 8)
      if (!(target in sha)) {
        print "unknown target in url line: " target > "/dev/stderr"
        failed = 1
        exit 1
      }
      if (!sub(/\/releases\/download\/v[0-9]+\.[0-9]+\.[0-9]+\//, "/releases/download/v" version "/")) {
        print "no /releases/download/vX.Y.Z/ in url line for " target > "/dev/stderr"
        failed = 1
        exit 1
      }
      urls[target]++
    }
  }
  /^ *sha256 "/ {
    if (target == "") {
      print "sha256 line without a url line above it" > "/dev/stderr"
      failed = 1
      exit 1
    }
    sub(/"[0-9a-f]*"/, "\"" sha[target] "\"")
    done[target]++
    target = ""
  }
  { print }
  END {
    if (failed) exit 1
    for (t in sha) {
      if (urls[t] != 1 || done[t] != 1) {
        print "expected one url and one sha256 line for " t ", found " urls[t] + 0 " and " done[t] + 0 > "/dev/stderr"
        exit 1
      }
    }
  }
' "$FORMULA" >"$tmp"; then
  rm -f "$tmp"
  die "could not rewrite $FORMULA"
fi
cat "$tmp" >"$FORMULA"
rm -f "$tmp"

echo "Updated $FORMULA to $TAG" >&2
