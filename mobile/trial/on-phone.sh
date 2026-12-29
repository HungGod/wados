#!/bin/sh
# Runs on the phone, in the trial image's small root. trial.sh sends it.
#   on-phone.sh setup    unpack the userland, modules and firmware into RAM
#   on-phone.sh touch | podman | wifi | join | charge | status
# Nothing here mounts or writes the phone's storage: the modem gets copies of
# its data, in RAM, from the backup.
R=/trial
# The userland has its own mount namespace with $R as its real root: the kernel
# refuses user namespaces to a chroot. A sleeping process holds it open.
root_ns() {
    [ -e /tmp/root.pid ] && [ -d "/proc/$(cat /tmp/root.pid)" ] && return
    busybox unshare -m sh -c "cd $R && mount --make-rprivate / && mount --move . / && exec busybox chroot . \
        /usr/bin/bash -c 'mount --make-rshared /; echo \$\$ > /run/root.pid; exec sleep infinity'" > /dev/null 2>&1 < /dev/null &
    i=0; while [ $i -lt 20 ] && [ ! -s $R/run/root.pid ]; do i=$((i + 1)); sleep 0.2; done
    cp $R/run/root.pid /tmp/root.pid || fail "the userland's root"
}
in_r() { root_ns; busybox nsenter -t "$(cat /tmp/root.pid)" -m /usr/bin/env -i PATH=/usr/bin HOME=/root TERM=dumb "$@"; }
fail() { echo "FAIL $*"; exit 1; }

setup() {
    case "$(uname -r)" in *wados-trial*) ;; *) fail "this isn't the trial kernel" ;; esac
    touch /tmp/keep
    for d in /dev/sd*; do [ "$(blockdev --getro "$d")" = 1 ] || fail "$d is writable"; done
    mkdir -p $R; mount -t tmpfs -o size=2600m,mode=755 trial $R || fail tmpfs
}

finish() {
    for d in proc sys dev run tmp; do mkdir -p $R/$d; done
    mount -t cgroup2 cgroup2 /sys/fs/cgroup || fail cgroup2
    mount -t proc proc $R/proc; mount --rbind /sys $R/sys; mount --rbind /dev $R/dev
    mount -t tmpfs run $R/run; mount -t tmpfs tmp $R/tmp
    [ -e $R/sys/fs/cgroup/cgroup.controllers ] || fail "cgroups in the userland"
    for c in $(cat /sys/fs/cgroup/cgroup.controllers); do echo "+$c" > /sys/fs/cgroup/cgroup.subtree_control; done
    # The kernel looks for modprobe and firmware in the small root, not ours.
    ln -s / $R/trial
    printf '#!/bin/sh\nexec /bin/busybox chroot %s /usr/bin/modprobe "$@"\n' $R > /bin/trial-modprobe
    chmod 755 /bin/trial-modprobe; echo /bin/trial-modprobe > /proc/sys/kernel/modprobe
    printf %s $R/usr/lib/firmware > /sys/module/firmware_class/parameters/path
    mkdir -p $R/etc/containers
    printf '[containers]\ncgroups="enabled"\n[engine]\ncgroup_manager="cgroupfs"\nevents_logger="file"\n' > $R/etc/containers/containers.conf
    echo nameserver 1.1.1.1 > $R/etc/resolv.conf
    in_r depmod -a "$(uname -r)" || fail depmod
    echo "ok   setup, $(free -m | awk '/Mem/{print $7}') MB free"
}

touch_() {
    in_r modprobe chipone_icnl9916 || fail "touch driver"
    # Its firmware goes in as the panel starts.
    echo 4 > /sys/class/graphics/fb0/blank; sleep 2; echo 0 > /sys/class/graphics/fb0/blank; sleep 4
    dmesg | grep -iE 'icnl9916_spi|ICNL9916 Touch' | tail -8
    grep -il 'icnl9916.*touch' /sys/class/input/input*/name || fail "no touch device"
}

