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
- **Compatibility mode.** On boot Reel detects an AMD GPU that needs the
  radeonsi workaround (`amdgpu`/`radeon`, libva error -13) and turns software
  decoding on by itself. Settings → Compatibility mode offers Auto, On and Off;
  manual choices win over detection. The boot menu entry and the three-failure
  fallback still work, and the active mode is shown on screen. The GPU type,
  mode and reason are written to the stick.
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

## New in 0.3.0

- **Coloured pointer from boot.** One coloured pointer at its current position,
  24 px at normal scale. Settings → Pointer offers 24/32/40/48 px,
  high-contrast and a preview over light and dark content; the choice is saved
  on the stick. The XCursor theme and Slint's custom cursor use the same
  artwork, and the session falls back to readable cursor sizes if the saved
  value is invalid. Text fields keep a visible focus outline and coloured
  insertion cursor.
- **Touch-friendly text entry.** Selecting any editable field opens an
  on-screen keyboard docked at the lower left, so the right-side panel and most
  controls stay visible. Keys insert or delete at the caret, `←`/`→` move the
  caret, and passwords stay masked. `Hide` closes it and a physical keyboard
  still works. Keys are delivered straight to the focused Slint text field, so
  no X input focus or extra tool is needed. Fields in the lower-left corner and
  the left edge of wide inputs can still sit behind the keyboard on a small
  screen; scroll the panel or tap the visible part.
- **Remote helper.** The Remote strip and keyboard send named Back, Select,
  Enter/Return, Backspace, Close, Tab, Escape and arrow keys to the focused
  field. Back returns Home from the main views and Close hides the strip.
  Arrow-key focus movement between buttons and links is not implemented yet.
- **Persistent status bar and honest network facts.** A compact bar outside
  full playback shows network/power/CPU/memory/clock. Click System for separate
  Interface, Address, DHCP/IP, Internet result, Last probe and WireGuard rows.
  Wi-Fi and Ethernet are distinguished; no connection, no internet and working
  connection have different words and are not colour-only. No battery shows
  `No battery` or `AC · no battery`. Slow queries run on worker threads.
- **Whole-session sleep timer.** Set it in Settings or from the film screen
  (mpv OSD: `F8` cycles Off/15/30/60/120 minutes, `F9` clears, with a visible
  `Sleep timer: ...` label). When it ends, a film stops and its position is
  saved; Firefox is paused by process group and keeps its page, and Reel comes
  back to Browser mode so the Resume control is visible. Clear or change it
  and the result is shown at once.
- **WireGuard facts, not guesses.** The pane shows the tunnel interface, last
  handshake and whether it is up, beside the separate internet probe. An up
  tunnel is not proof all traffic uses it. A profile on the stick never starts
  a tunnel by itself. No account or VPN provider is added.
- **Liquid glass material and accessibility.** Glass panels use layered tint,
  top-edge light, a restrained colour fringe and shadow; panels request real
  `backdrop-blur` sampling where the renderer supports it (Slint Skia/GPU).
  The image uses Slint's software renderer, which skips that blur pass and
  uses the cheaper layered material. Settings offers Full / Reduced / Off
  glass, reduce motion, reduced transparency and high contrast, all saved on
  the stick. Reducing or turning off glass removes work instead of only dimming
  the look.
- **Browser mode: Firefox + full uBlock Origin.** The real signed uBlock
  Origin 1.77.4 XPI from Mozilla Add-ons is pinned in the image and installed
  for the dedicated Firefox profile by enterprise policy and profile sideload.
  It is not Firefox's built-in tracking protection and not a homemade list.
  Bundled official lists keep blocking useful offline. Firefox's own toolbar
  gives back/forward/reload/address bar and the uBlock Origin button gives
  per-site off/on, one-page blocking-off retry and a way back. A `Back to Reel`
  bookmark, start page button and `127.0.0.1:38123/return` bridge raise Reel
  without closing Firefox or losing tabs. Another link opened from Reel is sent
  to the running Firefox as a new tab. Closing Firefox stops its whole process
  group and returns to Reel.
