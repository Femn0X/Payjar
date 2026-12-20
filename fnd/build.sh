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
usage='Usage: ./build.sh [x86_64|x86|arm64|arm32]'
(( $# <= 1 )) || fail "$usage"
arch=${1-x86_64}
required=(kernel bash-static busybox-static)
case $arch in
    x86_64)
        deb_arch=amd64
        flavour=amd64
        efi=x86_64-efi
        loader=BOOTX64.EFI
        label=FND_LIVE
        ;;
    x86)
        deb_arch=i386
        flavour=686
        efi=i386-efi
        loader=BOOTIA32.EFI
        label=FND_X86
        required+=(ntfs-3g libntfs-3g89 libc6)
        ;;
    arm64)
        deb_arch=arm64
        flavour=arm64
        efi=arm64-efi
        loader=BOOTAA64.EFI
        label=FND_ARM64
        required+=(grub-efi-arm64-bin)
        ;;
    arm32)
        deb_arch=armhf
        flavour=armmp
        efi=arm-efi
        loader=BOOTARM.EFI
        label=FND_ARM32
        required+=(grub-efi-arm-bin)
        ;;
    *) fail "$usage" ;;
esac
for tool in dpkg-deb cpio gzip xz zstd depmod modprobe grub-mkimage grub-script-check \
            xorriso mformat mmd mcopy sha256sum; do
    command -v "$tool" >/dev/null || fail "missing $tool (see README.md)"
done
for script in system/{init,fnd,live.bash} boot/packages*.sh; do bash -n "$script"; done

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
elif [[ $arch != x86_64 ]]; then
    ./boot/packages.sh "$arch" "$pkg"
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
    if [[ $name == linux-image-[0-9]*-"$flavour" ]]; then
        key=kernel
    elif [[ $name != kernel && " ${required[*]} " == *" $name "* ]]; then
        key=$name
    else
        fail "unexpected input $name for $arch"
    fi
    [[ $(dpkg-deb -f "$deb" Architecture) == "$deb_arch" ]] || fail "$name is not $deb_arch"
    [[ ! -v seen[$key] ]] || fail "multiple packages for $key"
    seen[$key]=1
    printf '%s %s\n' "$name" "$(dpkg-deb -f "$deb" Version)" >> "$iso/packages.txt"
    dpkg-deb -f "$deb" Package Source Version Built-Using >> "$iso/source/debian.txt"
    printf '\n' >> "$iso/source/debian.txt"
    dpkg-deb -x "$deb" "$sys"
    cp "$sys/usr/share/doc/$name/copyright" "$iso/licenses/$key.txt"
done
for key in "${required[@]}"; do
    [[ -v seen[$key] ]] || fail "missing $deb_arch package for $key"
done
cp /usr/share/common-licenses/{GPL-2,GPL-3,LGPL-2.1} "$iso/licenses/"
if [[ $arch == arm* ]]; then
    # grub-mkimage is a host tool. Its modules must match the target CPU.
    grub=$sys/usr/lib/grub
    menu=boot/grub-arm.cfg
else
    [[ -f $grub/i386-pc/linux.mod ]] || fail 'missing GRUB i386-pc modules'
    cp "$grub/../../share/doc/grub-common/copyright" "$iso/licenses/grub.txt"
    menu=boot/grub.cfg
fi
[[ -f $grub/$efi/linux.mod ]] || fail "missing GRUB $efi modules"
grub-mkimage --version >> "$iso/packages.txt"
grub-mkimage --version >> "$iso/source/debian.txt"
# Include only the reviewed distribution files, never the build environment.
cp --parents .gitignore LICENSE README.md build.sh \
    boot/{early.cfg,grub.cfg,grub-arm.cfg,modules,packages.sh,packages-x86.sh} \
    system/{fnd,init,live.bash,os-release} tests/{core.sh,vm.py} "$iso/source/fnd/"
