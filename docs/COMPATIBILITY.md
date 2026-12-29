# Compatibility mode

Reel must never leave someone looking at a dark screen because a GPU driver
misbehaved. Compatibility mode is the answer.

## What it does

- Xorg starts with `AccelMethod "none"` (no glamor, no DRI acceleration).
- mpv uses `--vo=x11` and `--hwdec=no` (software decoding and software
  scaling).
- Slint already uses its software renderer, so the UI needs no OpenGL.
- Everything else is the same: library, subtitles, resume, shares.

## How it is selected

1. **Automatic AMD detection.** On boot Reel reads the GPU from
   `/sys/class/drm/renderD*`. An AMD card (PCI vendor `1002`) with the
   `amdgpu` or `radeon` driver needs the radeonsi workaround, so Reel turns
   Compatibility mode on by itself. The session asks the player for the boot
   mode with `reel --compat-plan` before X starts, then uses the same mode in
   the player.
2. **Settings → Compatibility mode.** The three choices are **Auto** (the
   default, use detection), **On** (always software decoding) and **Off**
   (never turn it on for the GPU). A manual On or Off wins over automatic
   detection. A change applies on the next start; restart Reel or reboot.
3. **Boot menu.** Choose *Reel (Compatibility mode)*. The kernel gets
   `reel.compat=1`; the initramfs writes a request file and the session uses
   the software path for that boot.
4. **Failure fallback.** The session counts starts that fail (non-zero exit
   code, or stopped before 20 seconds). A recorded failure makes the next
   start use Compatibility mode, and at three failures it shows:
   *Compatibility mode: software decoding is on. The player failed to start 3
   times. Software decoding is on.*
   The reason from the last failure is kept in `reel-state/last-failure`.

The precedence is: boot menu entry, manual On, earlier failure fallback,
manual Off, then automatic AMD detection.

## Active mode on screen

- The bottom status bar always shows the active mode, for example
  `Compatibility mode · auto (AMD GPU)` or `Normal mode · hardware decode`.
- Settings → **Active mode** shows the same line and the detected GPU.
- When Compatibility mode is active, a banner at the top gives the reason.
- The boot screen shows `DECODE` (software or hardware) and `MODE` (normal or
  compatibility, with its source).

## The AMD read-only render node bug

The failure that started this work:

```
amdgpu: amdgpu_bo_cpu_map failed. (-13)
radeonsi: can't create radeon_winsys_ctx
radeonsi: Failed to create a context.
```

Mio's probe opened `/dev/dri/renderD*` read-only. VA-API needs the render node
open for write. `app/reel/src/compat.rs` opens it with `O_RDWR` and calls
`DRM_IOCTL_VERSION`. The log records the open mode, the DRM version and the
reason for a fallback.

Some AMD laptops still fail video decode with libva error `-13` on radeonsi.
For those cards Reel selects Compatibility mode automatically, unless the
manual setting says Off.

## What gets logged

`reel-state/logs/gpu.log` receives one line per start:

```
arch=x86_64 kernel=6.18... vendor=AMD device=1002:... driver=amdgpu
node=/dev/dri/renderD128 rw=true drm=DRM 3.61.0 hardware=false compat=true
amd=true compat_mode=true source=auto-amd
reason=AMD GPU (amdgpu) needs the radeonsi workaround (libva error -13).
```

`reel-state/logs/session.log` gets the session decisions and the failure count.
`reel-state/last-failure` is the one-line reason shown in the UI.

**Settings → Save bug report** writes
`reel-state/reports/reel-report-<timestamp>.txt` with the GPU probe, the
session tail, the player log tail and settings where every secret is replaced
by `set (hidden)`.

## Limits

- Compatibility mode still needs Xorg to start. On ARM, the framebuffer
  configuration is the last fallback; if the display controller has no
  framebuffer at all, no player can draw.
- Hardware decoding on ARM is off by design. It can be enabled by changing the
  branch in `compat.rs` when a driver is proven, but that is not supported yet.
- On NVIDIA, Reel uses software decoding because no VA-API driver is shipped.
- The automatic AMD check uses the kernel driver name (`amdgpu` or `radeon`)
  and the PCI vendor id. It was tested with unit tests and in a VM with a
  non-AMD GPU; a physical AMD laptop was not available here.
- Sleep/hibernation is not supported: a stick is meant to be plugged in and
  powered off.