podman_() {
    in_r podman load -q -i /root/alpine.tar || fail "podman load"
    in_r podman run --rm localhost/alpine:trial sh -c 'echo "ok   container on $(uname -m), $(uname -r), pid $$"' || fail "podman run"
    in_r podman run --rm --memory 64m --pids-limit 50 localhost/alpine:trial sh -c \
        '[ "$(cat /sys/fs/cgroup/memory.max)" = 67108864 ] && [ "$(cat /sys/fs/cgroup/pids.max)" = 50 ] && echo "ok   memory and process limits"' || fail limits
    in_r podman run --rm --uidmap 0:100000:65536 --gidmap 0:100000:65536 localhost/alpine:trial sh -c \
        'grep -q " 100000 " /proc/self/uid_map && echo "ok   user namespace"' || fail "user namespace"
    in_r podman network create trial > /dev/null || fail "network create"
    in_r podman run -d --name web --network trial localhost/alpine:trial \
        sh -c 'while :; do echo hello-from-web | nc -l -p 8080; done' > /dev/null || fail "background container"
    sleep 2
    in_r podman run --rm --network trial localhost/alpine:trial sh -c \
        '[ "$(nc -w 5 web 8080 < /dev/null)" = hello-from-web ] && echo "ok   two containers, by name over a bridge"' || fail "container network"
    in_r podman rm -f -t 0 web > /dev/null
}

