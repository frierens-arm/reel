# Testing and test status

This file says what was checked, how, and what is still unverified. The
0.3.3 build host is a Linux container with 4 vCPUs, 16 GB RAM, `/dev/kvm` and
no physical display. QEMU x86_64 ran with KVM and OVMF. QEMU aarch64 ran with
AAVMF firmware under TCG (emulation). There was no Mac/UTM, no Wi-Fi or
Bluetooth radio, no physical keyboard and no screen reader. The limits below
are real limits of that machine.

## Automated checks run on the build host

| Check | Result |
|---|---|
| `cargo test --release --workspace` | Passed: 60 tests in `reel`, 17 in `reel-flasher`; the `ext_host` binary has 0 unit tests. Covers settings round trip and old-file defaults, network facts and battery text, WireGuard profile parsing, FMHY catalogue parsing/assemble/offline search/hand-off actions, browser policy text and pinned XPI checksum, pointer sizes, sleep timer status, watch-state merge and SigV4, plus the mpv JSON command envelope and property/end-file event handling. |
| Release build | `cargo build --release` for x86_64, and for aarch64 through `tools/zig-cc.sh`, then `image/build.sh` for both architectures. |
| Slint UI compile | Passed for both architectures. |
| Shell syntax | `sh -n` passed for `build.sh`, `image/build.sh`, `image/overlay/usr/local/bin/reel-session`, `tools/bootstrap-tools.sh` and `tools/download-images.sh`. |
| mpv scripts | Both `reel-skip.lua` and `reel-controls.lua` load in the image's mpv 0.42.0 with no Lua error. Before the fix, `reel-skip.lua` failed to parse (`'<name>' expected near 'end'`). |
| mpv IPC | On the build host, mpv 0.42.0 accepted `{"command": [...]}` objects for `observe_property` and `loadfile` and emitted `time-pos`, `duration`, `pause`, `media-title`, `eof-reached`, `chapter-list` and `end-file` (`reason: "eof"`) events. |
| Image contents | Checked with `unsquashfs -ll` / `-cat` on both final images: `REEL_VERSION=0.3.3` with the matching architecture and kernel `6.18`; `/usr/bin/reel` is the 0.3.3 build; `/usr/share/reel/mpv/reel-skip.lua` contains both `skip["end"]` fixes and `reel-controls.lua` is present; `/usr/share/reel/browser/home.html` and `ublock-origin-1.77.4.xpi` are present and both policy files exist; `/etc/passwd` has `dbus:x:22:22`; `/etc/group` has `bluetooth`; `/usr/libexec/dbus-daemon-launch-helper` is mode 4755; the runit links `dbus`, `udevd`, `bluetoothd` and `NetworkManager` point to `/etc/sv/*`; `etc/udev/rules.d/60-reel-input.rules` is present; and `/etc/ssl/certs/ca-certificates.crt` holds 113 certificates. |
| Image structure | GPT, EFI System Partition, `BOOTX64.EFI` / `BOOTAA64.EFI`, boot menu entries, kernel, initramfs, squashfs and FAT state folder present. |
| Image checksums | `sha256sum -c` passed for both `.sha256` files; `SHA256SUMS` was made from the final files. |

## What was not tested here (and must not be claimed)

- **Real Wi-Fi and Bluetooth radios.** The VM has no Wi-Fi or Bluetooth
  adapter. Scanning for Wi-Fi networks, joining one, entering a password,
  reconnecting at boot, Wi-Fi speed, Bluetooth power on, scanning, pairing,
  connecting, Bluetooth audio and Bluetooth input were not run. The VM only
  proves that the system D-Bus, udev, NetworkManager and BlueZ start and
  answer: Ethernet comes up with DHCP and BlueZ answers with `No default
  controller available` instead of a D-Bus socket error.
