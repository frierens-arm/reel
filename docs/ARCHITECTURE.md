# Architecture

Reel is one player on one small Linux system. Everything else exists to get
either the player or a file to it.

## Boot chain

```
UEFI firmware
  └─ systemd-boot (unsigned EFI application, Linux EFI partition)
       ├─ Reel                 kernel + initramfs
       └─ Reel (Compatibility) same kernel + reel.compat=1
            └─ initramfs (busybox-static, gzip)
                 ├─ find FAT partition with label REEL
                 ├─ loop-mount /reel/<arch>/rootfs.squashfs read-only
                 ├─ overlay tmpfs over it
                 ├─ switch_root
                 └─ runit
                      ├─ udev, dbus, NetworkManager, bluetoothd
                      └─ reel service
                           └─ reel-session
                                ├─ mount disks read-only
                                ├─ mount the stick at /reel
                                ├─ PulseAudio (system mode)
                                ├─ Xorg (modesetting, or compat: no glamor)
                                └─ /usr/bin/reel
                                     └─ mpv child process (video)
```

There is no systemd, no login manager and no desktop environment. The root
filesystem is read-only. `/reel` is the only writable disk location, and it is
the stick's own FAT partition.

## Image layout

One GPT disk, one EFI System Partition (FAT32, label `REEL`):

```
/EFI/BOOT/BOOTX64.EFI        systemd-boot (x86_64 image)
/EFI/BOOT/BOOTAA64.EFI       systemd-boot (arm64 image)
/EFI/systemd/                same binaries, firmware fallback
/loader/loader.conf          default entry and timeout
/loader/entries/             Reel, Reel (Compatibility), arm64 boards
/reel/x86_64/vmlinuz         kernel
/reel/x86_64/initramfs.img   busybox initramfs
/reel/x86_64/rootfs.squashfs Void root, read-only
/reel/aarch64/...            same for arm64 (combined stick)
/reel/dtbs/                  device trees for ARM boards
/reel/reel-state/            watch state, settings, logs, reports
```

The combined image (`reel-usb.img`) contains both `/reel/<arch>` payloads and
both EFI boot files. Firmware picks the file that matches the machine.

Approximate sizes: squashfs is the big part. The kernel, initramfs and
firmware dominate the rest. The build prints the final size and warns above
400 MB.

## Why a custom initramfs

The initramfs only needs to mount a FAT partition and a squashfs. A custom one
is smaller and faster than dracut, and it is the same on both architectures.
It contains:

- busybox-static (from the Void package),
- the loop, squashfs, overlay, vfat, USB, ATA, NVMe, virtio and MMC modules,
- `init`, which waits up to 20 s for the stick, mounts the lower filesystem,
  creates a 1 GiB tmpfs overlay and switches root.

## The player

`app/reel` is a Rust binary with three modes:

- normal UI (Slint, software renderer),
- `--check`, which prints the GPU probe as JSON and exits,
- `--compat-plan`, which prints the boot Compatibility decision for the
  session script as `compat=`, `source=` and `reason=` lines.

mpv is a child process. The UI talks to it over its JSON IPC socket. That
isolation is deliberate: if mpv crashes, the UI stays alive and shows the
error; if the UI crashes, the session restarts it. Video decoding and GPU
drivers live entirely in mpv.

The UI never uses OpenGL. Slint's software renderer draws into the X window.
This is what makes Compatibility mode able to show a working interface even
when glamor or VA-API is broken.

Watch state is written every 5 seconds during playback, at stop, and on
`eof`. A merge compares `updated` timestamps, so pulling a remote copy cannot
roll back a newer local position.

## GPU probe and Compatibility mode

`compat.rs` opens `/dev/dri/renderD*` with `O_RDWR` and issues
`DRM_IOCTL_VERSION`. The open mode is the fix for the AMD failure:

```
amdgpu: amdgpu_bo_cpu_map failed. (-13)
radeonsi: can't create radeon_winsys_ctx
radeonsi: Failed to create a context.
```

VA-API needs a read-write render node. The old probe opened it read-only, so the
failure happened before decoding. Reel also records the vendor, driver, node,
kernel and exact failure in `reel-state/logs/gpu.log`.

Hardware decoding is enabled only when the probe succeeds and the architecture
is x86_64. On ARM it stays off by design until a driver is validated.

