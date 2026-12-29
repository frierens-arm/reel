#!/bin/sh
# Boot a Reel image in QEMU and take a screenshot. This is the test that the
# README documents for both architectures.
#
#   tools/vm.sh [x86_64|aarch64] [image]
#
# The image defaults to dist/reel-<arch>.img. A .qcow2 image is accepted too.
# The architecture defaults to the host: x86_64 on a PC, aarch64 on an Apple
# Silicon Mac.
#
# Writes dist/vm-<arch>/serial.log and screen.png, and returns 0 only when the
# session reached the player.
#
# Linux uses KVM when /dev/kvm is writable. macOS uses Apple's
# Hypervisor.framework (HVF), so an aarch64 image on an Apple Silicon Mac runs
# natively. A guest that does not match the host CPU runs under TCG (slow, but
# it still proves the image boots).
set -eu

host_arch() {
    case "$(uname -m)" in
    x86_64|amd64) echo x86_64 ;;
    aarch64|arm64) echo aarch64 ;;
    *) uname -m ;;
    esac
}

ARCH=${1:-$(host_arch)}
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
BUILD=${REEL_BUILD_DIR:-$ROOT/.build}
TOOLS=${REEL_TOOLS:-$BUILD/tools}
DIST=$ROOT/dist
IMAGE=${2:-$DIST/reel-$ARCH.img}
[ -f "$IMAGE" ] || { echo "no image $IMAGE" >&2; exit 1; }
case "$IMAGE" in
    *.qcow2|*.QCOW2) IMG_FMT=qcow2 ;;
    *) IMG_FMT=raw ;;
esac
WORK=$DIST/vm-$ARCH
mkdir -p "$WORK"
LOG=$WORK/serial.log
SHOT=$WORK/screen.png
QMP=$WORK/qmp.sock
DEBUG=${REEL_DEBUG:-0}
rm -f "$LOG" "$SHOT" "$QMP" "$WORK/qemu-debug.log"

# QEMU: an explicit REEL_QEMU, the build tools, then PATH and the usual install
# prefixes. Homebrew on Apple Silicon uses /opt/homebrew, Intel Macs and Linux
# use /usr/local or /usr.
find_qemu() {
    for c in "${REEL_QEMU:-}" "$TOOLS/bin/qemu-system-$ARCH" \
        "$(command -v "qemu-system-$ARCH" 2>/dev/null || true)" \
        "/opt/homebrew/bin/qemu-system-$ARCH" \
        "/usr/local/bin/qemu-system-$ARCH" \
        "/usr/bin/qemu-system-$ARCH"; do
        if [ -n "$c" ] && [ -x "$c" ]; then
            echo "$c"
            return 0
        fi
    done
    return 1
}
QEMU=$(find_qemu) || {
    echo "missing qemu-system-$ARCH" >&2
    echo "on macOS: brew install qemu; on Linux: run ./build.sh once" >&2
    exit 1
}

# QEMU's data directory (pc-bios, keymaps, VGA ROMs).
QEMU_DATA=""
for d in "$TOOLS/share/qemu" "$(dirname "$QEMU")/../share/qemu" \
    /opt/homebrew/share/qemu /usr/local/share/qemu /usr/share/qemu \
    "$TOOLS/sysroot/usr/share/qemu"; do
    if [ -d "$d" ]; then
        QEMU_DATA=$d
        break
    fi
done

# UEFI firmware. Homebrew ships EDK2 as separate code and vars files; Debian
# and Ubuntu use OVMF/AAVMF names. The first pair that exists wins.
FW_DIRS="$TOOLS/share $TOOLS/share/qemu $TOOLS/sysroot/usr/share/qemu"
FW_DIRS="$FW_DIRS $TOOLS/sysroot/usr/share/OVMF $TOOLS/sysroot/usr/share/AAVMF"
FW_DIRS="$FW_DIRS $TOOLS/sysroot/usr/share/qemu-efi-aarch64"
FW_DIRS="$FW_DIRS /opt/homebrew/share/qemu /usr/local/share/qemu"
FW_DIRS="$FW_DIRS /usr/share/qemu /usr/share/OVMF /usr/share/AAVMF"
FW_DIRS="$FW_DIRS /usr/share/qemu-efi-aarch64 /usr/share/edk2/x64 /usr/share/edk2/aarch64"

