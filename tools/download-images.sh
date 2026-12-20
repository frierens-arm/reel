#!/bin/sh
# Download Reel boot images from the GitHub release and check their SHA-256.
#
#   tools/download-images.sh              # this machine's architecture
#   tools/download-images.sh x86_64
#   tools/download-images.sh aarch64
#   tools/download-images.sh both         # both images
#
# Set REEL_RELEASE to fetch a different tag, or REEL_DIST_DIR to change the
# output folder (default: ./dist).
set -eu

VERSION=${REEL_RELEASE:-v0.3.2}
BASE=${REEL_RELEASE_URL:-https://github.com/frierens-arm/reel/releases/download/$VERSION}
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
DIST=${REEL_DIST_DIR:-$ROOT/dist}
WANT=${1:-$(uname -m)}

resolve() {
    case "$1" in
        x86_64|amd64) echo x86_64 ;;
        aarch64|arm64) echo aarch64 ;;
        *) echo "unknown architecture: $1 (use x86_64, aarch64 or both)" >&2; exit 2 ;;
    esac
}

if [ "$WANT" = both ] || [ "$WANT" = all ]; then
    ARCHES="x86_64 aarch64"
else
    ARCHES=$(resolve "$WANT")
fi

command -v curl >/dev/null 2>&1 || { echo "curl is needed" >&2; exit 1; }
command -v sha256sum >/dev/null 2>&1 || { echo "sha256sum is needed" >&2; exit 1; }
mkdir -p "$DIST"

for arch in $ARCHES; do
    name="reel-$arch.img"
    echo "==> $VERSION: $name"
    curl -fL --retry 3 --retry-delay 2 -o "$DIST/$name" "$BASE/$name"
    curl -fL --retry 3 --retry-delay 2 -o "$DIST/$name.sha256" "$BASE/$name.sha256"
    (cd "$DIST" && sha256sum -c "$name.sha256")
done

echo
echo "Images are in $DIST and their checksums match."
echo "Flash one with: sudo dist/reel-flasher --device /dev/sdX"
echo "Or with dd:     sudo dd if=$DIST/reel-x86_64.img of=/dev/sdX bs=16M status=progress conv=fsync"
