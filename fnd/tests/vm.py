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
from typing import NamedTuple

ROOT = Path(__file__).resolve().parents[1]


class Target(NamedTuple):
    emulator: str
    cpu: str
    machine: str
    firmware: str
    release: str


TARGETS = {
    "x86": Target("i386", "qemu32", "pc", "OVMF32", "-686 (i686-"),
    "x86_64": Target("x86_64", "qemu64", "pc", "OVMF", "-amd64 (x86_64-"),
    "arm32": Target("arm", "cortex-a15", "virt,highmem=off", "AAVMF32", "-armmp (arm-"),
    "arm64": Target("aarch64", "cortex-a57", "virt", "AAVMF", "-arm64 (aarch64-"),
}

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
        # Explicit PCI placement keeps vda..vdd in the same order on ARM and x86.
        args.extend(["-drive", f"file={path},if=none,id={fs},format=raw",
                     "-device", f"virtio-blk-pci,drive={fs}"])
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
    arm = args.arch.startswith("arm")
    console.until(b"Serial console", 90 if arm else 45)
    if not arm:  # ARM should reach the PL011 console without a key press.
        console.send("s")
    boot = console.until(b"fnd /root > ", 90)
    check("Flexible Native Distribution" in boot and "Driver unavailable:" not in boot, boot)
    cmd = console.command
    cmd("help", "Live system")
    kernel = cmd("info", "Kernel     Linux")
    expected_release = TARGETS[args.arch].release
    check(expected_release in kernel, f"wrong kernel for {args.arch}: {kernel}")
    field = "CPU implementer" if arm else "vendor_id"
    cpuinfo = cmd("cat /proc/cpuinfo", field)
    vendor = re.search(rf"^{field}\s*:\s*(\S+)", cpuinfo, re.M).group(1)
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


def firmware_args(target, directory):
    arm = target.firmware.startswith("AA")
    family = "AAVMF" if arm else "OVMF"
    folder = Path(os.environ.get(f"{family}_DIR", f"/usr/share/{family}"))
    suffix = "" if arm else "_4M"
    code = folder / f"{target.firmware}_CODE{suffix}.fd"
    template = folder / f"{target.firmware}_VARS{suffix}.fd"
    nvram = directory / "vars.fd"
    check(code.is_file() and template.is_file(), f"missing {code} or {template}")
    shutil.copyfile(template, nvram)
    return ["-drive", f"if=pflash,unit=0,format=raw,readonly=on,file={code}",
            "-drive", f"if=pflash,unit=1,format=raw,file={nvram}"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--uefi", action="store_true", help="use UEFI on x86 (always enabled on ARM)")
    parser.add_argument("--usb", action="store_true", help="boot from a virtual USB stick")
    parser.add_argument("--arch", choices=TARGETS, default="x86_64")
    parser.add_argument("--interactive", action="store_true", help="open a serial session without test disks")
    parser.add_argument("--cpu", help="QEMU CPU model and optional feature overrides")
    parser.add_argument("--vendor", help="verify the CPUID vendor or ARM implementer ID")
    parser.add_argument("--iso", type=Path)
    args = parser.parse_args()
    arm = args.arch.startswith("arm")
    target = TARGETS[args.arch]
    args.uefi = args.uefi or arm
    args.iso = args.iso or ROOT / "out" / f"fnd-{args.arch}.iso"
    args.cpu = args.cpu or target.cpu
    check(args.iso.is_file(), f"missing ISO: {args.iso}")
    with tempfile.TemporaryDirectory(prefix="fnd-vm-") as temp:
        directory = Path(temp)
        command = [f"qemu-system-{target.emulator}", "-machine", f"{target.machine},accel=tcg",
                   "-cpu", args.cpu, "-m", "512" if arm else "256",
                   "-display", "none", "-serial", "stdio", "-monitor", "none",
                   "-nic", "none"]
        if args.usb:
            command += ["-device", "qemu-xhci", "-drive",
                        f"if=none,id=stick,format=raw,file={args.iso},readonly=on",
                        "-device", "usb-storage,drive=stick,bootindex=1"]
        elif arm:
            command += ["-device", "virtio-scsi-pci,id=scsi",
                        "-drive", f"if=none,id=cdrom,media=cdrom,format=raw,file={args.iso},readonly=on",
                        "-device", "scsi-cd,bus=scsi.0,drive=cdrom,bootindex=1"]
        else:
            command += ["-boot", "d", "-cdrom", str(args.iso)]
        if not arm and "QEMU_BIOS_DIR" in os.environ:
            command.extend(["-L", os.environ["QEMU_BIOS_DIR"]])
        if args.uefi:
            command.extend(firmware_args(target, directory))
        if args.interactive:
            hint = "Wait for the serial console." if arm else "Select Serial console with s at GRUB."
            print(hint, "Use poweroff to exit.", flush=True)
            subprocess.run(command, check=True)
            return
        command.append("-no-reboot")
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