- **FMHY in the extension store.** The official FMHY catalogue is indexed in
  `image/overlay/usr/share/reel/fmhy/catalogue.json` (16,879 entries, 211
  categories, revision `563c0ab55a6f5d6b3a21f15513c23e4d0c0a749d`). Search
  covers catalogue, library and watch history offline and labels catalogue
  entries separately from things Reel can play. Refresh is explicit and keeps
  the working copy on failure; opened catalogue pages are recorded in local
  search history. Favourites and custom-link storage functions exist in the
  code but have no screen controls yet. FMHY is a curated catalogue, not proof
  a site is safe. Magnet/`.torrent` links become a hand-off for confirmation;
  listing never starts a swarm or download. The catalogue never receives
  browser profiles, passwords, site settings or blocking rules.
- **Kept:** portable x86_64/arm64 UEFI boot, read-only media library, native
  mpv playback, watch state, RAM-only torrent streaming and startup
  Compatibility mode.

## Fixes in 0.3.3

- **The browser launches and no longer restarts the session.** Reel hid its
  own window before opening Firefox. The only Slint window holds the event
  loop keepalive, so hiding it made the Reel player exit with code 0; the
  session then stopped X, Firefox closed with it, and Reel started again.
  Starting a film did the same. Reel now keeps its window mapped and raises
  Firefox above it at full display size with X input focus. In QEMU, Firefox
  opened full screen with the uBlock Origin button and the Reel start page;
  typing in the address bar and loading `example.com` worked; the Back to
  Reel bridge raised Reel, Raise Firefox raised Firefox again, and closing
  Firefox returned to Reel.
- **Firefox opens the local Reel start page.** The launch path passed
  `about:home`, which shows Firefox's own New Tab. It now opens
  `file:///usr/share/reel/browser/home.html` (FMHY links, DuckDuckGo search
  and Back to Reel).
- **Film playback starts and ends.** mpv 0.42 rejected the old control
  options: `--input-ipc-server PATH` needs one `--input-ipc-server=PATH`
  argument, `--no-input-default-bindings=no` is a fatal option, JSON IPC
  commands need the `{"command": [...]}` object, and `loadfile` rejects an
  empty options argument. Reel also did not observe mpv properties, the skip
  script used the reserved word `end` as a field name, and the control socket
  was placed on the FAT stick where Unix sockets cannot be created. The socket
  now lives in `/run/reel` (tmpfs), and the end-of-file event ends playback and
  returns to Reel. The mpv window now takes X input focus when a film starts,
  so `q`, `Esc`, arrows and `F8`/`F9` reach the player. In QEMU a generated
  16 s test clip started, played, ended and `Stopped. Watch state saved on the
  stick.` appeared; `q` also stopped it early and returned to Reel. The test
  clip was audio-only; real video decoding and audio output hardware were not
  tested.

## Fixes in 0.3.2

- **Wi-Fi and Bluetooth startup is fixed.** The image now creates the `dbus`
  user and group, makes the D-Bus launch helper setuid root, starts the udev
  service, creates the NetworkManager/BlueZ state folders and keeps the
  Intel, MediaTek and Marvell Avastar Wi-Fi and Bluetooth firmware. The
  D-Bus system bus, udev, NetworkManager and BlueZ now start at boot, so the
  `system_bus_socket` and `NetworkManager did not answer` errors are gone and
  Ethernet comes up with DHCP in the VM. Reel also clears a soft rfkill block
  at boot. The VM has no radio, so real Wi-Fi scanning/joining and Bluetooth
  pairing still need a test on hardware with an adapter.
- **A physical keyboard works in the Reel window.** X ran without a window
  manager, so the Reel window never had input focus and winit dropped every
  key. The session now focuses the Reel window when it maps, and Reel retries
  the focus in the background whenever the window is shown again after a film
  or Firefox. Tap a text field first to focus it; the on-screen keyboard opens
  and physical keys type into the same field.
- **HTTPS works in curl and the internet probe.** The image has the
  `ca-certificates` Mozilla roots, but the bundle at
  `/etc/ssl/certs/ca-certificates.crt` was not built in the rootless unpack.
  The build now creates it, so curl and the System panel probe verify HTTPS
  certificates; the System panel shows `Internet reachable (HTTP 204)` in
  QEMU.
