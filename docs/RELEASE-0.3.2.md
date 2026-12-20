# Reel 0.3.2: Wi-Fi, Bluetooth, keyboard and HTTPS fixes

Release page: <https://github.com/frierens-arm/reel/releases/tag/v0.3.2>

This release keeps the 0.3.1 feature set and fixes why Wi-Fi and Bluetooth
failed at boot and why a physical keyboard did not type into Reel. The 0.3.1
release and its files are left unchanged.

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
`https://github.com/frierens-arm/reel/releases/download/v0.3.2/<file>`.

## Flash and boot

```sh
sudo dist/reel-flasher --device /dev/sdX
# or
sudo dd if=dist/reel-x86_64.img of=/dev/sdX bs=16M status=progress conv=fsync
```

The boot loader is unsigned. Turn Secure Boot off or sign the image with your
own key.

## Fixes since 0.3.1

- **D-Bus, udev, NetworkManager and BlueZ start at boot.** The image now
  creates the `dbus` user and group (uid/gid 22), the `bluetooth` group,
  `/var/empty`, `/var/lib/NetworkManager`, `/var/lib/bluetooth` and the
  NetworkManager system-connections/dispatcher/VPN folders, enables the
  `dbus`, `udevd`, `bluetoothd` and `NetworkManager` runit services, and makes
  `/usr/libexec/dbus-daemon-launch-helper` setuid root. bluez no longer
  reports `failed to connect to socket /run/dbus/system_bus_socket: No such
  file or directory`; with no adapter it reports `No default controller
  available`. NetworkManager no longer reports `NetworkManager did not
  answer`; Ethernet comes up with DHCP and the Wi-Fi device and connect path
  runs through NetworkManager and wpa_supplicant.
- **Wi-Fi and Bluetooth firmware kept.** The image keeps the Intel
  (`iwlwifi`, `ibt*`), MediaTek (MT7921/MT7922/MT7925/MT7927), Marvell Avastar
  (`mrvl`, used by `mwifiex`/`btmrvl`) and Broadcom firmware together with the
  top-level Wi-Fi firmware; only switch and server NIC firmware is dropped.
  The build stops if a client firmware family or the CA bundle is missing.
  Reel also clears a soft rfkill block at boot.
- **A physical keyboard works in the Reel window.** X ran without a window
  manager, so the Reel window never got input focus and winit dropped every
  key. The session now focuses the Reel window when it maps, and Reel retries
  the focus in the background whenever the window is shown again after a film
  or Firefox. Tap a text field to focus it; the on-screen keyboard opens and
  physical keys type into the same field.
- **HTTPS certificates are installed.** The image has the `ca-certificates`
  Mozilla roots, but the package INSTALL script does not run in a rootless
  unpack, so `/etc/ssl/certs/ca-certificates.crt` was missing. curl and other
  HTTPS clients failed certificate verification and the internet probe said
  `probe got no response`. The build now creates the bundle with 113 roots;
  the System panel shows `Internet reachable (HTTP 204)` in QEMU.
- `/etc/reel-version` records the version again (the version was read from
  the wrong `Cargo.toml`).
- `tools/vm.sh` finds the QEMU VGA ROMs on a host whose tools were downloaded
  without root.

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
  at `release/v0.3.2/SHA256SUMS`.
- Both images contain `REEL_VERSION=0.3.2`, the `dbus` account (uid 22), the
  setuid D-Bus launch helper, the `dbus`/`udevd`/`bluetoothd`/`NetworkManager`
  service links, the `dbus` policies, the input udev rules,
  `/etc/ssl/certs/ca-certificates.crt` and the Intel/MediaTek firmware.

## Honest test status

See [TESTING.md](TESTING.md) for the full list of what was checked and what
could only be checked on the build host. In short:

- `cargo test --release --workspace` passed: 58 tests in `reel`, 17 in
  `reel-flasher`; `ext_host` has 0 unit tests.
- Both images were verified for GPT layout, EFI boot files, kernel, rootfs
  contents and checksums.
- `reel-x86_64.img` booted to Home in QEMU/OVMF with KVM in about 11–13 s to
  the player. The boot screen showed `v0.3.2 · x86_64`. The System panel showed
  `eth0 (Ethernet) · connected`, `10.0.2.15/24`,
  `DHCP (automatic) · gateway 10.0.2.2 · DNS 10.0.2.3`,
  `Internet reachable (HTTP 204)`, the Wi-Fi toggle on, and
  `Bluetooth: No default controller available` after pressing the Bluetooth
  toggle. Physical-key typing through QEMU's virtio keyboard typed
  `v0.3.2 ok` into the Library magnet field.
- `reel-aarch64.img` booted to Home in QEMU with AAVMF firmware under TCG.
- Real Wi-Fi scanning, joining a network and entering a Wi-Fi password; real
  Bluetooth power, scan, pairing, connecting and audio; a physical laptop
  keyboard on real hardware; macOS/UTM; audio output; hardware video decode;
  and focus return after a film ends were not tested here. Do not treat those
  as verified.
