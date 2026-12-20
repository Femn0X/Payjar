# FND · Flexible Native Distribution

FND 0.1.0 is a small live Linux system for 32-bit and 64-bit x86 and ARM systems. Each hybrid ISO boots from an optical drive or a USB stick. GRUB loads the kernel and a compressed RAM filesystem, then a Bash init process opens the FND console.

## Choose an image

| ISO | Use it for | Boot firmware | Approximate size |
| --- | --- | --- | --- |
| `fnd-x86_64.iso` | Most Intel and AMD PCs with a 64-bit x86 CPU | BIOS or 64-bit UEFI | 21 MiB |
| `fnd-x86.iso` | Older 32-bit i686-compatible CPUs or a PC with 32-bit UEFI | BIOS or IA32 UEFI | 15 MiB |
| `fnd-arm64.iso` | ARMv8-A in AArch64 mode, including QEMU `virt` | 64-bit ARM UEFI (AA64) | 45 MiB |
| `fnd-arm32.iso` | ARMv7-A with a hardware floating-point unit (Debian armhf), including QEMU `virt` | 32-bit ARM UEFI | 14 MiB |

**Match the CPU and the firmware.** Secure Boot is unsupported. For Intel and AMD PCs with 64-bit UEFI, use x86-64. The i686 build uses a non-PAE kernel and requires CMOV and CX8. The original Pentium, 486 and 386 fall outside that target.

**On ARM**, QEMU `virt` with AAVMF firmware is the tested platform. Physical hardware needs compatible UEFI, a hardware description from firmware (a device tree on ARM32, ACPI or a device tree on ARM64), and drivers for the console and storage. These images omit vendor firmware and board-specific device trees. They are unsuitable as direct replacements for a Raspberry Pi SD image, a phone ROM or an Apple Silicon installer. Physical boards are untested.

**Use a trusted local console.** It starts as root without a login. The system has no network services, accounts, package manager or desktop. The live root and session settings disappear at reboot. Writes to a mounted disk survive. There is no automatic disk installation or persistent root filesystem.

## Start a VM

### x86 and x86-64

Give a new VM at least 256 MiB of RAM, attach the ISO as its optical drive and boot from it. Use BIOS or matching UEFI with Secure Boot off. No hard disk is required. Select **Local console** or wait six seconds. Choose **Serial console** with `s` for COM1 at 115200 8N1.

On a Debian desktop, install QEMU with `sudo apt-get install qemu-system-x86 qemu-system-gui`. From the directory containing the ISO and the accompanying checksum, verify the download and start QEMU. The checksum detects changes to the image and is unsigned.

```sh
# 64-bit
sha256sum -c fnd-x86_64.iso.sha256
qemu-system-x86_64 -m 256 -nic none -boot d -cdrom fnd-x86_64.iso

# 32-bit
sha256sum -c fnd-x86.iso.sha256
qemu-system-i386 -m 256 -nic none -boot d -cdrom fnd-x86.iso
```

For a terminal-only VM, run the following and press `s` at the GRUB menu before the timeout.

```sh
qemu-system-x86_64 -m 256 -nic none -boot d -cdrom fnd-x86_64.iso \
  -display none -serial stdio -monitor none
```

### ARM64 and ARM32

On Debian 13, use the included [QEMU launcher](tests/vm.py) from the `fnd/` source directory. Put the ISO and its checksum in `out/` or specify an alternate ISO path with `--iso`. Run the pair of commands for your chosen architecture.

```sh
sudo apt-get install --no-install-recommends python3 qemu-system-arm qemu-efi-arm qemu-efi-aarch64

# ARM64 with a Cortex-A57
(cd out && sha256sum -c fnd-arm64.iso.sha256)
python3 tests/vm.py --arch arm64 --interactive

# ARM32 with a Cortex-A15
(cd out && sha256sum -c fnd-arm32.iso.sha256)
python3 tests/vm.py --arch arm32 --interactive
```

The launcher uses 512 MiB of RAM, a temporary copy of UEFI variables and a read-only ISO. Add `--usb` to emulate a USB stick. Interactive mode attaches no test disks. Wait for the GRUB countdown and the `fnd /root >` prompt, then enter `info`. Use `poweroff` to exit QEMU.