try_pair() { # dir, code name, optional vars name
    [ -f "$1/$2" ] || return 1
    CODE=$1/$2
    VARS=""
    if [ -n "${3:-}" ] && [ -f "$1/$3" ]; then
        VARS=$1/$3
    fi
    return 0
}

find_ovmf() {
    CODE=""
    VARS=""
    for d in $FW_DIRS; do
        try_pair "$d" OVMF_CODE_4M.fd OVMF_VARS_4M.fd && return 0
        try_pair "$d" OVMF_CODE.fd OVMF_VARS.fd && return 0
        try_pair "$d" edk2-x86_64-code.fd edk2-i386-vars.fd && return 0
        try_pair "$d" edk2-x86_64-code.fd edk2-x86_64-vars.fd && return 0
        try_pair "$d" edk2-x86_64-code.fd "" && return 0
    done
    return 1
}

find_aavmf() {
    CODE=""
    VARS=""
    for d in $FW_DIRS; do
        try_pair "$d" AAVMF_CODE.fd AAVMF_VARS.fd && return 0
        try_pair "$d" QEMU_EFI.fd "" && return 0
        try_pair "$d" edk2-aarch64-code.fd edk2-aarch64-vars.fd && return 0
        try_pair "$d" edk2-aarch64-code.fd edk2-arm-vars.fd && return 0
        try_pair "$d" edk2-aarch64-code.fd "" && return 0
    done
    return 1
}

HOST=$(host_arch)
OS=$(uname -s)
KVM=0
HVF=0
if [ "$ARCH" = "$HOST" ]; then
    case "$OS" in
    Linux) if [ -w /dev/kvm ]; then KVM=1; fi ;;
    Darwin)
        if "$QEMU" -accel help 2>&1 | grep -qw hvf; then
            HVF=1
        else
            echo "note: this QEMU has no HVF support; using TCG (slow). Update macOS to 15 or newer, or use UTM." >&2
        fi
        ;;
    esac
elif [ "$OS" = Darwin ]; then
    echo "note: the $ARCH image on $(uname -m) runs under TCG (emulated, slow)" >&2
fi

case "$ARCH" in
x86_64)
    if ! find_ovmf; then
        echo "missing x86_64 UEFI firmware (OVMF)" >&2
        echo "on macOS: brew install qemu; on Linux: run ./build.sh once" >&2
        exit 1
    fi
    set -- -name "reel-$ARCH" -machine q35 -m 2048 -smp 2
    if [ "$KVM" = 1 ]; then
        set -- "$@" -enable-kvm -cpu host
    elif [ "$HVF" = 1 ]; then
        set -- "$@" -accel hvf -cpu host
    fi
    if [ -n "$VARS" ]; then
        cp "$VARS" "$WORK/vars.fd"
        set -- "$@" -drive "if=pflash,format=raw,readonly=on,file=$CODE" \
            -drive "if=pflash,format=raw,file=$WORK/vars.fd"
    else
        set -- "$@" -bios "$CODE"
    fi
    VNC_PORT=5901
    set -- "$@" -drive "file=$IMAGE,format=$IMG_FMT,if=virtio" \
        -vga std \
        -device virtio-net-pci,netdev=n0 -netdev user,id=n0 \
        -device virtio-keyboard-pci -device virtio-tablet-pci
    if [ "$OS" = Darwin ]; then
        set -- "$@" -display cocoa
    else
        set -- "$@" -display none -vnc 127.0.0.1:1
    fi
    set -- "$@" -serial "file:$LOG" -monitor none \
        -qmp "unix:$QMP,server=on,wait=off"
    ;;
