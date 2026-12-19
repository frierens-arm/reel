# Testing and test status

This file says what was checked, how, and what is still unverified. The
0.3.1 build host is a Linux container with 2 vCPUs, 3.8 GB RAM and no physical
display. QEMU x86_64 ran with KVM. There was no Mac/UTM, no Firefox session
and no screen reader. The limits below are real limits of that machine.

## Automated checks run on the build host

| Check | Result |
|---|---|
| `cargo test --release --workspace` | Passed: 58 tests in `reel`, 17 in `reel-flasher`; the `ext_host` binary has 0 unit tests. Covers settings round trip and old-file defaults, network facts and battery text, WireGuard profile parsing, FMHY catalogue parsing/assemble/offline search/hand-off actions, browser policy text and pinned XPI checksum, pointer sizes, sleep timer status, watch-state merge and SigV4. |
| Slint UI compile | Passed. `app.slint` compiles with the custom mouse cursor feature and the new Browser, Store, Settings, OSK, remote and status bar views. |
| Shell syntax | `sh -n` passed for `build.sh`, `image/build.sh` and `reel-session`. |
| Release build | `cargo build --release` for x86_64 and aarch64, then `image/build.sh` for both architectures. See the build log summary below. |
| Image structure | Verified with `file`, `sfdisk`, `mcopy`, `sha256sum` and a FAT listing: GPT, EFI System Partition, BOOTX64.EFI / BOOTAA64.EFI, kernels of the expected architecture, initramfs, squashfs, browser assets and policy file present. |
| Image checksums | Re-computed from the finished files and compared with the published `.sha256` files. |

## What was not tested here (and must not be claimed)

- **UTM on macOS and real VM display scaling.** No macOS/UTM was available.
  QEMU with the downloaded UEFI firmware was the only VM check (see below).
- **Pointer on the actual image.** On the x86_64 QEMU image, a screenshot of
  Home showed the coloured pointer at the pointer position, and after mouse
  clicks the pointer was drawn on the Store and Settings tabs. Pointer sizes,
  high contrast, the boot screen, text fields, video and Firefox were not
  exercised on a running image.
- **On-screen keyboard and remote on the actual image.** On the x86_64 QEMU
  image, tapping the Library magnet field opened the docked keyboard at the
  lower left. Taps on `a`, `Shift`, `d`, `←`, `f` and `Backspace` produced
  `aD`: typing, Shift, caret movement and Backspace worked. `Hide` closed the
  keyboard in the earlier test build of the same handler. Keys are dispatched
  as Slint key events straight to the focused text field (no `xdotool` or X
  focus dependency). Password masking, other special keys and switching fields
  were not exercised. The Remote strip was opened on the x86_64 QEMU image and
  showed Up, Down, Left, Right, Select, Back, Backspace, Close and Hide
  remote; its buttons send keys to the focused text field only, and
  arrow-key focus movement between buttons is not implemented.
- **Firefox and uBlock Origin request blocking.** The image contains Void's
  `firefox` package for each architecture, the official signed uBlock Origin
  1.77.4 XPI from Mozilla Add-ons (SHA-256
  `5ffd52b863d5a02a639423e90252f7a7f8866c5599e360970f4d1f69dfc4b74a`), the
  enterprise policy file at both Linux locations and profile sideload. The XPI
  contains the official offline lists (uBlock filters, Badware risks, Privacy,
  Quick fixes, Unbreak, EasyList, EasyPrivacy and URL Haus). Real request
  blocking, cosmetic element removal, a site that needs an exception, reload
  and new-tab checks, online/offline first start, and per-site override
  persistence were **not** run here. Do not call this verified blocking yet.
- **Browser UI controls.** Back/forward/reload/address bar are Firefox's own
  toolbar. Reel adds the separate Browser view, the `Back to Reel` bookmark
  and toolbar entry, the loopback return bridge on `127.0.0.1:38123`, automatic
  return when Firefox exits, browser pause/resume by process group, sending a
  new link to a running Firefox as a new tab, and group stop on close. These
  were not clicked through on a running image; in particular, the new-tab
  forwarding and the sleep-timer return to Browser mode were not tested on a
  booted image.
- **FMHY refresh online.** The bundled catalogue snapshot (16,879 entries,
  211 categories, revision `563c0ab55a6f5d6b3a21f15513c23e4d0c0a749d`) is
  included and offline search/parse tests pass. A live refresh from GitHub was
  not performed inside the image. The refresh path writes atomically and keeps
  the old working copy on failure. Favourites and custom-link storage functions
  exist but have no screen controls; only opened-page history is recorded.