The default ARM menu entry (`s`) starts a serial session on PL011 (`ttyAMA0`, 115200 8N1). On a system with a display and keyboard, press `l` in GRUB for the local console. Press `t` for a 16550-compatible UART (`ttyS0`, 115200 8N1). The launcher connects only the PL011 console.

### First commands

Try a session in the RAM-backed home directory.

```text
help
info
config prompt lab
mkdir notes
cd notes
write "first note" "Hello from FND"
append "first note" "Second line"
cat "first note"
ls
cd
disks
filesystems
poweroff
```

## Install the live image on USB

On Windows, back up the USB stick and double-check its capacity under **Device** in Rufus. Select the ISO, click **Start**, and choose **DD Image mode** if prompted. This overwrites the entire stick with the tested disk layout. Decline any subsequent Windows request to format it. Boot from the stick using the target machine's one-time boot menu. Writing an ARM image from an x86 PC is fine. The target still needs matching ARM UEFI and USB boot support.

On Linux, use GNOME Disks.

1. Verify the checksum. Back up the entire target USB stick. Restoring an image erases its partition table and all data.
2. In GNOME Disks, select the removable drive by model and capacity. Confirm the selected device is the USB stick and unmount its volumes.
3. Choose **Restore Disk Image**, select the ISO, recheck the destination and start restoring. This writes the hybrid image to the whole device.
4. Eject the drive, select it in the target computer's boot menu and choose the appropriate console in GRUB. The firmware must permit unsigned UEFI applications or, on x86, legacy BIOS boot.

Tested under emulation. Physical firmware, real keyboards and disk controllers may behave differently. Keep a backup of important data. Never use a filesystem on a hibernated or actively shared disk for writes.

## Build from source

Use a Debian 13 (trixie) amd64 host with the standard main and security repositories. Start in this `fnd/` directory. The project is independent of the Payjar compiler and toolchain. Allow roughly 1 GiB of temporary disk space. Install the host tools once.

```sh
sudo apt-get update
sudo apt-get install --no-install-recommends \
  bash coreutils findutils gawk dpkg cpio gzip xz-utils zstd kmod \
  grub-common grub-pc-bin grub-efi-amd64-bin grub-efi-ia32-bin xorriso mtools \
  ca-certificates debian-archive-keyring
```

Build as a normal user. Choose any of the following targets. The builder downloads packages through APT and extracts them in a private temporary directory. It does not install a kernel, execute package maintainer scripts, mount images or change the host bootloader.

```sh
./build.sh x86_64
./build.sh x86
./build.sh arm64
./build.sh arm32
(cd out && sha256sum -c *.iso.sha256)
```

Each build creates an ISO and a matching `.sha256` file in `out/`. The default `./build.sh` selects x86-64. Each target includes a versioned Linux kernel, `bash-static` and `busybox-static`. Package versions, file timestamps and generated disk identifiers affect the output hash.

| Target | Debian suite and architecture | Kernel selected by | Extra target packages |
| --- | --- | --- | --- |
| `x86_64` | trixie amd64 | `linux-image-amd64` | Uses host GRUB modules |
| `x86` | bookworm i386 | `linux-image-686` | `ntfs-3g`, `libntfs-3g89`, `libc6` |
| `arm64` | trixie arm64 | `linux-image-arm64` | `grub-efi-arm64-bin` |
| `arm32` | trixie armhf | `linux-image-armmp` | `grub-efi-arm-bin` |

For x86-64 the builder uses the host APT indexes. The other targets use [isolated APT indexes](boot/packages.sh) and the Debian archive keyring. Cross-building needs no compiler, QEMU, multiarch configuration or target binary execution. The host's `grub-mkimage` uses modules from the downloaded ARM GRUB package when building for ARM. For background on i386, see the [Debian 13 architecture changes](https://www.debian.org/releases/trixie/release-notes/issues.en.html).

### Offline builds

For ARM64, ARM32 or i686, fetch the packages once on a connected build host. Set `target` to `arm64`, `arm32` or `x86` and use a separate empty directory for each. Transfer the resulting folder alongside the source to a host with the build tools installed. The original `boot/packages-x86.sh DIRECTORY` also works for i686.