cat "$iso/packages.txt"
kernels=("$sys"/boot/vmlinuz-*)
[[ ${#kernels[@]} == 1 && -s ${kernels[0]} ]] || fail 'expected a single bootable kernel'
release=${kernels[0]##*/vmlinuz-}
cp "${kernels[0]}" "$iso/boot/linux"
# Bookworm uses /bin and /lib, while Trixie packages use /usr/bin and /usr/lib.
[[ -d $sys/bin ]] || ln -s usr/bin "$sys/bin"
[[ -d $sys/lib ]] || ln -s usr/lib "$sys/lib"
install -m 755 "$sys/bin/bash-static" "$root/bin/bash"
install -m 755 "$sys/bin/busybox" "$root/bin/busybox"
if [[ $arch == x86 ]]; then
    # The Bookworm 686 kernel omits ntfs3. Only this helper needs shared libraries.
    install -m 755 "$sys/bin/ntfs-3g" "$root/bin/"
    install -m 755 "$sys"/lib/i386-linux-gnu/{ld-linux.so.2,libc.so.6,libntfs-3g.so.89} "$root/lib/"
    cp /usr/share/common-licenses/LGPL-2 "$iso/licenses/"
fi
install -m 755 system/init "$root/init"
install -m 755 system/fnd "$root/bin/fnd"
cp system/live.bash "$root/lib/live.bash"
cp system/os-release "$root/etc/os-release"
ln -s /proc/self/mounts "$root/etc/mtab"

# Resolve dependencies against this kernel only. Flatten the ordered set so
# PID 1 can load it with insmod, without udev or the host's modprobe rules.
depmod -b "$sys" "$release"
while read -r driver family _; do
    [[ -z $driver || $driver == \#* ]] && continue
    case $family in
        '') ;;
        x86|arm) [[ $arch == "$family"* ]] || continue ;;
        *) fail "invalid CPU family $family for module $driver" ;;
    esac
    if [[ $arch == x86 && $driver == ntfs3 ]]; then driver=fuse; fi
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

# Distinct labels prevent GRUB from loading the other architecture's kernel
# when both drives are attached.
sed "s/@LABEL@/$label/g" boot/early.cfg > "$work/early.cfg"
sed "s/@ARCH@/$arch/g" "$menu" > "$iso/boot/grub/grub.cfg"
grub-script-check "$work/early.cfg"
grub-script-check "$iso/boot/grub/grub.cfg"
common=(-c "$work/early.cfg" -p /boot/grub)
modules=(iso9660 part_gpt part_msdos normal linux search search_label test serial terminal echo)
bios=()
if [[ $arch == x86* ]]; then
    grub-mkimage "${common[@]}" -d "$grub/i386-pc" -O i386-pc-eltorito \
        -o "$iso/boot/bios.img" biosdisk "${modules[@]}"
    bios=(--grub2-mbr "$grub/i386-pc/boot_hybrid.img"
          -b boot/bios.img --grub2-boot-info -no-emul-boot -boot-load-size 4
          -boot-info-table -eltorito-alt-boot)
fi
grub-mkimage "${common[@]}" -d "$grub/$efi" -O "$efi" \
    -o "$work/$loader" fat efi_gop "${modules[@]}"
esp=$work/efi.img
mformat -i "$esp" -C -T 8192 ::
mmd -i "$esp" ::EFI ::EFI/BOOT
mcopy -i "$esp" "$work/$loader" ::EFI/BOOT/
image=fnd-$arch.iso
xorriso -as mkisofs -quiet -V "$label" -R -partition_offset 16 "${bios[@]}" \
    -append_partition 2 0xef "$esp" -appended_part_as_gpt \
    -e '--interval:appended_partition_2:all::' -no-emul-boot \
    -o "$work/$image" "$iso"
(cd "$work" && sha256sum "$image" > "$image.sha256")
mv -f -- "$work/$image" "$work/$image.sha256" "$output/"
printf 'Built %s/%s\n' "$output" "$image"
