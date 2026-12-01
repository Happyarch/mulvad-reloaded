#!/usr/bin/env bash
# Run a test in a disposable Arch Linux guest without a virtual network adapter.
set -euo pipefail

if (( $# < 2 )); then
    echo "Usage: $0 KERNEL_RELEASE TEST.py|TEST.sh [EXTRA_EXECUTABLE|RESOURCE_DIRECTORY ...] [-- TEST_ARG ...]" >&2
    exit 2
fi

release=$1
suite=$2
shift 2
modules="/usr/lib/modules/$release"
if [[ ! -r "$modules/vmlinuz" || ! -f "$suite" ]]; then
    echo 'The kernel release must be installed and the test file must exist.' >&2
    exit 2
fi
case "$suite" in
    *.py) runner=python3 ;;
    *.sh) runner=bash ;;
    *) echo 'The test must be a Python or Bash script.' >&2; exit 2 ;;
esac

temp=$(mktemp -d)
trap 'rm -rf -- "$temp"' EXIT
root="$temp/root"
mkdir -p "$root"/{dev,etc,proc,run,sys,tmp,usr/bin,usr/lib,usr/lib64,var}
for dir in bin sbin lib lib64; do
    target=$dir
    [[ "$dir" != sbin ]] || target=bin
    ln -s "usr/$target" "$root/$dir"
done
ln -s /run "$root/var/run"

copy_file() {
    local source=$1
    local destination=${2:-$source}
    mkdir -p "$root${destination%/*}"
    cp -L "$source" "$root$destination"
}

copy_executable() {
    local source=$1
    local library
    copy_file "$source" "/usr/bin/${source##*/}"
    # ldd returns nonzero for statically linked test binaries.
    while IFS= read -r library; do
        copy_file "$library"
    done < <(ldd "$source" | awk '/=> \// {print $3} $1 ~ /^\// {print $1}')
}

for command in bash cat cut env grep ip mkdir modprobe mount nft od ping python3 readlink     sed setpriv sh sleep stat tcpdump timeout umount unshare; do
    copy_executable "$(command -v "$command")"
done
while (( $# > 0 )) && [[ "$1" != -- ]]; do
    input=$1
    shift
    if [[ -d "$input" ]]; then
        mkdir -p "$root/resources"
        cp -a "$input/." "$root/resources/"
    else
        copy_executable "$(realpath "$input")"
    fi
done
if (( $# > 0 )); then
    shift
fi
touch "$root/arguments"
if (( $# > 0 )); then
    printf '%s\0' "$@" > "$root/arguments"
fi

stdlib=$(python3 -c 'import sysconfig; print(sysconfig.get_path("stdlib"))')
mkdir -p "$root$stdlib"
(
    cd "$stdlib"
    tar --exclude=site-packages --exclude=test --exclude=__pycache__ -cf - .
) | tar -xf - -C "$root$stdlib"

for module in veth tun wireguard nf_tables nf_conntrack nf_defrag_ipv4 nf_defrag_ipv6     nft_chain_nat nft_ct nft_reject_inet nft_fib_inet nft_log; do
    while read -r action path; do
        [[ "$action" != insmod ]] || copy_file "$path"
    done < <(modprobe --show-depends --set-version "$release" "$module" 2>/dev/null)
done
for metadata in "$modules"/modules.*; do
    copy_file "$metadata"
done

cp "$suite" "$root/suite"
printf '%s\n' "$runner" > "$root/runner"
cat > "$root/init" <<'GUEST'
#!/bin/bash
set -eu
export PATH=/usr/bin
mount -t devtmpfs devtmpfs /dev
mount -t proc proc /proc
mount -t sysfs sysfs /sys
mount -t tmpfs tmpfs /run
ip link set lo up
modprobe veth
modprobe tun
modprobe wireguard
modprobe nf_tables

result=0
mapfile -d '' -t arguments < /arguments
"$(cat /runner)" /suite "${arguments[@]}" || result=$?
printf 'MULLVAD_GUEST_RESULT=%d\n' "$result"
echo o > /proc/sysrq-trigger
exec sleep infinity
GUEST
chmod +x "$root/init"
(
    cd "$root"
    find . -print0 | cpio --null --quiet -o -H newc | gzip -1 > "$temp/initramfs.cpio.gz"
)

timeout 120 qemu-system-x86_64 -accel tcg -m 768M -smp 2 -display none \
    -serial stdio -monitor none -no-reboot -nic none -kernel "$modules/vmlinuz" \
    -initrd "$temp/initramfs.cpio.gz" -append 'console=ttyS0 quiet loglevel=3 panic=1 mullvad_selective_lab=1' \
    | tee "$temp/guest.log"
grep -qx $'MULLVAD_GUEST_RESULT=0\r' "$temp/guest.log"