```sh
target=arm64
mkdir -p "packages/$target"
./boot/packages.sh "$target" "packages/$target"
FND_PACKAGES="$PWD/packages/$target" ./build.sh "$target"
```

For an offline x86-64 build, create a directory containing exactly the three trusted amd64 `.deb` files. Use the actual versioned kernel package, such as `linux-image-6.12.122+deb13-amd64`. The small `linux-image-amd64` metapackage contains no kernel. On a connected Debian machine with matching indexes, prepare the directory as follows.

```sh
mkdir -p packages/amd64
kernel=$(LC_ALL=C apt-cache depends linux-image-amd64 |
  awk '/Depends: linux-image-[0-9].*-amd64$/ {print $2; exit}')
test -n "$kernel" && (cd packages/amd64 && apt-get download bash-static busybox-static "$kernel")
FND_PACKAGES="$PWD/packages/amd64" ./build.sh
```

Local input packages must come from a trusted source. Offline mode checks their names and architecture, and assumes their contents have already been authenticated. For the x86 targets, `GRUB_DIR` can point to an alternate Debian `usr/lib/grub` tree with matching tools, platform modules and the adjacent `usr/share/doc/grub-common` copyright file.

## FND command language

The core interpreter in [system/fnd](system/fnd) runs directly in Bash 5.2 with an empty command search path. Run it on a Linux host to try the core features. Host file operations affect the current directory with your usual permissions.

```sh
./system/fnd
./system/fnd -c 'ls "boot"'
printf '%s\n' 'config prompt test' 'config' 'info' | ./system/fnd
```

Use one command per line, up to 4096 bytes. Separate words with spaces or tabs. Single and double quotes preserve spaces and empty words. A backslash escapes the next character outside single quotes. Variables, globs, pipes, redirections, command substitution and semicolons are ordinary input. The parser never calls `eval`. Interactive sessions have line editing and in-memory history. In batch mode the final command determines the exit status. Invalid syntax or usage returns 2, unknown commands return 127 and other errors return a nonzero status.

| Bash-only command | Behavior |
| --- | --- |
| `help`, `clear`, `exit` | Show available commands, clear the screen or end the session. The live system opens a fresh session on exit or EOF. |
| `ls [DIR]`, `cd [DIR]`, `pwd` | Include hidden entries, change directory or print the physical path. Bare `cd` goes home. A trailing slash marks directories and `@` marks symlinks. |
| `write FILE TEXT`, `append FILE TEXT` | Create a new text file or append a line. `write` refuses an existing file. Both reject a final symlink or device. Multiple text arguments are joined with spaces. |
| `cat FILE` | Read a text file. Bash variables cannot preserve NUL bytes. Use `cp` on the live system for binary files. |
| `info`, `disks`, `mounts`, `filesystems` | Inspect Linux host, memory, uptime, block devices, current mounts and registered drivers via procfs. |
| `config` | Show the current prompt label, color setting and file creation mask. |
| `config prompt lab-1`, `config color on`, `config umask 077` | Change session defaults. Labels accept 1–24 letters, digits, dots, underscores or hyphens. Colors accept `on` or `off`. Use three octal digits with an optional leading zero for the mask. |

[system/live.bash](system/live.bash) extends the same parser with the operations below. The extension and PID 1 call the image's single static BusyBox binary for system calls and file operations that Bash lacks. No general shell command fallback is exposed.

| Live command | Behavior |
| --- | --- |
| `mkdir DIR`, `rmdir DIR`, `rm FILE` | Create a directory, remove an empty directory or unlink one file. Deletion is immediate and nonrecursive. |
| `cp FILE NEW`, `mv FILE NEW` | Copy or move a regular file. Give the complete destination filename. Existing destinations are refused. |
| `hostname [NAME]` | Show or set the running hostname. Use a single 1–63 character label with alphanumeric ends and optional internal hyphens. |
| `df`, `sync` | Show space usage or flush buffered writes. |
| `mount DEVICE TYPE [MODE]`, `umount /mnt/NAME` | Mount at an automatically created path or detach the volume and remove its mount point. |
| `poweroff`, `reboot` | Ask PID 1 to sync, unmount managed volumes and stop or restart the machine. |

