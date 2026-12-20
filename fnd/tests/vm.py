#!/usr/bin/env python3
"""Boot the actual ISO and exercise FND over the emulated UART."""
import argparse
import os
from pathlib import Path
import re
import select
import shutil
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
FILESYSTEMS = {
    "ext4": ("ext4", ["mkfs.ext4", "-F", "-q"]),
    "fat32": ("vfat", ["mkfs.fat", "-F", "32"]),
    "exfat": ("exfat", ["mkfs.exfat"]),
    "ntfs": ("ntfs3", ["mkntfs", "-F", "-Q"]),
}


def check(condition, message):
    if not condition:
        raise RuntimeError(message)


def make_drives(directory):
    """Format only new regular files in this run's private temporary directory."""
    args = []
    for fs, (_, command) in FILESYSTEMS.items():
        path = directory / (fs + ".img")
        with path.open("xb") as disk:
            disk.truncate(96 * 1024 * 1024)
        result = subprocess.run([*command, path], stdout=subprocess.PIPE,
                                stderr=subprocess.STDOUT, text=True)
        check(result.returncode == 0, result.stdout)
        args.extend(["-drive", f"file={path},if=virtio,format=raw"])
    return args


class Console:
    def __init__(self, process):
        self.process = process
        self.buffer = b""

    def until(self, marker, seconds=45):
        deadline = time.monotonic() + seconds
        while marker not in self.buffer:
            timeout = max(0, deadline - time.monotonic())
            ready, _, _ = select.select([self.process.stdout], [], [], timeout)
            if not ready:
                raise RuntimeError(f"timeout waiting for {marker!r}: {self.buffer[-1600:]!r}")
            data = os.read(self.process.stdout.fileno(), 8192)
            if not data:
                raise RuntimeError(f"unexpected end of serial output: {self.buffer[-1600:]!r}")
            self.buffer += data
        result, _, self.buffer = self.buffer.partition(marker)
        return result.decode(errors="replace").replace("\r", "")

    def send(self, data):
        self.process.stdin.write(data.encode())
        self.process.stdin.flush()

    def command(self, line, expected=None, prompt="fnd /root > "):
        self.send(line + "\r")
        response = self.until(prompt.encode(), 15)
        # Discard the echoed input so it cannot satisfy an output assertion.
        echo, _, output = response.partition("\n")
        check(echo.endswith(line), f"unexpected echo for {line!r}: {response!r}")
        output = output.strip()
        if expected is None:
            check(not output, f"{line}: {output}")
        else:
            check(expected in output, f"{line}: missing {expected!r}: {output!r}")
        return output


