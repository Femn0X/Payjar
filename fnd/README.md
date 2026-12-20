# FND · Flexible Native Distribution

FND 0.1.0 is a small x86-64 live Linux system. One hybrid ISO boots from an optical drive or a USB stick under legacy BIOS or 64-bit UEFI. GRUB loads the kernel and a compressed RAM filesystem, then a Bash init process opens the FND console. The image is about 21 MiB with the tested package versions.

**Use a trusted local console.** It starts as root without a login. The system has no network services, accounts, package manager or desktop. The live root and session settings disappear at reboot. Writes to a mounted disk survive. There is no automatic disk installation or persistent root filesystem.

## Start a VM

Give a new x86-64 VM at least 256 MiB of RAM, attach the ISO as its optical drive and boot from it. Use BIOS or UEFI with Secure Boot off. No hard disk is required. Select **Local console** or wait six seconds. Choose **Serial console** with `s` for COM1 at 115200 8N1.

On a Debian desktop, install QEMU with `sudo apt-get install qemu-system-x86 qemu-system-gui`. From the directory containing the ISO and the accompanying checksum, verify the download and start QEMU. The checksum detects changes to the image and is unsigned.

```sh
sha256sum -c fnd-x86_64.iso.sha256
qemu-system-x86_64 -m 256 -nic none -boot d -cdrom fnd-x86_64.iso
```

For a terminal-only VM, run the following and press `s` at the GRUB menu before the timeout.

```sh
qemu-system-x86_64 -m 256 -nic none -boot d -cdrom fnd-x86_64.iso \
  -display none -serial stdio -monitor none
```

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

1. Verify the checksum. Back up the entire target USB stick. Restoring an image erases its partition table and all data.
2. In GNOME Disks, select the removable drive by model and capacity. Confirm the selected device is the USB stick and unmount its volumes.
3. Choose **Restore Disk Image**, select the ISO, recheck the destination and start restoring. This writes the hybrid image to the whole device.
4. Eject the drive, select it in the target computer's boot menu and choose the local console. Use an environment that permits booting unsigned UEFI applications or legacy BIOS.

Tested under emulation. Physical firmware, real keyboards and disk controllers may behave differently. Keep a backup of important data. Never use a filesystem on a hibernated or actively shared disk for writes.

## Build from source

Use a Debian 13 (trixie) amd64 host with the standard main and security repositories. Start in this `fnd/` directory. The project is independent of the Payjar compiler and toolchain. Allow roughly 1 GiB of temporary disk space. Install the host tools once.

```sh
sudo apt-get update
sudo apt-get install --no-install-recommends \
  bash coreutils findutils gawk dpkg cpio gzip xz-utils zstd kmod \
  grub-common grub-pc-bin grub-efi-amd64-bin xorriso mtools
```

Build as a normal user. The build downloads three packages through APT and extracts them in a private temporary directory. It does not install a kernel, execute package maintainer scripts, mount images or change the host bootloader.

```sh
./build.sh
(cd out && sha256sum -c fnd-x86_64.iso.sha256)
```

The outputs are `out/fnd-x86_64.iso` and `out/fnd-x86_64.iso.sha256`. Build failures leave a previous successful image in place. The build reads the dependency of `linux-image-amd64` to select the current versioned kernel. It also downloads `bash-static` and `busybox-static`. Changing APT versions, file timestamps and generated disk identifiers affect the output hash.

For an offline build, create a directory containing exactly those three trusted amd64 `.deb` files. Use the actual versioned kernel package, such as `linux-image-6.12.122+deb13-amd64`. The small `linux-image-amd64` metapackage contains no kernel. On a connected Debian machine with matching indexes, prepare the directory as follows.

```sh
mkdir -p packages
kernel=$(LC_ALL=C apt-cache depends linux-image-amd64 |
  awk '/Depends: linux-image-[0-9].*-amd64$/ {print $2; exit}')
test -n "$kernel" && (cd packages && apt-get download bash-static busybox-static "$kernel")
FND_PACKAGES="$PWD/packages" ./build.sh
```