## Work with a disk

FND never automatically mounts data disks. Use `disks` to find the device, then specify its filesystem explicitly. A partition such as `/dev/vda1` and a whole-disk filesystem such as `/dev/vda` are different. Check the partition layout and type beforehand. Use only trusted media and trusted files. The root session is not a security sandbox.

| On disk | FND type | Linux driver | Modes |
| --- | --- | --- | --- |
| NTFS | `ntfs` or `ntfs3` | ARM32, ARM64 and x86-64 use `ntfs3`. i686 uses NTFS-3G over FUSE (`fuseblk`). | ro, rw |
| ext4 | `ext4` | `ext4` | ro with `noload`, rw |
| FAT32 | `fat32` or `vfat` | `vfat` | ro, rw |
| exFAT | `exfat` | `exfat` | ro, rw |
| ISO 9660 | `iso9660` | `iso9660` | ro |

Mounts default to `ro` and always request `nosuid,nodev,noexec`. Check `mounts` for actual flags. Read-only ext4 skips journal replay, so an unclean volume may show stale data. FND does not force NTFS mounts, repair filesystems or unlock encrypted volumes. If Windows left NTFS dirty or hibernated, return to Windows and resolve that condition first.

For example, on a **disposable NTFS test volume** that you have identified as `/dev/vda`, inspect its contents before explicitly enabling writes.

```text
disks
mount /dev/vda ntfs
ls /mnt/vda
umount /mnt/vda
mount /dev/vda ntfs rw
mounts
write /mnt/vda/fnd-demo.txt "Saved on NTFS"
sync
umount /mnt/vda
```

Use `cd` to leave a volume before detaching it. Changes under `/root` are temporary. To keep a file, copy it to a writable data volume and unmount that volume before removing the disk.

## Tests

Install the additional host tools for the VM suite. The host uses `mkntfs` from the NTFS-3G package to format temporary test files. The i686 guest includes only the NTFS mount helper and its runtime libraries alongside the static Bash and BusyBox binaries.

```sh
sudo apt-get install --no-install-recommends \
  python3 qemu-system-x86 seabios ovmf ovmf-ia32 qemu-system-arm \
  qemu-efi-aarch64 qemu-efi-arm e2fsprogs dosfstools exfatprogs ntfs-3g shellcheck
./tests/core.sh
shellcheck -x build.sh boot/packages*.sh system/init system/fnd system/live.bash tests/core.sh

# ARM UEFI optical and USB boots
python3 tests/vm.py --arch arm32 --vendor 0x41
python3 tests/vm.py --arch arm32 --cpu cortex-a7 --vendor 0x41 --usb
python3 tests/vm.py --arch arm64 --vendor 0x41
python3 tests/vm.py --arch arm64 --cpu cortex-a72 --vendor 0x41 --usb

# 32-bit x86 CPU and firmware coverage
python3 tests/vm.py --arch x86 --cpu pentium2,-pae --vendor GenuineIntel --usb
python3 tests/vm.py --arch x86 --cpu pentium3,-pae --vendor GenuineIntel
python3 tests/vm.py --arch x86 --cpu athlon --vendor AuthenticAMD --usb
python3 tests/vm.py --arch x86 --cpu n270 --vendor GenuineIntel --uefi
python3 tests/vm.py --arch x86 --cpu qemu32,vendor=CentaurHauls --vendor CentaurHauls --uefi --usb

# 64-bit x86 CPU and firmware coverage
python3 tests/vm.py --cpu core2duo --vendor GenuineIntel --usb
python3 tests/vm.py --cpu Haswell --vendor GenuineIntel --uefi --usb
python3 tests/vm.py --cpu phenom --vendor AuthenticAMD --uefi
python3 tests/vm.py --cpu EPYC --vendor AuthenticAMD
```

