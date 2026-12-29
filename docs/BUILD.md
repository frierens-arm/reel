# Building Reel

```sh
./build.sh
```

That is the whole build. On a Linux x86_64 host it produces:

```
dist/reel-x86_64.img
dist/reel-x86_64.img.sha256
dist/reel-aarch64.img
dist/reel-aarch64.img.sha256
```

`--usb` adds `dist/reel-usb.img`, one stick with both architectures.
`--arch x86_64` or `--arch aarch64` limits the build.

## Host requirements

- Linux x86_64 (the test host is Ubuntu 24.04).
- Rust stable 1.85 or newer (`rustup`), with `cargo`, `rustup` on `PATH`.
- `curl`, `tar`, `gzip`, `cpio`, `zstd`, `sha256sum`, `coreutils`.
- About 8 GB of free disk in `.build` and `target`.
- **No root.** The build downloads Void's static `xbps` and unpacks packages
  into a directory. It never uses `mount`, `chroot` or loop devices.

The image build needs Linux. `xbps` and the host tools that the build downloads
are Linux binaries, so macOS cannot build an image. On a Mac, use a built image
and boot it with `tools/vm.sh aarch64` or UTM; see [VM.md](VM.md).

Host build tools are reused when present:

```
mksquashfs mformat mcopy sfdisk
qemu-system-x86_64 qemu-system-aarch64     (for tools/vm.sh)
OVMF firmware, AAVMF firmware
```

On Debian/Ubuntu, `tools/bootstrap-tools.sh` downloads them without root if
they are missing. On other distributions install the equivalents:

| Distribution | Packages |
|---|---|
| Debian/Ubuntu | `squashfs-tools mtools fdisk dosfstools qemu-system-x86 qemu-system-arm qemu-efi-aarch64 ovmf seabios ipxe-qemu systemd-boot-efi cpio zstd` |
| Fedora | `squashfs-tools mtools util-linux dosfstools qemu-system-x86 qemu-system-aarch64 edk2-aarch64 edk2-ovmf systemd-boot-unsigned` |
| Arch | `squashfs-tools mtools util-linux dosfstools qemu-system-x86 qemu-system-aarch64 edk2-armvirt edk2-ovmf systemd` |
| Void | `squashfs-tools mtools util-linux dosfstools qemu-system-x86_64 qemu-system-aarch64 edk2-ovmf edk2-aarch64 systemd-boot` |

For QEMU tests, the host also needs `/dev/kvm` for x86_64 speed. ARM tests run
under TCG and do not need KVM.

## What the build does

1. Downloads a static `xbps` and a copy of the build tools into `.build/tools`.
2. Builds the player for the host and, for arm64, cross-links with Zig
   (`tools/zig-cc.sh` downloads Zig 0.14.1; it is only a linker).
3. For each architecture, unpacks the Void packages in
   [`image/packages.txt`](../image/packages.txt) into `.build/image-<arch>/rootfs`.
4. Adds the overlay: runit service, session script, Xorg configs, PulseAudio.
5. Strips docs, headers, static libraries and locales.
6. Builds the initramfs with busybox-static and the kernel modules that the
   live boot needs.
7. Builds a squashfs (`xz`, 1 MiB blocks).
8. Assembles the FAT EFI partition with systemd-boot, the boot menu entries,
   kernel, initramfs and squashfs.
9. Writes a GPT image with one EFI System Partition and prints its size.

The `systemd-boot` EFI files come from Ubuntu's signed `systemd-boot-efi`
packages: x86_64 from the main archive, arm64 from Ubuntu ports. The arm64
package is verified against the SHA-256 in the ports package index. Reel does
not sign the boot loader, so Secure Boot must be off.

## Why not void-mklive for this path

`void-mklive` is the official live image maker, but it needs root and loop
devices: it formats and mounts its own image. The sandbox that produced and
tested these images has neither root nor `CAP_SYS_ADMIN`, so the build uses the
same **Void Linux binary packages, runit, kernel and overlay** with a small
rootless assembler. This is a deviation from the original plan and is recorded
in the pull request. On a root host, `void-mklive` can make an equivalent
squashfs; Reel's boot menu and `/reel` state path expect the layout above, so
the rootless path is the supported one.

## Size and boot targets

| Target | Goal | Measured |
|---|---|---|
| Image size | under 400 MB | 797 MB x86_64, 957 MB arm64 — target missed |
| Cold boot, x86_64 laptop | under 8 s | not measured on hardware; x86_64 QEMU with KVM reached Home in about 11–17 s here |
| Cold boot, small ARM board | under 15 s | not measured on hardware; the arm64 image reached Home in about 6 minutes under TCG in QEMU |

Use `REEL_SQUASH_COMP=zstd` for a faster, larger image while developing.
`REEL_JOBS` sets the number of mksquashfs processes.

## Reproducibility

The Rust dependency graph is locked by `Cargo.lock`. The base packages come
from Void's rolling `current` repository, so image contents change when Void
publishes new versions. A production release should pin the Void snapshot and
record the package versions; see the pull request.

## Flashing

```sh
dist/reel-flasher --list
sudo dist/reel-flasher --device /dev/sdX
sudo dist/reel-flasher --device /dev/sdX --both
```

The flasher writes a whole-disk image, checks the `.sha256` file when present,
refuses mounted or root disks, and asks you to type the device path. Writing a
new image erases `reel-state`; copy that folder first if you want to keep your
history.

Raw `dd` works too:

```sh
sudo dd if=dist/reel-x86_64.img of=/dev/sdX bs=16M conv=fsync status=progress
```

## Running a single app build

```sh
cargo run -p reel -- --check      # GPU probe and Compatibility mode as JSON
cargo run -p reel -- --compat-plan  # boot mode decision for the session script
cargo run -p reel                  # UI, for development on an X11 desktop
```

For a development run, set `REEL_MEDIA_DIRS=/path/to/videos` and
`REEL_STATE_DIR=/tmp/reel-state`. `REEL_FORCE_COMPAT=1` sets software
decoding. mpv must be installed on the host.

### UI development on a Mac

The player UI is a plain Rust + Slint app. It runs natively on macOS without
a VM, so layout and style changes can be checked in a normal resizable window
before booting an image:

```sh
cargo run -p reel -- --no-boot
```

This opens the 1280x720 baseline layout and keeps the Mac's Retina scale
factor. `--no-boot` skips the start screen. Playback and the system probes
(GPU, Wi-Fi, Bluetooth) need the Linux image; everything else is the same
Slint code that the image runs. State goes to `~/.local/state/reel` unless
`REEL_STATE_DIR` is set.

On a booted image the player reads the screen size, fills it, and scales the
UI by `height / 720` through `SLINT_SCALE_FACTOR`. It also watches for display
size changes, so a VM window that goes fullscreen after boot is rescaled.


## Browser assets and FMHY catalogue in the image (0.3.0)

`image/build.sh` copies `image/browser/` into `/usr/share/reel/browser/` in the
rootfs: the pinned signed `ublock-origin-1.77.4.xpi`, `policies.json`,
`ublock-info.json`, and the local `home.html` start page. It also writes
`policies.json` to `/usr/lib/firefox/distribution/` when that directory
exists and to `/etc/firefox/policies/`, and copies the FMHY catalogue overlay
to `/usr/share/reel/fmhy/catalogue.json`. The `firefox` and `xdotool` packages
come from Void Linux for both architectures. The image build sets
`REEL_DIST_DIR` if you want the large `.img` files outside the checkout; the
default remains `dist/`.