Local input packages must come from a trusted source. Offline mode checks their names and architecture, and assumes their contents have already been authenticated. `GRUB_DIR` can point to an alternate Debian `usr/lib/grub` tree with matching tools, platform modules and the adjacent `usr/share/doc/grub-common` copyright file.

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
| NTFS | `ntfs` or `ntfs3` | `ntfs3` | ro, rw |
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

Install the additional host tools for the VM suite. The NTFS userspace package supplies `mkntfs` to the test host only. In the guest, NTFS I/O goes through the kernel's `ntfs3` driver.

```sh
sudo apt-get install --no-install-recommends \
  python3 qemu-system-x86 seabios ovmf e2fsprogs dosfstools exfatprogs ntfs-3g shellcheck
./tests/core.sh
shellcheck -x build.sh system/init system/fnd system/live.bash tests/core.sh
python3 tests/vm.py
python3 tests/vm.py --uefi
python3 tests/vm.py --usb
python3 tests/vm.py --usb --uefi
```

The host suite runs Bash with a clean environment and empty `PATH`. The VM suite uses QEMU software emulation, 256 MiB RAM, a serial console and no network. Each run formats four new 96 MiB temporary regular files. It boots via GRUB, exercises commands and error paths, reads the boot medium, writes each filesystem, remounts it read-only, verifies its contents and rejects another write. The guest then powers off. No host block devices are passed through. Use `--iso PATH` to test a different build, `OVMF_DIR` for a custom OVMF location or `QEMU_BIOS_DIR` for a custom QEMU firmware directory.

## Design and extension

- [boot/early.cfg](boot/early.cfg) locates the `FND_LIVE` ISO label. [boot/grub.cfg](boot/grub.cfg) selects the local or serial Linux console. [build.sh](build.sh) produces BIOS and EFI boot images and packs the hybrid ISO with xorriso.
- [boot/modules](boot/modules) lists required drivers. The builder resolves dependencies against the extracted kernel, decompresses modules and records their load order. Add one module name per line, then rebuild and retest. A missing required module stops the build.
- [system/init](system/init) mounts devtmpfs, procfs and sysfs, loads modules, starts a new session with a controlling terminal and handles shutdown. Session statuses 80 and 81 request poweroff and reboot respectively.
- Add a core command in `dispatch` and update `fnd_help` and the host tests. For an OS service, extend `live_command`, `live_help` and the VM tests. Validate arguments and keep commands explicitly enumerated. Include any new source files in the ISO copy list.

### Limits and troubleshooting

- The target is Debian's generic x86-64 kernel. The image includes VirtIO block and SCSI, AHCI, PIIX, NVMe, common USB storage and keyboard drivers. It omits most firmware and hardware-specific modules. USB enumeration can take a few seconds. Retry `disks` if a drive is absent.
- If the serial terminal goes quiet, reboot and press `s` while the GRUB menu is visible. The default session uses the local keyboard and display.
- If APT reports a missing kernel candidate, refresh the Debian package indexes. If a driver fails, check `filesystems`, the boot messages and the module list. There is no runtime driver download.
- The root filesystem consumes RAM. Check `info` and `df` before large copies. There is no swap, network configuration, disk partitioner or permanent installation wizard.

## Components and source

The original FND scripts use the repository's [MIT license](LICENSE). The ISO carries a copy of the FND source under `/source/fnd`, Debian package versions in `/packages.txt`, source package metadata in `/source/debian.txt` and component notices under `/licenses`. Linux, GRUB, Bash, BusyBox and linked system libraries retain their own licenses.

The tested build used Linux `6.12.122+deb13-amd64`, Bash `5.2.37-2+b10`, BusyBox `1:1.37.0-6+b9` and GRUB `2.12-9+deb13u4`. To obtain upstream component source with Debian patches, enable matching Debian source indexes and use `apt-get source` with the exact source versions in the manifest, including the `Built-Using` entries. For versions no longer in the active indexes, use the [Debian snapshot archive](https://snapshot.debian.org/).