The VM suite checks the guest kernel and Bash architecture and reads the ARM implementer ID or x86 CPUID vendor string from `/proc/cpuinfo`. The two Pentium tests explicitly disable PAE. The Centaur case changes the vendor string of a generic QEMU CPU to check for vendor-specific assumptions. These are emulation tests. QEMU can omit individual hardware features, and the Centaur case does not model a particular VIA processor.

The host suite runs Bash with a clean environment and empty `PATH`. The VM suite uses QEMU software emulation, 512 MiB RAM for ARM or 256 MiB for x86, a serial console and no network. Each run formats four new 96 MiB temporary regular files. It boots via GRUB, exercises commands and error paths, reads the boot medium, writes each filesystem, remounts it read-only, verifies its contents and rejects another write. The guest then powers off. No host block devices are passed through. Use `--iso PATH` to test a different build, `AAVMF_DIR` or `OVMF_DIR` for a custom UEFI firmware location or `QEMU_BIOS_DIR` for a custom QEMU firmware directory.

## Design and extension

- [boot/early.cfg](boot/early.cfg) locates the ISO by label. The labels are `FND_LIVE` (x86-64), `FND_X86` (i686), `FND_ARM64` and `FND_ARM32`. [boot/grub.cfg](boot/grub.cfg) and [boot/grub-arm.cfg](boot/grub-arm.cfg) select the console.
- [build.sh](build.sh) generates the ISO with an EFI system partition for optical and USB boot. ARM uses `EFI/BOOT/BOOTAA64.EFI` or `EFI/BOOT/BOOTARM.EFI`. The two x86 images include legacy BIOS boot code as well.
- [boot/modules](boot/modules) lists required drivers. The builder resolves dependencies against the extracted kernel, decompresses modules and records their load order. Add one module name per line, optionally followed by `arm` or `x86` to limit it to that CPU family. A missing required module stops the build.
- [system/init](system/init) mounts devtmpfs, procfs and sysfs, loads modules, starts a new session with a controlling terminal and handles shutdown. Session statuses 80 and 81 request poweroff and reboot respectively.
- Add a core command in `dispatch` and update `fnd_help` and the host tests. For an OS service, extend `live_command`, `live_help` and the VM tests. Validate arguments and keep commands explicitly enumerated. Include any new source files in the ISO copy list.

### Limits and troubleshooting

- All builds include VirtIO block and SCSI, AHCI, NVMe, common USB storage and keyboard drivers. ARM also includes VirtIO MMIO, VirtIO GPU and selected MMC drivers. The images omit most firmware and hardware-specific modules. USB enumeration can take a few seconds. Retry `disks` if a drive is absent.
- For a blank display after GRUB on ARM, reboot and press `l` for a local console. For serial on x86, press `s` during GRUB. Check the actual UART and baud rate if a serial terminal goes quiet.
- If APT reports a missing kernel candidate, refresh the Debian package indexes. If a driver fails, check `filesystems`, the boot messages and the module list. There is no runtime driver download.
- The root filesystem consumes RAM. Check `info` and `df` before large copies. There is no swap, network configuration, disk partitioner or permanent installation wizard.

## Components and source

The original FND scripts use the repository's [MIT license](LICENSE). The ISO carries a copy of the FND source under `/source/fnd`, Debian package versions in `/packages.txt`, source package metadata in `/source/debian.txt` and component notices under `/licenses`. Linux, GRUB, Bash, BusyBox, NTFS-3G and linked system libraries retain their own licenses.

The tested x86-64, ARM64 and ARM32 builds used Linux `6.12.122+deb13` with the `amd64`, `arm64` and `armmp` flavours respectively, Bash `5.2.37-2+b10` and BusyBox `1:1.37.0-6+b9`. The i686 build used Linux `6.1.0-59-686`, Bash `5.2.15-2+b13`, BusyBox `1:1.35.0-4+deb12u1+b1` and NTFS-3G `1:2022.10.3-1+deb12u4`. All four used GRUB `2.12-9+deb13u4`.

To obtain upstream component source with Debian patches, enable matching Debian source indexes and use `apt-get source` with the exact source versions in the manifest, including the `Built-Using` entries. For versions no longer in the active indexes, use the [Debian snapshot archive](https://snapshot.debian.org/).
