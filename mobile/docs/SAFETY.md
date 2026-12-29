# Safety

- **Every write to the phone needs the owner's go-ahead**, naming the partition. `fastboot boot` writes nothing.
- **Anything that needs hands on the phone: ask if they're there first.**
- **Never write:** `xbl`, `xbl_config`, `abl`, `tz`, `rpm`, `hyp`, `keymaster`, `devcfg`, `persist`, `modemst1`, `modemst2`, `fsg`, `fsc`, `utags`, `hw`, or the partition tables.
- **`vendor_boot`, `dtbo` and `init_boot` stay stock.** The bootloader builds its device tree from them before it starts anything. W-Floyd's notes say it won't hand over with replaced ones. (Pocketblue's flash scripts erase `dtbo`: don't copy that.)
- **The backup is this phone's identity.** It never leaves this computer's private folder, and one phone's is never written to the other.
- **The spare phone stays on Android**, as the reference.
- **Fedora's modem services use the phone's identity partitions.** Its `rmtfs.service` serves the modem its own partitions (read-only, so far), and `tqftpserv-populate-readwrite` mounts `persist`, where mounting alone can write. The image replaces the first with copies in `/var/lib/rmtfs`, and masks the second and `rmtfs-dir`. `os/tests/image-check` checks it.
- **The modem runs on copies.** In the trial, `rmtfs` serves it copies of its data from RAM, never the partitions, and every disk stays read-only.

## Bootloader facts (from W-Floyd's pmaports)

An image built this way starts on our phone (2026-12-24). What happens without each of these wasn't tried.

- `fastboot boot` takes the device tree, command line and ramdisk from flash and ignores ours. So both are built into the kernel (`CONFIG_BUILTIN_DTB`, `CONFIG_INITRAMFS_SOURCE`).
- It wants boot header version 4, and an arm64 Image whose `text_offset` is 0.

## What the install will write

- **`userdata`:** one ext4 filesystem with everything, `/boot` as a folder in it. This erases Android's data.
- **`boot_a`:** the boot stage. Until then it can be started with `fastboot boot`, which writes nothing.
- **Open, before the install: the bootloader's count of tries.** Writing `boot_a` took its mark from `slot-successful: yes` to `no`, with 7 tries. Android marks itself working; our boot stage doesn't yet. After 7 starts the bootloader would leave slot A, and slot B is marked unbootable. The mark is in the partition table's entry for `boot_a`, which is on the list above. **Plan, which leaves the table alone:** let Android start and mark the slot, then write `boot_a` from our own RAM image, not with `fastboot flash`: only the bootloader's flashing resets the mark. Read it with `fastboot getvar slot-successful:_a` before and after. If the mark doesn't survive, stop and ask.

## The way back to Android

The owner has no Windows computer for Motorola's Software Fix, so it's the phone's own backup (their choice, 2026-12-24). It has every partition but `userdata`, from the build that's on the phone. Step 1 is rehearsed, step 2 isn't tried:

1. `fastboot flash boot_a` with the backup's `boot_a.img`.
2. Erase `userdata`, and `metadata`, which holds its keys. Android sets itself up as new; the owner has nothing on it to keep.

**Rehearsed (2026-12-24), with the owner's go-ahead:** the backup's `boot_a` written to `boot_a`, read back identical, and Android started from it in 38 s. It's the only write to the phone so far. The backup can't help if the bootloader itself breaks, and the install never writes that.

## Charging

**No charging code of ours runs unattended until it is.**

- Stock, on this phone, reports a 4.53 V maximum and 4 A. The tree sets 4.40 V and 3 A, which is more cautious.
- **Nothing in the tree's charging path protects by temperature.** Its author's notes: the pack's thermistor is on the fuel gauge, so the charger's own temperature input is unconnected, and mainline has no temperature zones for this chip. Stock derates to 4.25 V below 15 C and 4.20 V above 45 C.
- **Worse, on our phone the tree's driver starts charging and then isn't there.** It sets the charger going, then waits for a Type-C controller this phone doesn't have. Never enable that node without our patch.
- **Our patch** (`kernel/patches/0001`) keeps charging off unless a fresh, believable temperature allows it. Below 0 C and from 50 C there's none; between, never above stock's limits. It's off while asleep, at shutdown, when the driver goes, and when the gauge can't be read. `build.sh test` checks the arithmetic. **On the phone (2026-12-24, `trial.sh charge`):** charges at 28.5 C, stops at a pretend 60 C and -5 C, lowers its limits at 47 C, and unloading it turns charging off. Not tried there: a gauge that stops answering, sleep, shutdown, a full charge, or a fast charger (this was a computer's USB port).
- **What it can't catch:** a kernel that hangs while charging (the charger keeps its last limits), or a gauge that keeps answering with one wrong temperature. The image turns the SoC's watchdog on for the first (30 s; on the phone, one nobody fed restarted it after 34 s. A real freeze while charging wasn't tried).
- The gauge's temperature looks right so far (27.0 to 27.5 C under mainline). Stock's `factory_mode_ntc_exist = 0` is still unexplained: compare both kernels' readings before trusting it.
- Without a charger driver the phone runs down even on a cable: keep trials short.
- **The OS image has the driver but can't load it** (`os/usr/lib/modprobe.d`), until the tests above are done.
- The rescue image has no charger driver, and the trial's is a module only `trial.sh charge` loads. The rescue image disables the charger's I2C bus: the hardware stays as the bootloader left it.
