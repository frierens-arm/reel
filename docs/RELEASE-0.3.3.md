# Reel 0.3.3: browser launch and film playback fixes

Release page: <https://github.com/frierens-arm/reel/releases/tag/v0.3.3>

This release keeps the 0.3.2 feature set and fixes the browser crash and the
film playback path that was found while testing it. The 0.3.2 release and its
files are left unchanged.

## Files

| File | Purpose |
|---|---|
| `reel-x86_64.img` | UEFI boot image for x86_64 PCs and laptops |
| `reel-aarch64.img` | UEFI boot image for arm64 machines and UTM/AAVMF VMs |
| `reel-x86_64.img.sha256` | SHA-256 checksum for the x86_64 image |
| `reel-aarch64.img.sha256` | SHA-256 checksum for the arm64 image |
| `SHA256SUMS` | Both checksums in one file |

The download script in the repository fetches the right image and verifies it:

```sh
tools/download-images.sh            # host architecture
tools/download-images.sh both       # both images
```

Or fetch a file by hand from
`https://github.com/frierens-arm/reel/releases/download/v0.3.3/<file>`.

## Flash and boot

```sh
sudo dist/reel-flasher --device /dev/sdX
# or
sudo dd if=dist/reel-x86_64.img of=/dev/sdX bs=16M status=progress conv=fsync
```

The boot loader is unsigned. Turn Secure Boot off or sign the image with your
own key.

## Fixes since 0.3.2

- **Opening the browser no longer ends the Reel session.** Reel hid its own
  window before starting Firefox. The only Slint window holds the event loop
  keepalive, so hiding it ended `ui.run()` with `Ok(())`: the Reel player
  exited with code 0, `reel-session` stopped X (which closed Firefox) and the
  session started Reel again. Starting a film hid the window in the same way.
  Reel now keeps its window mapped, opens Firefox above it at full display
  size and gives it X input focus. In QEMU, Firefox 162 opened the Reel start
  page at 1280x800 with its toolbar and the uBlock Origin button, typing
  `example.com` in the address bar and loading it worked, the
  `http://127.0.0.1:38123/return` bridge raised Reel (its Home view) while
  Firefox stayed open, Browser → Raise Firefox raised Firefox again, and
  closing Firefox returned to Reel's Home view with the session still alive.
- **Firefox opens the local start page.** The default target was `about:home`
  (Firefox's own New Tab) instead of `file:///usr/share/reel/browser/home.html`.
  The local page with FMHY links, DuckDuckGo search and Back to Reel now
  opens at launch.
- **Film playback starts and ends.** Reel's mpv control was broken against
  mpv 0.42.0 in several places:
  - `--input-ipc-server PATH` (two arguments) is rejected; Reel now passes one
    `--input-ipc-server=PATH` argument.
  - `--no-input-default-bindings=no` is a fatal option error; it is now
    `--input-default-bindings=yes`.
  - The control socket was created in the FAT state folder on the stick,
    where Unix sockets cannot exist. It now lives in `/run/reel` (tmpfs).
  - Commands were sent as bare JSON arrays, which mpv treats as plain input
    commands and splits at spaces; they are now sent as
    `{"command": [...]}` objects.
  - Reel never sent `observe_property`, so time, duration, pause, title,
    chapters and EOF stayed at their defaults.
  - `loadfile` was sent with an empty options string, which mpv rejects.
  - `reel-skip.lua` used `end` (a Lua keyword) as a field name and failed to
    parse; it now uses `skip["end"]`.
  - After end of file, mpv clears `eof-reached`, so the playback loop missed
    it. Reel now handles the `end-file` event with `reason: "eof"`.
  - The new mpv window did not get X input focus: the image has no window
    manager and Reel stays mapped behind it. Reel now focuses the mpv window
    with `xdotool` when a film starts, so `q`, `Esc`, arrows and `F8`/`F9`
    reach the player.
  In QEMU, a generated 16 s test clip started in mpv and ended on its own;
  Reel came back with `Stopped. Watch state saved on the stick.` Pressing `q`
  after 5 s also stopped the film and returned to Reel; typing in Reel worked
  again after that.

## What is in this release

- Coloured pointer at the current position from boot, with 24/32/40/48 px
  sizes, high-contrast variant and a saved preview in Settings.
- On-screen keyboard for editable fields, masked passwords, remote helper
  controls, Back/Close/Backspace and a persistent compact status bar.
- Separate network facts (interface, address, DHCP, reachability result and
  time, WireGuard state) and a sleep timer for films and browser mode.
- Firefox browser mode with the real signed uBlock Origin 1.77.4 extension
  pinned in the image, plus an FMHY catalogue in the extension store with
  offline search and explicit refresh.
- Reading and glass choices: reduced motion, reduced transparency, high
  contrast, glass quality and a non-glass fallback, saved on the stick.
- Existing features kept: read-only media library, native mpv playback,
  watch state, RAM-only torrent streaming and Compatibility mode.

## Build files and checksums

- `reel-x86_64.img` is 797 MB; `reel-aarch64.img` is 957 MB.
- SHA-256 checksums are attached as `reel-x86_64.img.sha256`,
  `reel-aarch64.img.sha256` and `SHA256SUMS`, and committed in the repository
  at `release/v0.3.3/SHA256SUMS`.
- Both images contain `REEL_VERSION=0.3.3`, `/etc/reel-version` with 0.3.3, the
  Reel 0.3.3 player and the fixed mpv scripts. The 0.3.2 system fixes (D-Bus,
  NetworkManager, BlueZ, udev, certificate bundle, firmware, input focus) are
  unchanged and still present.

## Honest test status

See [TESTING.md](TESTING.md) for the full list of what was checked and what
could only be checked on the build host. In short:

- `cargo test --release --workspace` passed: 60 tests in `reel`, 17 in
  `reel-flasher`; `ext_host` has 0 unit tests.
- Both images were verified for GPT layout, EFI boot files, kernel, rootfs
  contents and checksums.
- `reel-x86_64.img` booted to Home in QEMU/OVMF with KVM. Browser launch, the
  start page, loading `example.com`, the Back to Reel bridge, Raise Firefox
  and closing Firefox (return to Reel) were checked on this image. A test film
  on a second FAT disk played to its end and was also stopped early with `q`;
  typing in Reel worked after the early stop.
- `reel-aarch64.img` booted to Home in QEMU with AAVMF firmware under TCG
  (browser launch and playback were not exercised on aarch64).
- Not tested here: real Wi-Fi/Bluetooth radios, physical laptop keyboard,
  macOS/UTM, audible audio output, real video files (the test clip was an
  audio-only WAV named `.avi`), hardware video decode, uBlock Origin request
  blocking on real sites, new-tab forwarding, resume from a saved position,
  browser pause/resume, sleep timer, TMDB/Trakt/AniList, torrent streaming and
  screen readers. Do not treat those as verified.
