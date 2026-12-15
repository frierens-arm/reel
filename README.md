<div align="center">

# REEL

**A portable live-boot OS for films, TV shows and anime.**

Plug in a USB stick, boot, watch. One native player. Nothing else.

[![CI](https://github.com/frierens-arm/reel/actions/workflows/build.yml/badge.svg)](https://github.com/frierens-arm/reel/actions/workflows/build.yml)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-f0a500.svg)](LICENSE)
[![Architectures](https://img.shields.io/badge/arch-x86__64%20%7C%20arm64-3dd68c.svg)](#two-architectures)
[![Base: Void Linux](https://img.shields.io/badge/base-Void%20Linux%20%2B%20runit-478061.svg)](https://voidlinux.org/)

</div>

Reel is a small Linux system on a stick. It boots straight into a player, finds
the media on the machine or your network, and keeps your watch state on the
stick. It ships no content and no sources. It is not a media library server and
it does not phone home.

![Reel home screen in QEMU](docs/screenshot-x86-home.png)

At start, Reel types a live boot log, then shows the wordmark with a short
glitch before Home:

![Reel boot screen in QEMU](docs/screenshot-x86-boot.png)

Reel is inspired by [Mio](https://github.com/heyngra/Mio). Reel is new code
under GPL-3.0; no Mio source was copied. See [NOTICE](NOTICE).

## What works

- **Live boot on x86_64 and arm64**, UEFI, from one code base.
- **Boot screen.** A live boot log types on screen, then the Reel wordmark with
  a short glitch, then Home. The console shows a short card before graphics
  start, so the whole boot has one look.
- **Films, TV and anime** in the same library. TMDB supplies film and TV
  metadata; AniList and MyAnimeList serve anime.
- **Resume anywhere.** Position, episode and list are saved to one small file on
  the stick. Optional sync to your own WebDAV folder or S3 bucket. No paid
  server is involved.
- **Compatibility mode.** One entry in the boot menu starts the player with
  software decoding. A GPU fault never stops the film. After three failed
  starts Reel selects Compatibility mode itself and shows one line with the
  reason. The GPU type and the failure are written to the stick.
- **Files from the booted computer**, mounted read-only, plus SMB, NFS, SFTP,
  FTP and WebDAV shares.
- **Torrent streaming into RAM.** The download folder is on `/run` (RAM);
  nothing from a torrent is written to a disk.
- **Small-player features:** subtitle style, audio and subtitle language,
  OP/ED skip (via AniSkip or chapters), episode picker, sleep timer.
- **Status menu.** Time, battery, Wi-Fi, Bluetooth, CPU, memory and the IP
  address sit in the header. Click it to scan and join a network, pair a
  device, read the address, or power off. Reel rejoins the last Wi-Fi network
  at boot.
- **Touch and gamepad input, Bluetooth audio, WireGuard, Wi-Fi and Ethernet**
  through the standard Linux and PipeWire/PulseAudio stack. Wi-Fi and Bluetooth
  are set from the status menu; Ethernet works without setup.
- **One-tap extension store.** It ships no content source. Extensions are
  separate processes with a JSON protocol and a timeout; they never receive
  your API keys.
- **Bug report in one click.** Settings → *Save bug report* writes a redacted
  report and the GPU log to `reel-state/reports/` on the stick.

## Quick start

You need a USB stick of 2 GB or more and a UEFI computer.

1. Get an image. Download `reel-x86_64.img` or `reel-aarch64.img` from the
   release, or [build it](docs/BUILD.md).
2. Write it. Use the flasher or `dd`:

   ```sh
   sudo dist/reel-flasher --list
   sudo dist/reel-flasher --device /dev/sdX
   # or
   sudo dd if=dist/reel-x86_64.img of=/dev/sdX bs=16M status=progress conv=fsync
   ```

   `reel-flasher --device /dev/sdX --both` writes `reel-usb.img`, which holds
   both architectures on one stick.
3. Reboot, open the firmware boot menu (usually F12, F10, F9 or Esc), choose
   the stick, then **Reel**.

The first screen is the library. Pick a file and Reel starts. Press `q` in the
video window or Esc to stop; Reel comes back and saves your position.

> **Secure Boot:** the shipped boot loader is unsigned. Turn Secure Boot off,
> or sign the image with your own key. Reel cannot provide a signing key.

### Compatibility mode

- Boot menu → **Reel (Compatibility mode)**. This selects the framebuffer
  display configuration and `--hwdec=no --vo=x11` in mpv.
- Or Settings → **Software decoding** to keep it on for every boot.
- Reel counts failed starts. On the third failure it starts with software
  decoding and shows: *Compatibility mode: software decoding is on.* followed
  by the reason.
- The report is on the stick at `reel-state/logs/gpu.log`, and one click in
  Settings copies everything to `reel-state/reports/`.

More detail: [docs/COMPATIBILITY.md](docs/COMPATIBILITY.md).

### Flash once, boot anywhere

The flasher picks `dist/reel-<hostarch>.img` by default. With `--both` it
writes a stick that contains both images and a boot menu with both entries. A
stick made on an x86_64 laptop works on an ARM laptop; the firmware chooses
`BOOTX64.EFI` or `BOOTAA64.EFI`. The two images share one EFI partition and one
state folder.

## Two architectures

| Image | Boots on | Status |
|---|---|---|
| `reel-x86_64` | UEFI PCs and laptops, AMD and Intel graphics | Built. Boots to Home in QEMU/OVMF with KVM; Compatibility boot checked. Not tested on physical hardware yet. |
| `reel-aarch64` | UEFI arm64 machines: Snapdragon X laptops, ARM Linux laptops, SBCs and servers | Built. Boots to Home in QEMU/AAVMF under TCG. Not tested on physical hardware yet. |
| Apple Silicon | A Mac **cannot boot from a USB stick**. Run `reel-aarch64` in a UTM, Parallels or VMware Fusion arm64 VM. | Steps in [docs/VM.md](docs/VM.md). Not tested on a Mac here. |

![Reel Home on arm64 in QEMU](docs/screenshot-arm-home.png)

The VM has no usable GPU, so both screenshots show the software renderer.
Hardware decoding, playback, audio and networking still need real-hardware
tests. The current images are **563 MB (x86_64)** and **729 MB (arm64)**, above
the 400 MB goal; [docs/TESTING.md](docs/TESTING.md) explains what is in them.

### ARM computers that run Windows (Snapdragon X and similar)

These machines are UEFI and can boot from USB, but the firmware may have a
locked boot order and Secure Boot on. **Check the firmware settings first:**
disable Secure Boot and enable USB boot, or use the one-time boot menu. Some
vendors remove the USB entry from the firmware menu; in that case Reel cannot
be booted without a firmware update or a vendor tool. See
[docs/ARM.md](docs/ARM.md).

### ARM laptops, boards and servers

Use the arm64 image with UEFI firmware. Boards that need a device tree get a
boot-menu entry from the Linux DTBs in the image. Add a board in
`image/boards/<name>.conf` (`NAME`, `DTB`, `CMDLINE`) and rebuild. Raspberry Pi
boards need the Raspberry Pi UEFI firmware, not the stock VC4 boot chain.

Graphics use the Mesa free drivers. Hardware decoding is off on ARM until the
driver is known to work; Compatibility mode works there too.

## Run it on an Apple Silicon Mac

A Mac cannot boot a USB stick, so run the arm64 image in a virtual machine with
Apple's virtualization backend. This is native ARM, not emulation.

- **QEMU:** `brew install qemu`, then
  `tools/vm.sh aarch64 path/to/reel-aarch64.img`. This is the automated test
  harness: it uses Apple's Hypervisor.framework and writes
  `dist/vm-aarch64/screen.png`.
- **UTM:** create an arm64 Linux VM with *Virtualize*, UEFI, 2 vCPU, 4 GB RAM,
  attach `reel-aarch64.img` as a virtio disk. Boot.
- **Parallels / VMware Fusion:** create an arm64 Linux VM, UEFI, attach the raw
  image (convert to VMDK if the app requires it), virtio disk and network.

The VM gives Reel a CPU count and memory; Reel uses what it gets. Pass folders
over the network from macOS with SMB or WebDAV and add the share in Reel.
Exact steps: [docs/VM.md](docs/VM.md).

## Current limits

- Image size is above the 400 MB target. The GPU driver stack and firmware are
  kept so normal playback and the AMD fallback work.
- Boot time is measured only in QEMU. The xz image takes about 40-90 s there;
  the 8 s laptop target needs a physical test and a faster compressor.
- No physical x86_64 laptop, ARM board, Snapdragon X machine or Mac was
  available. Those rows in the test matrix are unverified.

## Build it

Every build step runs from a clean checkout with one command:

```sh
./build.sh
```

On a Linux host this builds both `dist/reel-x86_64.img` and
`dist/reel-aarch64.img`. It downloads a private toolchain (no root) and takes
roughly 15–30 minutes on a laptop. Add `--usb` for the combined image.

```sh
./build.sh --usb            # both images plus dist/reel-usb.img
./build.sh --arch x86_64    # one image, for a fast loop
./tools/vm.sh x86_64        # boot it in QEMU and take a screenshot
```

Prerequisites and details: [docs/BUILD.md](docs/BUILD.md).

## Test it

```sh
cargo test                     # unit tests: parsing, state merge, SigV4, store
tools/vm.sh                    # the image for this machine
tools/vm.sh x86_64             # UEFI + KVM (or TCG), software decoding
tools/vm.sh aarch64            # UEFI arm64; KVM, HVF or TCG
```

The VM script waits for the session to reach the player, grabs a screenshot
into `dist/vm-<arch>/screen.png`, and prints the serial log. It runs on Linux
and macOS; on an Apple Silicon Mac it uses Apple's Hypervisor.framework, so the
arm64 image is not emulated. What was tested and what was not is listed in
[docs/TESTING.md](docs/TESTING.md).

## How it is built

Reel is Rust with a Slint software-rendered UI. mpv plays the video. On the
system side it is **Void Linux with runit**, built from Void binary packages.
There is no systemd, no desktop environment and no display manager. The player
starts from a runit service. The root filesystem is a read-only squashfs with a
tmpfs overlay; the stick is mounted read-write only at `/reel` for state.

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the boot chain, the image
layout and the extension isolation model.

## Keys and accounts

Reel ships no keys and no accounts. Optional keys are entered in Settings and
stored in `reel-state/settings.json` (mode 0600) on the stick:

- a **TMDB** API key for film and TV metadata,
- a **Trakt** client id and token for sync,
- an AniList or MyAnimeList user name,
- your own WebDAV or S3 credentials for watch-state sync,
- the Wi-Fi password of the network you joined in the status menu.

Nothing is sent anywhere unless you fill those in. The extension host never
receives them. Settings → *Save bug report* replaces every secret with
`set (hidden)`. Forget the Wi-Fi network from the status menu to remove its
password.

## What Reel is not

- It does not host, ship or link to media, and it ships no torrent or streaming
  site.
- It is not affiliated with TMDB, Trakt, AniList, MyAnimeList or AniSkip.
- It is not a general-purpose desktop. There is one window and one player.
- It does not support Mac booting from USB, and it does not bypass Secure Boot.

## Project

- [Contributing](CONTRIBUTING.md)
- [Security policy](SECURITY.md)
- [Privacy](docs/PRIVACY.md)
- [Licence](LICENSE): GPL-3.0. New code. Mio-inspired, not copied.
- [NOTICE](NOTICE)

Reel is made for people who want to watch their own files without carrying a
laptop OS, an account, or a recommendation feed.
