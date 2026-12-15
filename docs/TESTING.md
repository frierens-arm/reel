# Testing

Reel is tested in virtual machines. Real hardware is not available to this
project yet. This page says exactly what was run, on which setup, and what is
still unproven.

## Automated

```sh
cargo test
```

Unit tests cover:

- file-name parsing (`S01E02`, `1x02`, absolute anime numbers),
- watch-state merge and resume ordering,
- settings round-trip and secret redaction in reports,
- AniSkip interval parsing,
- share name and URL handling, WebDAV/S3 SigV4, torrent range/bitfield logic,
- extension ids, index parsing and archive traversal rejection,
- flasher argument and image selection logic.

## VM matrix

| Test | Environment | Result |
|---|---|---|
| x86_64 image boots to the player | QEMU 8.2, OVMF, KVM, 2 vCPU, 2 GB RAM, virtio disk, `-vga std` | **Pass.** Reached Home. GPU reported “not found”, so the UI used the software renderer. |
| x86_64 Compatibility boot | same, entry with `reel.compat=1` | **Pass.** The session logged “Compatibility mode: software decoding” and started the player. |
| x86_64 plays a video with software decoding | attach a test file on a second disk | **Not run.** No test media was attached. |
| arm64 image boots to the player | QEMU 8.2, AAVMF, TCG, 2 vCPU, 2 GB RAM, virtio disk, VGA | **Pass.** Reached Home. Software rendering. |
| arm64 Compatibility boot | same | **Not run** as a separate boot; the same session script and entry are in the image. |
| Combined `reel-usb.img` boots on x86_64 | QEMU 8.2 + OVMF | **See the note below.** |
| Apple Silicon VM | UTM / Parallels / VMware Fusion, or QEMU/HVF via `tools/vm.sh` | **Not tested** (no Mac). The macOS code path exists but was not run here. |
| Snapdragon X laptop | physical | **Not tested.** Check Secure Boot and USB boot in the firmware first. |
| AMD laptop with the original Mio failure | physical | **Not tested.** The read-write render-node probe is in `compat.rs`; the fallback is tested in a VM. |
| ARM boards and SBCs | physical | **Not tested.** |
| Secure Boot | physical | **Not supported** (unsigned loader). |

### The actual runs

```text
Date:     2026-12-13
Host:     Linux x86_64, no root, QEMU 8.2 (Ubuntu build), OVMF/AAVMF 2024.02
x86_64:   PASS  QEMU/OVMF/KVM, boots to Home, normal mode, software decode
arm64:    PASS  QEMU/AAVMF/TCG, boots to Home, normal mode, software decode
compat:   PASS  x86_64 with reel.compat=1; session selected software decode
USB:      PASS  dist/reel-usb.img on x86_64 QEMU/OVMF
size:     563 MB x86_64, 729 MB arm64, 1.2 GB combined USB
boot:     x86_64 QEMU reaches the player in about 40-90 s with xz;
          arm64 TCG needs about 2 min. These are not hardware numbers.
```

The screenshots are [x86_64 Home](screenshot-x86-home.png) and
[arm64 Home](screenshot-arm-home.png). Both were taken by `tools/vm.sh` after
the session logged `starting player`.

### What the tests prove

- The GPT/FAT layout, systemd-boot entries, kernel, initramfs, squashfs,
  overlay, runit service, Xorg, and the Slint UI all work together.
- The state folder is a separate writable vfat mount at `/reel`; the boot log
  shows the mount and the session writes there.
- Compatibility mode passes `reel.compat=1` through the initramfs and the
  session switches to software decoding.

### What the tests do not prove

- Playback. No video or audio file was attached to the VM.
- GPU decoding, HDMI audio, Wi-Fi, Bluetooth, gamepads, touch, SMB/NFS/SFTP/
  FTP/WebDAV, torrent streaming and WireGuard.
- Boot time on real hardware. The 8 s laptop and 15 s ARM board targets are
  goals, not measurements.
- The 400 MB image target. The current images are above it; see below.
- Apple Silicon virtual machines and Snapdragon X firmware behaviour.
- The macOS branch of `tools/vm.sh` (Homebrew QEMU and firmware, HVF).
- Secure Boot. The loader is unsigned.

## Size

| Image | Size (decimal) | Target | Status |
|---|---|---|---|
| `reel-x86_64.img` | 563 MB | under 400 MB | Over target |
| `reel-aarch64.img` | 729 MB | under 400 MB | Over target |
| `reel-usb.img` | 1.2 GB | both images on one stick | Expected to be the sum |

The images use xz-compressed squashfs. The largest remaining parts are the
Mesa/LLVM graphics stack (needed for the normal `vo=gpu` path and AMD VA-API),
the kernel modules, and firmware for AMD, Qualcomm, Intel Wi-Fi and Ethernet.
Removing LLVM and Mesa would save about 150-200 MB, but would break normal GPU
playback; the project keeps the working driver stack and records the miss.
The boot menu timeout is 2 s.

## Manual test: playback

1. Prepare a short video (any H.264/H.265 file you own).
2. Put it on a second raw disk and attach it to QEMU, or copy it onto the FAT
   partition under a folder such as `media/` before flashing. Reel mounts the
   stick at `/reel`; media there is not scanned by default. Attach a second disk
   instead, which Reel mounts read-only under `/media/disks`.
3. In Reel → Library, press Refresh, then Play.
4. The Reel window hides and mpv shows the video.
5. Press `q` in mpv, or wait for the end. Reel returns.
6. `reel-state/watch.json` on the stick has the position.

## Manual test: extensions

1. Settings → Store, turn on **Intro database** and **Next up**.
2. Play an anime episode with a MyAnimeList match. AniSkip intervals are
   applied by the bundled mpv Lua script.
3. Turn the community index URL on only if you trust the index. Extensions run
   as separate processes with a 10 s timeout and no settings.

## Manual test: status menu, Wi-Fi and Bluetooth

1. Click the status chip at the top right of the header. It shows the time,
   battery, Wi-Fi, Bluetooth, CPU and memory.
2. Turn Wi-Fi on, press **Scan**, pick your network, type the password and
   press **Connect**. The line above the list shows the result.
3. The address row shows the new IPv4 address. Open Library and press
   **Refresh** to see files from a network share.
4. Reboot. Reel joins the saved network without a click. **Forget** in the
   status menu removes it again.
5. Bluetooth: turn it on, press **Scan for devices**, then **Pair** on a
   headset. **Connect** and **Disconnect** work on paired devices.
6. Save a bug report: the Wi-Fi password is replaced by `set (hidden)`.
   `reel-state/logs/` and `reel-state/reports/` hold the rest; there is no
   shell on the image to run `nmcli` or `bluetoothctl` yourself.

## Manual test: compatibility fallback

1. Boot normally and kill the player three times before it runs 20 seconds
   (for example `pkill reel` over the serial console).
2. The next start shows the Compatibility line and uses software decoding.
3. `reel-state/failures` contains `3` and `last-failure` contains the reason.
4. Settings → Save bug report writes a redacted report under
   `reel-state/reports/`.

## Boot time measurement

The serial log has monotonic kernel timestamps only up to userspace. For a fair
measurement:

```sh
tools/vm.sh x86_64
grep -E 'reel: (session start|display .*starting player)' dist/vm-x86_64/serial.log
```

On a physical laptop, use a stopwatch from power-on to the library. The target
is 8 seconds on a modern x86_64 laptop and 15 seconds on a small ARM board.
