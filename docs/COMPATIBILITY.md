# Compatibility mode

Reel must never leave someone looking at a dark screen because a GPU driver
misbehaved. Compatibility mode is the answer.

## What it does

- Xorg starts with `AccelMethod "none"` (no glamor, no DRI acceleration).
- mpv uses `--vo=x11` and `--hwdec=no` (software decoding and software
  scaling).
- Slint already uses its software renderer, so the UI needs no OpenGL.
- Everything else is the same: library, subtitles, resume, shares.

## How to enter it

1. **Boot menu.** Choose *Reel (Compatibility mode)*. The kernel gets
   `reel.compat=1`; the initramfs writes a request file and the session uses
   the software path.
2. **Settings → Software decoding.** This is saved on the stick and applies to
   every start. For the current boot, restart Reel or reboot.
3. **Automatic.** The session counts starts that fail (non-zero exit code, or
   stopped before 20 seconds). At three, it starts Compatibility mode itself
   and shows one line in the UI:
   *Compatibility mode: software decoding is on. The player failed to start 3
   times. Software decoding is on.*
   The reason from the last failure is kept in `reel-state/last-failure`.

## The AMD read-only render node bug

The failure that started this work:

```
amdgpu: amdgpu_bo_cpu_map failed. (-13)
radeonsi: can't create radeon_winsys_ctx
radeonsi: Failed to create a context.
```

Mio's probe opened `/dev/dri/renderD*` read-only. VA-API needs the render node
open for write. `app/reel/src/compat.rs` opens it with `O_RDWR` and calls
`DRM_IOCTL_VERSION`. Only when that succeeds is `--hwdec=vaapi` used. The log
records the open mode, the DRM version and the reason for a fallback.

This is a code fix, not just a workaround: a correct read-write probe is the
first condition for hardware decoding. Compatibility mode is the fallback when
the driver still fails after the fix.

## What gets logged

`reel-state/logs/gpu.log` receives one line per start:

```
arch=x86_64 kernel=6.18... vendor=AMD device=PCI 1002:... driver=amdgpu
node=/dev/dri/renderD128 rw=true drm=DRM 3.61.0 hardware=true compat=false
reason=amdgpu render node opened read-write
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
- Sleep/hibernation is not supported: a stick is meant to be plugged in and
  powered off.