- The image records its version in `/etc/reel-version` again.
- `tools/vm.sh` finds the QEMU VGA ROMs on a host that downloaded the tools
  without root.

## Fixes in 0.3.1

- Browser links sent while Firefox is already open now open in a new tab, and
  closing the browser stops its whole process group.
- When the sleep timer pauses Firefox, Reel comes back to the Browser view so
  Resume is visible.
- WireGuard start and stop use the same interface profile link, so Stop can
  remove the tunnel.
- The on-screen keyboard has `←`/`→` caret keys and sits at the lower left so
  right-side fields stay visible. The clipped extra Store caption was removed.
- Wording for the Remote strip, FMHY history and extension entries now matches
  what the build actually does.

Detailed build and test status, including what is not verified: see
[docs/TESTING.md](docs/TESTING.md). Release files and checksums:
[docs/RELEASE-0.3.3.md](docs/RELEASE-0.3.3.md).

## Quick start

You need a USB stick of 2 GB or more and a UEFI computer.

1. Get an image. Download `reel-x86_64.img` or `reel-aarch64.img` from the
   [v0.3.3 release](https://github.com/frierens-arm/reel/releases/tag/v0.3.3)
   with `tools/download-images.sh`, or [build it](docs/BUILD.md).

   ```sh
   tools/download-images.sh              # this machine's architecture
   tools/download-images.sh both         # x86_64 and arm64, checksums verified
   ```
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

- On boot Reel detects an AMD card that needs the radeonsi workaround
  (libva/radeonsi error -13) and turns Compatibility mode on by itself.
  Compatibility mode selects the framebuffer display configuration and
  `--hwdec=no --vo=x11` in mpv.
- Boot menu → **Reel (Compatibility mode)** forces it for that boot.
- Settings → **Compatibility mode** offers **Auto**, **On** and **Off**. On and
  Off are manual choices and win over automatic detection.
- Reel counts failed starts. A failure starts the next try with software
  decoding, and on the third failure it shows: *Compatibility mode: software
  decoding is on.* followed by the reason.
- The bottom status bar, Settings → Active mode, the top banner and the boot
  screen show which mode is active and why.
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
| `reel-x86_64` | UEFI PCs and laptops, AMD and Intel graphics | Built. Booted to Home in QEMU/OVMF with KVM; Ethernet/DHCP, the internet probe, the System panel and physical-key typing tested. Not tested with real Wi-Fi/Bluetooth radios, on macOS/UTM or on physical hardware. |
| `reel-aarch64` | UEFI arm64 machines: Snapdragon X laptops, ARM Linux laptops, SBCs and servers | Built and verified. Booted to Home in QEMU with AAVMF firmware (TCG). Not tested with radios or on physical hardware yet. |
| Apple Silicon | A Mac **cannot boot from a USB stick**. Run `reel-aarch64` in a UTM, Parallels or VMware Fusion arm64 VM. | Steps in [docs/VM.md](docs/VM.md). Not tested on a Mac here. |

![Reel Home on arm64 in QEMU](docs/screenshot-arm-home.png)

The VM has no usable GPU, so both screenshots show the software renderer.
Hardware decoding, playback, audio, Wi-Fi and Bluetooth still need
real-hardware tests. The current images are **797 MB (x86_64)** and
**957 MB (arm64)**, above the 400 MB goal; [docs/TESTING.md](docs/TESTING.md)
explains what is in them.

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

No USB stick? Every push to `main` uploads ready-to-run `.qcow2` VM images as
GitHub Actions artifacts (free, no account or key needed). Steps for UTM, QEMU
on macOS and Linux are in [docs/VM-IMAGE.md](docs/VM-IMAGE.md).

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
- Boot time is measured only in QEMU. The xz image reaches Home in about 10–20 s
  with KVM here; the 8 s laptop target needs a physical test and a faster
  compressor.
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

Reel is Rust with a Slint UI (software renderer in this image). mpv plays the
video. Firefox is the separate browser process with the pinned uBlock Origin
extension. On the system side it is **Void Linux with runit**, built from Void
binary packages.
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