aarch64)
    if ! find_aavmf; then
        echo "missing aarch64 UEFI firmware (AAVMF/EDK2)" >&2
        echo "on macOS: brew install qemu; on Linux: run ./build.sh once" >&2
        exit 1
    fi
    set -- -name "reel-$ARCH" -machine virt -m 2048 -smp 2
    if [ "$KVM" = 1 ]; then
        set -- "$@" -enable-kvm -cpu host
    elif [ "$HVF" = 1 ]; then
        set -- "$@" -accel hvf -cpu host
    else
        set -- "$@" -cpu max
    fi
    if [ -n "$VARS" ]; then
        cp "$VARS" "$WORK/vars.fd"
        set -- "$@" -drive "if=pflash,format=raw,readonly=on,file=$CODE" \
            -drive "if=pflash,format=raw,file=$WORK/vars.fd"
    else
        set -- "$@" -bios "$CODE"
    fi
    VNC_PORT=5902
    set -- "$@" -drive "file=$IMAGE,format=$IMG_FMT,if=virtio" \
        -device VGA \
        -device virtio-net-pci,netdev=n0 -netdev user,id=n0 \
        -device virtio-keyboard-pci -device virtio-tablet-pci
    if [ "$OS" = Darwin ]; then
        set -- "$@" -display cocoa
    else
        set -- "$@" -display none -vnc 127.0.0.1:2
    fi
    set -- "$@" -serial "file:$LOG" -monitor none \
        -qmp "unix:$QMP,server=on,wait=off"
    ;;
*) echo "unknown arch $ARCH" >&2; exit 2 ;;
esac

if [ -n "$QEMU_DATA" ]; then
    set -- "$@" -L "$QEMU_DATA"
fi
if [ "$DEBUG" = 1 ]; then
    set -- "$@" -D "$WORK/qemu-debug.log" -d guest_errors,unimp,cpu_reset
fi

{
    printf 'cmd:'
    for a in "$QEMU" "$@"; do printf ' %s' "$a"; done
    printf '\n'
} >"$WORK/qemu.log"
"$QEMU" "$@" >>"$WORK/qemu.log" 2>&1 &
PID=$!
cleanup() { kill "$PID" 2>/dev/null || true; wait "$PID" 2>/dev/null || true; }
trap cleanup EXIT INT TERM

if [ "$OS" = Darwin ]; then
    echo "display: QEMU window"
else
    echo "vnc: vnc://127.0.0.1:$VNC_PORT (no window is opened)"
fi
if [ "$DEBUG" = 1 ]; then
    echo "image: $IMAGE ($(wc -c <"$IMAGE" | tr -d ' ') bytes)"
    echo "serial log: $LOG"
    echo "qemu debug log: $WORK/qemu-debug.log"
fi

# Wait for the player line in the serial log, then for the window.
LIMIT=${REEL_VM_TIMEOUT:-240}
echo "booting: keep the window open; the screen can stay black while Reel starts (limit ${LIMIT}s)"
i=0
while [ $i -lt "$LIMIT" ]; do
    if grep -q 'starting player' "$LOG" 2>/dev/null; then break; fi
    if ! kill -0 "$PID" 2>/dev/null; then
        RC=0
        wait "$PID" 2>/dev/null || RC=$?
        if [ "$RC" -eq 0 ]; then
            echo "QEMU exited (exit code 0). The window may have been closed." >&2
        else
            echo "QEMU exited early (exit code $RC)." >&2
        fi
        echo "--- qemu.log ---" >&2
        tail -n 30 "$WORK/qemu.log" >&2 || true
        echo >&2
        if [ -s "$LOG" ]; then
            echo "--- serial.log (last 40 lines) ---" >&2
            tail -n 40 "$LOG" >&2 || true
            echo >&2
        else
            echo "serial.log is empty: $LOG" >&2
        fi
        if [ -s "$WORK/qemu-debug.log" ]; then
            echo "--- qemu-debug.log (last 20 lines) ---" >&2
            tail -n 20 "$WORK/qemu-debug.log" >&2 || true
            echo >&2
        fi
        echo "logs: $WORK" >&2
        exit 1
    fi
    sleep 1
    i=$((i + 1))
    if [ $((i % 15)) -eq 0 ]; then
        echo "still booting: ${i}s"
    fi
done
if ! grep -q 'starting player' "$LOG" 2>/dev/null; then
    echo "VM did not reach the player within ${LIMIT}s" >&2
    if [ -s "$LOG" ]; then
        echo "--- serial.log (last 40 lines) ---" >&2
        tail -n 40 "$LOG" >&2 || true
        echo >&2
    else
        echo "serial.log is empty or missing: $LOG" >&2
    fi
    if [ -f "$WORK/qemu-debug.log" ]; then
        echo "--- qemu.log ---" >&2
        tail -n 20 "$WORK/qemu.log" >&2 || true
        echo >&2
        echo "debug log: $WORK/qemu-debug.log" >&2
    fi
    echo "logs: $WORK" >&2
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
