#!/usr/bin/env bash
# A static arm64 kexec for the boot stage, in an arm64 Fedora (build.sh tools
# runs this). The source is pinned in build.sh.
set -euo pipefail
dnf -y -q --setopt=install_weak_deps=False install gcc make glibc-static xz tar binutils diffutils > /dev/null 2>&1
mkdir /tmp/k; tar -xJf "$1" -C /tmp/k --strip-components=1; cd /tmp/k
./configure --without-xen --without-lzma --without-zlib --sbindir=/bin CFLAGS="-O2 -std=gnu17" LDFLAGS=-static > /tmp/log 2>&1 \
    && make -j4 >> /tmp/log 2>&1 || { tail -30 /tmp/log >&2; exit 1; }
strip -o /out/kexec build/sbin/kexec
if readelf -d /out/kexec | grep -q NEEDED; then echo "kexec isn't static" >&2; exit 1; fi
/out/kexec --version