- **A physical keyboard on real hardware or macOS.** The VM's
  `virtio-keyboard-pci` was driven through QEMU's QMP `send-key`, which
  exercises the guest kernel input stack, libinput, X and the Slint window
  focus. It does not prove every laptop keyboard controller works. UTM on
  macOS, a Mac keyboard and physical laptops were not available. Typing in
  Reel after a film was stopped early with `q` was exercised; typing after a
  film ended naturally was not.
- **UTM on macOS and real VM display scaling.** No macOS/UTM was available.
- **Firefox and uBlock Origin request blocking.** The image contains Void's
  `firefox` package for each architecture, the official signed uBlock Origin
  1.77.4 XPI from Mozilla Add-ons (SHA-256
  `5ffd52b863d5a02a639423e90252f7a7f8866c5599e360970f4d1f69dfc4b74a`), the
  enterprise policy file at both Linux locations and profile sideload. Real
  request blocking, cosmetic element removal, site exceptions, reload and
  new-tab checks, online/offline first start and per-site override persistence
  were **not** run here. Do not call this verified blocking yet.
- **Browser UI controls.** On the final x86_64 image in QEMU, Open Browser
  launched Firefox full screen above Reel on the local start page with the
  uBlock Origin button in the toolbar; typing in the address bar and loading
  `example.com` worked; opening `http://127.0.0.1:38123/return` in the address
  bar raised Reel (its Home view) while Firefox kept running; Browser →
  Raise Firefox raised Firefox again; and closing Firefox (Ctrl+Shift+W, then
  `Quit Firefox`) returned to Reel's Home view with the session still alive.
  Reel's `Return to Reel` button and the start page's `Back to Reel` button
  were not clicked separately (the same `/return` URL was opened directly).
  Browser pause/resume by process group, sending a new link to a running
  Firefox as a new tab, the sleep timer pause and group stop on close were not
  clicked through.
- **FMHY refresh online.** The bundled catalogue snapshot (16,879 entries,
  211 categories, revision `563c0ab55a6f5d6b3a21f15513c23e4d0c0a749d`) is
  included and offline search/parse tests pass. A live refresh from GitHub was
  not performed inside the image.
- **TMDB/Trakt/AniList metadata, sync, extensions and torrent streaming.** No
  API keys were available. These paths were not exercised on a booted image.
- **Screen readers.** Controls have accessible names and roles in Slint, but
  no screen reader was run. No screen-reader test is claimed.
- **Glass cost measurements.** The Slint project in this image uses the
  software renderer. `backdrop-blur` is set on glass panels and is active
  with Slint's Skia/GPU renderer, but the software renderer skips the blur
  pass and uses the layered tint, edge light, colour fringe and shadow
  material. CPU and memory with glass on/off were **not** measured on the
  image. No performance claim is made.
- **Audio, real video, hardware decoding, sleep timer, suspend and battery.**
  Film start and end were tested with a generated 16 s, 6-channel PCM WAV file
  named `.avi` (8.5 MB) on a second FAT disk: mpv played it to its end and
  Reel returned with `Stopped. Watch state saved on the stick.` Pressing `q`
  after 5 s also stopped it, returned to Reel with the same message, and
  typing `abc` into Reel's Library magnet field worked afterwards (so X input
  focus returned from mpv to Reel). Resume from a saved position was not
  exercised. No audio device, GPU or battery is emulated here, so audible
  sound, H.264/HEVC or other real video decoding, hardware video decode, the
  sleep timer, suspend and battery behaviour were not tested. `No battery` /
  `AC · no battery` is shown as designed.
- **Physical x86_64 laptops, ARM boards, Snapdragon X and Apple Silicon.**
- **QEMU on macOS.**

## QEMU smoke check

- **x86_64 (final `reel-x86_64.img`):** booted in QEMU/OVMF with KVM to Home; the
  serial log reached `reel: display 1280x800, starting player`. The status bar
  showed `Ethernet · Online`.
