# Debugging

Nearly everything exists already as open source. Ours are two small scripts: one to try the shell on a computer, and one still to write, which collects a report from the phone.

## On the computer: most of the work

`scripts/try.sh <pictures folder> <script>` runs the real shell on a hidden screen of the phone's size, with sample wadspaces and real app windows. The script moves a finger (`finger flick 180 790 180 600`) and takes pictures (`pic name`). `TRY_LOG=1` prints the log. `wados-phone --window` is the same shell in a window.

It can't show the phone's GPU speed, touch panel, radios, sleep or memory limits.

## On the phone

| To | Use | State |
|---|---|---|
| Get in over USB: shell, files, ports | `adb`. The phone's end is Debian's build of `adbd`, the computer's is Fedora's `android-tools` | Works in the rescue and RAM images. **Not in the installed image yet** |
| Get in over the network | `ssh`, keys only. The USB cable is also a network, with the phone at 172.16.42.1 | In the image. A wadspace only gets raw USB, so from there use `adb forward tcp:2222 tcp:22` |
| Read logs | `journalctl`; `scripts/ram.sh log` saves them, with what crashed and how smooth the shell was, in `private/logs` | In the image |
| Look into a crashed program | `coredumpctl`, `gdb` | `gdb` from the debug container; check that `coredumpctl` is in the image |
| Look into a running one | `gdbserver` over `adb forward`, `strace`, `perf`, `sysprof` | From Fedora, in the debug container |
| Look into an app's windows | `GTK_DEBUG=interactive`, `WAYLAND_DEBUG=1` | Built into GTK and Wayland |
| Read a kernel crash after the restart | `pstore`: the kernel's last lines are kept in memory at `0xaf000000` | Turned on, **not proven** |
| Talk to a kernel that doesn't get to USB | A serial port over USB, once the kernel's up; the test pads before that | Not tried |
| Use wadd and the containers | `wadsctl`, `podman` | In the image |

Android's own commands (`logcat`, `dumpsys`, `am`, `pm`, `screencap`, `adb install`) talk to parts of Android that WadOS doesn't have. The table has what replaces them.

**Never attach `strace` or a debugger to process 1 on the phone.** systemd feeds the hardware watchdog, and 30 s after it stops the phone restarts (it did, 2026-12-29, ending a start from RAM). In a virtual machine it only hangs.

## Still to do

- [ ] `adbd` in the image, **off until a switch in Settings turns it on**, and off again after a restart. First check that this build of it asks before it lets a new computer in. If it doesn't, it stays out, and `ssh` is the way in
- [ ] A debug container with `gdb`, `strace`, `perf` and `sysprof`, so the image doesn't carry them
- [ ] `wados-debug`: one file with the journal, crashes, kernel messages, versions and a picture of the screen, without Wi-Fi names, passwords, serial numbers or IMEI
- [ ] Prove `pstore`: crash the kernel on purpose, once, with the person there
- [ ] Perhaps a second kernel with the slow checks (`KASAN`, `FTRACE`, `KPROBES`, `DEBUG_INFO`), all off in the normal one
