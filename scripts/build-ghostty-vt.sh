#!/usr/bin/env bash
# Fetches and builds libghostty-vt, the Ghostty terminal core, as a static
# library for Pumice. Idempotent: a no-op once the library is built.
#
#   ./scripts/build-ghostty-vt.sh [--force]
#
# The version, the tarball URLs and their SHA-256 sums are pinned below, so
# the build is reproducible and never picks up an unreleased change. Output:
# vendor/ghostty-vt/out/{lib,include}. `cargo build` runs this itself when the
# library is missing (see build.rs).
set -euo pipefail

VERSION="1.1.0"
SHA256_SRC="e6bc7f1299b57c74c61fbf8d8a05cc102974d0a848731dae568bb7a362eee570"
SHA256_DEPS="a4165a3ad16193a0740eb77d1b1379d43cfd90f42d42a89bf74ce21794eb5ac8"
BASE_URL="https://release.files.ghostty.org/libghostty-vt/${VERSION}"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VENDOR="${PUMICE_GHOSTTY_VT_VENDOR_DIR:-$ROOT/vendor/ghostty-vt}"
OUT="$VENDOR/out"
LIB="$OUT/lib/libghostty-vt.a"

if [[ "${1:-}" != "--force" && -f "$LIB" ]]; then
    echo "libghostty-vt ${VERSION} already built: $LIB"
    exit 0
fi

if ! command -v zig >/dev/null 2>&1; then
    echo "error: zig is required to build libghostty-vt ${VERSION}." >&2
    echo "       Install the Zig version named in build.zig.zon (0.17.x):" >&2
    echo "       https://ziglang.org/download/" >&2
    exit 1
fi

DL="$VENDOR/dl"
mkdir -p "$DL"

fetch() {
    local name="$1" sum="$2"
    if [[ -f "$DL/$name" ]] && echo "$sum  $DL/$name" | shasum -a 256 -c - >/dev/null 2>&1; then
        return
    fi
    echo "downloading $name"
    curl -sSL --http1.1 -o "$DL/$name" "$BASE_URL/$name"
    echo "$sum  $DL/$name" | shasum -a 256 -c - >/dev/null
}

fetch "libghostty-vt-${VERSION}.tar.gz" "$SHA256_SRC"
fetch "libghostty-vt-${VERSION}-deps.tar.gz" "$SHA256_DEPS"

SRC="$VENDOR/src"
rm -rf "$SRC"
mkdir -p "$SRC"
tar -xzf "$DL/libghostty-vt-${VERSION}.tar.gz" -C "$SRC" --strip-components=1
mkdir -p "$VENDOR/deps"
tar -xzf "$DL/libghostty-vt-${VERSION}-deps.tar.gz" -C "$VENDOR/deps" --strip-components=1

echo "building libghostty-vt ${VERSION} with $(zig version)"
# A fresh global cache is required: with Zig 0.17 `--system` trips over
# archives an earlier Ghostty build left in ~/.cache/zig.
rm -rf "$VENDOR/zig-global-cache" "$OUT"
mkdir -p "$VENDOR/zig-global-cache"
(
    cd "$SRC"
    ZIG_GLOBAL_CACHE_DIR="$VENDOR/zig-global-cache" \
        zig build \
        --prefix "$OUT" \
        --system "$VENDOR/deps" \
        -Doptimize=ReleaseFast \
        -Dcpu=baseline
)

test -f "$LIB"
# Only the static library is used: Pumice ships as one binary. Leaving the
# shared library beside the archive would make some linkers prefer it, and a
# binary then needs the dylib at run time.
rm -f "$OUT"/lib/libghostty-vt*.dylib
echo "libghostty-vt ${VERSION} built: $LIB"