def exercise(console, args):
    console.until(b"Serial console")
    console.send("s")
    boot = console.until(b"fnd /root > ", 90)
    check("Flexible Native Distribution" in boot and "Driver unavailable:" not in boot, boot)
    cmd = console.command
    cmd("help", "Live system")
    kernel = cmd("info", "Kernel     Linux")
    expected_release = "-686 (i686-" if args.arch == "x86" else "-amd64 (x86_64-"
    check(expected_release in kernel, f"wrong kernel for {args.arch}: {kernel}")
    cpuinfo = cmd("cat /proc/cpuinfo", "vendor_id")
    vendor = re.search(r"^vendor_id\s*:\s*(\S+)", cpuinfo, re.M).group(1)
    if args.vendor:
        check(vendor == args.vendor, f"expected {args.vendor}, saw {vendor}")
    print(f"CPU {args.cpu} ({vendor})")
    print(kernel, flush=True)
    cmd("hostname fnd-test")
    cmd("hostname", "fnd-test")
    cmd("config umask 077")
    cmd("config", "umask 0077")
    cmd("config prompt lab", prompt="lab /root > ")
    cmd("config prompt fnd")
    cmd("mkdir work")
    cmd("cd work", prompt="fnd /root/work > ")
    cmd("pwd", "/root/work", prompt="fnd /root/work > ")
    cmd("cd")
    cmd('write "work/a b" "one two"')
    cmd(r"append work/a\ b three")
    cmd('cp "work/a b" work/c')
    cmd("mv work/c work/d")
    cmd("cat work/d", "one two\nthree")
    cmd("rm work/d")
    cmd('rm "work/a b"')
    cmd("rmdir work")
    cmd("mount /dev/null ntfs rw", "block device")
    cmd("mount /dev/vda ext4 wrong", "usage:")
    cmd("unknown", "unknown command")
    cmd("write 'broken", "unclosed quote")
    medium = "sda" if args.usb else "sr0"
    for _ in range(20):  # USB mass storage probes asynchronously.
        if medium in cmd("disks", "vda").split():
            break
        time.sleep(0.25)
    cmd(f"mount /dev/{medium} iso9660", "iso9660, ro")
    cmd(f"cat /mnt/{medium}/packages.txt", "linux-image-")
    cmd(f"ls /mnt/{medium}/source/fnd", "README.md")
    cmd("df", f"/mnt/{medium}")
    cmd(f"umount /mnt/{medium}")
    drivers = cmd("filesystems", "ext4").split()
    disks = cmd("disks", "vda").split()
    for letter, (fs, (driver, _)) in zip("abcd", FILESYSTEMS.items()):
        if fs == "ntfs" and args.arch == "x86":
            driver = "fuseblk"
        dev, target = f"/dev/vd{letter}", f"/mnt/vd{letter}"
        check(driver in drivers and f"vd{letter}" in disks, f"missing {driver} or {dev}")
        cmd(f"mount {dev} {fs} rw", f"{driver}, rw")
        data = cmd("mounts", f"{target} {driver} rw,")
        options = re.search(rf" {target} {driver} (\S+)", data).group(1).split(",")
        check({"nodev", "nosuid", "noexec"} <= set(options), data)
        cmd(f"write {target}/hello.txt FND-{fs}")
        cmd("sync")
        cmd(f"umount {target}")
        cmd(f"mount {dev} {fs}", f"{driver}, ro")
        cmd("mounts", f"{target} {driver} ro,")
        cmd(f"append {target}/hello.txt forbidden", "Read-only file system")
        check(cmd(f"cat {target}/hello.txt", f"FND-{fs}") == f"FND-{fs}",
              f"{fs} readback failed")
        cmd(f"umount {target}")
        print(f"PASS {fs} ({driver}): write, remount, read, reject read-only append", flush=True)
    console.send("exit\r")
    console.until(b"fnd /root > ", 20)
    cmd("config", "umask 0022")
    console.send("poweroff\r")
    console.until(b"Power down", 20)
    check(console.process.wait(timeout=15) == 0, "QEMU failed on poweroff")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--uefi", action="store_true", help="use OVMF instead of SeaBIOS")
    parser.add_argument("--usb", action="store_true", help="boot from a virtual USB stick")
    parser.add_argument("--arch", choices=("x86", "x86_64"), default="x86_64")
    parser.add_argument("--cpu", help="QEMU CPU model and optional feature overrides")
    parser.add_argument("--vendor", help="verify this CPUID vendor string inside the guest")
    parser.add_argument("--iso", type=Path)
    args = parser.parse_args()
    ia32 = args.arch == "x86"
    args.iso = args.iso or ROOT / "out" / f"fnd-{args.arch}.iso"
    args.cpu = args.cpu or ("qemu32" if ia32 else "qemu64")
    emulator = "qemu-system-i386" if ia32 else "qemu-system-x86_64"
    check(args.iso.is_file(), f"missing ISO: {args.iso}")
    with tempfile.TemporaryDirectory(prefix="fnd-vm-") as temp:
        directory = Path(temp)
        command = [emulator, "-machine", "accel=tcg", "-cpu", args.cpu, "-m", "256",
                   "-display", "none", "-serial", "stdio", "-monitor", "none",
                   "-nic", "none", "-no-reboot"]
        if args.usb:
            command += ["-device", "qemu-xhci", "-drive",
                        f"if=none,id=stick,format=raw,file={args.iso},readonly=on",
                        "-device", "usb-storage,drive=stick,bootindex=1"]
        else:
            command += ["-boot", "d", "-cdrom", str(args.iso)]
        if "QEMU_BIOS_DIR" in os.environ:
            command.extend(["-L", os.environ["QEMU_BIOS_DIR"]])
        if args.uefi:
            ovmf = Path(os.environ.get("OVMF_DIR", "/usr/share/OVMF"))
            prefix = "OVMF32" if ia32 else "OVMF"
            nvram = directory / "vars.fd"
            shutil.copyfile(ovmf / f"{prefix}_VARS_4M.fd", nvram)
            command += ["-drive", f"if=pflash,unit=0,format=raw,readonly=on,file={ovmf}/{prefix}_CODE_4M.fd",
                        "-drive", f"if=pflash,unit=1,format=raw,file={nvram}"]
        command.extend(make_drives(directory))
        with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.STDOUT) as vm:
            try:
                exercise(Console(vm), args)
            finally:
                if vm.poll() is None:
                    vm.kill()
        print("PASS", "UEFI" if args.uefi else "BIOS", "USB" if args.usb else "CD",
              "boot, commands and shutdown")


if __name__ == "__main__":
    main()
