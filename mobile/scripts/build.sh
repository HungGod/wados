#!/usr/bin/env bash
# Builds WadOS Mobile's parts, in localhost/wados-mobile-builder:44.
#
#   mobile/scripts/build.sh fetch    the sources in kernel/sources.lock and rescue/debs.lock
#   mobile/scripts/build.sh rescue   out/rescue.img, for `fastboot boot` (it flashes nothing)
#   mobile/scripts/build.sh boot      out/boot.img: starts the installed system, or is the rescue
#   mobile/scripts/build.sh ram       out/ram.img and phone.erofs: the OS image, to start from RAM (after os)
#   mobile/scripts/build.sh trial    out/trial.img, the same with the full kernel, and its modules
#   mobile/scripts/build.sh phone-kernel  the installed system's kernel (out/phone-kernel)
#   mobile/scripts/build.sh trial-os  the trial's userland: arm64 Fedora with Podman
#   mobile/scripts/build.sh wados     WadOS's own programs, for arm64 (out/wados-bin)
#   mobile/scripts/build.sh labwc     WadOS's labwc, for arm64 (slow: under emulation)
#   mobile/scripts/build.sh os        the phone's OS image, from phone-kernel, wados and labwc
#   mobile/scripts/build.sh wadspace  the base every wadspace on a phone runs on (out/wadspace-base.tar; after wados)
#   mobile/scripts/build.sh wadspace-store  the same as a read-only image store (out/wadspace-store.erofs), for ram.sh wadspace
#   mobile/scripts/build.sh tools     what scripts/starts.sh sends to the phone
#   mobile/scripts/build.sh test      our kernel code's tests, on this computer
#   mobile/scripts/build.sh firmware  the phone's own firmware, out of its backup
#
# Everything lands in WADOS_MOBILE_CACHE (~/.cache/wados-mobile), outside the
# repo: the images hold the phone's serial number (WADOS_PHONE_SERIAL, or the
# one phone adb sees, or saw last), so they're never for sharing. Env: JOBS (6).
set -euo pipefail
HERE="$(cd "$(dirname "$0")/.." && pwd)"
CACHE="${WADOS_MOBILE_CACHE:-${HOME}/.cache/wados-mobile}"
JOBS="${JOBS:-6}"
BUILDER=localhost/wados-mobile-builder:44
die() { echo "build.sh: $*" >&2; exit 1; }
pin() { awk -v n="$1" '$1 == n { print $2, $3 }' "${HERE}/kernel/sources.lock"; }
in_builder() { podman run --rm --security-opt label=disable -v "${CACHE}:/cache" -v "${HERE}:/mobile:ro" "${BUILDER}" "$@"; }

fetch_git() { # name, folder
    local url commit; read -r url commit <<< "$(pin "$1")"
    [[ -n "${commit:-}" ]] || die "no pin for $1"
    [[ -d "${CACHE}/$2/.git" ]] || git init -q "${CACHE}/$2"
    git -C "${CACHE}/$2" cat-file -e "${commit}^{commit}" 2> /dev/null \
        || git -C "${CACHE}/$2" fetch -q --depth 1 "${url}" "${commit}"
    [[ "$(git -C "${CACHE}/$2" rev-parse -q --verify HEAD || true)" == "${commit}" ]] \
        || git -C "${CACHE}/$2" checkout -q --detach "${commit}"
}

fetch() {
    mkdir -p "${CACHE}/debs" "${CACHE}/out"
    podman image exists "${BUILDER}" || podman build --platform linux/amd64 -t "${BUILDER}" "${HERE}/builder"
    fetch_git linux-rescue linux
    fetch_git pmaports pmaports
    local sum url _
    while read -r sum url _; do
        local f="${CACHE}/debs/${url##*/}"
        [[ -f "${f}" ]] || curl -fsSL -o "${f}" "${url}"
        echo "${sum}  ${f}" | sha256sum -c --quiet -
    done < "${HERE}/rescue/debs.lock"
}

image() { # rescue, boot or trial
    fetch
    local serial="${WADOS_PHONE_SERIAL:-$(adb get-serialno 2> /dev/null || true)}"
    # Not plugged in: the one of last time.
    [[ -n "${serial}" ]] || serial="$(cat "${CACHE}/usb-serial" 2> /dev/null || true)"
    [[ "${serial}" =~ ^[A-Za-z0-9]+$ ]] || die "no phone: plug it in, or set WADOS_PHONE_SERIAL"
    printf '%s\n' "${serial}" > "${CACHE}/usb-serial"
    in_builder env JOBS="${JOBS}" bash /mobile/scripts/image-in-builder.sh "$1"
    ls -l "${CACHE}/out/$1.img"
}

