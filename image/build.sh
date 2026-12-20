#!/bin/sh
# Build one Reel image from Void Linux binary packages.
#
# Runs without root: xbps unpacks packages into a directory, Reel then
# assembles the initramfs, squashfs, FAT EFI partition and GPT image.
# Set REEL_ARCH (x86_64 or aarch64). Output: $DIST/reel-$arch.img.
set -eu

ARCH=${REEL_ARCH:?REEL_ARCH is required}
case "$ARCH" in x86_64|aarch64) ;; *) echo "bad arch: $ARCH" >&2; exit 2 ;; esac
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
BUILD=${REEL_BUILD_DIR:-$ROOT/.build}
TOOLS=${REEL_TOOLS:-$BUILD/tools}
DIST=${REEL_DIST_DIR:-$ROOT/dist}
JOBS=${REEL_JOBS:-2}
WORK=$BUILD/image-$ARCH
ROOTFS=$WORK/rootfs
ESP=$WORK/esp
REPO=https://repo-default.voidlinux.org/current
if [ "$ARCH" = aarch64 ]; then
    REPO=$REPO/aarch64
    TARGET=aarch64-unknown-linux-gnu
else
    TARGET=x86_64-unknown-linux-gnu
fi

XBPS_INSTALL=$TOOLS/xbps/usr/bin/xbps-install
[ -x "$XBPS_INSTALL" ] || { echo "run ./build.sh first (tools are missing)" >&2; exit 1; }
MKSQUASHFS=$TOOLS/bin/mksquashfs
MFORMAT=$TOOLS/bin/mformat
MCOPY=$TOOLS/bin/mcopy
SFDISK=$TOOLS/bin/sfdisk
for t in "$MKSQUASHFS" "$MFORMAT" "$MCOPY" "$SFDISK"; do
    [ -x "$t" ] || { echo "missing build tool $t" >&2; exit 1; }
done

mkdir -p "$WORK" "$TOOLS/cache" "$DIST"
if [ "${REEL_KEEP_ROOTFS:-0}" = "1" ] && [ -x "$ROOTFS/usr/bin/mpv" ]; then
    echo "--> $ARCH: reusing unpacked rootfs"
else
    rm -rf "$ROOTFS"
fi
rm -rf "$ESP"
mkdir -p "$ROOTFS/var/db/xbps/keys" "$ESP"

# -- package list -------------------------------------------------------------
REUSE=0
if [ "${REEL_KEEP_ROOTFS:-0}" = "1" ] && [ -x "$ROOTFS/usr/bin/mpv" ]; then
    REUSE=1
    echo "--> $ARCH: reusing unpacked rootfs"
fi
if [ "$REUSE" = 0 ]; then
    pkgs=""
    while IFS= read -r line; do
        line=$(printf '%s' "$line" | sed 's/#.*//; s/^[[:space:]]*//; s/[[:space:]]*$//')
        [ -z "$line" ] && continue
        name=$(printf '%s' "$line" | awk '{print $1}')
        tag=$(printf '%s' "$line" | awk '{print $2}')
        case "$tag" in
            %x86_64) [ "$ARCH" = x86_64 ] || continue ;;
            %aarch64) [ "$ARCH" = aarch64 ] || continue ;;
            "") ;;
            *) echo "bad package tag: $tag" >&2; exit 1 ;;
        esac
        pkgs="$pkgs $name"
    done < "$ROOT/image/packages.txt"
    echo "--> $ARCH: syncing Void repositories"
    yes | XBPS_ARCH=$ARCH "$XBPS_INSTALL" -S -r "$ROOTFS" -R "$REPO" -c "$TOOLS/cache" -M >/dev/null 2>&1 || true
    echo "--> $ARCH: unpacking packages"
    # -U installs files only. Configure scripts are not needed for a live root:
    # Reel creates its accounts, keys and caches explicitly below.
    XBPS_ARCH=$ARCH "$XBPS_INSTALL" -r "$ROOTFS" -R "$REPO" -c "$TOOLS/cache" -M -U -y $pkgs
    # The package cache would fill the build disk. It is only a download cache.
    find "$TOOLS/cache" -maxdepth 1 -name '*.xbps*' -delete 2>/dev/null || true
fi