- **Film (x86_64 final image):** a second FAT disk held a generated 16 s,
  6-channel PCM WAV file named `Short Test.avi` (8.5 MB). Home listed
  `Short Test` under Recently Added. Clicking its play control opened mpv on a
  black audio-only screen with its busy indicator and sleep-timer OSD; after
  the file ended, Reel came back with `Stopped. Watch state saved on the
  stick.` In a second play, pressing `q` after 5 s stopped mpv and Reel came
  back with the same status; clicking Library and typing `abc` into the magnet
  field worked, so keyboard focus returned to Reel. The Reel session did not
  restart and the serial log was unchanged.
- **Browser (x86_64 final image):** Browser → Open Browser opened Firefox 162
  full screen (1280x800) above Reel, in front of Home, on
  `file:///usr/share/reel/browser/home.html`. The tab was `Reel Browser`, the
  toolbar had the uBlock Origin button (with a badge), and the Bookmarks
  toolbar had `Reel`. Ctrl+L typed `example.com`; Enter loaded the Example
  Domain page through QEMU user-mode networking. Ctrl+L then opening
  `http://127.0.0.1:38123/return` showed the `Back to Reel` bridge page and
  raised Reel (its Home view) while Firefox stayed running. Browser → Raise
  Firefox raised Firefox again, still on that bridge page. Reopening Firefox and
  closing it with Ctrl+Shift+W then `Quit Firefox` returned to Reel's Home
  view. The serial log did not show a session restart.
- **aarch64 (final `reel-aarch64.img`):** booted in QEMU `virt` with AAVMF pflash firmware under TCG. The
  serial log reached `reel: display 1280x800, starting player`, and Home was
  visible with `Ethernet · Online` in the status bar. Browser launch and film
  playback were not exercised on aarch64.
- QEMU on macOS and physical hardware were not tested.

## Manual checklist for a tester with UTM or hardware

1. Boot the image on a machine with a Wi-Fi adapter. Open System: the Wi-Fi
   list must show nearby networks after Scan; join one with the password. No
   `NetworkManager did not answer` message may appear. Reboot and check Reel
   rejoins the network.
2. On a machine with Bluetooth, open System and turn Bluetooth on. The toggle
   must not show `No default controller available` or a D-Bus socket error;
   scan, pair and connect a device. Check Bluetooth audio if a speaker or
   headset is available.
3. Plug in or use the built-in physical keyboard. On Home, click Library, click
   the magnet field, and type with the physical keyboard; letters, digits,
   Shift, Backspace and Space must land in the field and the on-screen keyboard
   must open. Play a film, stop it, and type again; focus must return to Reel.
4. System panel → Internet: with a working network, the probe must report
   `Internet reachable (HTTP 204)` (not `probe got no response`).
5. On UTM/macOS (Apple Silicon): boot `reel-aarch64.img` with Virtualize, UEFI,
   virtio disk and network; repeat steps 1–4 with the Mac's keyboard and any
   USB Wi-Fi/Bluetooth adapter passed through to the VM.
6. Library → magnet field: tap it; the OSK opens at the lower left and the
   field stays visible above it. Type, use `←`/`→` to move the caret, press
   Backspace and Hide. A physical keyboard must still work. Share password
   and WebDAV/S3 password fields must show dots, never clear text.
7. Sleep timer: set 1 minute in Settings or on the film screen (F8 cycles
   15/30/60/120 and F9 clears in the mpv player). Start a film; it must stop
   and save its position. Set it again and keep Firefox open; when the timer
   ends, Reel must come back to Browser mode with `Paused` and a Resume control.
8. Store: search `fmhy`, open a catalogue page in Firefox. Open a second
   catalogue link from Reel; it must appear as a new Firefox tab. Check
   `Back to Reel` returns without closing Firefox. Close Firefox or use
   Browser → Close Firefox; Reel must come back and no Firefox process may
   remain.
9. Firefox: check the uBlock Origin button is present, the dashboard shows
   active lists, and a test page with a blocked script/element loads correctly
   online and offline.
10. Accessibility: high contrast, reduced motion, reduced transparency and
    glass off in Settings; confirm readable boundaries, no motion and the saved
    values after reboot.
