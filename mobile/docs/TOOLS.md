# Tools

**In the wadspace:** adb, fastboot, podman, mkbootimg, unpack_bootimg, avbtool, lpunpack, simg2img, Rust, REA.

**In `localhost/wados-mobile-builder:44`** (`builder/Containerfile`): the arm64 cross compiler, dtc, bison, flex, cpio, dpkg, uboot-tools, rizin.

**In `localhost/wados-phone-builder:44`** (`os/builder/Containerfile`): Rust, the arm64 cross compiler and arm64 Fedora's libraries, for WadOS's own programs.

**Limits of this wadspace**

- It gets the phone as a raw USB device only: no network interface or serial port from it. So our images speak adb, with the phone's own USB identity (22b8:2e81 and its serial), and WadOS hands them back to this wadspace.
- It can't register ARM emulation itself, and uses the machine's. WadOS registers Fedora's `qemu-aarch64-static`, but its label (`bin_t`) is one SELinux won't let a wadspace map, so arm64 programs crash. Until WadOS ships a copy labelled `container_file_t`, that's done by hand on the machine after each start. With it, `podman run --platform linux/arm64` and arm64 `RUN` steps work here (2026-12-24).

**Only if needed:** Ghidra, jadx, Frida.
