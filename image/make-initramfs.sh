#!/bin/sh
# Build a small initramfs with busybox-static. It finds the REEL FAT
# partition, loop-mounts the squashfs, puts a tmpfs over it and switches root.
# Only the modules needed for USB/ATA/NVMe/virtio/MMC boot are included.
set -eu

ROOTFS=${1:?rootfs}
ARCH=${2:?arch}
OUT=${3:?output}
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
WORK=$(dirname "$OUT")/initramfs-root
rm -rf "$WORK"
mkdir -p "$WORK/bin" "$WORK/sbin" "$WORK/etc" "$WORK/proc" "$WORK/sys" "$WORK/dev" \
         "$WORK/run" "$WORK/tmp" "$WORK/mnt" "$WORK/lib/modules"

KERNEL=$(find "$ROOTFS/boot" -maxdepth 1 -type f \( -name 'vmlinuz-*' -o -name 'vmlinux-*' -o -name 'Image-*' \) | sort | tail -1)
KVER=$(basename "$KERNEL" | sed -e 's/^vmlinuz-//' -e 's/^vmlinux-//' -e 's/^Image-//')
MODDIR=$ROOTFS/usr/lib/modules/$KVER
[ -d "$MODDIR" ] || MODDIR=$ROOTFS/lib/modules/$KVER
[ -d "$MODDIR" ] || { echo "no modules for $KVER" >&2; exit 1; }

# busybox-static is a real static binary. Do not use the dynamic /bin/busybox.
BB=$(find "$ROOTFS" -maxdepth 3 -type f \( -name 'busybox.static' -o -name 'busybox-static' \) 2>/dev/null | head -1)
if [ -z "$BB" ]; then
    for candidate in "$ROOTFS/bin/busybox" "$ROOTFS/usr/bin/busybox"; do
        if [ -f "$candidate" ] && file "$candidate" 2>/dev/null | grep -q 'statically linked'; then BB=$candidate; break; fi
    done
fi
[ -n "$BB" ] || { echo "no static busybox in rootfs" >&2; exit 1; }
cp "$BB" "$WORK/bin/busybox"
for applet in sh mount umount mkdir cat echo sleep modprobe insmod losetup switch_root findfs blkid mknod grep sed awk df dmesg ls chmod chown mdev reboot poweroff; do
    ln -sf busybox "$WORK/bin/$applet"
done
ln -sf /bin/busybox "$WORK/sbin/busybox" 2>/dev/null || true

