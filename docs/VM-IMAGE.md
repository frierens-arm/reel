# Try Reel in a virtual machine without a USB stick

Every push to `main` builds two bootable VM images in GitHub Actions. The
workflow needs no API key, secret or paid service; it uploads the images as
artifacts of the public workflow run (kept for 14 days).

1. Open the repository on GitHub and click **Actions**.
2. Open the latest **vm-image** run for `main`.
3. Download the artifact for your computer:
   - `reel-vm-aarch64` for an Apple silicon Mac or an arm64 Linux machine,
   - `reel-vm-x86_64` for an x86_64 Linux PC.
4. Unzip it. You get `reel-aarch64.qcow2` or `reel-x86_64.qcow2` and a
   `.sha256` file. Check the checksum:

   ```sh
   shasum -a 256 -c reel-aarch64.qcow2.sha256    # macOS
   sha256sum -c reel-x86_64.qcow2.sha256         # Linux
   ```

The VM has no hardware video decoder, so Reel plays with software decoding.
That is not a fault. Watch state is saved inside the `.qcow2` file; copy the
file to keep it.

## macOS (Apple silicon)

A Mac cannot boot a USB stick. Use the arm64 image (`reel-vm-aarch64`).

### UTM (free)

1. Install UTM 4 or newer from https://mac.getutm.app (or the Mac App Store).
2. Choose **Create a New Virtual Machine → Virtualize → Linux**.
   Architecture **arm64**, system **UEFI**.
3. Set **4096 MB** RAM and **2–4 CPUs**.
4. When UTM asks for installation media, choose **Skip**. No ISO is needed.
5. Open the VM settings → **Drives**. Delete any empty disk UTM created. Add a
   drive: type **Disk Image**, file `reel-aarch64.qcow2`, interface **VirtIO**,
   read-only **off**.
6. Display: **VirtIO GPU**. Network: **Shared Network**.
7. Start the VM. It boots to the Reel boot menu and then Home.

If the firmware drops to an EFI shell, run:

```
fs0:
\EFI\BOOT\BOOTAA64.EFI
```

### QEMU on a Mac

1. Install Homebrew's QEMU: `brew install qemu`.
2. Get the helper script from this repository (clone it with
   `git clone https://github.com/frierens-arm/reel`).
3. From the repository folder, run the downloaded image:

   ```sh
   tools/vm.sh aarch64 /path/to/reel-aarch64.qcow2
   ```

The script uses Apple's Hypervisor.framework (`-accel hvf`) and opens a QEMU
window. Close the window to stop the VM.

## Linux

Use `reel-vm-x86_64` on an x86_64 PC, or `reel-vm-aarch64` on an arm64 machine.

### Option A: the helper script

1. Install QEMU and UEFI firmware. On Debian/Ubuntu:

   ```sh
   sudo apt-get install -y qemu-system-x86 ovmf          # x86_64
   sudo apt-get install -y qemu-system-arm qemu-efi-aarch64   # arm64 host
   ```

2. Clone this repository and run the helper with the downloaded image:

   ```sh
   tools/vm.sh x86_64 /path/to/reel-x86_64.qcow2
   # or on an arm64 Linux host:
   tools/vm.sh aarch64 /path/to/reel-aarch64.qcow2
   ```

3. The script uses KVM when `/dev/kvm` is writable and opens no window on
   Linux. Connect a VNC viewer to `vnc://127.0.0.1:5901` (x86_64) or
   `vnc://127.0.0.1:5902` (aarch64) to see and use Reel.

### Option B: one direct QEMU command (x86_64)

```sh
cp /usr/share/OVMF/OVMF_VARS_4M.fd ./OVMF_VARS.fd
qemu-system-x86_64 -machine q35 -m 2048 -smp 2 \
  -enable-kvm -cpu host \
  -drive if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd \
  -drive if=pflash,format=raw,file=OVMF_VARS.fd \
  -drive file=reel-x86_64.qcow2,format=qcow2,if=virtio \
  -device virtio-net-pci,netdev=n0 -netdev user,id=n0 \
  -display gtk
```

Drop `-enable-kvm -cpu host` if `/dev/kvm` is unavailable. If the firmware
drops to an EFI shell, run `fs0:` and then `\EFI\BOOT\BOOTX64.EFI`.

## First boot

The boot menu starts Reel automatically after 2 seconds. The screen can stay
black for a while while the kernel, X and the player start. Click the VM
window first so it gets your keyboard.

To play a film, put a media file in a shared network folder and add it in
Reel → Shares, or use Reel → Library with a mounted folder. See
[VM.md](VM.md) for shares, Parallels, VMware Fusion and Hyper-V notes.