phone_kernel() {
    fetch
    in_builder env JOBS="${JOBS}" bash /mobile/scripts/image-in-builder.sh phone
}

ram() {
    [[ -d "${CACHE}/obj-ram" ]] || cp -a --reflink=auto "${CACHE}/obj-phone" "${CACHE}/obj-ram"
    image ram
    # Not what only updates and people reading manuals need.
    podman unshare bash -euc 'm="$(podman image mount "$1")"; trap "podman image unmount $1 > /dev/null" EXIT
        podman run --rm --network none --security-opt label=disable -v "${m}:/image:ro" -v "$2:/out" "$3" bash -euc "
            rm -f /out/phone.erofs.new
            mkfs.erofs -zzstd,level=9 -C65536 --quiet --exclude-regex=\"^(sysroot/ostree/repo|usr/share/(locale|doc|man|licenses|info)|usr/lib/firmware/(ath11k|ath12k))/\" /out/phone.erofs.new /image; mv /out/phone.erofs.new /out/phone.erofs"' \
        _ localhost/wados-phone:latest "${CACHE}/out" "${BUILDER}"
    ls -lh "${CACHE}/out/phone.erofs"
}

trial_os() {
    mkdir -p "${CACHE}/out"
    podman run --rm --security-opt label=disable -v "${CACHE}:/cache" -v "${HERE}:/mobile:ro" \
        "$(awk '$1 == "FROM" { print $2 }' "${HERE}/builder/Containerfile")" bash /mobile/scripts/trial-os-in-container.sh
    [[ -f "${CACHE}/out/alpine-arm64.tar" ]] || skopeo copy -q --override-arch arm64 \
        docker://quay.io/libpod/alpine:latest "docker-archive:${CACHE}/out/alpine-arm64.tar:localhost/alpine:trial"
    ls -l "${CACHE}/out/trial-os.tar.zst"
}

firmware() {
    fetch_git qca-swiss-army-knife qca-swiss-army-knife
    local serial private backup
    serial="$(cat "${CACHE}/usb-serial")"
    private="${WADOS_MOBILE_PRIVATE:-${HOME}/.local/share/wados-mobile/private}/${serial}"
    backup="$(find "${private}" -mindepth 2 -maxdepth 2 -name COMPLETE -printf '%h\n' | sort | tail -n1)"
    [[ -n "${backup}" ]] || die "no complete backup in ${private}"
    podman run --rm --network none --security-opt label=disable -v "${CACHE}:/cache:ro" -v "${HERE}:/mobile:ro" \
        -v "${backup}:/backup:ro" -v "${private}:/private" "${BUILDER}" bash /mobile/scripts/firmware-in-builder.sh
}

# As host/build.sh's build_bins, with the cross compiler and its own target folder.
wados() {
    local root builder=localhost/wados-phone-builder:44 b="${CACHE}/wados"
    root="$(cd "${HERE}/.." && pwd)"
    podman build -q --platform linux/amd64 -t "${builder}" "${HERE}/os/builder" > /dev/null
    mkdir -p "${b}"/{registry,git,target} "${CACHE}/out/wados-bin"
    podman run --rm --security-opt label=disable -v "${root}:/src:ro" --tmpfs /src/host/secrets:notmpcopyup \
        -v "${b}/registry:/usr/local/cargo/registry" -v "${b}/git:/usr/local/cargo/git" \
        -v "${b}/target:/target" -e CARGO_TARGET_DIR=/target -v "${CACHE}/out/wados-bin:/out" -w /src "${builder}" \
        bash -c 'set -eo pipefail
            nice cargo build --release --locked -j "$0" -p wadd -p wadsctl -p wad-clip -p wadbrowser \
                -p wados-settings -p wados-files -p wadspaces-home -p wados-phone -p wados-phone-settings -p wados-builder
            for b in wadd wadsctl wadspaces-clipboard wadbrowser wados-settings wados-files wadspaces-home wados-phone wados-phone-settings wados-builder; do
                aarch64-linux-gnu-strip -o "/out/${b}" "/target/aarch64-unknown-linux-gnu/release/${b}"
                aarch64-linux-gnu-readelf -h "/out/${b}" | grep -q AArch64
            done' "${JOBS}"
    ls -l "${CACHE}/out/wados-bin"
}