- **Screen readers.** Controls have accessible names and roles in Slint, but no
  screen reader was run. No screen-reader test is claimed.
- **Glass cost measurements.** The Slint project in this image uses the
  software renderer. `backdrop-blur` is set on glass panels and is active with
  Slint's Skia/GPU renderer, but the software renderer skips the blur pass and
  uses the layered tint, edge light, colour fringe and shadow material. CPU
  and memory with glass on/off, and blocked/unblocked pages, were **not**
  measured on the image. No performance claim is made.
- **Battery, Wi-Fi, Ethernet, Bluetooth, WireGuard tunnels, audio and hardware
  decoding.** No battery is invented: without a battery Reel reports `No
  battery` or `AC · no battery`. Hardware paths were not available in this
  build container. The session script no longer starts WireGuard from a
  present profile; a profile alone never enables a tunnel.
- **Physical x86_64 laptops, ARM boards, Snapdragon X and Apple Silicon.**

## QEMU smoke check

- **x86_64:** the final `reel-x86_64.img` booted in QEMU/OVMF with KVM to
  Home. The screenshot showed the coloured pointer, the header, Home with no
  library files on this machine, and the status bar with `Ethernet · No
  connection`, `No battery`, CPU/RAM and the clock. Mouse clicks sent through
  QEMU QMP opened Store (FMHY catalogue loaded from the bundled snapshot,
  16,879 entries; status `Offline search ready. 0 history items.`), Library
  with its on-screen keyboard, and the System panel with separate Interface,
  Address, DHCP/IP, Internet, Last probe and WireGuard rows. On the Library
  screen the keyboard typed `a`, `Shift`+`d`, moved the caret left with `←`,
  typed `f` and removed it with `Backspace`, leaving `aD`. The clipped extra
  Store header caption is gone; the curated-list and not-a-safety-proof notice
  remains inside the FMHY card. With the keyboard open, the System panel was
  still open on the right and its rows and Connect button were visible; the
  left edge of the wide Wi-Fi password input sits behind the keyboard, so that
  field still needs a tap on its visible part or a physical keyboard. The
  Remote strip was opened in an earlier build of the same UI and showed its
  nine controls.
- **aarch64:** the image was built and its structure and checksum verified,
  but it was not booted here.
- QEMU on macOS and physical hardware were not tested.

## Manual checklist for a tester with UTM or hardware

1. Boot the image. The coloured pointer must be visible at once on the boot
   screen and stay at its position. Pressing a key or clicking skips boot.
2. Home: pointer at 24 px on dark panels and bright thumbnails. Settings →
   Pointer: change size and high contrast; check both previews; reboot and check
   the choice was kept.
3. Library → magnet field: tap it; the OSK opens at the lower left and the
   field stays visible above it. Type, use `←`/`→` to move the caret, press
   Backspace and Hide. Also open System → Wi-Fi password: the panel on the
   right stays beside the keyboard, but tapping the left edge of a wide input
   that sits behind it may need a tap on the visible part. A physical keyboard
   must still work. Share password and WebDAV/S3 password fields must show
   dots, never clear text.
4. System status bar: click System. Check interface, address, DHCP/IP, Internet
   result and last probe time are separate, and that no battery shows
   `No battery`/`AC`. Pull Wi-Fi/Ethernet and check the offline state and
   last-measured time.
5. Sleep timer: set 1 minute in Settings or on the film screen (F8 cycles
   15/30/60/120 and F9 clears in the mpv player). Start a film; it must stop
   and save its position. Set it again and keep Firefox open; when the timer
   ends, Reel must come back to Browser mode with `Paused` and a Resume control,
   and Firefox must resume with its page kept.
6. Store: search `fmhy`, see catalogue vs playable labels, open a catalogue
   page in Firefox. Open a second catalogue link from Reel; it must appear as a
   new Firefox tab. Check `Back to Reel` returns without closing Firefox.
   Close Firefox or use Browser → Close Firefox; Reel must come back and no
   Firefox process may remain.
7. Firefox: check the uBlock Origin button is present, the dashboard shows
   active lists, and a test page with a blocked script/element loads correctly
   online and offline. Remove a per-site override and confirm protection
   returns.
8. Accessibility: high contrast, reduced motion, reduced transparency and glass
   off in Settings; confirm readable boundaries, no motion and the saved
   values after reboot.
