#!/bin/bash
# Add the Linux services to an FND session, only when started by init.
[[ $PPID == 1 && -x /bin/busybox && -r /bin/fnd ]] || exit 1
# shellcheck source=system/fnd
source /bin/fnd

live_help() {
    printf '%s\n' \
        'Live system' \
        '  mkdir DIR       rmdir DIR        rm FILE         df' \
        '  cp FILE NEW     mv FILE NEW      sync            hostname [NAME]' \
        '  mount /dev/DEVICE ext4|fat32|exfat|ntfs|iso9660 [ro|rw]' \
        '  umount /mnt/DEVICE               reboot          poweroff'
}

mount_disk() {
    local device=$1 fs=$2 mode=${3-ro} target flags path driver options
    local -a mount_cmd
    [[ $device =~ ^/dev/[a-zA-Z0-9_-]+$ && -b $device ]] ||
        { fnd_error 'specify a block device from /dev'; return; }
    [[ $mode == ro || $mode == rw ]] || { usage 'mount DEVICE TYPE [ro|rw]'; return; }
    flags=$mode,nosuid,nodev,noexec
    case $fs in
        ntfs|ntfs3) fs=ntfs3 ;;
        fat32|vfat) fs=vfat ;;
        ext4) if [[ $mode == ro ]]; then flags+=,noload; fi ;;
        exfat) ;;
        iso9660) [[ $mode == ro ]] || { fnd_error 'ISO media are read-only'; return; } ;;
        *) fnd_error 'unsupported filesystem'; return ;;
    esac
    target=/mnt/${device##*/}
    if [[ $fs == ntfs3 && -x /bin/ntfs-3g ]]; then
        # i686 uses the FUSE driver. Never replay a dirty NTFS journal here.
        mount_cmd=(/bin/ntfs-3g -o "$flags,norecover")
    else
        mount_cmd=(/bin/busybox mount -i -t "$fs" -o "$flags")
    fi
    # mkdir refuses an existing path, including a symlink or an active mount.
    /bin/busybox mkdir -- "$target" || return
    if ! "${mount_cmd[@]}" "$device" "$target"; then
        /bin/busybox rmdir -- "$target"
        fnd_error "mount failed for $device"
        return
    fi
    # A driver can fall back to read-only. Report what Linux actually mounted.
    while read -r _ path driver options _; do
        [[ $path == "$target" ]] || continue
        printf 'Mounted %s at %s (%s, %s)\n' "$device" "$target" "$driver" "${options%%,*}"
        return
    done </proc/mounts
    fnd_error "cannot confirm mount at $target, check mounts"
}

live_command() {
    local cmd=$1
    shift
    case $cmd in
        mkdir|rmdir|rm)
            (($# == 1)) || { usage "$cmd PATH"; return; }
            /bin/busybox "$cmd" -- "$1" ;;
        cp|mv)
            (($# == 2)) || { usage "$cmd FILE NEW"; return; }
            [[ -f $1 && ! -L $1 ]] || { fnd_error 'expected a regular source file'; return; }
            [[ ! -e $2 && ! -L $2 ]] || { fnd_error 'destination already exists'; return; }
            /bin/busybox "$cmd" -nT -- "$1" "$2" ;;
        mount)
            (($# == 2 || $# == 3)) || { usage 'mount DEVICE TYPE [ro|rw]'; return; }
            mount_disk "$@" ;;
        umount)
            [[ $# == 1 && $1 =~ ^/mnt/[a-zA-Z0-9_-]+$ && ! -L $1 ]] ||
                { usage 'umount /mnt/DEVICE'; return; }
            /bin/busybox umount "$1" && /bin/busybox rmdir -- "$1" ;;
        hostname)
            if (($# == 0)); then
                show_text /proc/sys/kernel/hostname
            elif [[ $# == 1 && $1 =~ ^[a-zA-Z0-9]([a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?$ ]]; then
                printf '%s\n' "$1" > /proc/sys/kernel/hostname
            else
                usage 'hostname [NAME]'
            fi ;;
        df|sync|poweroff|reboot)
            (($# == 0)) || { usage "$cmd"; return; }
            case $cmd in
                df) /bin/busybox df -hT ;;
                sync) /bin/busybox sync ;;
                poweroff) exit 80 ;;
                reboot) exit 81 ;;
            esac ;;
        *) fnd_error "unknown command '$cmd' (try help)"; return 127 ;;
    esac
}

printf 'Live root session  |  RAM resets at boot  |  Disks default to read-only\n'
fnd_main
exit 0