# -- accounts and basic files -------------------------------------------------
# Package INSTALL scripts do not run in a rootless unpack. dbus-daemon drops
# to the dbus user (uid/gid 22, as /etc/sv/dbus/run uses) and bluez/Linux use
# the bluetooth group, so both must exist here.
printf '%s\n' \
    'root:x:0:0:root:/root:/bin/sh' \
    'dbus:x:22:22:System Message Bus:/var/empty:/sbin/nologin' \
    'pulse:x:497:497:PulseAudio System Daemon:/var/run/pulse:/sbin/nologin' \
    'reel:x:1000:1000:Reel:/home/reel:/bin/sh' > "$ROOTFS/etc/passwd"
printf '%s\n' \
    'root:x:0:' \
    'bin:x:1:' \
    'daemon:x:2:' \
    'tty:x:5:' \
    'disk:x:6:' \
    'utmp:x:14:' \
    'input:x:20:root' \
    'network:x:21:' \
    'dbus:x:22:' \
    'audio:x:63:root,reel' \
    'video:x:986:root,reel' \
    'render:x:987:root,reel' \
    'pulse:x:497:' \
    'pulse-access:x:498:root,reel' \
    'bluetooth:x:499:' \
    'reel:x:1000:' > "$ROOTFS/etc/group"
chmod 644 "$ROOTFS/etc/passwd" "$ROOTFS/etc/group"
mkdir -p "$ROOTFS/home/reel" "$ROOTFS/root" "$ROOTFS/media/reel" "$ROOTFS/media/disks"
# Directories that package INSTALL scripts would create. NetworkManager and
# BlueZ write profiles, leases and paired devices here; / is an overlay.
mkdir -p "$ROOTFS/var/empty" "$ROOTFS/var/lib/bluetooth" \
    "$ROOTFS/var/lib/NetworkManager" \
    "$ROOTFS/etc/NetworkManager/system-connections" \
    "$ROOTFS/etc/NetworkManager/dispatcher.d/pre-up.d" \
    "$ROOTFS/etc/NetworkManager/dispatcher.d/pre-down.d" \
    "$ROOTFS/etc/NetworkManager/VPN"
printf 'reel\n' > "$ROOTFS/etc/hostname"
printf '127.0.0.1 localhost reel\n::1 localhost reel\n' > "$ROOTFS/etc/hosts"
: > "$ROOTFS/etc/fstab"
printf 'LANG=C.UTF-8\n' > "$ROOTFS/etc/locale.conf"
printf 'TIMEZONE="UTC"\nKEYMAP="us"\nHARDWARECLOCK="UTC"\n' > "$ROOTFS/etc/rc.conf"
mkdir -p "$ROOTFS/var/lib/dbus"
printf 'b7e3f4f0a5c64f43a1f1a1f1a1f1a1f1\n' > "$ROOTFS/var/lib/dbus/machine-id"
mkdir -p "$ROOTFS/usr/share/reel/extensions" "$ROOTFS/usr/share/reel/mpv"

# -- CA bundle ----------------------------------------------------------------
# ca-certificates ships the Mozilla roots and its INSTALL script builds the
# bundle with update-ca-certificates. INSTALL scripts do not run in a rootless
# unpack, so /etc/ssl/certs/ca-certificates.crt would be missing and every
# HTTPS client (curl, Reel's internet probe, TMDB, sync) would fail with a
# certificate verify error. Build the bundle and the per-cert links here.
if [ -d "$ROOTFS/usr/share/ca-certificates/mozilla" ]; then
    CERTS=$ROOTFS/etc/ssl/certs
    mkdir -p "$CERTS"
    : > "$CERTS/ca-certificates.crt"
    if [ -f "$ROOTFS/etc/ca-certificates.conf" ]; then
        sed -e '/^$/d' -e '/^#/d' -e '/^!/d' "$ROOTFS/etc/ca-certificates.conf" > "$WORK/ca-list"
    else
        (cd "$ROOTFS/usr/share/ca-certificates" && find mozilla -type f -name '*.crt' | sort) > "$WORK/ca-list"
    fi
    while IFS= read -r crt; do
        cert=$ROOTFS/usr/share/ca-certificates/$crt
        [ -f "$cert" ] || continue
        sed -e '$a\' "$cert" >> "$CERTS/ca-certificates.crt"
        ln -sf "/usr/share/ca-certificates/$crt" "$CERTS/$(basename "$crt" .crt).pem"
    done < "$WORK/ca-list"
    rm -f "$WORK/ca-list"
    chmod 644 "$CERTS/ca-certificates.crt"
    CA_COUNT=$(grep -c 'BEGIN CERTIFICATE' "$CERTS/ca-certificates.crt" || true)
    [ "${CA_COUNT:-0}" -gt 0 ] || { echo "ERROR: CA bundle is empty in $CERTS/ca-certificates.crt" >&2; exit 1; }
    echo "--> $ARCH: CA bundle: $CA_COUNT certificates"
