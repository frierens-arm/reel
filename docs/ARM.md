# ARM notes

Reel has one code base and two images. The arm64 image is UEFI-only.

## ARM computers that run Windows (Snapdragon X, Surface, Dev Kit)

These machines use UEFI and can boot from USB, but the firmware is the first
problem, not Reel.

1. **Check the firmware settings first.** They differ by vendor:
   - Surface: hold **Volume Down** while powering on to enter UEFI; disable
     **Secure Boot**, enable **USB boot** (or use **Boot from USB** in the UEFI
     menu).
   - Lenovo / HP / Dell Snapdragon laptops: usually **F2**/*F12* at power-on.
     Disable **Secure Boot**, enable **USB Boot** / **Boot from USB**, disable
     **Fast Boot**.
   - Windows **Settings → Recovery → Restart now → Troubleshoot → Advanced
     options → UEFI Firmware Settings** is the reliable way in.
2. **Secure Boot must be off.** Reel's boot loader is unsigned. Reel cannot
   provide Microsoft-signed binaries. Signing with your own key is possible but
   not shipped.
3. Some devices lock the boot order or remove the USB entry. In that case
   Reel cannot boot from the stick until the vendor firmware is updated.

Known blockers reported for this class of device:

- USB boot disabled or removed from the firmware menu,
- Secure Boot with no way to disable it (some managed/enterprise units),
- the device only boots from the internal NVMe in the firmware boot list.

Tested here: **none of these machines**. The arm64 image was booted under QEMU
with AAVMF. Treat physical support as unproven until you test it.

## ARM Linux laptops, boards and servers

- Requires UEFI firmware. The image contains an EFI System Partition with
  `BOOTAA64.EFI`, a kernel and an initramfs.
- Connect a keyboard and a screen; Reel has no remote login service.
- The kernel is Void's `linux6.18` with the standard arm64 modules and firmware
  set included in the image (`linux-firmware-network`, `linux-firmware-broadcom`).
- Hardware decoding is **off**. Mesa's free drivers render the UI; video is
  decoded on the CPU. Compatibility mode also works.

### Device trees

Some boards need a device tree that the firmware does not pass. Reel includes
the kernel's device trees under `/reel/dtbs` on the stick and creates boot-menu
entries for boards listed in `image/boards/`.

Add a board:

```sh
cat > image/boards/myboard.conf <<'EOF'
NAME="My board"
DTB="vendor/myboard.dtb"
CMDLINE=""
EOF
./build.sh --arch aarch64
```

`DTB` is a path inside `/reel/dtbs`. The entry is skipped when the file is not
in the image. Rebuild and choose the new entry in the boot menu. This is the
place to add a new board.

Raspberry Pi 4/400 need the Raspberry Pi UEFI firmware (the stock boot chain
does not load EFI applications); the `rpi4.conf` example is for that setup.
Raspberry Pi 5 is not tested.

## Apple Silicon

A Mac cannot boot from a USB stick. Use a VM: [VM.md](VM.md). The arm64 image
works with UEFI firmware and virtio disk/network, so UTM, Parallels and VMware
Fusion (all arm64) can run it natively.

## Graphics

- Mesa free drivers are used (`mesa-dri`, `mesa-vaapi` on x86_64 only).
- Adreno and Mali are not used for hardware decoding. The probe deliberately
  forces software on arm64.
- If the display driver cannot start, Compatibility mode uses
  `AccelMethod "none"`. If there is no framebuffer at all, no player can draw.

## Bluetooth, audio and network

- Bluetooth: `bluez` and `bluetoothd`; scan, pair and connect from the status
  menu in the header. PulseAudio in system mode plays A2DP through
  `module-bluez5-discover`.
- Wi-Fi: NetworkManager. Open the status menu in the header, pick a network and
  type the password. Reel joins that network again at boot until you press
  **Forget**.
- Ethernet: NetworkManager brings it up with DHCP.
- WireGuard: put a `wg-quick` config at `reel-state/wireguard.conf` on the
  stick. The session brings it up at boot.
