#!/bin/sh
# Put both architectures on one stick. The FAT partition holds both EFI
# boot files and both payloads; the boot menu lists each one.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
BUILD=${REEL_BUILD_DIR:-$ROOT/.build}
DIST=$ROOT/dist
WORK=$BUILD/image-usb
ESP=$WORK/esp
ARCHES=${*:-x86_64 aarch64}
mkdir -p "$DIST"
rm -rf "$WORK"
mkdir -p "$ESP/EFI/BOOT" "$ESP/EFI/systemd" "$ESP/loader/entries" "$ESP/reel/reel-state/logs"

for arch in $ARCHES; do
    src=$BUILD/image-$arch/esp
    [ -d "$src" ] || { echo "missing $src; build $arch first" >&2; exit 1; }
    mkdir -p "$ESP/reel/$arch"
    cp -a "$src/reel/$arch/." "$ESP/reel/$arch/"
    cp -a "$src/loader/entries/." "$ESP/loader/entries/"
    if [ "$arch" = x86_64 ]; then
        cp "$src/EFI/BOOT/BOOTX64.EFI" "$ESP/EFI/BOOT/BOOTX64.EFI"
        cp "$src/EFI/systemd/systemd-bootx64.efi" "$ESP/EFI/systemd/systemd-bootx64.efi"
    else
        cp "$src/EFI/BOOT/BOOTAA64.EFI" "$ESP/EFI/BOOT/BOOTAA64.EFI"
        cp "$src/EFI/systemd/systemd-bootaa64.efi" "$ESP/EFI/systemd/systemd-bootaa64.efi"
    fi
    [ -d "$src/reel/dtbs" ] && cp -a "$src/reel/dtbs" "$ESP/reel/dtbs"
done
cp "$BUILD/image-x86_64/esp/reel/reel-state/README.txt" "$ESP/reel/reel-state/README.txt" 2>/dev/null || \
    printf 'Reel keeps watch state and logs in this folder.\n' > "$ESP/reel/reel-state/README.txt"

cat > "$ESP/loader/loader.conf" <<'EOF'
default reel-x86_64
timeout 5
console-mode max
editor no
auto-entries no
auto-firmware no
EOF

sh "$ROOT/image/assemble.sh" "$WORK" "$DIST/reel-usb.img" "reel-x86_64.conf"
(cd "$DIST" && sha256sum reel-usb.img > reel-usb.img.sha256)
echo "reel-usb.img: $(du -h "$DIST/reel-usb.img" | awk '{print $1}')"
