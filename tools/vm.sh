#!/bin/sh
# Boot a Reel image in QEMU and take a screenshot. This is the test that the
# README documents for both architectures.
#
#   tools/vm.sh x86_64 [image]
#   tools/vm.sh aarch64 [image]
#
# Writes dist/vm-<arch>/serial.log and screen.png, and returns 0 only when
# the session reached the player. x86_64 uses KVM when it is available;
# aarch64 runs under TCG (slow, but it proves the image boots).
set -eu
ARCH=${1:-x86_64}
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
BUILD=${REEL_BUILD_DIR:-$ROOT/.build}
TOOLS=${REEL_TOOLS:-$BUILD/tools}
DIST=$ROOT/dist
IMAGE=${2:-$DIST/reel-$ARCH.img}
[ -f "$IMAGE" ] || { echo "no image $IMAGE" >&2; exit 1; }
WORK=$DIST/vm-$ARCH
mkdir -p "$WORK"
LOG=$WORK/serial.log
SHOT=$WORK/screen.png
QMP=$WORK/qmp.sock
rm -f "$LOG" "$SHOT" "$QMP"

QEMU_DATA=$TOOLS/share/qemu
[ -d "$QEMU_DATA" ] || QEMU_DATA=/usr/share/qemu
[ -d "$QEMU_DATA" ] || QEMU_DATA=$TOOLS/sysroot/usr/share/qemu
QEMU=$TOOLS/bin/qemu-system-x86_64
[ "$ARCH" = aarch64 ] && QEMU=$TOOLS/bin/qemu-system-aarch64
[ -x "$QEMU" ] || { echo "missing $QEMU" >&2; exit 1; }

case "$ARCH" in
x86_64)
    [ -f "$TOOLS/share/OVMF_CODE.fd" ] || { echo "missing OVMF" >&2; exit 1; }
    [ -f "$TOOLS/share/OVMF_VARS.fd" ] || { echo "missing OVMF vars" >&2; exit 1; }
    cp "$TOOLS/share/OVMF_VARS.fd" "$WORK/vars.fd"
    ACCEL=""
    if [ -w /dev/kvm ]; then ACCEL="-enable-kvm -cpu host"; fi
    # shellcheck disable=SC2086
    "$QEMU" -name reel-$ARCH -machine q35 -m 2048 -smp 2 $ACCEL \
        -drive if=pflash,format=raw,readonly=on,file="$TOOLS/share/OVMF_CODE.fd" \
        -drive if=pflash,format=raw,file="$WORK/vars.fd" \
        -drive file="$IMAGE",format=raw,if=virtio \
        -vga std -L "$QEMU_DATA" \
        -device virtio-net-pci,netdev=n0 -netdev user,id=n0 \
        -device virtio-keyboard-pci -device virtio-tablet-pci \
        -display none -vnc 127.0.0.1:1 \
        -serial "file:$LOG" -monitor none \
        -qmp "unix:$QMP,server=on,wait=off" >"$WORK/qemu.log" 2>&1 &
    ;;
aarch64)
    [ -f "$TOOLS/share/AAVMF_CODE.fd" ] || { echo "missing AAVMF" >&2; exit 1; }
    "$QEMU" -name reel-$ARCH -machine virt -cpu max -m 2048 -smp 2 \
        -bios "$TOOLS/share/AAVMF_CODE.fd" \
        -drive file="$IMAGE",format=raw,if=virtio \
        -device VGA -L "$QEMU_DATA" \
        -device virtio-net-pci,netdev=n0 -netdev user,id=n0 \
        -device virtio-keyboard-pci -device virtio-tablet-pci \
        -display none -vnc 127.0.0.1:2 \
        -serial "file:$LOG" -monitor none \
        -qmp "unix:$QMP,server=on,wait=off" >"$WORK/qemu.log" 2>&1 &
    ;;
*) echo "unknown arch $ARCH" >&2; exit 2 ;;
esac
PID=$!
cleanup() { kill "$PID" 2>/dev/null || true; wait "$PID" 2>/dev/null || true; }
trap cleanup EXIT INT TERM

# Wait for the player line in the serial log, then for the window.
LIMIT=${REEL_VM_TIMEOUT:-240}
i=0
while [ $i -lt "$LIMIT" ]; do
    if grep -q 'starting player' "$LOG" 2>/dev/null; then break; fi
    if ! kill -0 "$PID" 2>/dev/null; then
        echo "QEMU exited early. Log:" >&2
        tail -30 "$WORK/qemu.log" >&2 || true
        exit 1
    fi
    sleep 1
    i=$((i + 1))
done
if ! grep -q 'starting player' "$LOG" 2>/dev/null; then
    echo "VM did not reach the player within ${LIMIT}s" >&2
    tail -40 "$LOG" >&2 || true
    exit 1
fi
sleep "${REEL_SCREENSHOT_DELAY:-8}"
python3 "$ROOT/tools/screenshot.py" "$QMP" "$SHOT" || true
if [ -f "$SHOT" ]; then
    echo "screenshot: $SHOT"
fi
echo "serial log: $LOG"
grep 'reel:' "$LOG" | tail -20 || true
if grep -q 'compatibility mode' "$LOG"; then echo "MODE=compatibility"; else echo "MODE=normal"; fi
