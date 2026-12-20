#!/bin/sh
# Prepare the build tools Reel needs, without root.
#
# Reuses tools that are already on PATH when all of them exist. Otherwise
# downloads Debian/Ubuntu packages into $BUILD/tools/sysroot and writes thin
# wrappers. Also downloads a static xbps and the two systemd-boot EFI files.
set -eu

BUILD=${1:?build dir}
JOBS=${2:-2}
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
TOOLS=${REEL_TOOLS:-$BUILD/tools}
SYSROOT=$TOOLS/sysroot
XBPS=$TOOLS/xbps
mkdir -p "$TOOLS/bin" "$SYSROOT" "$XBPS" "$TOOLS/boot" "$TOOLS/share" "$TOOLS/apt" "$TOOLS/debs"

host_has() {
    command -v "$1" >/dev/null 2>&1
}

# -- wrappers -----------------------------------------------------------------
write_wrapper() {
    name=$1
    shift
    path=$SYSROOT/usr/bin/$name
    [ -x "$path" ] || path=$SYSROOT/usr/sbin/$name
    {
        echo '#!/bin/sh'
        echo "LD_LIBRARY_PATH=$SYSROOT/usr/lib/x86_64-linux-gnu:$SYSROOT/usr/lib:$SYSROOT/lib/x86_64-linux-gnu:\${LD_LIBRARY_PATH:-} exec $path \"\$@\""
    } > "$TOOLS/bin/$name"
    chmod +x "$TOOLS/bin/$name"
}

# -- static xbps --------------------------------------------------------------
if [ ! -x "$XBPS/usr/bin/xbps-install" ]; then
    echo "--> xbps"
    tmp=$TOOLS/xbps.tar.xz
    curl -fsSL -o "$tmp" https://repo-default.voidlinux.org/static/xbps-static-latest.x86_64-musl.tar.xz
    tar -xf "$tmp" -C "$XBPS"
    rm -f "$tmp"
fi
XBPS_INSTALL=$XBPS/usr/bin/xbps-install

# -- firmware and bootloader --------------------------------------------------
find_ovmf() {
    for d in /usr/share/OVMF /usr/share/edk2/x64 "$SYSROOT/usr/share/OVMF"; do
        [ -f "$d/OVMF_CODE_4M.fd" ] && { echo "$d/OVMF_CODE_4M.fd"; return; }
        [ -f "$d/OVMF_CODE.fd" ] && { echo "$d/OVMF_CODE.fd"; return; }
    done
}
find_aavmf() {
    for d in /usr/share/qemu-efi-aarch64 /usr/share/AAVMF "$SYSROOT/usr/share/qemu-efi-aarch64" "$SYSROOT/usr/share/AAVMF"; do
        [ -f "$d/QEMU_EFI.fd" ] && { echo "$d/QEMU_EFI.fd"; return; }
        [ -f "$d/AAVMF_CODE.fd" ] && { echo "$d/AAVMF_CODE.fd"; return; }
    done
}

have_host_tools() {
    for t in mksquashfs mformat mcopy sfdisk; do host_has "$t" || return 1; done
    [ -n "$(find_ovmf)" ] || return 1
    return 0
}

if [ -n "${REEL_PREBUILT_TOOLS:-}" ]; then
    echo "--> using prebuilt tools from $REEL_PREBUILT_TOOLS"
    SYSROOT=$REEL_PREBUILT_TOOLS
    for t in mksquashfs mformat mcopy sfdisk qemu-system-x86_64 qemu-system-aarch64; do
        if [ -x "$SYSROOT/usr/bin/$t" ] || [ -x "$SYSROOT/usr/sbin/$t" ]; then write_wrapper "$t"; fi
    done
