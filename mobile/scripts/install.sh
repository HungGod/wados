#!/usr/bin/env bash
# Puts WadOS on the phone. The steps, in order; the two that write to it want
# the word `write` as well, and its owner's yes each time (docs/SAFETY.md).
#
#   install.sh prepare            on this computer: the system in a filesystem of the phone's exact size
#   install.sh slot               Android or fastboot: is the slot marked as working?
#   install.sh ram                fastboot to the small root, from RAM: it writes nothing
#   install.sh check              it's the phone of the backup, nothing is mounted, no disk can be written
#   install.sh boot_a write       WRITES boot_a: the boot stage. Android's data stays
#   install.sh userdata write     WRITES userdata: ERASES ANDROID'S DATA, and puts WadOS there
#   install.sh stock write        WRITES boot_a: the backup's, for Android again
#   install.sh vm                 all of it on the virtual phone, and its first start
#
# On its first start the phone asks for Wi-Fi, a name and a PIN. Until then its
# account has a password nobody knows. What's the phone's own (firmware, the
# Wi-Fi in private/wifi.txt) is put together in private/, sent to it alone, and removed.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
cache="${WADOS_MOBILE_CACHE:-${HOME}/.cache/wados-mobile}"; serial="$(cat "${cache}/usb-serial")"
private="${WADOS_MOBILE_PRIVATE:-${HOME}/.local/share/wados-mobile/private}"
out="${cache}/out/install" vm=wados-phone-install-vm
builder=localhost/wados-mobile-builder:44 vmbox=localhost/wados-phone-vm:44
virtual="${WADOS_INSTALL_VM:-}"
die() { echo "install.sh: $*" >&2; exit 1; }
say() { echo "$(date +%T) $*"; }
backup="$(find "${private}/${serial}" -mindepth 2 -maxdepth 2 -name COMPLETE -printf '%h\n' | sort | tail -n1)"
[[ -n "${backup}" ]] || die "no complete backup of this phone"
bytes() { awk -v n="$1" '$1 == n { print $3 }' "${backup}/partitions.txt"; }

# ---- to the phone: adb, or the virtual one's port
raw() {
    if [[ -n "${virtual}" ]]; then
        podman exec -i "${vm}" bash -c 'exec 3<> /dev/tcp/127.0.0.1/5000; cat >&3; cat <&3' <<< "$1; exit"
    else
        timeout "${T:-60}" adb -s "${serial}" shell "$1" < /dev/null
    fi
}
# A command's words, and its own verdict: adb's isn't always it.
on() {
    local o; o="$(raw "{ $1; } 2>&1; r=\$?; echo; echo rc=\$r" | tr -d '\r')" || die "the phone doesn't answer"
    o="$(raw_rc "${o}")" || { echo "${o}" >&2; return 1; }
    [[ -z "${o}" ]] || echo "${o}"
}
raw_rc() { sed '$d' <<< "$1" | sed '${/^$/d}'; [[ "$(tail -n1 <<< "$1")" == rc=0 ]]; }
part() { on "/tmp/on-phone $*"; }
send() { # from stdin, to a file there
    if [[ -n "${virtual}" ]]; then
        raw "rm -f $1.ok"; podman exec -i "${vm}" bash -c '{ echo "$1"; cat; } > /dev/tcp/127.0.0.1/5001' _ "$1"
        for _ in $(seq 300); do [[ "$(raw "ls $1.ok")" == *.ok ]] && return; sleep 0.2; done
        die "$1 didn't arrive"
    fi
    timeout 300 adb -s "${serial}" shell -T "cat > $1"
}

prepare() {
    [[ "$(bytes userdata)" =~ ^[0-9]+$ ]] || die "how large is userdata?"
    [[ -f "${cache}/out/wadspace-base.tar" && -f "${cache}/out/boot.img" ]] || die "build.sh wadspace, and boot"
    [[ -n "${KEEP:-}" ]] || BARE=1 VM_DIR="${out}" SIZE="$(bytes userdata)" "${here}/scripts/vm.sh" install
    rm -rf "${out:?}/parts"; mkdir -p "${out}/parts"
    podman run --rm --network none --security-opt label=disable -v "${out}:/vm" -v "${cache}/out:/out:ro" -v "${here}/install:/src:ro" "${builder}" bash -euc '
        e2fsck -fn /vm/userdata.img > /vm/fsck.log 2>&1 || { cat /vm/fsck.log; exit 1; }
        dumpe2fs /vm/userdata.img > /vm/dumpe2fs.txt 2> /dev/null
        python3 -I /src/pack.py map /vm/userdata.img /vm/dumpe2fs.txt /vm/parts
        # As large as the partition and made as stock makes its own: a footer with the hash, no key.
        cp /out/boot.img /vm/boot_a.img
        avbtool add_hash_footer --image /vm/boot_a.img --partition_name boot --partition_size "$1"
        ln -s /vm/boot_a.img /tmp/boot.img # it looks for a file with the name in the footer
        avbtool verify_image --image /tmp/boot.img > /dev/null' _ "$(bytes boot_a)"
    ls -lh "${out}/boot_a.img"
}

