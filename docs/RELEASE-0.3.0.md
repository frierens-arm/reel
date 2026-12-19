# Reel 0.3.0: pointer, browser mode and FMHY

Release page: <https://github.com/frierens-arm/reel/releases/tag/v0.3.0>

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
`https://github.com/frierens-arm/reel/releases/download/v0.3.0/<file>`.

## Flash and boot

```sh
sudo dist/reel-flasher --device /dev/sdX
# or
sudo dd if=dist/reel-x86_64.img of=/dev/sdX bs=16M status=progress conv=fsync
```

The boot loader is unsigned. Turn Secure Boot off or sign the image with your
own key.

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
  at `release/v0.3.0/SHA256SUMS`.

## Honest test status

See [TESTING.md](TESTING.md) for the full list of what was checked and what
could only be checked on the build host. In short:

- `cargo test --release --workspace` passed: 58 tests in `reel` and 17 in
  `reel-flasher`.
- Both images were verified for GPT layout, EFI boot files, kernel
  architecture, squashfs contents (Firefox, policies, pinned uBlock Origin XPI,
  FMHY catalogue, cursor themes, mpv controls, Reel binary) and checksums.
- `reel-x86_64.img` booted to Home in QEMU/OVMF with KVM. Store, Settings, the
  Remote strip and the System panel were opened with mouse clicks. The Store
  header caption is slightly clipped at 1280x800; the same notice is readable
  inside the FMHY card.
- `reel-aarch64.img` was not booted here. Real UTM/macOS, physical hardware,
  Firefox uBlock Origin request blocking, on-screen keyboard typing, screen
  readers and glass cost measurements were not available here.