elif have_host_tools; then
    echo "--> using host tools"
    for t in mksquashfs mformat mcopy sfdisk; do
        ln -sf "$(command -v "$t")" "$TOOLS/bin/$t"
    done
    if host_has qemu-system-x86_64; then ln -sf "$(command -v qemu-system-x86_64)" "$TOOLS/bin/qemu-system-x86_64"; fi
    if host_has qemu-system-aarch64; then ln -sf "$(command -v qemu-system-aarch64)" "$TOOLS/bin/qemu-system-aarch64"; fi
    [ -f "$TOOLS/share/OVMF_CODE.fd" ] || cp "$(find_ovmf)" "$TOOLS/share/OVMF_CODE.fd"
    for vars in /usr/share/OVMF/OVMF_VARS_4M.fd /usr/share/OVMF/OVMF_VARS.fd "$SYSROOT/usr/share/OVMF/OVMF_VARS_4M.fd"; do
        [ -f "$vars" ] && cp "$vars" "$TOOLS/share/OVMF_VARS.fd" && break
    done
    [ -f "$TOOLS/share/AAVMF_CODE.fd" ] || cp "$(find_aavmf)" "$TOOLS/share/AAVMF_CODE.fd" 2>/dev/null || true
else
    echo "--> downloading build tools (Debian/Ubuntu host, no root needed)"
    if ! command -v apt-get >/dev/null 2>&1 || ! command -v dpkg-deb >/dev/null 2>&1; then
        echo "No host tools and no apt. Install squashfs-tools, mtools, fdisk, qemu-system-x86, qemu-efi-aarch64, ovmf and rerun." >&2
        exit 1
    fi
    LISTS=$TOOLS/apt/lists
    CACHE=$TOOLS/apt/cache
    mkdir -p "$LISTS/partial" "$CACHE/archives/partial" "$TOOLS/debs"
    APT="apt-get -o Dir::State::lists=$LISTS -o Dir::Cache=$CACHE -o APT::Sandbox::User=root"
    $APT update >/dev/null 2>&1 || { echo "apt update failed" >&2; exit 1; }
    packages="squashfs-tools mtools fdisk dosfstools qemu-system-x86 qemu-system-arm qemu-efi-aarch64 ovmf seabios ipxe-qemu cpio zstd systemd-boot-efi"
    # qemu needs its runtime libraries; ask apt for the dependency set.
    deps=$($APT -s -y install qemu-system-x86 qemu-system-arm qemu-efi-aarch64 squashfs-tools 2>/dev/null | awk '/^Inst /{print $2}' | sort -u | tr '\n' ' ')
    # Download into $TOOLS/debs, not the caller's folder; apt-get download and
    # the unpack loop both use the current directory.
    (
        cd "$TOOLS/debs" || exit 1
        $APT -y download $packages $deps >/dev/null 2>&1 ||
            $APT -y download $packages >/dev/null 2>&1
    ) || { echo "cannot download build tools" >&2; exit 1; }
    for deb in "$TOOLS/debs"/*.deb; do
        if [ -f "$deb" ]; then dpkg-deb -x "$deb" "$SYSROOT"; fi
    done
    rm -f "$TOOLS/debs"/*.deb
    [ -d "$SYSROOT/usr/lib/ipxe/qemu" ] && cp -n "$SYSROOT/usr/lib/ipxe/qemu/"* "$SYSROOT/usr/share/qemu/" 2>/dev/null || true
    # QEMU gets a single data directory (-L). SeaBIOS ships the VGA ROMs in
    # share/seabios, so copy them beside the QEMU drivers for the VM test.
    for f in "$SYSROOT/usr/share/seabios"/vgabios-*.bin "$SYSROOT/usr/share/seabios/bios-256k.bin"; do
        [ -f "$f" ] && cp -n "$f" "$SYSROOT/usr/share/qemu/" 2>/dev/null || true
    done
    [ -x "$SYSROOT/usr/bin/cpio" ] && install -m 755 "$SYSROOT/usr/bin/cpio" "$TOOLS/bin/cpio"
    [ -x "$SYSROOT/usr/bin/zstd" ] && install -m 755 "$SYSROOT/usr/bin/zstd" "$TOOLS/bin/zstd"
    [ -d "$SYSROOT/usr/share/qemu" ] && ln -sfn "$SYSROOT/usr/share/qemu" "$TOOLS/share/qemu"
    for t in mksquashfs mformat mcopy sfdisk qemu-system-x86_64 qemu-system-aarch64; do
        if [ -x "$SYSROOT/usr/bin/$t" ] || [ -x "$SYSROOT/usr/sbin/$t" ]; then write_wrapper "$t"; fi
    done
    [ -n "$(find_ovmf)" ] && cp "$(find_ovmf)" "$TOOLS/share/OVMF_CODE.fd"
    for vars in /usr/share/OVMF/OVMF_VARS_4M.fd /usr/share/OVMF/OVMF_VARS.fd "$SYSROOT/usr/share/OVMF/OVMF_VARS_4M.fd"; do
        [ -f "$vars" ] && cp "$vars" "$TOOLS/share/OVMF_VARS.fd" && break
    done
    [ -n "$(find_aavmf)" ] && cp "$(find_aavmf)" "$TOOLS/share/AAVMF_CODE.fd"
fi

# firmware for the VM tests, whatever branch set it up
[ -f "$TOOLS/share/OVMF_CODE.fd" ] || { [ -n "$(find_ovmf)" ] && cp "$(find_ovmf)" "$TOOLS/share/OVMF_CODE.fd"; }
[ -f "$TOOLS/share/OVMF_VARS.fd" ] || {
    for vars in /usr/share/OVMF/OVMF_VARS_4M.fd /usr/share/OVMF/OVMF_VARS.fd "$SYSROOT/usr/share/OVMF/OVMF_VARS_4M.fd"; do
        [ -f "$vars" ] && cp "$vars" "$TOOLS/share/OVMF_VARS.fd" && break
    done
}
[ -f "$TOOLS/share/AAVMF_CODE.fd" ] || { [ -n "$(find_aavmf)" ] && cp "$(find_aavmf)" "$TOOLS/share/AAVMF_CODE.fd"; }

# systemd-boot, x86_64
if [ ! -f "$TOOLS/boot/systemd-bootx64.efi" ]; then
    src=$(find /usr/lib/systemd/boot/efi "$SYSROOT/usr/lib/systemd/boot/efi" -name systemd-bootx64.efi 2>/dev/null | head -1)
    [ -n "$src" ] && cp "$src" "$TOOLS/boot/systemd-bootx64.efi"
fi
# systemd-boot, arm64: Ubuntu ports publishes the same package for arm64.
if [ ! -f "$TOOLS/boot/systemd-bootaa64.efi" ]; then
    echo "--> arm64 systemd-boot"
    ports=http://ports.ubuntu.com/ubuntu-ports
    pkglist=$TOOLS/apt/arm64-Packages
    if [ ! -s "$pkglist" ]; then
        curl -fsSL "$ports/dists/noble/universe/binary-arm64/Packages.gz" | gzip -dc > "$pkglist" || true
    fi
    arena=$(awk 'BEGIN{RS="";FS="\n"} $1 == "Package: systemd-boot-efi" {for(i=1;i<=NF;i++){if($i ~ /^Filename: /) f=substr($i,11); if($i ~ /^SHA256: /) s=substr($i,9)}; print f; print s; exit}' "$pkglist")
    filename=$(printf '%s\n' "$arena" | sed -n 1p)
    sha=$(printf '%s\n' "$arena" | sed -n 2p)
    if [ -z "$filename" ]; then echo "cannot find systemd-boot-efi for arm64" >&2; exit 1; fi
    tmpdeb=$TOOLS/debs/systemd-boot-arm64.deb
    curl -fsSL -o "$tmpdeb" "$ports/$filename"
    echo "$sha  $tmpdeb" | sha256sum -c - >/dev/null
    mkdir -p "$TOOLS/arm64-deb"
    dpkg-deb -x "$tmpdeb" "$TOOLS/arm64-deb"
    cp "$TOOLS/arm64-deb/usr/lib/systemd/boot/efi/systemd-bootaa64.efi" "$TOOLS/boot/systemd-bootaa64.efi"
fi

[ -x "$TOOLS/bin/mksquashfs" ] || { echo "mksquashfs missing after bootstrap" >&2; exit 1; }
[ -x "$TOOLS/bin/mformat" ] || { echo "mformat missing after bootstrap" >&2; exit 1; }
[ -f "$TOOLS/share/OVMF_CODE.fd" ] || { echo "x86_64 UEFI firmware missing" >&2; exit 1; }
[ -f "$TOOLS/boot/systemd-bootx64.efi" ] || { echo "systemd-boot x86_64 missing" >&2; exit 1; }
[ -f "$TOOLS/boot/systemd-bootaa64.efi" ] || { echo "systemd-boot arm64 missing" >&2; exit 1; }
touch "$TOOLS/.ready"
