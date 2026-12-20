#!/bin/bash
# Cross-build from authenticated target packages without changing the host's
# installed architectures, repositories, package database or APT cache.
set -euo pipefail
export LC_ALL=C
usage() { printf 'Usage: %s x86|arm32|arm64 EMPTY_PACKAGE_DIRECTORY\n' "$0" >&2; exit 2; }
[[ $# == 2 ]] || usage
case $1 in
    x86)   arch=i386;  suite=bookworm; flavour=686;   extra=(ntfs-3g libntfs-3g89 libc6) ;;
    arm32) arch=armhf; suite=trixie;   flavour=armmp; extra=(grub-efi-arm-bin) ;;
    arm64) arch=arm64; suite=trixie;   flavour=arm64; extra=(grub-efi-arm64-bin) ;;
    *) usage ;;
esac
cd -- "$2"
state=$(mktemp -d "$PWD/.apt.XXXXXXXX")
trap 'rm -rf -- "$state"' EXIT
mkdir -p "$state"/{empty,lists/partial,archives/partial}
touch "$state/status"
keyring=/usr/share/keyrings/debian-archive-keyring.gpg
cat > "$state/sources.list" <<EOF
deb [arch=$arch signed-by=$keyring] https://deb.debian.org/debian $suite main
deb [arch=$arch signed-by=$keyring] https://deb.debian.org/debian-security $suite-security main
EOF

# Isolate this APT invocation from host update hooks and multiarch settings.
export APT_CONFIG=$state/apt.conf
cat > "$APT_CONFIG" <<EOF
Dir::Etc::parts "";
Dir::Etc::main "/dev/null";
APT::Architecture "$arch";
APT::Architectures { "$arch"; };
Acquire::Languages "none";
EOF
options=(-o "Dir::Etc::sourcelist=$state/sources.list" -o "Dir::Etc::sourceparts=$state/empty"
         -o "Dir::State::status=$state/status" -o "Dir::State::lists=$state/lists"
         -o "Dir::Cache=$state/" -o "Dir::Cache::archives=$state/archives" -o "Dir::Log=$state/")
apt-get "${options[@]}" -o APT::Update::Error-Mode=any update
kernel=$(apt-cache "${options[@]}" depends "linux-image-$flavour" |
    awk -v suffix="-$flavour" '$1=="Depends:" && $2 ~ ("^linux-image-[0-9].*" suffix "$") && !found {print $2; found=1}')
[[ -n $kernel ]] || { printf 'No %s kernel candidate for %s\n' "$suite" "$flavour" >&2; exit 1; }
apt-get "${options[@]}" download "$kernel" bash-static busybox-static "${extra[@]}"
