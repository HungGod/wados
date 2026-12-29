# WadOS Mobile

WadOS on a phone: a mainline Linux kernel, Fedora bootc, and wadspaces in Podman running natively. The first phone is the Moto G Play 2024 (`fogona`, XT2413V, Snapdragon 680 / SM6225).

**Status (2026-12-24): WadOS's kernel starts on the phone from RAM and runs Podman containers natively, with the display, touch, USB and Wi-Fi working.** Nothing has been flashed, and the phone is backed up. Charging follows the battery's temperature. The OS image installs, starts, updates and rolls back in a virtual machine; its boot stage and kernel start on the phone, from RAM. Next is what the first install needs. See [docs/TASKS.md](docs/TASKS.md).

It's part of the WadSpaces repo so the phone uses the same crates as the machine. The phone's shell will be `apps/wados-phone`, a member of the same workspace.

| Path | What it is |
|---|---|
| `builder/` | The build tools' container |
| `kernel/` | Pinned sources (`sources.lock`), our config fragments and device trees |
| `rescue/` | The rescue image: storage read-only, adb over USB |
| `trial/` | What the trial runs on the phone, all in its RAM |
| `scripts/build.sh` | Fetches the sources and builds the images |
| `scripts/backup.sh` | Copies the phone's partitions off it, from the rescue image |
| `scripts/starts.sh` | Starts an image again and again, and records how each start went |
| `os/` | The phone's OS image, its services and their tests |
| `boot/` | The boot stage: starts the installed system, or is the rescue |
| `vm/`, `scripts/vm.sh` | The image in a virtual arm64 machine on this computer |
| `scripts/handover.sh` | Tries the boot stage, its handover and the watchdog on the phone, from RAM |
| `scripts/ram.sh` | Starts the whole WadOS image on the phone from RAM, with every disk read-only; `ram.sh log` saves its journal and crashes |
| `scripts/shot.sh` | A picture of a program at the phone's size, on this computer |
| `scripts/trial.sh` | Sends the trial's userland to the phone and runs its tests |
| `docs/` | [Hardware](docs/HARDWARE.md), [reverse engineering](docs/REVERSE-ENGINEERING.md), [tasks](docs/TASKS.md), [tools](docs/TOOLS.md), [safety](docs/SAFETY.md), [the shell](docs/SHELL.md), [debugging](docs/DEBUGGING.md) |

Sources and builds land in `~/.cache/wados-mobile`, and the phone's backups in `~/.local/share/wados-mobile/private`. Both are outside the repo on purpose: they hold serial numbers, keys and Motorola's files.

```bash
mobile/scripts/build.sh rescue                             # ~/.cache/wados-mobile/out/rescue.img
fastboot boot ~/.cache/wados-mobile/out/rescue.img         # with someone at the phone
mobile/scripts/backup.sh

for part in trial trial-os firmware; do mobile/scripts/build.sh $part; done   # firmware needs the backup
fastboot boot ~/.cache/wados-mobile/out/trial.img          # with someone at the phone
mobile/scripts/trial.sh
mobile/scripts/trial.sh join                               # onto the Wi-Fi in private/wifi.txt
```
