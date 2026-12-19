# Reel 0.3.1: 0.3.0 fixes and updated images

Release page: <https://github.com/frierens-arm/reel/releases/tag/v0.3.1>

This release keeps the 0.3.0 feature set and fixes problems found in review.
The 0.3.0 release and its files are left unchanged.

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
`https://github.com/frierens-arm/reel/releases/download/v0.3.1/<file>`.

## Flash and boot

```sh
sudo dist/reel-flasher --device /dev/sdX
# or
sudo dd if=dist/reel-x86_64.img of=/dev/sdX bs=16M status=progress conv=fsync
```

The boot loader is unsigned. Turn Secure Boot off or sign the image with your
own key.

## Fixes since 0.3.0

- Browser links sent while Firefox is already open now open in a new tab.
  Firefox starts without `--no-remote` so new-tab requests reach the running
  profile.
- Closing Firefox stops its whole process group, not only the leader process.
- When the sleep timer pauses Firefox, Reel comes back to the Browser view so
  the Resume control is visible; the paused page is kept.
- WireGuard start and stop share a profile link in `/etc/wireguard`, so Stop
  can find the profile and remove the tunnel.
- The on-screen keyboard has `←`/`→` caret keys and sits at the lower left so
  right-side fields stay visible.
- The clipped extra Store header caption was removed; the curated-list notice
  stays inside the FMHY card.
- Wording in the Store, Browser view and README now matches the build: Remote
  keys go to the focused text field, opened catalogue pages are recorded in
  local history, and extension entries are settings entries.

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

- `reel-x86_64.img` is 661 MB; `reel-aarch64.img` is 819 MB.
- SHA-256 checksums are attached as `reel-x86_64.img.sha256`,
  `reel-aarch64.img.sha256` and `SHA256SUMS`, and committed in the repository
  at `release/v0.3.1/SHA256SUMS`.

## Honest test status

See [TESTING.md](TESTING.md) for the full list of what was checked and what
could only be checked on the build host. In short:

- `cargo test --release --workspace` passed: 58 tests in `reel` and 17 in
  `reel-flasher`.
- Both images were verified for GPT layout, EFI boot files, kernel
  architecture, squashfs contents (Firefox, policies, pinned uBlock Origin XPI,
  FMHY catalogue, cursor themes, mpv controls, Reel 0.3.1 binary) and
  checksums.
- `reel-x86_64.img` booted to Home in QEMU/OVMF with KVM. Home, Store,
  Library, the on-screen keyboard and the System panel were opened with mouse
  clicks on the final image. On-screen keyboard typing, Shift, the `←` caret
  key and Backspace were exercised (`a`, Shift+`d`, `←`, `f`, Backspace gave
  `aD`). Hide was checked in an earlier build of the same handler; the Remote
  strip was opened in an earlier build of the same UI. The Store header caption
  is gone. With the keyboard open the System panel stayed visible on the right,
  but the left edge of the wide Wi-Fi password input sat behind the keyboard.
- `reel-aarch64.img` was not booted here. Real UTM/macOS, physical hardware,
  Firefox new-tab forwarding, sleep-timer browser resume, WireGuard tunnel
  start/stop, uBlock Origin request blocking, OSK password masking, remote
  button actions, screen readers and glass cost measurements were not
  available here.