wifi() {
    mkdir -p $R/var/lib/rmtfs $R/var/lib/tqftpserv
    r=/sys/bus/platform/devices/mmi-unit-info/radio
    [ -e $r ] && cat $R/root/radio > $r
    in_r modprobe -a qrtr qrtr_smd rmtfs_mem qcom_pd_mapper qcom_q6v5_pas ath10k_snoc
    in_r tqftpserv > /tmp/tqftpserv.log 2>&1 &
    # Writes go to the copies in RAM; -s starts the modem.
    in_r rmtfs -v -o /var/lib/rmtfs -s > /tmp/rmtfs.log 2>&1 &
    i=0; while [ $i -lt 45 ] && [ ! -e /sys/class/net/wlan0 ]; do i=$((i + 1)); sleep 1; done
    for p in /sys/class/remoteproc/*; do echo "$(cat $p/name) $(cat $p/state)"; done
    [ -e /sys/class/net/wlan0 ] || { dmesg | grep -iE 'ath10k|remoteproc|q6v5|wlfw' | tail -25; tail -5 /tmp/rmtfs.log /tmp/tqftpserv.log; fail "no wlan0 after 45 s"; }
    in_r ip link set wlan0 up || fail "wlan0 up"
    echo "ok   Wi-Fi sees $(in_r iw dev wlan0 scan | grep -c '^BSS') networks"
}

# Network name and password on stdin, one a line; kept in RAM only.
join() {
    IFS= read -r ssid; IFS= read -r psk
    [ -n "$ssid" ] && [ -n "$psk" ] || fail "no network name or password"
    [ -e /sys/class/net/wlan0 ] || fail "no wlan0: run wifi first"
    # The one an earlier join left.
    [ -s $R/run/wpa.pid ] && kill "$(cat $R/run/wpa.pid)" && sleep 1
    : > $R/run/wpa.log
    (umask 077; {
        echo 'network={'
        echo "ssid=$(printf %s "$ssid" | od -An -v -tx1 | tr -d ' \n')"
        printf 'psk="%s"\n' "$psk"
        echo 'key_mgmt=WPA-PSK WPA-PSK-SHA256 SAE'; echo 'ieee80211w=1'; echo '}'
    } > $R/root/wpa.conf)
    in_r ip link set wlan0 up
    in_r wpa_supplicant -B -P /run/wpa.pid -f /run/wpa.log -i wlan0 -c /root/wpa.conf > /dev/null || fail wpa_supplicant
    i=0; while [ $i -lt 30 ] && ! grep -q CTRL-EVENT-CONNECTED $R/run/wpa.log; do i=$((i + 1)); sleep 1; done
    grep -q CTRL-EVENT-CONNECTED $R/run/wpa.log || {
        # The reasons only: the log has names and addresses in it.
        grep -oE 'WRONG_KEY|auth_failures=[0-9]+|status_code=[0-9]+|reason=[0-9]+|ASSOC-REJECT|NETWORK-NOT-FOUND|Failed.*' $R/run/wpa.log | sort | uniq -c
        fail "didn't join"; }
    echo "ok   joined"
    in_r timeout 40 dhcpcd -4 -1 -w wlan0 > /tmp/dhcp.log 2>&1 || { tail -5 /tmp/dhcp.log; fail "no address"; }
    in_r ip -4 route | grep -q '^default' && echo "ok   address and route"
    in_r curl -sS -o /dev/null -m 20 -w 'ok   HTTPS answers %{http_code}\n' https://quay.io/ || fail "no HTTPS"
    in_r podman pull -q quay.io/libpod/busybox:latest > /dev/null || fail "podman pull"
    in_r podman run --rm quay.io/libpod/busybox:latest sh -c 'nslookup quay.io > /dev/null && echo "ok   a pulled container, online, on $(uname -m)"' || fail "container online"
}

# Charging that follows the battery's temperature, with someone at the phone
# and the cable in. It pretends temperatures (which can only make it stricter)
# and takes the gauge away, and leaves charging off.
charge() {
    T=/sys/module/bq25890_charger/parameters/guard_test_temp
    G=/sys/class/power_supply/cw221X-bat
    trap 'in_r modprobe -r bq25890_charger; echo "charging off, driver unloaded"' EXIT
    # Before: Linux has not touched the charger.
    in_r modprobe i2c_qcom_geni; sleep 2
    real=$(cat $G/temp) || fail "no battery temperature"
    { [ "$real" -ge 170 ] && [ "$real" -le 400 ]; } || fail "battery at $real tenths C: test between 17 and 40"
    in_r modprobe bq25890_charger || fail "charger driver"
    i=0; while [ $i -lt 10 ] && ! ls -d /sys/class/power_supply/bq25890-charger-* > /dev/null 2>&1; do i=$((i + 1)); sleep 1; done
    P=$(ls -d /sys/class/power_supply/bq25890-charger-* | head -n1); [ -n "$P" ] || fail "no charger"
    say() { echo "$1: $(cat $P/status), $(cat $P/health), limit $(cat $P/constant_charge_current) uA $(cat $P/constant_charge_voltage) uV, battery $(cat $G/current_now) uA $(cat $G/temp) dC"; }
    # What it must be: charging or full, or stopped.
    on() { sleep 7; say "$1"; case "$(cat $P/status)" in Charging | Full) echo "ok   $1" ;; *) fail "$1: should charge" ;; esac; }
    off() { sleep 7; say "$1"; case "$(cat $P/status)" in "Not charging") echo "ok   $1" ;; *) fail "$1: should stop" ;; esac; }
    [ "$(cat $P/online)" = 1 ] || fail "no cable"
    on "real temperature"
    echo 600 > $T; off "60 C"
    echo -50 > $T; off "-5 C"
    # A nearly full battery is above 4.2 V, so only the limits say anything here.
    echo 470 > $T; sleep 7; say "47 C"
    [ "$(cat $P/constant_charge_voltage)" -le 4200000 ] && [ "$(cat $P/constant_charge_current)" -le 1500000 ] || fail "47 C: limits"
    echo "ok   47 C: lower limits"
    echo -2147483648 > $T; on "real again"
    # Nor can userspace ask for more.
    echo 9000000 > $P/constant_charge_current 2>/dev/null
    [ "$(cat $P/constant_charge_current)" -le 3000000 ] && echo "ok   3 A at most" || fail "over 3 A"
}

status() {
    uname -r; free -m | sed -n 2p
    # The fuel gauge's bus is a module.
    in_r modprobe i2c_qcom_geni; i=0
    while [ $i -lt 10 ] && [ ! -e /sys/class/power_supply/cw221X-bat ]; do i=$((i + 1)); sleep 0.5; done
    for f in capacity temp current_now; do echo "battery $f $(cat /sys/class/power_supply/cw221X-bat/$f)"; done
    for d in /dev/sd*; do [ "$(blockdev --getro "$d")" = 1 ] || echo "WRITABLE $d"; done
    for p in /sys/class/remoteproc/*; do echo "$(cat $p/name) $(cat $p/state)"; done
    dmesg | grep -iE 'panic|oops|BUG:|unhandled|call trace|crash|recover' | tail -5
    return 0
}

case "$1" in
    setup | finish | wifi | join | charge | status) "$1" ;;
    touch) touch_ ;;
    podman) podman_ ;;
    *) sed -n '3,4p' "$0"; exit 2 ;;
esac
