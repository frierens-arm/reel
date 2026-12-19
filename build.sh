#!/bin/sh
# Reel: one command from a clean checkout to two bootable images.
#
#   ./build.sh                 reel-x86_64.img and reel-aarch64.img
#   ./build.sh --usb           also reel-usb.img with both architectures
#   ./build.sh --arch x86_64   one architecture only (for fast iteration)
#
# The build works without root. It downloads the Void packages, the host
# tools and the aarch64 linker into .build/, then writes dist/.
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
cd "$ROOT"

# xbps and the downloaded host tools are Linux binaries. macOS can run the
# finished image in a VM, but it cannot build one without Linux.
case "$(uname -s)" in
    Darwin)
        echo "The image build needs Linux: xbps and the host tools are Linux binaries." >&2
        echo "On macOS, boot a built image: tools/vm.sh aarch64 path/to/reel-aarch64.img" >&2
        exit 2
        ;;
esac

BUILD=${REEL_BUILD_DIR:-$ROOT/.build}
DIST=${REEL_DIST_DIR:-$ROOT/dist}
ARCHES="x86_64 aarch64"
USB=0
JOBS=${REEL_JOBS:-$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 2)}

while [ $# -gt 0 ]; do
    case "$1" in
        --arch) ARCHES=$2; shift 2 ;;
        --arch=*) ARCHES=${1#--arch=}; shift ;;
        --usb) USB=1; shift ;;
        --build-dir) BUILD=$2; shift 2 ;;
        --help|-h)
            sed -n '2,12p' "$0" | sed 's/^# \{0,1\}//'
            exit 0 ;;
        *) echo "unknown option: $1" >&2; exit 2 ;;
    esac
done

if [ "$ARCHES" = "all" ]; then ARCHES="x86_64 aarch64"; fi
for arch in $ARCHES; do
    case "$arch" in x86_64|aarch64) ;; *) echo "unknown architecture: $arch" >&2; exit 2 ;; esac
done

mkdir -p "$BUILD" "$DIST"
export PATH="$HOME/.cargo/bin:$PATH"
export REEL_BUILD_DIR=$BUILD
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$BUILD/target}

need() { command -v "$1" >/dev/null 2>&1 || { echo "missing $1. Install Rust from https://rustup.rs first." >&2; exit 1; }; }
need cargo
need rustc
need curl
need tar

# Host tools: squashfs, FAT, GPT, QEMU and UEFI firmware. The script reuses
# host tools when present, else fetches a private copy (Debian/Ubuntu).
sh "$ROOT/tools/bootstrap-tools.sh" "$BUILD" "$JOBS"

# Ensure the cross target and the linker wrapper exist.
if printf '%s\n' "$ARCHES" | grep -qx aarch64; then
    if ! rustup target list --installed 2>/dev/null | grep -qx aarch64-unknown-linux-gnu; then
        rustup target add aarch64-unknown-linux-gnu
    fi
fi

build_app() {
    arch=$1
    if [ "$arch" = x86_64 ]; then
        cargo build --release --target x86_64-unknown-linux-gnu -p reel --bins
    else
        sh "$ROOT/tools/zig-cc.sh" "$BUILD"
        CC_AARCH64=$BUILD/tools/bin/aarch64-linux-gnu-cc
        CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=$CC_AARCH64 \
        CC_aarch64_unknown_linux_gnu=$CC_AARCH64 \
        AR_aarch64_unknown_linux_gnu=$BUILD/tools/bin/zig-ar \
        cargo build --release --target aarch64-unknown-linux-gnu -p reel --bins
    fi
}

for arch in $ARCHES; do
    echo "==> app for $arch"
    build_app "$arch"
    echo "==> image for $arch"
    REEL_ARCH=$arch sh "$ROOT/image/build.sh"
done

if [ "$USB" = 1 ]; then
    echo "==> combined USB image (both architectures)"
    sh "$ROOT/image/build-usb.sh" $ARCHES
fi

echo
echo "Images in $DIST:"
ls -lh "$DIST" | sed 's/^/  /'