# Resolve only the modules the live boot needs, with their dependencies.
MODULES="loop squashfs overlay vfat nls_cp437 nls_iso8859-1 nls_utf8 usbcore usb-common xhci-hcd xhci-pci ehci-hcd ehci-pci ohci-hcd uhci-hcd usb-storage uas sd_mod sr_mod ahci libahci ata_piix nvme nvme_core virtio virtio_ring virtio_pci virtio_blk virtio_scsi sdhci sdhci_acpi sdhci_pci sdhci_of_arasan mmc_core mmc_block hid hid-generic usbhid"
mkdir -p "$WORK/lib/modules/$KVER"
ZSTD=${REEL_ZSTD:-zstd}
if command -v modprobe >/dev/null 2>&1; then
    for m in $MODULES; do
        modprobe --show-depends -S "$KVER" -d "$ROOTFS" "$m" 2>/dev/null | awk '/^insmod /{print $2}' | while read -r ko; do
            [ -f "$ko" ] || continue
            rel=${ko#"$ROOTFS"}
            case "$rel" in
                /usr/lib/modules/"$KVER"/*) rel=${rel#/usr/lib/modules/"$KVER"/} ;;
                /lib/modules/"$KVER"/*) rel=${rel#/lib/modules/"$KVER"/} ;;
            esac
            dest=$WORK/lib/modules/$KVER/$rel
            mkdir -p "$(dirname "$dest")"
            case "$ko" in
                *.zst)
                    command -v "$ZSTD" >/dev/null 2>&1 || { echo "zstd is needed to unpack $ko" >&2; exit 1; }
                    "$ZSTD" -dc "$ko" > "${dest%.zst}" ;;
                *.gz) gzip -dc "$ko" > "${dest%.gz}" ;;
                *.xz) xz -dc "$ko" > "${dest%.xz}" ;;
                *) cp "$ko" "$dest" ;;
            esac
        done
    done
else
    # Fallback: copy the whole driver groups that matter.
    for d in drivers/block drivers/usb drivers/ata drivers/nvme drivers/virtio drivers/mmc drivers/scsi fs/squashfs fs/overlayfs fs/fat; do
        [ -d "$MODDIR/kernel/$d" ] && cp -a "$MODDIR/kernel/$d" "$WORK/lib/modules/$KVER/kernel/$(dirname "$d")/" 2>/dev/null || true
    done
fi
cp "$MODDIR/modules.order" "$WORK/lib/modules/$KVER/" 2>/dev/null || true
if command -v depmod >/dev/null 2>&1; then
    depmod -b "$WORK" "$KVER" 2>/dev/null || true
fi
# A missing modules.dep is not fatal: the init script uses insmod fallbacks.
cat > "$WORK/init" <<EOF
#!/bin/busybox sh
/bin/busybox --install -s /bin 2>/dev/null || true
export PATH=/bin:/sbin
mount -t devtmpfs devtmpfs /dev 2>/dev/null || true
mount -t proc proc /proc
mount -t sysfs sysfs /sys
mkdir -p /run /mnt/esp /mnt/ro /mnt/rw /newroot
for m in loop squashfs overlay vfat nls_cp437 nls_iso8859-1 nls_utf8 \
         xhci_pci xhci_hcd usb_storage uas ahci nvme virtio_pci virtio_blk virtio_scsi \
         sdhci_acpi sdhci_pci mmc_block sd_mod; do modprobe "\$m" 2>/dev/null || true; done
if [ ! -e /dev/loop0 ]; then mknod /dev/loop0 b 7 0 2>/dev/null || true; fi

# Wait for the stick (the kernel may still be probing USB).
esp=""
i=0
while [ \$i -lt 20 ]; do
    esp=\$(findfs LABEL=REEL 2>/dev/null || true)
    [ -n "\$esp" ] && break
    sleep 1
    i=\$((i+1))
done
if [ -z "\$esp" ]; then
    for t in /dev/ttyS0 /dev/ttyAMA0; do echo "reel: cannot find the REEL partition" > "\$t" 2>/dev/null || true; done
    exec sh
fi
mount -t vfat -o rw,iocharset=utf8 "\$esp" /mnt/esp
ARCH=\$(uname -m)
case "\$ARCH" in
    aarch64) ARCH=aarch64 ;;
    x86_64|amd64) ARCH=x86_64 ;;
esac
if [ ! -f "/mnt/esp/reel/\$ARCH/rootfs.squashfs" ]; then
    echo "reel: no rootfs for \$ARCH on this stick"
    exec sh
fi
if losetup /dev/loop0 "/mnt/esp/reel/\$ARCH/rootfs.squashfs" 2>/dev/null; then
    mount -t squashfs -o ro /dev/loop0 /mnt/ro
else
    mount -t squashfs -o ro,loop "/mnt/esp/reel/\$ARCH/rootfs.squashfs" /mnt/ro
fi
mount -t tmpfs -o mode=755,size=1024M tmpfs /mnt/rw
mkdir -p /mnt/rw/upper /mnt/rw/work
mount -t overlay -o lowerdir=/mnt/ro,upperdir=/mnt/rw/upper,workdir=/mnt/rw/work overlay /newroot
mkdir -p /newroot/reel /newroot/dev /newroot/proc /newroot/sys /newroot/run
# Mount the state partition before moving /dev: after the move the initramfs
# /dev is empty, so the /dev/vdX node would no longer exist.
mkdir -p /newroot/reel/reel-state/logs
mount -t vfat -o rw,iocharset=utf8 "\$esp" /newroot/reel || echo "reel: cannot mount the state partition"
mount -o move /dev /newroot/dev
mount -o move /proc /newroot/proc
mount -o move /sys /newroot/sys
mount -t tmpfs -o mode=755 tmpfs /newroot/run
if grep -q 'reel.compat=1' /newroot/proc/cmdline 2>/dev/null; then
    echo "1" > /newroot/reel/reel-state/compat-request
fi
for t in /dev/ttyS0 /dev/ttyAMA0; do echo "reel: switching root (\$ARCH)" > "\$t" 2>/dev/null || true; done
exec switch_root /newroot /sbin/init
EOF
chmod +x "$WORK/init"

# Copy modules.dep files and compress. gzip keeps unpacking fast.
CPIO=${REEL_CPIO:-cpio}
command -v "$CPIO" >/dev/null 2>&1 || { echo "cpio is missing (install cpio, or run ./build.sh)" >&2; exit 1; }
(cd "$WORK" && find . | "$CPIO" -o -H newc) | gzip -9 > "$OUT"
gzip -dc "$OUT" | "$CPIO" -it >/dev/null 2>&1 || true
echo "initramfs: $(du -h "$OUT" | awk '{print $1}') for $KVER ($ARCH)"