in_fastboot() { [[ "$(timeout 5 fastboot devices)" == *"${serial}"* ]]; }
to_fastboot() {
    in_fastboot || timeout 20 adb -s "${serial}" reboot bootloader
    for _ in $(seq 40); do in_fastboot && return; sleep 1; done
    die "the phone isn't in fastboot"
}
getvar() { timeout 10 fastboot -s "${serial}" getvar "$1" 2>&1 | sed -n "s/^$1: *//p"; }
slot() {
    to_fastboot
    local v; for v in current-slot slot-successful:_a slot-unbootable:_a slot-retry-count:_a unlocked battery-soc-ok battery-voltage; do echo "${v}: $(getvar "${v}")"; done
    [[ "$(getvar current-slot)" == a && "$(getvar slot-successful:_a)" == yes ]] || die "slot A isn't marked as working: start Android once, and look again"
}

ram() { "${here}/scripts/ram.sh" small; }

check() {
    [[ -f "${out}/parts/zeros.map" && -f "${out}/boot_a.img" ]] || die "nothing to write: install.sh prepare"
    [[ "$(on 'uname -r; touch /tmp/keep')" == *wados-phone* ]] || die "the phone isn't in the RAM image's small root"
    [[ "$(on 'cat /etc/usb-serial')" == "${serial}" ]] || die "another phone"
    send /tmp/on-phone < "${here}/install/on-phone"; on 'chmod 755 /tmp/on-phone; grep -q " /ram " /proc/mounts || { mkdir -p /ram; mount -t tmpfs -o size=2g ram /ram; }' > /dev/null
    # For its first minute or so rescue/init locks every disk again each second:
    # a write in that time is refused halfway (the first install, 2026-12-30).
    [[ -n "${virtual}" ]] || while (($(on 'cut -d. -f1 /proc/uptime') < 120)); do sleep 3; done
    local p d; d="$(part disks)"; [[ "${d}" == checked ]] || die "these can be written: ${d}"
    for p in userdata boot_a; do [[ "$(part part "${p}" | cut -d' ' -f2)" == "$(bytes "${p}")" ]] || die "${p} isn't as large as in the backup"; done
    [[ -n "${virtual}" ]] || for p in vendor_boot_a init_boot_a dtbo_a vbmeta_a; do
        [[ "$(part hash "${p}")" == "$(sum "${backup}/${p}.img")" ]] || die "${p} isn't the backup's: another firmware?"
    done
    case "$(part hash boot_a)" in
        "$(sum "${backup}/boot_a.img")") say "boot_a: Android's" ;;
        "$(sum "${out}/boot_a.img")") say "boot_a: our boot stage" ;;
        *) say "boot_a: neither Android's nor this boot stage" ;;
    esac
    say "checked: the phone of the backup, and no disk can be written"
}
sum() { sha256sum "$1" | cut -c1-64; }

boot_a() { # file
    [[ "$(grep ' boot_a.img$' "${backup}/SHA256SUMS" | cut -c1-64)" == "$(sum "${backup}/boot_a.img")" ]] || die "the backup's boot_a isn't what was read"
    [[ "$(stat -c %s "$1")" == "$(bytes boot_a)" ]] || die "$1 isn't as large as boot_a"
    check; send /ram/boot_a.img < "$1"
    [[ "$(on 'sha256sum /ram/boot_a.img' | cut -c1-64)" == "$(sum "$1")" ]] || die "the copy differs: nothing written"
    say "writing boot_a"; part raw boot_a /ram/boot_a.img
    [[ "$(part hash boot_a)" == "$(sum "$1")" ]] || die "boot_a doesn't read back as written: DON'T RESTART. install.sh stock write"
    on 'rm /ram/boot_a.img'; say "boot_a is written, and reads back the same"
}

