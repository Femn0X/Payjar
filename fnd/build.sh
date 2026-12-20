#!/bin/bash
# Build the live medium as a normal user. Never mount or modify host disks.
set -euo pipefail
export LC_ALL=C
umask 022
cd -- "$(dirname -- "$0")"
base=$PWD
output=$base/out
grub=${GRUB_DIR:-/usr/lib/grub}
fail() { printf 'build: %s\n' "$*" >&2; exit 1; }
[[ $# == 0 ]] || fail 'Usage: ./build.sh (see README.md for environment options)'
for tool in dpkg-deb cpio gzip xz zstd depmod modprobe grub-mkimage grub-script-check \
            xorriso mformat mmd mcopy sha256sum; do
    command -v "$tool" >/dev/null || fail "missing $tool (see README.md)"
done
for platform in i386-pc x86_64-efi; do
    [[ -f $grub/$platform/linux.mod ]] || fail "missing GRUB $platform modules"
done
for script in system/{init,fnd,live.bash}; do bash -n "$script"; done
for file in boot/*.cfg; do grub-script-check "$file"; done

work=$(mktemp -d "$base/.build.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
pkg=$work/packages
sys=$work/sysroot
root=$work/root
iso=$work/iso
mkdir -p "$pkg" "$sys" "$root"/{bin,dev,etc,lib/modules,mnt,proc,root,run,sys,tmp} \
    "$iso"/{boot/grub,licenses,source/fnd} "$work/empty" "$output"
chmod 700 "$root/root"
chmod 1777 "$root/tmp"

# apt-get download does not install packages or run their maintainer scripts.
if [[ -n ${FND_PACKAGES:-} ]]; then
    pkg=$(cd -- "$FND_PACKAGES" && pwd)
else
    kernel_pkg=$(apt-cache depends linux-image-amd64 |
        awk '/Depends: linux-image-[0-9].*-amd64$/ && !found {print $2; found=1}')
    [[ -n $kernel_pkg ]] || fail 'no Debian amd64 kernel candidate, refresh APT indexes'
    (cd "$pkg" && apt-get download bash-static busybox-static "$kernel_pkg")
fi
declare -A seen=()
for deb in "$pkg"/*.deb; do
    [[ -f $deb ]] || fail "no .deb packages in $pkg"
    name=$(dpkg-deb -f "$deb" Package)
    case $name in
        bash-static|busybox-static) key=$name ;;
        linux-image-[0-9]*-amd64) key=kernel ;;
        *) fail "unexpected input $name" ;;
    esac
    [[ $(dpkg-deb -f "$deb" Architecture) == amd64 ]] || fail "$name is not amd64"
    [[ ! -v seen[$key] ]] || fail "multiple packages for $key"
    seen[$key]=1
    printf '%s %s\n' "$name" "$(dpkg-deb -f "$deb" Version)" >> "$iso/packages.txt"
    dpkg-deb -f "$deb" Package Source Version Built-Using >> "$iso/source/debian.txt"
    printf '\n' >> "$iso/source/debian.txt"
    dpkg-deb -x "$deb" "$sys"
    cp "$sys/usr/share/doc/$name/copyright" "$iso/licenses/$key.txt"
done
[[ ${#seen[@]} == 3 ]] || fail 'need one kernel, bash-static and busybox-static'
cp /usr/share/common-licenses/{GPL-2,GPL-3,LGPL-2.1} "$iso/licenses/"
cp "$grub/../../share/doc/grub-common/copyright" "$iso/licenses/grub.txt"
grub-mkimage --version >> "$iso/packages.txt"
grub-mkimage --version >> "$iso/source/debian.txt"
# Include only the reviewed distribution files, never the build environment.
cp --parents .gitignore LICENSE README.md build.sh boot/{early.cfg,grub.cfg,modules} \
    system/{fnd,init,live.bash,os-release} tests/{core.sh,vm.py} "$iso/source/fnd/"
cat "$iso/packages.txt"
kernels=("$sys"/boot/vmlinuz-*)
[[ ${#kernels[@]} == 1 && -s ${kernels[0]} ]] || fail 'expected a single bootable kernel'
release=${kernels[0]##*/vmlinuz-}
cp "${kernels[0]}" "$iso/boot/linux"
install -m 755 "$sys/usr/bin/bash-static" "$root/bin/bash"
install -m 755 "$sys/usr/bin/busybox" "$root/bin/busybox"
install -m 755 system/init "$root/init"
install -m 755 system/fnd "$root/bin/fnd"
cp system/live.bash "$root/lib/live.bash"
cp system/os-release "$root/etc/os-release"
ln -s /proc/self/mounts "$root/etc/mtab"

# Resolve dependencies against this kernel only. Flatten the ordered set so
# PID 1 can load it with insmod, without udev or the host's modprobe rules.
ln -s usr/lib "$sys/lib"
depmod -b "$sys" "$release"
while read -r driver _; do
    [[ -z $driver || $driver == \#* ]] && continue
    modprobe --show-depends -C "$work/empty" -d "$sys" -S "$release" "$driver"
done < boot/modules > "$work/deps"
while read -r action path; do
    [[ $action == builtin ]] && continue
    [[ $action == insmod && -f $path ]] || fail "unexpected module record $action $path"
    module=${path##*/}
    module=${module%.xz}
    module=${module%.zst}
    dest=$root/lib/modules/$module
    [[ ! -e $dest ]] || continue
    case $path in
        *.ko.xz) xz -dc "$path" > "$dest" ;;
        *.ko.zst) zstd -dq -c "$path" > "$dest" ;;
        *.ko) cp "$path" "$dest" ;;
        *) fail "unrecognized module format $path" ;;
    esac
    printf '%s\n' "$module" >> "$root/etc/modules"
done < "$work/deps"

(cd "$root" && find . -print0 | sort -z | cpio --null -o -H newc --owner=0:0 --quiet) |
    gzip -n -9 > "$iso/boot/initrd.gz"

# Embed the small subset of GRUB needed to locate and load the ISO.
cp boot/grub.cfg "$iso/boot/grub/"
common=(-c boot/early.cfg -p /boot/grub)
modules=(iso9660 part_gpt part_msdos normal linux search search_label test serial terminal echo)
grub-mkimage "${common[@]}" -d "$grub/i386-pc" -O i386-pc-eltorito \
    -o "$iso/boot/bios.img" biosdisk "${modules[@]}"
grub-mkimage "${common[@]}" -d "$grub/x86_64-efi" -O x86_64-efi \
    -o "$work/BOOTX64.EFI" fat efi_gop "${modules[@]}"
esp=$work/efi.img
mformat -i "$esp" -C -T 8192 ::
mmd -i "$esp" ::EFI ::EFI/BOOT
mcopy -i "$esp" "$work/BOOTX64.EFI" ::EFI/BOOT/
image=fnd-x86_64.iso
xorriso -as mkisofs -quiet -V FND_LIVE -R \
    --grub2-mbr "$grub/i386-pc/boot_hybrid.img" -partition_offset 16 \
    -b boot/bios.img --grub2-boot-info -no-emul-boot -boot-load-size 4 -boot-info-table \
    -append_partition 2 0xef "$esp" -appended_part_as_gpt \
    -eltorito-alt-boot -e '--interval:appended_partition_2:all::' -no-emul-boot \
    -o "$work/$image" "$iso"
(cd "$work" && sha256sum "$image" > "$image.sha256")
mv -f -- "$work/$image" "$work/$image.sha256" "$output/"
printf 'Built %s/%s\n' "$output" "$image"
