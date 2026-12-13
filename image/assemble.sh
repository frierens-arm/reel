#!/bin/sh
# Turn an ESP directory into a GPT disk image with one FAT32 EFI partition.
# The firmware finds /EFI/BOOT/BOOTX64.EFI or BOOTAA64.EFI; systemd-boot then
# reads /loader/entries.
set -eu

WORK=${1:?work dir}
OUT=${2:?output image}
DEFAULT_ENTRY=${3:?default loader entry}
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
BUILD=${REEL_BUILD_DIR:-$ROOT/.build}
TOOLS=${REEL_TOOLS:-$BUILD/tools}
ESP=$WORK/esp
[ -d "$ESP" ] || { echo "no ESP at $ESP" >&2; exit 1; }
[ -f "$ESP/loader/entries/$DEFAULT_ENTRY" ] || { echo "missing entry $DEFAULT_ENTRY" >&2; exit 1; }

SIZE_MB=$(du -sm "$ESP" | awk '{print $1}')
SIZE_MB=$((SIZE_MB + 24))
[ "$SIZE_MB" -lt 64 ] && SIZE_MB=64
SECTORS=$((SIZE_MB * 2048))
FAT=$WORK/esp.fat
rm -f "$FAT" "$OUT"
"$TOOLS/bin/mformat" -i "$FAT" -C -F -T "$SECTORS" -v REEL ::
(cd "$ESP" && find . -mindepth 1 -maxdepth 1 -printf '%f\n') | while IFS= read -r entry; do
    "$TOOLS/bin/mcopy" -i "$FAT" -s -o "$ESP/$entry" "::/"
done

# GPT: 1 MiB of padding, one EFI System Partition, backup header at the end.
DISK_SECTORS=$((2048 + SECTORS + 2048))
truncate -s $((DISK_SECTORS * 512)) "$OUT"
{
    echo "label: gpt"
    echo "start=2048, size=$SECTORS, type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B, name=\"REEL\""
} | "$TOOLS/bin/sfdisk" --force --no-reread -q "$OUT" >/dev/null
dd if="$FAT" of="$OUT" bs=512 seek=2048 conv=notrunc status=none
rm -f "$FAT"
sync