# The first boot's files, for the installed system's /var.
provision() { # folder
    local v="$1/var" p="$1/var/lib/wados/provision" h="$1/home/home/me" key="${private}/ssh/phone" pass f
    mkdir -p "${p}/nm" "${v}"/lib/wados-phone/{firmware,base,setup} "${h}/.ssh" "${private}/ssh"
    chmod 711 "${v}/lib/wados" "${v}/lib/wados-phone"; chmod 700 "${p}" "${h}" "${h}/.ssh" "${v}/lib/wados-phone/setup" "${private}/ssh"
    pass="$(head -c 32 /dev/urandom | base64 | tr -dc 'A-Za-z0-9')"
    printf 'me\n%s\n' "$(P="${pass}" perl -e 'my @c = ("a".."z", 0..9); print crypt($ENV{P}, "\$6\$" . join("", map { $c[rand 36] } 1..12))')" > "${p}/account"
    echo "${pass}" > "${v}/lib/wados-phone/setup/key"; chmod 600 "${v}/lib/wados-phone/setup/key"
    echo wados-phone > "${p}/hostname"
    tar -I zstd -xf "${private}/${serial}/firmware.tar.zst" -C "$1" ./usr/lib/firmware
    cp -r "$1/usr/lib/firmware/." "${v}/lib/wados-phone/firmware/"
    cp "${cache}/out/wadspace-base.tar" "${v}/lib/wados-phone/base/"
    [[ -n "${virtual}" ]] || "${here}/scripts/ram.sh" wifi "${p}/nm/home.nmconnection"
    # This computer's way in, for work on it: SSH takes keys only.
    [[ -f "${key}" ]] || ssh-keygen -q -t ed25519 -N '' -C wados-phone -f "${key}"
    install -m 600 "${key}.pub" "${h}/.ssh/authorized_keys"
    f="$1/provision.tar"
    tar -C "${v}" --owner=0 --group=0 --exclude=./lib/wados-phone/setup -cf "${f}" .
    tar -C "${v}" --owner=1000 --group=1000 -rf "${f}" ./lib/wados-phone/setup
    tar -C "$1/home" --owner=1000 --group=1000 -rf "${f}" home/me
}

userdata() {
    local f n i h; umask 077; t="$(mktemp -d "${private}/install.XXXXXX")"; trap 'rm -rf "${t:?}"' EXIT
    provision "${t}"; check
    n="$(find "${out}/parts" -name '[0-9]*.map' | wc -l)"
    say "writing userdata: ${n} parts"; part erase userdata
    for ((i = 0; i < n; i++)); do
        f="${out}/parts/${i}"; send /ram/map < "${f}.map"
        python3 -I "${here}/install/pack.py" part "${out}/userdata.img" "${f}.map" | send /ram/part
        [[ "$(on 'sha256sum /ram/part' | cut -c1-64)" == "$(cat "${f}.sha256")" ]] || die "part ${i}: the copy differs. userdata is half written: run this again"
        part units userdata /ram/part /ram/map; say "part $((i + 1)) of ${n}"
    done
    on 'rm -f /ram/part'; send /ram/map < "${out}/parts/zeros.map"; T=300 part zeros userdata /ram/map
    say "reading all of it back"
    for i in zeros $(seq 0 $((n - 1))); do
        send /ram/map < "${out}/parts/${i}.map"; h="$(T=300 part read userdata /ram/map)"
        [[ "${h}" == "$(cat "${out}/parts/${i}.sha256")" ]] || die "part ${i} doesn't read back as written"
    done
    say "it reads back the same. This phone's own files"
    send /ram/provision.tar < "${t}/provision.tar"
    [[ "$(on 'sha256sum /ram/provision.tar' | cut -c1-64)" == "$(sum "${t}/provision.tar")" ]] || die "the copy differs"
    T=300 part provision /ram/provision.tar; on 'rm /ram/provision.tar'
    [[ "$(part disks)" == checked ]] || die "something can still be written"
    say "WadOS is in userdata"
}

case "${1:-}" in
    prepare | slot | ram | check) "$1" ;;
    boot_a | stock | userdata)
        [[ "${2:-}" == write ]] || die "$1 writes to the phone. With its owner's yes: install.sh $1 write"
        case "$1" in boot_a) boot_a "${out}/boot_a.img" ;; stock) boot_a "${backup}/boot_a.img" ;; *) userdata ;; esac ;;
    vm) "${here}/install/vm_test.sh" "${@:2}" ;;
    *) sed -n '2,17p' "$0" | sed 's/^# \{0,1\}//'; exit 2 ;;
esac
