# Android's platform tools: adb and fastboot, Fedora's android-tools. A
# phone (USB debugging on) is found once it's given to the wadspace: Devices,
# in WadOS's tray (wadd mounts its node at /dev/bus/usb/…).
dnf_install android-tools
# adb looks in /dev/bus/usb itself, each second. Its libusb way waits for
# udev to say, and there's no udev in a wadspace.
cat > /usr/local/bin/adb <<'WRAPPER'
#!/bin/sh
export ADB_LIBUSB="${ADB_LIBUSB-0}"
exec /usr/bin/adb "$@"
WRAPPER
chmod 0755 /usr/local/bin/adb
adb version > /dev/null
fastboot --version > /dev/null