else
    echo "ERROR: ca-certificates Mozilla roots are missing from $ROOTFS" >&2
    exit 1
fi

# -- overlay ------------------------------------------------------------------
(cd "$ROOT/image/overlay" && find . -type f -o -type l) | while IFS= read -r f; do
    if [ -L "$ROOT/image/overlay/$f" ]; then
        mkdir -p "$ROOTFS/$(dirname "$f")"
        ln -sf "$(readlink "$ROOT/image/overlay/$f")" "$ROOTFS/$f"
    else
        mkdir -p "$ROOTFS/$(dirname "$f")"
        cp "$ROOT/image/overlay/$f" "$ROOTFS/$f"
    fi
done
chmod +x "$ROOTFS/usr/local/bin/reel-session" "$ROOTFS/usr/local/bin/reel-mount-drives" "$ROOTFS/etc/sv/reel/run"
chmod 755 "$ROOTFS/usr/local/bin" "$ROOTFS/etc/sv/reel"

# -- runit services -----------------------------------------------------------
DEFAULT=$ROOTFS/etc/runit/runsvdir/default
mkdir -p "$DEFAULT" "$ROOTFS/etc/runit/runsvdir"
ln -sfn default "$ROOTFS/etc/runit/runsvdir/current"
for svc in dbus udevd bluetoothd NetworkManager; do
    if [ -d "$ROOTFS/etc/sv/$svc" ]; then
        ln -sf "/etc/sv/$svc" "$DEFAULT/$svc"
    fi
done
ln -sf /etc/sv/reel "$DEFAULT/reel"
# X owns vt1. Do not race with a getty on it.
rm -f "$DEFAULT/agetty-tty1"
# The dbus package INSTALL script makes the activation helper setuid root.
# Without it dbus-daemon (running as dbus) cannot start wpa_supplicant, so
# NetworkManager has no Wi-Fi backend. mksquashfs -all-root sets the owner.
if [ -f "$ROOTFS/usr/libexec/dbus-daemon-launch-helper" ]; then
    chmod 4755 "$ROOTFS/usr/libexec/dbus-daemon-launch-helper"
fi

# -- app ----------------------------------------------------------------------
APP=$BUILD/target/$TARGET/release/reel
EXT=$BUILD/target/$TARGET/release/reel-ext-host
[ -x "$APP" ] || { echo "missing app binary $APP (run ./build.sh)" >&2; exit 1; }
install -m 755 "$APP" "$ROOTFS/usr/bin/reel"
install -m 755 "$EXT" "$ROOTFS/usr/bin/reel-ext-host"
if [ -d "$ROOT/extensions" ]; then
    (cd "$ROOT/extensions" && find . -type f) | while IFS= read -r f; do
        mkdir -p "$ROOTFS/usr/share/reel/extensions/$(dirname "$f")"
        cp "$ROOT/extensions/$f" "$ROOTFS/usr/share/reel/extensions/$f"
    done
    find "$ROOTFS/usr/share/reel/extensions" -name provider -exec chmod 755 {} +