# host/Containerfile's own labwc stage, as it is but for the processor's name.
labwc() {
    local root; root="$(cd "${HERE}/.." && pwd)"
    sed -n '/^FROM .* AS labwc$/,/^# -* cursors$/p' "${root}/host/Containerfile" | sed '$d; s/x86_64/aarch64/g' > "${CACHE}/labwc.Containerfile"
    grep -q 'rpmbuild -bb' "${CACHE}/labwc.Containerfile" || die "host/Containerfile's labwc stage moved"
    podman build --platform linux/arm64 -t localhost/wados-phone-labwc:44 -f "${CACHE}/labwc.Containerfile" "${root}/host"
}

os() {
    local root share="${CACHE}/out/share" app; root="$(cd "${HERE}/.." && pwd)"
    python3 -I "${HERE}/os/tests/identity_test.py"
    "${HERE}/os/tests/modem_data_test.sh"
    "${HERE}/os/tests/started_test.sh"; "${HERE}/os/tests/touch_test.sh"
    [[ -d "${CACHE}/out/phone-kernel" ]] || die "no kernel: build.sh phone-kernel"
    [[ -x "${CACHE}/out/wados-bin/wadd" ]] || die "no programs: build.sh wados"
    podman image exists localhost/wados-phone-labwc:44 || die "no labwc: build.sh labwc"
    # As host/build.sh's build_bins does.
    install -Dm644 "${root}/apps/wadbrowser/data/io.wados.Browser.desktop" "${share}/applications/io.wados.Browser.desktop"
    install -Dm644 "${root}/apps/wadbrowser/data/icons/io.wados.Browser.svg" "${share}/icons/hicolor/scalable/apps/io.wados.Browser.svg"
    for app in Settings Files; do
        install -Dm644 "${root}/apps/wados-${app,,}/data/io.wados.${app}.desktop" "${share}/applications/io.wados.${app}.desktop"
    done
    # host/secrets isn't copied: only etc, usr and cursors are.
    podman build --platform linux/arm64 -f "${HERE}/os/Containerfile" \
        --build-context "host=${root}/host" --build-context "assets=${root}/assets" \
        --build-context labwc=container-image://localhost/wados-phone-labwc:44 \
        --build-context "bin=${CACHE}/out/wados-bin" --build-context "share=${share}" \
        --build-context "kernel=${CACHE}/out/phone-kernel" \
        --build-context "pmaports=${CACHE}/pmaports/device/testing/device-motorola-fogona" \
        -t localhost/wados-phone:latest "${HERE}/os"
}

# The phone's localhost/wados-base:44, tagged so here that it never takes the
# place of this computer's. WADSPACE_ARCH=amd64 with WADSPACE_BIN (a folder with
# that computer's wadbrowser and wadspaces-home): the same image, to look at here.
wadspace() {
    local root arch="${WADSPACE_ARCH:-arm64}" from="${WADSPACE_BIN:-${CACHE}/out/wados-bin}" ctx b
    root="$(cd "${HERE}/.." && pwd)"; ctx="${CACHE}/wadspace-${arch}"
    rm -rf "${ctx:?}"; mkdir -p "${ctx}/bin"
    for b in wadbrowser wadspaces-home; do
        [[ -x "${from}/${b}" ]] || die "no ${b} in ${from}: build.sh wados"
        cp "${from}/${b}" "${ctx}/bin/"
    done
    install -Dm644 "${root}/apps/wadbrowser/data/io.wados.Browser.desktop" "${ctx}/share/applications/io.wados.Browser.desktop"
    install -Dm644 "${root}/apps/wadbrowser/data/icons/io.wados.Browser.svg" "${ctx}/share/icons/hicolor/scalable/apps/io.wados.Browser.svg"
    podman build --platform "linux/${arch}" --build-arg VERSION="$(date -u +%Y%m%d)" \
        --build-context "base=${root}/images/base/root" --build-context "bin=${ctx}/bin" --build-context "share=${ctx}/share" \
        --build-context "assets=${root}/assets" \
        -t "localhost/wados-phone-base:${arch}" "${HERE}/wadspace"
    [[ "${arch}" == arm64 ]] || return 0
    rm -f "${CACHE}/out/wadspace-base.tar"
    podman tag localhost/wados-phone-base:arm64 localhost/wados-phone-base:44
    podman save -q --format oci-archive -o "${CACHE}/out/wadspace-base.tar" localhost/wados-phone-base:44
    ls -lh "${CACHE}/out/wadspace-base.tar"
}

