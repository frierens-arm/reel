# Running Reel in a virtual machine

The x86_64 image boots on any UEFI VM. The arm64 image boots on an arm64 VM.
Apple Silicon Macs use their own virtualization backend, so the arm64 code runs
natively and is not emulated.

To start a ready-to-run `.qcow2` image from GitHub Actions without a USB stick,
see [VM-IMAGE.md](VM-IMAGE.md). The steps here cover building and testing
images locally; `tools/vm.sh` also accepts `.qcow2` files.

## QEMU (the automated test)

```sh
tools/vm.sh                     # the image for this machine
tools/vm.sh x86_64 [image]
tools/vm.sh aarch64 [image]
```

Without an argument the script picks the host architecture: x86_64 on a PC,
aarch64 on an Apple Silicon Mac. The optional second argument is the image
path; the default is `dist/reel-<arch>.img`.

The script:

- copies the UEFI variable store so the test starts clean,
- attaches the raw image as a virtio disk,
- attaches a VGA adapter, virtio-net and virtio input,
- captures the serial console to `dist/vm-<arch>/serial.log`,
- waits for the session to reach the player,
- takes `dist/vm-<arch>/screen.png` over QMP.

On Linux, QEMU opens no window. Connect to `vnc://127.0.0.1:5901` (x86_64)
or `vnc://127.0.0.1:5902` (aarch64) with a VNC viewer to watch the screen. On
macOS, QEMU opens its own window. It does not use VNC, so no password is
needed.

On Linux x86_64 KVM is used when `/dev/kvm` is writable. On macOS the QEMU
binary from Homebrew is used, with Apple's Hypervisor.framework, when the image
matches the host CPU. Homebrew's QEMU has no HVF on macOS 14 or older; there
the script uses TCG and warns. Use UTM for native speed on those systems. Other
combinations also run under TCG and are slow.
After the boot menu, the screen stays black while the kernel, X and the player
start. This is normal. Keep the QEMU window open and wait. The script prints a
progress line every 15 seconds and stops after 240 seconds by default. Under
TCG the arm64 image needs about two minutes. `REEL_VM_TIMEOUT` changes the
wait, for example `REEL_VM_TIMEOUT=600 tools/vm.sh aarch64`. For a short
diagnostic run, use `REEL_VM_TIMEOUT=10 REEL_DEBUG=1 tools/vm.sh aarch64`.

When the script stops, it prints the last serial log lines. `REEL_DEBUG=1`
also prints the image size and writes QEMU's guest error, unimplemented device
and CPU reset messages to `dist/vm-<arch>/qemu-debug.log`. The script writes
the QEMU command line at the top of `qemu.log`. If QEMU exits early, the
script prints its exit code, the end of `qemu.log` and the end of `serial.log`.

The VM has no hardware video decoder. Reel probes the render node, finds no
usable VA-API path (or is on ARM where hardware decoding is off), and plays with
software decoding. That is the same code path as Compatibility mode.

A virtual machine has no Wi-Fi or Bluetooth adapter. The System panel does not
list Wi-Fi networks and Bluetooth reports `No default controller available`;
this is the honest state, not an error. Pass a USB adapter through to the VM
or use real hardware to test Wi-Fi and Bluetooth radios.

To type with the physical keyboard, click the text field in Reel first. The
field gets focus and the on-screen keyboard opens; physical keys then type into
the same field. Click the VM window first so the VM has your Mac's keyboard.

## Apple Silicon Mac

A Mac cannot boot a USB stick. Run the arm64 image in a VM with Apple's
virtualization framework.

Get `reel-aarch64.img` from the release, or copy `dist/reel-aarch64.img` from a
Linux build.

### QEMU with Hypervisor.framework

This is the shortest path, and it is the same harness the project tests with:

```sh
brew install qemu
tools/vm.sh aarch64 path/to/reel-aarch64.img
```

The script finds Homebrew's QEMU and its `edk2-aarch64-code.fd` firmware, and
boots with `-accel hvf`, so the ARM code runs natively. A QEMU window opens and
shows the live screen. The script also writes `dist/vm-aarch64/serial.log` and
`screen.png`. On an Apple Silicon Mac only the arm64 image has hardware
acceleration, and `tools/vm.sh` selects it by default.

### UTM (recommended, free)

1. Install UTM 4 or newer.
2. **Create a New Virtual Machine → Virtualize → Linux**.
   Architecture **arm64**, system **UEFI**.
3. Use **4096 MB** RAM and **2–4 CPUs**. Reel uses what the VM gives it.
4. When UTM asks for installation media, choose **Skip** / no ISO. You do not
   need an installer.
5. Open the VM settings → **Drives**. Add a drive:
   - Type: **Disk image**
   - File: `reel-aarch64.img` (the name in the release)
   - Interface: **VirtIO**
   - Read-only: off (Reel writes its state on the image)
   Delete any empty created disk so the firmware boots from the Reel disk.
6. Display: **VirtIO GPU** (default). Network: **Shared Network**.
7. Start the VM. It boots to the Reel library.

If the firmware drops to an EFI shell, run:

```
fs0:
\EFI\BOOT\BOOTAA64.EFI
```

and check that the disk is first in the UTM boot order.

### Parallels Desktop

1. Convert the raw image to a disk Parallels accepts:

   ```sh
   qemu-img convert -f raw -O vmdk reel-aarch64.img reel-aarch64.vmdk
   ```

   (`brew install qemu` gives you `qemu-img`.)

2. **New VM → Install Windows or another OS from a DVD or image file**, choose
   the VMDK, then **Other Linux**, architecture **arm64**, UEFI, 4 GB RAM,
   2 CPUs.
3. Network: **Shared Network**. Start.

### VMware Fusion (arm64)

1. Convert to VMDK as above (Fusion can also use a raw disk with its own
   import, but VMDK is simpler).
2. **New → Create a custom virtual machine → Linux → Other Linux 6.x arm64**,
   firmware **UEFI**. Add the VMDK as the only hard disk. 4 GB RAM, 2 CPUs.
3. Remove the installer CD. Network: NAT or bridged. Start.

### Sharing files with the VM

Reel does not mount virtiofs or shared folders. Share a folder from macOS over
the network instead:

- **SMB:** System Settings → General → Sharing → File Sharing, add the folder.
  In Reel → Shares, protocol `smb`, server your Mac's name or IP, share name,
  your macOS user and password.
- **WebDAV:** run a local WebDAV server and add it the same way.

The VM keeps its watch state on `reel-aarch64.img`. Copy the file to move it, or
turn on Settings → Sync watch state with your WebDAV folder.

### Performance

Apple's virtualization runs ARM code natively, so the UI is quick. The VM does
not expose the Mac's video decoder to Linux; Reel plays with software decoding.
For 1080p software decoding, give the VM at least 2 CPUs and 4 GB RAM.

## Snapdragon X Windows laptops (Hyper-V fallback)

If the firmware refuses to boot an unsigned USB, boot the same image as a
Hyper-V generation 2 VM on the laptop:

```sh
qemu-img convert -f raw -O vhdx reel-aarch64.img reel-aarch64.vhdx
```

Create a **Generation 2** Hyper-V VM, attach the VHDX as the only disk, turn
Secure Boot off, 4 GB RAM, 2 CPUs, and start. This is a fallback; it is not the
same as booting from the stick and it was not tested here.