fi
cp "$ROOT/image/mpv/reel-skip.lua" "$ROOTFS/usr/share/reel/mpv/reel-skip.lua"
cp "$ROOT/image/mpv/reel-controls.lua" "$ROOTFS/usr/share/reel/mpv/reel-controls.lua"
# Browser assets: pinned signed uBlock Origin XPI, start page and facts.
mkdir -p "$ROOTFS/usr/share/reel/browser"
for f in "$ROOT"/image/browser/*; do
    [ -f "$f" ] && cp "$f" "$ROOTFS/usr/share/reel/browser/"
done
# Firefox enterprise policy: force-install the local signed XPI, set the
# FMHY start page, bookmarks toolbar with Back to Reel. Deploy to every
# location Firefox reads on Linux.
fffound=0
for ffd in "$ROOTFS"/usr/lib/firefox "$ROOTFS"/usr/lib/firefox-esr "$ROOTFS"/usr/lib64/firefox "$ROOTFS"/usr/lib64/firefox-esr; do
    if [ -d "$ffd" ]; then
        mkdir -p "$ffd/distribution"
        cp "$ROOT/image/browser/policies.json" "$ffd/distribution/policies.json"
        fffound=1
    fi
done
mkdir -p "$ROOTFS/etc/firefox/policies"
cp "$ROOT/image/browser/policies.json" "$ROOTFS/etc/firefox/policies/policies.json"
if [ "$fffound" = 0 ]; then
    echo "WARNING: Firefox directory not found in rootfs; browser mode will report it missing." >&2
fi
# FMHY catalogue is installed in the overlay; keep its revision beside it.
if [ -f "$ROOT/image/overlay/usr/share/reel/fmhy/catalogue.json" ]; then
    ls -l "$ROOTFS/usr/share/reel/fmhy/catalogue.json" >/dev/null
fi
printf 'REEL_VERSION=%s\nREEL_ARCH=%s\nREEL_KERNEL=%s\n' "$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)" "$ARCH" "6.18" > "$ROOTFS/etc/reel-version"

# -- strip what a kiosk does not need -----------------------------------------
rm -rf "$ROOTFS/usr/share/doc" "$ROOTFS/usr/share/man" "$ROOTFS/usr/share/info" \
       "$ROOTFS/usr/share/gtk-doc" "$ROOTFS/usr/share/gir-1.0" "$ROOTFS/usr/include" \
       "$ROOTFS/usr/lib/pkgconfig" "$ROOTFS/usr/share/pkgconfig" "$ROOTFS/usr/lib/debug" \
       "$ROOTFS/var/cache/xbps" "$ROOTFS/usr/share/locale" "$ROOTFS/var/db/xbps" \
       "$ROOTFS/usr/share/i18n" "$ROOTFS/usr/share/misc" \
       "$ROOTFS/usr/lib/python3.14"
find "$ROOTFS/usr/lib" -name '*.a' -delete 2>/dev/null || true
find "$ROOTFS/usr/share" -name '*.pyc' -delete 2>/dev/null || true
mkdir -p "$ROOTFS/usr/share/locale"

# Firmware: keep what a laptop can meet. Server NIC, NVIDIA and switch
# firmware alone is hundreds of megabytes and cannot be used by Reel.
# Keep intel/ and mediatek/: they hold the Intel Wi-Fi (intel/iwlwifi) and
# Bluetooth (intel/ibt-*) firmware and the MediaTek Wi-Fi/Bluetooth firmware
# that laptops need. Intel GPU firmware is in i915/ and xe/, not intel/.
# Keep mrvl/: it holds the Marvell Avastar Wi-Fi/Bluetooth firmware used by
# mwifiex and btmrvl (Surface and other laptops); only the Prestera switch
# firmware is dropped.
FW=$ROOTFS/usr/lib/firmware
for d in nvidia mellanox qed liquidio netronome asihpi dpaa2 fsl \
         cxgb4 bnx2x s5p-mfc tehuti netxen myri10ge tigon sxgbe smsc \
         emulex vxge; do
    rm -rf "$FW/$d"
done
if [ -d "$FW/mrvl" ]; then
    rm -rf "$FW/mrvl/prestera" "$FW/mrvl"/cpt0*
fi
# Intel: keep Wi-Fi (iwlwifi/) and Bluetooth (ibt-*); drop audio DSP, camera,
# QAT and other Intel firmware the player does not use.
if [ -d "$FW/intel" ]; then
    find "$FW/intel" -mindepth 1 -maxdepth 1 ! -name iwlwifi ! -name 'ibt*' -exec rm -rf {} + 2>/dev/null || true
fi
# MediaTek: keep client Wi-Fi/Bluetooth (top-level files, mt7925, mt7927);
# drop access-point/router firmware (mt798x, mt799x).
if [ -d "$FW/mediatek" ]; then
    find "$FW/mediatek" -mindepth 1 -maxdepth 1 -type d ! -name mt7925 ! -name mt7927 -exec rm -rf {} + 2>/dev/null || true
fi
# A silent prune or a package rename would bring back the Wi-Fi/Bluetooth
# failure on real hardware. Stop the build if a client firmware family is gone.
for fw in intel/iwlwifi mediatek mrvl brcm; do
    [ -d "$FW/$fw" ] || { echo "ERROR: firmware $fw is missing from $FW" >&2; exit 1; }
done
find "$FW/intel" -maxdepth 1 -name 'ibt-*' | grep -q . || { echo "ERROR: Intel Bluetooth firmware intel/ibt-* is missing" >&2; exit 1; }
rm -f "$ROOTFS"/usr/lib/libz3.so* "$ROOTFS"/usr/lib/libpython3*.so*
rm -rf "$ROOTFS/usr/share/icu"
# One font family; the UI and subtitles use it.
find "$ROOTFS/usr/share/fonts" -mindepth 1 -maxdepth 1 ! -name 'TTF' ! -name 'misc' -exec rm -rf {} + 2>/dev/null || true
# Keep only DejaVu inside the font directory.
if [ -d "$ROOTFS/usr/share/fonts/TTF" ]; then
    find "$ROOTFS/usr/share/fonts/TTF" -type f ! -name 'DejaVu*' -delete 2>/dev/null || true
fi
mkdir -p "$ROOTFS/usr/share/reel"

# -- kernel and initramfs -----------------------------------------------------
KERNEL=$(find "$ROOTFS/boot" -maxdepth 1 -type f \( -name 'vmlinuz-*' -o -name 'vmlinux-*' -o -name 'Image-*' \) | sort | tail -1)
[ -n "$KERNEL" ] || { echo "no kernel in $ROOTFS/boot" >&2; exit 1; }
KVER=$(basename "$KERNEL" | sed -e 's/^vmlinuz-//' -e 's/^vmlinux-//' -e 's/^Image-//')
MODDIR=$ROOTFS/usr/lib/modules/$KVER
[ -d "$MODDIR" ] || MODDIR=$ROOTFS/lib/modules/$KVER
[ -d "$MODDIR" ] || { echo "no modules for $KVER" >&2; exit 1; }
echo "--> $ARCH: initramfs for $KVER"
CPIO_BIN=$TOOLS/bin/cpio
[ -x "$CPIO_BIN" ] || CPIO_BIN=cpio
ZSTD_BIN=$TOOLS/bin/zstd
[ -x "$ZSTD_BIN" ] || ZSTD_BIN=zstd
REEL_CPIO=$CPIO_BIN REEL_ZSTD=$ZSTD_BIN sh "$ROOT/image/make-initramfs.sh" "$ROOTFS" "$ARCH" "$WORK/initramfs.img"

# -- EFI payload --------------------------------------------------------------
mkdir -p "$ESP/EFI/BOOT" "$ESP/EFI/systemd" "$ESP/loader/entries" "$ESP/reel/$ARCH" "$ESP/reel/reel-state/logs"
if [ "$ARCH" = x86_64 ]; then
    cp "$TOOLS/boot/systemd-bootx64.efi" "$ESP/EFI/BOOT/BOOTX64.EFI"
    cp "$TOOLS/boot/systemd-bootx64.efi" "$ESP/EFI/systemd/systemd-bootx64.efi"
else
    cp "$TOOLS/boot/systemd-bootaa64.efi" "$ESP/EFI/BOOT/BOOTAA64.EFI"
    cp "$TOOLS/boot/systemd-bootaa64.efi" "$ESP/EFI/systemd/systemd-bootaa64.efi"
fi
cp "$KERNEL" "$ESP/reel/$ARCH/vmlinuz"
# The kernel is in the ESP now; do not store a second copy in the rootfs.
rm -f "$KERNEL"
cp "$WORK/initramfs.img" "$ESP/reel/$ARCH/initramfs.img"

# -- device trees for ARM boards ---------------------------------------------
if [ "$ARCH" = aarch64 ]; then
    DTBSRC=""
    for d in "$ROOTFS/usr/lib/modules/$KVER/dtbs" "$ROOTFS/boot/dtbs/$KVER" "$ROOTFS/usr/share/dtb"; do
        [ -d "$d" ] && DTBSRC=$d && break
    done
    if [ -n "$DTBSRC" ]; then
        mkdir -p "$ESP/reel/dtbs"
        cp -a "$DTBSRC/." "$ESP/reel/dtbs/" 2>/dev/null || true
        for board in "$ROOT/image/boards/"*.conf; do
            [ -f "$board" ] || continue
            BNAME=$(sed -n 's/^NAME="\(.*\)"/\1/p' "$board" | head -1)
            BDTB=$(sed -n 's/^DTB="\(.*\)"/\1/p' "$board" | head -1)
            BCMD=$(sed -n 's/^CMDLINE="\(.*\)"/\1/p' "$board" | head -1)
            [ -n "$BDTB" ] || continue
            [ -f "$ESP/reel/dtbs/$BDTB" ] || continue
            slug=$(basename "$board" .conf)
            cat > "$ESP/loader/entries/reel-board-$slug.conf" <<EOF
title Reel ($BNAME)
linux /reel/$ARCH/vmlinuz
initrd /reel/$ARCH/initramfs.img
devicetree /reel/dtbs/$BDTB
options reel=1 reel.arch=$ARCH quiet loglevel=3 console=tty0 console=ttyAMA0,115200 console=ttyS0,115200 $BCMD
EOF
        done
    fi
fi

echo "--> $ARCH: squashfs"
SCOMP=${REEL_SQUASH_COMP:-xz}
# -all-root: the rootless unpack leaves every file owned by the build user.
# The live system needs root-owned files, including the setuid dbus helper.
if [ "$SCOMP" = xz ]; then
    "$MKSQUASHFS" "$ROOTFS" "$WORK/rootfs.squashfs" -noappend -all-root -comp xz -b 1M -Xdict-size 100% -processors "$JOBS" -no-progress
else
    "$MKSQUASHFS" "$ROOTFS" "$WORK/rootfs.squashfs" -noappend -all-root -comp "$SCOMP" -b 1M -processors "$JOBS" -no-progress
fi
mv "$WORK/rootfs.squashfs" "$ESP/reel/$ARCH/rootfs.squashfs"
# The unpacked tree is no longer needed; recover the space for the image.
# A developer rebuild after a small app change can set REEL_KEEP_ROOTFS=1 to
# reuse the unpacked rootfs and only reinstall the app and squash it again.
if [ "${REEL_KEEP_ROOTFS:-0}" = "1" ]; then
    echo "--> $ARCH: keeping unpacked rootfs for a fast rebuild"
else
    rm -rf "$ROOTFS"
fi

# -- boot menu ----------------------------------------------------------------
cat > "$ESP/loader/loader.conf" <<EOF
default reel-$ARCH
timeout 2
console-mode max
editor no
auto-entries no
auto-firmware no
EOF
cat > "$ESP/loader/entries/reel-$ARCH.conf" <<EOF
title Reel ($ARCH)
linux /reel/$ARCH/vmlinuz
initrd /reel/$ARCH/initramfs.img
options reel=1 reel.arch=$ARCH quiet loglevel=3 console=tty0 console=ttyAMA0,115200 console=ttyS0,115200
EOF
cat > "$ESP/loader/entries/reel-$ARCH-compat.conf" <<EOF
title Reel ($ARCH, Compatibility mode)
linux /reel/$ARCH/vmlinuz
initrd /reel/$ARCH/initramfs.img
options reel=1 reel.arch=$ARCH reel.compat=1 quiet loglevel=3 console=tty0 console=ttyAMA0,115200 console=ttyS0,115200
EOF

cat > "$ESP/reel/reel-state/README.txt" <<'EOF'
Reel keeps its state in this folder: watch.json, settings.json, logs and
reports. Copy the folder to keep it, or delete it to start fresh.
No media files belong here.
EOF

# -- disk image ---------------------------------------------------------------
echo "--> $ARCH: FAT partition and GPT"
sh "$ROOT/image/assemble.sh" "$WORK" "$DIST/reel-$ARCH.img" "reel-$ARCH.conf"

BYTES=$(stat -c %s "$DIST/reel-$ARCH.img")
MB=$((BYTES / 1000000))
echo "--> reel-$ARCH.img: ${MB} MB"
if [ "$MB" -gt 400 ]; then
    echo "WARNING: image is ${MB} MB, above the 400 MB target." >&2
fi
(cd "$DIST" && sha256sum "reel-$ARCH.img" > "reel-$ARCH.img.sha256")