# One layer, as the phone names it, in a store of its own that Podman reads
# through additionalimagestores: nothing to unpack, so it fits in the phone's RAM.
wadspace_store() {
    local st="${CACHE}/wadspace-store"
    podman image exists localhost/wados-phone-base:arm64 || die "no base: build.sh wadspace"
    printf 'FROM localhost/wados-phone-base:arm64\n' | podman build -q --platform linux/arm64 --pull=never --squash-all -t localhost/wados-phone-base:one - > /dev/null
    podman unshare rm -rf "${st:?}"; mkdir -p "${st}"
    podman save -q --format oci-archive localhost/wados-phone-base:one \
        | podman --root "${st}/root" --runroot "${st}/run" --storage-driver overlay load -q > /dev/null
    podman --root "${st}/root" --runroot "${st}/run" --storage-driver overlay tag localhost/wados-phone-base:one localhost/wados-base:44
    podman --root "${st}/root" --runroot "${st}/run" --storage-driver overlay untag localhost/wados-base:44 localhost/wados-phone-base:one
    podman run --rm --network none --security-opt label=disable -v "${st}/root:/store:ro" -v "${CACHE}/out:/out" "${BUILDER}" bash -euc '
        rm -f /out/wadspace-store.new
        mkfs.erofs -zzstd,level=9 -C65536 --quiet /out/wadspace-store.new /store; mv /out/wadspace-store.new /out/wadspace-store.erofs'
    podman unshare rm -rf "${st:?}"
    ls -lh "${CACHE}/out/wadspace-store.erofs"
}

tools() {
    [[ -d "${CACHE}/rescue-headers" ]] || in_builder make -s -C /cache/linux O=/cache/obj-trial ARCH=arm64 INSTALL_HDR_PATH=/cache/rescue-headers headers_install
    in_builder bash -euc 'cd /tmp; aarch64-linux-gnu-gcc -Wall -O2 -nostdlib -static -ffreestanding -I /cache/rescue-headers/include \
        -o /cache/out/reboot-bootloader /mobile/trial/reboot-bootloader.c
        aarch64-linux-gnu-gcc -Wall -O2 -nostdlib -static -ffreestanding -fno-builtin -I /cache/rescue-headers/include \
        -o /cache/out/keys /mobile/boot/keys.c'
    local f=kexec-tools-2.0.32.tar.xz
    [[ -f "${CACHE}/debs/${f}" ]] || curl -fsSL -o "${CACHE}/debs/${f}" "https://mirrors.edge.kernel.org/pub/linux/utils/kernel/kexec/${f}"
    echo "8f81422a5fd2362cf6cb001b511e535565ed0f32c2f4451fb5eb68fed6710a5d  ${CACHE}/debs/${f}" | sha256sum -c --quiet -
    [[ -x "${CACHE}/out/kexec" ]] || podman run --rm --platform linux/arm64 --security-opt label=disable -v "${CACHE}/debs:/debs:ro" \
        -v "${CACHE}/out:/out" -v "${HERE}/scripts:/s:ro" registry.fedoraproject.org/fedora:44 bash /s/kexec-in-container.sh "/debs/${f}"
}

tests() {
    "${HERE}/boot/tests/pick_test.sh"
    python3 -I "${HERE}/os/tests/identity_test.py"
    "${HERE}/os/tests/modem_data_test.sh"
    "${HERE}/os/tests/started_test.sh"; "${HERE}/os/tests/touch_test.sh"
    in_builder bash -euc 'cd /tmp; dts=/mobile/kernel/sm6225-motorola-fogona-trial.dts
        zones=$(tr "\n" " " < "${dts}" | sed -n "s/.*battery-temperature-zones =\([^;]*\);.*/\1/p" | tr -d "<>,")
        gcc -Wall -Wextra -Werror -I /cache/linux/drivers/power/supply -o guard /mobile/kernel/tests/guard_test.c
        ./guard ${zones}'
}

case "${1:-}" in
    fetch) fetch ;;
    boot) [[ -x "${CACHE}/out/kexec" && -x "${CACHE}/out/keys" ]] || tools; image boot ;;
    rescue | trial) image "$1" ;;
    phone-kernel) phone_kernel ;;
    ram) ram ;;
    trial-os) trial_os ;;
    firmware) firmware ;;
    test) tests ;;
    wados) wados ;;
    labwc) labwc ;;
    os) os ;;
    wadspace) wadspace ;;
    wadspace-store) wadspace_store ;;
    tools) tools ;;
    *) sed -n '2,22p' "$0" | sed 's/^# \{0,1\}//'; exit 2 ;;
esac