An AMD GPU (PCI vendor `1002`) with the `amdgpu` or `radeon` driver needs the
radeonsi workaround, so Reel turns Compatibility mode on by itself. The
session calls `reel --compat-plan` before X starts and gets the mode, source
and reason from the same logic the player uses. Settings → Compatibility mode
is Auto, On or Off; manual On and Off win over automatic detection. The boot
menu's Compatibility entry forces it for that boot.

A recorded failure (exit code != 0, or a run shorter than 20 seconds) makes the
session start the player with `REEL_FORCE_COMPAT=1` and the saved reason; at
three failures it shows that reason in the UI. The active mode and its source
are shown in the status bar, in Settings and on the boot screen.

## Extensions

The app has a store, but extensions are not linked into it. Each extension is a
folder with `extension.json` and an executable provider. `reel-ext-host` runs
the provider in a separate process:

- environment cleared, `HOME` and cwd set to the extension folder,
- one JSON request on stdin, one JSON reply on stdout,
- 10 second timeout in the parent, killed after that,
- no API keys, no state directory and no shared memory,
- install checks a SHA-256 and refuses archive traversal.

This is process isolation, not a security sandbox. Only install extensions you
trust. Reel ships two curated extensions and no content source.

## Settings and secrets

`reel-state/settings.json` holds user settings and optional API keys. It lives
on the stick, never in this repository. Bug reports replace every secret with
the text `set (hidden)`. The extension host does not receive settings.

## Directory map

| Path | Purpose |
|---|---|
| `app/reel` | player, UI, metadata, store, shares, sync |
| `app/reel-flasher` | write images to a stick |
| `image/` | package list, overlay, initramfs, EFI and disk assembly |
| `image/overlay` | runit service, session, Xorg config, PulseAudio config |
| `tools/` | tool bootstrap, cross linker wrapper, QEMU test harness |
| `extensions/` | two harmless bundled extensions and the manifest format |
| `docs/` | build, test, VM, ARM and compatibility notes |


## Browser mode, FMHY catalogue and session timer (0.3.0)

- `app/reel/src/browser.rs` owns the Firefox child process, its profile at
  `reel-state/browser-profile`, downloads at `reel-state/browser-downloads`, the
  pinned signed uBlock Origin XPI under `/usr/share/reel/browser`, the Firefox
  enterprise policy under `/usr/lib/firefox/distribution/policies.json` and
  `/etc/firefox/policies/policies.json`, `Back to Reel` bookmarks, and the
  loopback HTTP bridge on `127.0.0.1:38123/return`. Pause and resume use the
  process group (`SIGSTOP`/`SIGCONT`), so the page and tabs stay in memory.
  `user.js` is refreshed on each start; profile data is never copied into
  Reel settings or extension data.
- `app/reel/src/fmhy.rs` reads the bundled snapshot and an optional working copy
  at `reel-state/fmhy-catalogue.json`, keeps user favourites/history/custom
  links in `reel-state/fmhy-user.json`, searches catalogue + library + watch
  state in one result list with separate hit kinds, and refreshes explicitly
  from the official `fmhy/edit` pages with an atomic write that preserves the
  previous working copy on failure. Catalogue entries never become playable
  entries; magnet/`.torrent` links are handed to the user for confirmation.
- `SessionTimer` in `ui.rs` is shared by the UI monitor, the playback thread
  and the browser handle. Expiry stops a film (the playback loop saves the
  position before showing Reel) or pauses Firefox without closing it. A
  separate mpv Lua script (`image/mpv/reel-controls.lua`) offers `F8`/`F9`
  sleep timer controls and a visible label over the film.
- The XCursor themes `reel` and `reel-hc` under `/usr/share/icons` carry the
  coloured pointer for the X root window and OS text cursors. Slint draws the
  same PNGs through `MouseCursor.custom` at the saved size for every control.
- Glass panels use translucent linear gradients, a top light sheet, edge
  border, drop shadow and, on large floating cards, a low-alpha colour fringe.
  `backdrop-blur` is declared for renderers that implement it (Slint Skia/GPU).
  The software renderer used by this image ignores the blur element and draws
  the cheaper layered material. `A11y.glass-quality`, `reduce-transparency`,
  `high-contrast` and `reduce-motion` switch these layers off or to solid,
  high-contrast surfaces.
- `image/browser/home.html` is the local Firefox start page (FMHY, search, and
  a large `Back to Reel` link). `extensions/fmhy-catalogue/extension.json`
  lists the FMHY catalogue in the store; it has no provider process and no
  permissions. Search is implemented in Reel's core so it works offline.
