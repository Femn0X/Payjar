#!/bin/bash
# Fetch a complete i386 guest from Bookworm without changing host repositories,
# installed packages, architectures, APT lists or caches.
set -euo pipefail
export LC_ALL=C
[[ $# == 1 ]] || { printf 'Usage: %s EMPTY_PACKAGE_DIRECTORY\n' "$0" >&2; exit 2; }
cd -- "$1"
state=$(mktemp -d "$PWD/.apt.XXXXXXXX")
trap 'rm -rf -- "$state"' EXIT
mkdir -p "$state"/{empty,lists/partial,archives/partial}
touch "$state/status"
keyring=/usr/share/keyrings/debian-archive-keyring.gpg
cat > "$state/sources.list" <<EOF
deb [arch=i386 signed-by=$keyring] https://deb.debian.org/debian bookworm main
deb [arch=i386 signed-by=$keyring] https://deb.debian.org/debian-security bookworm-security main
EOF

# Isolate this APT invocation from host update hooks and multiarch settings.
export APT_CONFIG=$state/apt.conf
cat > "$APT_CONFIG" <<'EOF'
Dir::Etc::parts "";
Dir::Etc::main "/dev/null";
APT::Architecture "i386";
APT::Architectures { "i386"; };
Acquire::Languages "none";
EOF
options=(-o "Dir::Etc::sourcelist=$state/sources.list" -o "Dir::Etc::sourceparts=$state/empty"
         -o "Dir::State::status=$state/status" -o "Dir::State::lists=$state/lists"
         -o "Dir::Cache=$state/" -o "Dir::Cache::archives=$state/archives" -o "Dir::Log=$state/")
apt-get "${options[@]}" -o APT::Update::Error-Mode=any update
kernel=$(apt-cache "${options[@]}" depends linux-image-686 |
    awk '/Depends: linux-image-[0-9].*-686$/ && !found {print $2; found=1}')
[[ -n $kernel ]] || { printf 'No Bookworm i686 kernel candidate\n' >&2; exit 1; }
apt-get "${options[@]}" download "$kernel" bash-static busybox-static ntfs-3g libntfs-3g89 libc6
