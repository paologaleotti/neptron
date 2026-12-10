# 1. Power-on to first picture

This flow covers the PC image from the power button to the first frame of the frontend, and back down at shutdown: what the screen gets before NEPTRON code runs, how the init scripts mount the state and share partitions (and when the first boot makes the share partition), and how the launcher (`apps/neptron-launch`) holds the display and restarts the frontend. [Frontend boot](02-frontend-boot.md) continues after the frontend process starts. [Settings and files on disk](08-on-disk.md) lists the files on the partitions.

## Diagrams

### Boot sequence

```mermaid
flowchart TD
    FW["Firmware POST<br/>the firmware's own mode"] -->|"BIOS or UEFI"| GRUB["GRUB<br/>timeout 0, no menu, no video module"]
    GRUB -->|"loads bzImage"| K["Kernel<br/>no VT, no fbdev, no panic screen"]
    K -->|"kernel panic"| PANIC["Reboot after 10 s<br/>panic=10"]
    K -->|"root PARTUUID signature-02, EROFS read-only"| INIT["BusyBox init<br/>sysinit lines of inittab"]
    INIT -->|"rcS, in name order"| S05["S05neptron-mounts<br/>debugfs, 9p host folder"]
    S05 --> S06["S06neptron-storage<br/>/state and /share"]
    S06 --> S07B["S07neptron-boot<br/>/boot read-only"]
    S07B --> S07["S07neptron-qemu<br/>QEMU run only"]
    S07 -->|"other S scripts"| S99["S99neptron-run<br/>QEMU command only"]
    S99 -->|"rcS done"| LS["launch script<br/>respawn entry"]
    LS -->|"no /run/neptron/hold"| NL["neptron-launch<br/>opens every display card"]
    LS -->|"hold file there"| LS
    NL -->|"NEPTRON_DRM_FD"| F["neptron --backend kms<br/>first frame"]
```

### State partition (partition 3)

```mermaid
flowchart TD
    P3{"Partition 3 on the disk of the root?"} -->|"no"| RAM["/state is a RAM folder<br/>nothing is kept"]
    P3 -->|"yes"| FSCK{"e2fsck -p exit code"}
    FSCK -->|"4 or more"| RAM
    FSCK -->|"0, 1 or 2"| MNT{"mount ext4, noatime"}
    MNT -->|"fails"| RAM
    MNT -->|"mounted"| OK["/state on disk<br/>state_writable = yes"]
```

### Share partition: the first boot makes partition 4

`make_partition` runs only when the kernel has no partition 4, the table on the disk has none either, and the disk has a partition 3. The exit status of `sfdisk` and of `addpart` decides nothing: the table read back after a flush of the cache of the whole disk (`blockdev --flushbufs`) and the kernel's list of partitions decide.

```mermaid
flowchart TD
    Q4{"Partition 4 in the kernel?"} -->|"yes"| NODE
    Q4 -->|"no"| T4{"Partition 4 in the table on the disk?"}
    T4 -->|"yes, with its start and size"| PX
    T4 -->|"no, no partition 3"| RAM["/share is a RAM folder<br/>the line names the reason"]
    T4 -->|"no, partition 3 there"| W{"/state mounted from the disk?"}
    W -->|"no"| RAM
    W -->|"yes"| FREE{"Free sectors after state at least 131072?"}
    FREE -->|"no"| RAM
    FREE -->|"yes"| OLD{"Old exFAT boot sector in the first 4 GiB of free space?"}
    OLD -->|"yes, not at the planned start"| RAM
    OLD -->|"none, or at the planned start"| MARK["Write /state/share-pending with the planned start and size, sync"]
    MARK -->|"write fails"| RAM
    MARK --> SF["sfdisk appends partition 4 at the planned start, type 0x07<br/>no wipe, no question, any exit status"]
    SF --> FL["blockdev --flushbufs on the disk<br/>exit status logged"]
    FL --> RD{"sfdisk --dump reads the table?<br/>up to 5 tries, 0.5 s apart"}
    RD -->|"no: marker stays"| RAM
    RD -->|"yes"| RB{"Partition 4, type 7, planned start and planned size?"}
    RB -->|"no partition 4, or another one: marker removed"| RAM
    RB -->|"yes"| PX{"addpart disk 4 start size: kernel sees partition 4?<br/>up to 5 tries, 0.5 s apart"}
    PX -->|"no, after 5 tries"| RAM
    PX -->|"yes"| NODE{"Device node there within 5 s?"}
    NODE -->|"no"| RAM
    NODE -->|"yes"| PREP["Prepare partition 4<br/>next diagram"]
```

### Share partition: format only by the rules, then mount

```mermaid
flowchart TD
    SIG{"blkid probe of partition 4"} -->|"filesystem or table found: marker removed"| MOUNT{"mount exFAT, noatime, utf8"}
    SIG -->|"probe not clean"| RAM["/share is a RAM folder"]
    SIG -->|"nothing found"| MK{"Marker /state/share-pending there?"}
    MK -->|"no"| RAM
    MK -->|"yes"| TS{"Type 0x07 and start at the first 1 MiB boundary after state?"}
    TS -->|"no"| RAM
    TS -->|"yes"| MS{"Marker names this start and size?"}
    MS -->|"no"| RAM
    MS -->|"yes"| RD{"First 16 MiB read with no error?"}
    RD -->|"no"| RAM
    RD -->|"yes"| BK{"exFAT backup boot sector at sector 12, 24, 48 or 96?"}
    BK -->|"yes, a damaged share"| RAM
    BK -->|"no"| FMT["mkfs.exfat -L NEPTRON"]
    FMT -->|"fails"| RAM
    FMT -->|"done"| MOUNT
    MOUNT -->|"fails"| RAM
    MOUNT -->|"mounted"| DONE["/share on disk<br/>marker removed, sync"]
    DONE --> DIRS["mkdir roms per system, and bios"]
    RAM --> OFFER{"Empty partition 4 that every rule of the user format allows?"}
    OFFER -->|"yes"| FIX["storage.toml: share_fix = format,<br/>device, start, size, type"]
    OFFER -->|"no"| DIRS
    FIX --> DIRS
```

### Share partition: the format that the user confirms

The offer comes after a refusal of the rules above for an empty partition 4 (no marker, another type or start, a marker of other numbers) and after a failed `mkfs.exfat`, never after an unclean probe, a filesystem, or a failed mount. `Settings > Machine > Format share` writes `/state/share-format-request` and reboots. The next boot:

```mermaid
flowchart TD
    ST["/state mounted"] --> RQ{"/state/share-format-request there?"}
    RQ -->|"no"| RULES["The rules above"]
    RQ -->|"yes"| RM["Read it, rm -f, sync"]
    RM -->|"still there"| RULES
    RM -->|"removed"| P4{"Partition 4 reaches the format rules?"}
    P4 -->|"no"| REF["share_format = refused<br/>the reason of /share"]
    P4 -->|"yes"| MATCH{"Same device, start, size, type in the table now?<br/>Every rule of the offer holds again?"}
    MATCH -->|"no"| REFR["share_format = refused, with why"] --> RULES
    MATCH -->|"yes"| TYPE{"Type 7?"}
    TYPE -->|"no"| SET["sfdisk --part-type disk 4 7,<br/>flush, read the table back"]
    SET -->|"not type 7 with the same start and size"| REFR
    SET -->|"type 7"| FMT["mkfs.exfat -L NEPTRON"]
    TYPE -->|"yes"| FMT
    FMT -->|"fails"| FAIL["share_format = failed, offer again,<br/>/share a RAM folder"]
    FMT -->|"done"| MOUNT["mount, share_format = done"]
```

### The launcher

The state names are the values of `Exit`, `Next` and `StopAction` in the launcher code.

```mermaid
stateDiagram-v2
    [*] --> OpenDevice
    OpenDevice --> Failed : device error
    OpenDevice --> Running : device open and checked
    Running --> Running : Relaunch, exit 75, at most 10 in 10 s
    Running --> Restart : Crash, any other exit or a signal
    Running --> Restart : exit 69, no display, restart after 1 s
    Running --> Restart : eleventh Relaunch in 10 s
    Restart --> Running : backoff wait ends
    Restart --> Stopped : stop flag set after the wait
    Running --> Stopped : Quit, exit 0
    Running --> Power : Reboot exit 80 or PowerOff exit 81
    Power --> Stopped : with --power, the command ran and the stop signal of init came
    Power --> Running : the command failed, or no stop in 30 s; the next start gets NEPTRON_POWER_FAILED
    Power --> Stopped : no --power
    Running --> Term : SIGTERM or SIGINT to the launcher
    Term --> Stopped : frontend ends
    Term --> Kill : 5 s after the SIGTERM
    Kill --> Stopped : frontend ends
    Running --> Failed : frontend cannot start
    Stopped --> [*] : launcher exit 0
    Failed --> [*] : launcher exit 1
```

BusyBox init starts the launch script again each time the launcher ends (the `respawn` entry), whatever the exit code, unless `/run/neptron/hold` exists.

### Shutdown order

```mermaid
flowchart TD
    SP["Machine panel: Shut down or Reboot<br/>frontend exits 81 or 80"] --> LP["launcher --power runs<br/>/sbin/poweroff or /sbin/reboot"]
    LP --> T
    T["poweroff or reboot<br/>BusyBox init shutdown"] --> ST["stop script<br/>touch /run/neptron/hold"]
    ST -->|"launcher runs"| TERM["SIGTERM to neptron-launch"]
    ST -->|"no launcher"| RCK
    TERM --> FWD["Launcher forwards SIGTERM once"]
    FWD -->|"frontend ends in 5 s"| QUIT["Frontend quits<br/>last save RAM write, exit 0"]
    FWD -->|"still there after 5 s"| KILL["SIGKILL to the frontend"]
    QUIT --> LEND["Launcher exits"]
    KILL --> LEND
    LEND --> WAIT{"Both gone within 8 s?"}
    WAIT -->|"yes or no, a line says which"| RCK["rcK<br/>init.d scripts with stop"]
    RCK --> UM["umount -a -r"]
    UM --> KALL["init: SIGTERM and SIGKILL to all,<br/>then power off or reboot"]
```

## States and screens

### What the screen gets before the frontend

| Stage | What the screen gets | Source |
| --- | --- | --- |
| Firmware (POST) | The firmware's own mode. On a PC this is usually 31 kHz. NEPTRON code cannot change it. | Outside the image |
| GRUB | No change. `grub.cfg` has `set timeout=0` and no menu. GRUB loads no video module, so it sets no display mode. The built-in modules are `boot linux fat part_msdos normal` (plus `biosdisk` for BIOS). | `os/board/pc/grub.cfg`, defconfig |
| Kernel | No mode of its own. `video.config` turns off `CONFIG_DRM_FBDEV_EMULATION`, `CONFIG_FRAMEBUFFER_CONSOLE`, `CONFIG_FB`, `CONFIG_DRM_SIMPLEDRM`, `CONFIG_SYSFB_SIMPLEFB`, `CONFIG_DRM_PANIC`, `CONFIG_DRM_EFIDRM`, `CONFIG_DRM_VESADRM`, `CONFIG_DRM_CLIENT_LOG` and `CONFIG_LOGO`. `console.config` turns off `CONFIG_VT`. `check-kernel-config.sh` fails the build when one of these is on. i915 is built in; amdgpu and radeon are modules. The kernel log goes to `ttyS0` only (`console=ttyS0,115200 quiet`). | `os/board/pc/video.config`, `console.config`, `check-kernel-config.sh` |
| Init scripts | No change. No script touches the display. | `os/board/common/rootfs-overlay/etc/init.d` |
| Launcher | No change. It opens the DRM devices and holds them, but it sets no mode and makes no commit. | `apps/neptron-launch/README.md`, "What it does not do" |
| Frontend | Its first commit is the first NEPTRON picture. See [Frontend boot](02-frontend-boot.md). | `apps/neptron` |

Which mode stays on the wire until the first commit depends on the driver. The hardware checklist expects that i915 keeps the firmware's mode until the first `set_mode`. This is not verified on hardware.

### Launcher states

| State | What the user sees |
| --- | --- |
| `OpenDevice` | Nothing new on the screen. |
| `Running` | The frontend's picture. |
| `Power` | No frontend runs. The launcher keeps the cards open, so the last validated mode of the menus stays on the wire until init stops the launcher. Then the cards close as in `Stopped`, and the machine turns off or starts again. |
| `Restart` (the backoff wait) | No frontend runs. The launcher keeps the cards open, so the last mode stays on the wire (see `Device` in `device.rs`). The wait is 250 ms to 8 s. |
| `Term` | The frontend ends its frame loop as a quit. |
| `Kill` | The frontend is stopped by force. A save RAM write in progress does not finish. |
| `Stopped` | The launcher closes the cards. The kernel removes the framebuffers; some drivers switch the CRTC off. |
| `Failed` | The launcher exits with code 1 and a line on standard error. Init starts the launch script again. |

### Storage results

| Result | What the user sees |
| --- | --- |
| `/state` on disk, `/share` on disk | Normal. Settings, saves and the guard record are kept. The game list shows the ROMs of `/share/roms`. |
| `/state` is a RAM folder | A Warning notice that stays until OK: "The state partition is not in use (<reason>). Settings, saves and display choices are lost at power-off." The guard record in RAM still counts the failed boots of this power cycle, so the guard boots as usual: the boot prompt, then the safe default with nothing kept. Settings, saves and the guard record are lost at power off. No share partition is made. |
| `/share` is a RAM folder | A Warning notice that stays until OK: "The share partition is not in use (<reason>). The game folder is empty, and files copied to it are lost at power-off." The ROM folders are empty, so the game list has no games. When `storage.toml` offers a format, the notice ends with "Settings > Machine can format it." |

The script writes one line for each decision to the console (`ttyS0`) and to syslog with the tag `neptron-storage` (`/var/log/messages`, a RAM folder). With `/state` mounted, the script also appends the lines of the boot to `/state/log/storage.log` itself (the last 300 lines). `cargo xtask os logs` prints both. The console lines start with `neptron-storage:`. A RAM folder at `/share` always comes with a line that names its reason, and that line is the reason in `storage.toml` and in the notice.

## Transitions

### Boot

| From | To | Condition | Constant = value | On the wire, on disk |
| --- | --- | --- | --- | --- |
| Firmware | GRUB | BIOS: GRUB boot code in the MBR gap. UEFI: `EFI/BOOT/bootx64.efi` on the FAT partition. | | No change |
| GRUB | Kernel | At once, entry `NEPTRON` | `timeout=0` | Kernel line: `root=PARTUUID=<signature>-02 rootfstype=erofs ro rootwait quiet console=ttyS0,115200 panic=10 usbcore.old_scheme_first=1 mitigations=off` (ADR 0033) |
| Kernel | Reboot | Kernel panic | `panic=10` (10 s) | |
| Kernel | BusyBox init | Root mounted read-only | | Root filesystem EROFS, never written |
| init | rcS | After the sysinit lines: mount `/proc`, `mount -a`, hostname | | |
| rcS | Launch script | All `S??*` scripts have run in name order | | `S05neptron-mounts`, `S06neptron-storage`, `S07neptron-boot` (partition 1 read-only at `/boot`), `S07neptron-qemu`, `S08neptron-mixer` (PC and Pi), `S40neptron-network` (DHCP, background), `S45neptron-share` (SMB and mDNS, background), Buildroot's own scripts, then `S99neptron-run`. The development image adds `S49neptron-ssh-keys`. `S40neptron-network` writes `/run/neptron/network.toml` at boot; the hook of `udhcpc` writes it again at each lease event |
| Launch script | `neptron-launch` | `/run/neptron/hold` does not exist (checked each second) | | Release: sources `mesa-cache` (the Mesa shader cache on `/state/cache/mesa`, off when `/state` is not a read-write ext4 mount), then `exec /usr/bin/neptron-launch --power -- /usr/bin/neptron --backend kms`. Development: the hot folder binaries when present, output to `svlogd` |

The disk signature is fixed for each build variant: `4e505452` (release), `4e505444` (development), `4e50544e` (release with no 15 kHz patches), `4e505445` (development with no 15 kHz patches). The root partition is `<signature>-02`.

### Storage

| From | To | Condition | Constant = value | On disk |
| --- | --- | --- | --- | --- |
| Start | `/state` on disk | Partition 3 of the root disk exists, `e2fsck -p` exits 0, 1 or 2 (or 4 to 7 and the one `e2fsck -fy` after it exits 0 to 3), and the ext4 mount works | | Mounted at `/state`, `noatime,errors=remount-ro`. After a `-fy` repair: `state_repair` in `storage.toml` and a notice |
| Start | `/state` RAM folder | No partition 3; or `e2fsck -p` exits 4 to 7 and the one `e2fsck -fy` that follows also exits 4 or more; or `e2fsck -p` exits 8 or more (an error of the check, `-fy` never runs); or the mount fails | | `tmpfs` at `/state`. Line: `neptron-storage: e2fsck <dev> left errors (exit <code>), and e2fsck -fy could not repair them (exit <code>); /state is a RAM folder`, `neptron-storage: e2fsck <dev> failed (exit <code>), an error of the check itself such as a read error of the card, so nothing is repaired; /state is a RAM folder`, `neptron-storage: <dev> does not mount; /state is a RAM folder` `neptron-storage: the boot disk has no partition 3, so there is no state partition; /state is a RAM folder` or `neptron-storage: the root filesystem is not on a partition of a disk, so there is no state partition; /state is a RAM folder`. With `/state` mounted: `neptron-storage: <dev> mounted at /state (e2fsck exit <code>)` |
| No partition 4 | Partition 4 in the table | `/state` on disk, free space at least the limit, no old share at another start | `SHARE_MIN_SECTORS` = 131072 sectors (64 MiB), `ALIGN_SECTORS` = 2048 sectors (1 MiB), `OLD_SHARE_SCAN_SECTORS` = 8388608 sectors (4 GiB) | `/state/share-pending` written and synced, then `sfdisk --append` with type 7 over all free space, with the start given and `--no-tell-kernel --wipe never --wipe-partitions never --lock=nonblock`, then `blockdev --flushbufs` and `sfdisk --dump` (up to 5 tries, `TABLE_READ_TRIES`). Lines: `neptron-storage: making partition 4 at sector <n> from <m> free sectors`, the output of sfdisk with its exit status, and `neptron-storage: the partition table holds partition 4 as planned (<start> <size> 7), sfdisk exit <code>`. With an old share at the planned start: `neptron-storage: an old exFAT share starts at sector <n>; partition 4 is made around it and keeps its files` |
| No partition 4 | `/share` RAM folder | `/state` not on disk | | Line: `neptron-storage: the state partition is not mounted, so no share partition is made` |
| No partition 4 | `/share` RAM folder | No partition 3 on the boot disk, or the root is not on a partition | | Line: `neptron-storage: the boot disk has no partition 3, so no share partition is made` or `neptron-storage: the root filesystem is not on a partition of a disk, so there is no share partition` |
| No partition 4 | `/share` RAM folder | Too little free space | `SHARE_MIN_SECTORS` = 131072 | Line: `neptron-storage: <n> free sectors after the state partition, less than 131072, so the disk has no room for a share partition` |
| No partition 4 | `/share` RAM folder | An exFAT boot sector in the free space, not at the planned start | `OLD_SHARE_SCAN_SECTORS` = 8388608 | Line: `neptron-storage: an old exFAT share starts at sector <n>, not at <m>; no share partition made, the disk is left untouched` |
| No partition 4 | `/share` RAM folder | The marker cannot be written | | Line: `neptron-storage: /state/share-pending cannot be written, so no share partition is made` |
| sfdisk ran | `/share` RAM folder this boot | The table cannot be read back after 5 tries | `TABLE_READ_TRIES` = 5, `TABLE_READ_RETRY_US` = 500000 | The marker stays. Line: `neptron-storage: the partition table cannot be read back after sfdisk (exit <code>); the marker stays and the next boot uses partition 4` |
| sfdisk ran | `/share` RAM folder | The table read back has no partition 4, or one at another start, of another type, or of another size | | The marker is removed. Line: `neptron-storage: sfdisk exit <code>, and the partition table has no partition 4, so no share partition is made` or `neptron-storage: sfdisk exit <code>, and the table holds partition 4 at sector <n> with <m> sectors and type <t>, not type 7 at sector <p> ...; the share partition is left untouched` |
| Partition 4 in the table, not in the kernel | Partition 4 in the kernel | `addpart <disk> 4 <start> <size>` with the numbers of the table, then the kernel lists partition 4 | `ADD_TRIES` = 5, `ADD_RETRY_US` = 500000 (0.5 s) | Line for each failed try: `neptron-storage: addpart try <n> of 5, exit <code>: the kernel does not see partition 4` |
| Partition 4 in the table, not in the kernel | `/share` RAM folder this boot | The kernel does not list partition 4 after 5 tries | `ADD_TRIES` = 5 | Line: `neptron-storage: partition 4 is in the partition table, but the kernel does not see it after 5 tries of addpart (last exit <code>); restart to use it`. The next boot reads the table and mounts it |
| Partition 4 in the kernel | `/share` RAM folder | No device node within 5 s | `NODE_WAIT_STEPS` = 50, `NODE_WAIT_STEP_US` = 100000 (0.1 s) | Line: `neptron-storage: the kernel sees partition 4, but its device node <dev> does not appear within 5000 ms` |
| Partition 4 | Mounted | `blkid` finds a filesystem or a partition table | | No format. Mount `exfat`, `noatime,iocharset=utf8` |
| Partition 4 with a filesystem | Mounted read-write | `timeout 120 fsck.exfat -n` exits 0; or it exits 4 and `fsck.exfat -p` (no time limit) exits 0, 1 or 2; or the check does not end in time or fails as a program | `SHARE_CHECK_SECONDS` = 120 | Lines: `neptron-storage: fsck.exfat <dev>: clean`, `neptron-storage: fsck.exfat repaired <dev> (exit <code>)`, or `neptron-storage: the check of <dev> did not end within 120 s or failed (exit <code>), so it is mounted unchecked` |
| Partition 4 with a filesystem | Mounted read-only | `fsck.exfat -n` exits 4 and `fsck.exfat -p` exits 4 or more | | `share_read_only = true` and `share_read_only_reason` in `storage.toml`, a notice. No format, no new folder |
| Partition 4, empty | Formatted | Marker there, type 7, start in the first 1 MiB after state, first 16 MiB read cleanly, no exFAT backup boot sector, and no exFAT boot sector in the first 4 GiB from the planned start (`OLD_SHARE_SCAN_SECTORS`) | `READ_CHECK_MIB` = 16, `EXFAT_BACKUP_SECTORS` = 12 24 48 96 | `mkfs.exfat -L NEPTRON`. Line: `neptron-storage: <dev> holds no filesystem; formatting it exFAT` |
| Partition 4 | `/share` RAM folder | One rule fails | | Line: `neptron-storage: the share partition <dev> was left untouched: <reason>`. The reasons are in "What can go wrong" |
| Mounted | Marker removed | The mount worked and the marker exists | | `rm -f /state/share-pending /state/share-format-interrupted`, `sync`. Line: `neptron-storage: <dev> mounted at /share` |
| First format cut off | `/share` RAM folder at every boot | The marker (or `/state/share-format-interrupted`) says `format=started` with no `format=done`, and the share does not mount | | Never formatted again by the script. `share_first_format = "interrupted"` in `storage.toml` and a notice: format partition 4 as exFAT on a computer |
| Partition 4, empty, refused by the rules | Format offer | Every rule of the user format holds (`os/REFERENCE.md`, "A format that the user confirms") | `EXTENDED_TYPES` = 5 f 85, `READ_CHECK_MIB`, `EXFAT_BACKUP_SECTORS`, `OLD_SHARE_SCAN_SECTORS` | `share_fix` in `storage.toml`. Line: `neptron-storage: a format of <dev> (start <n>, size <m>, type <t>) is offered in Settings > Machine`, or `neptron-storage: the share partition <dev> cannot be offered a format: <why>` |
| `/state` mounted | Request read | `/state/share-format-request` exists | | Read, removed, synced. Line: `neptron-storage: format request of the user for <dev>: start <n>, size <m>, type <t>; <file> removed` |
| Request read | Formatted | Partition 4 matches the request and every rule holds | | `sfdisk --part-type <disk> 4 7` when the type differs, then `mkfs.exfat -L NEPTRON`. Line: `neptron-storage: <dev> is formatted exFAT on the request of the user`; `share_format = "done"` |
| Request read | Refused | Any mismatch, or no partition 4 reaches the rules | | Nothing is formatted. Line: `neptron-storage: the format request is refused: <why>`; `share_format = "refused"`, `share_format_reason` |
| Any | Status file | Always | | `/run/neptron/storage.toml`: `state` and `share`, each `partition` or `ram`, and `state_reason` or `share_reason` for a RAM folder: the `neptron-storage:` line that names the reason. The frontend reads it at boot (`StorageStatus::read`), logs `neptron: storage: <notice>` and shows the notice. |
| Any | ROM folders | Always, also on a RAM folder | | `mkdir -p /share/roms/<id>` for each `/usr/share/neptron/systems/<id>.toml` (the files of `data/systems`: `arcade`, `megadrive`, `neogeo`, `nes`, `snes`), and `mkdir -p /share/bios` |

### Launcher

| From | To | Exact condition | Constant = value | What happens |
| --- | --- | --- | --- | --- |
| `OpenDevice` | `Running` | No card in `/sys/class/drm` has a connector entry (`cardN-<connector>`) (ADR 0032) | `DRM_FD_ENV` = `NEPTRON_DRM_FD` | The frontend starts with `NEPTRON_DRM_FD` set and empty, a list of no cards. Line: `neptron-launch: no DRM card in /sys/class/drm has a connector; the frontend starts with no card and listens for the recovery hold`. The first run of a boot listens for the power-on recovery hold for `POWER_ON_RECOVERY_WINDOW_NS` = 15 s, then writes `auto` (exit 80) or exits 69; a later run of the boot exits 69 at once. After each exit 69 the launcher scans the cards again, so a card that binds late is passed at the next run |
| `OpenDevice` | `Failed` | Cards have a connector and none opens. A card does not open when its node cannot be opened, is not a character device of the DRM major, opens on descriptor 0, 1 or 2, or close-on-exec cannot be cleared. With `--device PATH`, the one device at `PATH` does not open | `DRM_CLASS` = `/sys/class/drm`, `DRI_DIR` = `/dev/dri`, `STANDARD_FD_MAX` (from `neptron-kms`), `DEVICE_MISSING_WAIT_NS` = 2 s | The launcher waits `DEVICE_MISSING_WAIT_NS` (a stop signal ends the wait), then exits with code 1. Each line ends with `; exit in 2000 ms`. Lines: `cannot open <path>: <error>`, `<path> is not a DRM device (a character device of major 226)`, `<path> opened on descriptor <fd>, a standard stream; start the launcher with 0, 1 and 2 open`, `cannot pass <path> to the frontend: <error>`. With no card open, the line is the error of the first card |
| `OpenDevice` | `Running` | At least one display card opens, or the device of `--device` opens | `DRM_FD_ENV` = `NEPTRON_DRM_FD` | The launcher opens each card that has a connector (the GPU `v3d` of a Pi 4 or 5 has none), in card order. A card that does not open is left out with the line `neptron-launch: <error>; the frontend runs without <card>`. The frontend starts with the list of the cards and their descriptors in `NEPTRON_DRM_FD`, such as `card1:7,card2:8` (ADR 0028). A device of `--device` gives a bare number, such as `7`. The launcher and the frontend share one open file description for each card: DRM master, framebuffers and mode. Before each run of the frontend, the launcher lists the cards again and opens each new card, such as the RP1 card of a Pi 5 that binds late. Line: `neptron-launch: the display card <card> is there now; it is passed`. The launch script names no device |
| `Running` | `Running` | Frontend exit code 75, and at most 10 relaunches in the last 10 s | `RELAUNCH_EXIT_CODE` = 75, `RELAUNCHES_MAX` = 10, `RELAUNCH_WINDOW_NS` = 10 s | New frontend at once, no wait. The cards stay open, so the mode stays on the wire. The new run reads `/run/neptron/next.toml` |
| `Running` | `Restart` | Frontend exit code 69: no display answered in the frontend's wait | `NO_DISPLAY_EXIT_CODE` = 69, `NO_DISPLAY_WAIT_NS` = 1 s | Wait 1 s. No crash is counted, and no relaunch of the window is used. Line, at the first such exit and then at most once a minute (`NO_DISPLAY_LOG_INTERVAL_NS` = 60 s): `neptron-launch: the frontend found no display; it starts again every 1000 ms. An analog connector with no EDID (a VGA CRT) is used only when display.output names it` |
| `Running` | `Restart` | Any exit code other than 0, 69 and 75, or a signal (a panic is 101) | `BACKOFF_FIRST_NS` = 250 ms, `BACKOFF_MAX_NS` = 8 s | Wait 250 ms, doubled for each crash in a row: 250 ms, 500 ms, 1 s, 2 s, 4 s, then 8 s for each further crash. Line: `neptron-launch: the frontend ended with <code> after <ms> ms, crash <n> in a row; start again in <ms> ms` |
| `Running` | `Restart` | The eleventh exit 75 in 10 s | `RELAUNCHES_MAX` = 10, `RELAUNCH_WINDOW_NS` = 10 s | Counted as a crash, with its wait |
| any run | crash count reset | The run lasted at least 30 s | `STABLE_RUN_NS` = 30 s | The next crash waits 250 ms again |
| `Running` | `Stopped` | Frontend exit code 0 | | Launcher exit 0. Line: `neptron-launch: the frontend ended after <n> runs`. The frontend exits 0 only after SIGTERM or SIGINT |
| `Running` | `Term` | SIGTERM or SIGINT to the launcher | `CHILD_POLL` = 20 ms | SIGTERM to the frontend, once. The frontend reads its stop flag at the end of the next frame and ends as a quit |
| `Term` | `Kill` | The frontend is still there 5 s after the SIGTERM | `STOP_WAIT_NS` = 5 s | SIGKILL first, then the line `neptron-launch: the frontend did not end 5000 ms after SIGTERM; SIGKILL` |
| `Restart` | `Stopped` | A stop signal came during the wait | | The wait looks at the stop flag every 20 ms (`CHILD_POLL`) and ends at once; the launcher exits |
| `Running` | `Failed` | The frontend program cannot start (spawn or wait fails) | | Launcher exit 1. Line: `neptron-launch: cannot run the frontend after <n> runs: <error>` |
| `Running` | `Power` | Frontend exit code 80 or 81, and no stop signal during the run | `REBOOT_EXIT_CODE` = 80, `POWER_OFF_EXIT_CODE` = 81 | No new run, no wait, no crash counted. With `--power`: line `neptron-launch: the frontend asks for a reboot; /sbin/reboot` (or `a power-off; /sbin/poweroff`), and the command runs once. BusyBox without `-f` only signals init (SIGTERM for reboot, SIGUSR2 for poweroff) |
| `Power` | `Stopped` | With `--power`: the command exited 0 and SIGTERM came (from the stop script) | `POWER_STOP_WAIT_NS` = 30 s | Launcher exit 0. Line: `neptron-launch: init stops the launcher for a reboot` |
| `Power` | `Running` | With `--power`: the command did not start, exited non-zero, or no SIGTERM came within 30 s | `POWER_STOP_WAIT_NS` = 30 s, `POWER_FAILED_ENV` = `NEPTRON_POWER_FAILED` | The machine still runs. Line: `neptron-launch: <error>; the frontend starts again and says so`. The launcher starts the frontend again at once with the cards open; that start only gets `NEPTRON_POWER_FAILED=reboot` or `=power-off`, and shows the Warning notice `The restart did not work.` or `The shut down did not work.` |
| `Power` | `Stopped` | No `--power` | | Launcher exit 0, nothing runs. Line: `neptron-launch: the frontend asks for a power-off, and the launcher has no --power; it stops` |

Exit codes of the frontend, as the launcher sees them:

| Frontend exit | When | Launcher |
| --- | --- | --- |
| 0 | SIGTERM or SIGINT (`Outcome::Quit`) | Stops |
| 75 | A planned relaunch: into a game, back to the list, a game that did not start | Starts it at once |
| 80 | `Settings > Machine > Reboot`, confirmed (`Outcome::Reboot`) | With `--power`: `/sbin/reboot`, no new run |
| 81 | `Settings > Machine > Shut down`, confirmed (`Outcome::PowerOff`) | With `--power`: `/sbin/poweroff`, no new run |
| 69 | No connected display. The first run of a boot waits up to 15 s (`DISPLAY_WAIT_MAX_NS`), or 3 s (`COMPOSITE_FALLBACK_WAIT_NS`) when a composite TV connector is there, which then opens. Log: `neptron: no connected display after <ms> ms`, then `neptron: cannot open the display: no connected display found; ...`. Also a TV connector whose `TV mode` property lists no standard that NEPTRON knows | Restart after 1 s, no backoff |
| 1 | The display does not open for another reason (`neptron: cannot open the display: ...`), the boot fails (`neptron: the frontend cannot start: ...`), the relaunch file cannot be written, the build has no backend | Crash, backoff |
| 2 | A wrong command line | Crash, backoff |
| 101 or a signal | A panic or a kill | Crash, backoff |

Exit codes of the launcher: 0 after a quit or a stop, 1 after a device error or a start failure, 2 for a wrong command line (also `--power` with `--no-device`). Init starts the launch script again in every case.

### Shutdown

| Step | Exact condition | Constant = value | What happens |
| --- | --- | --- | --- |
| 1. `stop` script | First `::shutdown:` entry of `inittab` | `STOP_WAIT_DS` = 80 (8 s, in 100 ms steps) | Creates `/run/neptron/hold` so no new launcher starts. Sends SIGTERM to `neptron-launch`. Waits until neither `neptron-launch` nor `neptron` runs, at most 8 s (3 s more than `STOP_WAIT_NS`). Line: `neptron-stop: the launcher and the frontend stopped in <s> s` or `neptron-stop: the launcher or the frontend still runs after 8 s; init stops them` |
| 2. `rcK` | After step 1 | | The init.d scripts with `stop`, in reverse order. `S45neptron-share` stops the SMB server and `mdnsd` and syncs, so no file is open on the share partition. `S40neptron-network` stops the DHCP clients. The other NEPTRON scripts do nothing on `stop` |
| 3. `umount -a -r` | After step 2 | | Unmounts every filesystem, or remounts it read-only. The ext4 state partition and the exFAT share partition are clean after it |
| 4. init | After the shutdown entries | | SIGTERM, then SIGKILL to every process, then power off or reboot. The PC turns off through ACPI (`CONFIG_ACPI`, required by `check-kernel-config.sh`); the aarch64 QEMU image through PSCI (`CONFIG_ARM_PSCI_FW` of the Buildroot QEMU kernel configuration) |

The frontend's quit writes the game's save RAM (`Session::quit`) and the writer backlog (`Outbox::finish`) before exit 0. Steps 1 to 3 run before the file systems become read-only, so these writes reach the disk.

`Settings > Machine` starts this order on both images. The frontend ends its run in the game list (the rows are disabled in a game, so the game's own quit always writes its save RAM first), writes its backlog and exits 80 or 81. The launcher (both launch scripts pass `--power`) runs BusyBox `reboot` or `poweroff`, which only signal init. The launcher does not make the system call and does not run the stop script: init runs it as step 1, and it stops the launcher. On the development image, `poweroff` or `reboot` over SSH runs the same order. The power button of a PC has no handler: a press is a power cut, unless the firmware turns it into an ACPI event that nothing reads.

## What can go wrong

| Case | What the user sees | Way out |
| --- | --- | --- |
| A 15 kHz monitor on a PC | The firmware's POST and the time to the first commit are at the firmware's frequency, usually 31 kHz. The launcher does not blank the output. | Firmware fast boot. A sync-protecting adapter for an arcade monitor. |
| Two NEPTRON sticks of the same variant plugged in | Both have the same root `PARTUUID`. The kernel can take the root from either, and the storage script uses partitions 3 and 4 of that disk. | Plug in one stick only. |
| The disk has no free space after the state partition, or less than 64 MiB | No share partition. The game list is empty at every boot. | Write the image to a larger stick. |
| A new image written over a stick with an older NEPTRON share at the same start | Nothing: the first boot makes partition 4 around the old share and mounts it with its files. | None needed. |
| The kernel does not take partition 4 in this boot | The notice gives the reason: `partition 4 is in the partition table, but the kernel does not see it after 5 tries of addpart (last exit <code>); restart to use it`. Empty game list for this boot. | Restart. |
| An old exFAT share lies at another start than the planned one (a different image layout) | No share partition, the disk is left untouched, empty game list. | Copy the ROMs off on a PC, then make the free space empty. |
| Partition 4 exists with no filesystem and no marker | `the share partition <dev> was left untouched: holds no file system that blkid finds and has no /state/share-pending, so it is left untouched`. Empty game list. | Format it exFAT on a PC. |
| Partition 4 has another type or start | `... left untouched: its type or its start is not those of the share partition of this image`. | Fix the partition on a PC. |
| Partition 4 does not read cleanly | `... left untouched: its first 16 MiB do not read cleanly`. | Replace the stick. |
| Partition 4 has a damaged exFAT main boot sector and a good backup | `... left untouched: it holds an exFAT backup boot sector (sector <n>), so it is a damaged share`. Empty game list. | Repair the share with an exFAT tool on a PC. |
| `blkid` cannot probe partition 4 cleanly | `... left untouched: blkid could not probe it cleanly`. | Check the stick on a PC. |
| `e2fsck` cannot repair the state partition | `e2fsck -fy` runs once after `-p` leaves errors (exit 4 to 7), never after an error of the check (exit 8 or more). When the repair fails, `/state` is a RAM folder, as in "Storage results". The notice reads "The state partition is not in use (e2fsck <dev> left errors (exit <code>), and e2fsck -fy could not repair them (exit <code>); /state is a RAM folder). ...". The guard starts with no record. | Repair or re-create the ext4 state partition on a Linux PC. |
| No card has a connector (no display driver bound, for example a board overlay with no driver) | The launcher starts the frontend with an empty `NEPTRON_DRM_FD`. The first run of the boot listens 15 s for the recovery hold; the hold writes `auto` and restarts the machine. Else the frontend exits 69, and the launcher scans the cards again every 1 s. No picture from NEPTRON. | Hold Select and Start (or Right Shift and Enter) from power-on until the activity LED blinks. Else a shell: check the driver. |
| Cards have a connector and none opens | The launcher logs one line, waits `DEVICE_MISSING_WAIT_NS` = 2 s and exits 1; init starts it again. So it tries the cards every 2 s and does not spin. No picture from NEPTRON. | Needs a shell; check the driver and the device node. |
| The frontend crashes in a loop | The last mode stays on the wire while the launcher waits 250 ms, then up to 8 s. Each start counts as a boot for the [guard](03-guard.md). After `SAFE_MODE_FAILED_BOOTS` = 2 failed boots the next start is in safe mode. | Wait for safe mode, or see [What happens when](10-what-happens-when.md). |
| A frontend stuck in a core at shutdown | SIGKILL 5 s after the SIGTERM. The save RAM since the last flush is lost. | None needed. The shutdown goes on. |
| Kernel panic | The machine restarts after 10 s. | None needed. |

## Source

- [grub.cfg](../../os/board/pc/grub.cfg): the boot entry.
- [genimage.cfg](../../os/board/pc/genimage.cfg), [post-image.sh](../../os/board/pc/post-image.sh): the disk image, the partitions and the disk signature.
- [post-build.sh](../../os/board/pc/post-build.sh): the release checks, the development SSH key.
- [video.config](../../os/board/pc/video.config), [console.config](../../os/board/pc/console.config), [check-kernel-config.sh](../../os/board/pc/check-kernel-config.sh): the silent kernel.
- [inittab](../../os/board/pc/rootfs-overlay/etc/inittab): sysinit, the `respawn` launcher, the shutdown entries.
- [S05neptron-mounts](../../os/board/common/rootfs-overlay/etc/init.d/S05neptron-mounts), [S06neptron-storage](../../os/board/common/rootfs-overlay/etc/init.d/S06neptron-storage) (`partition`, `signature`, `format_refusal`, `old_share`, `make_partition`, `prepare_share`), [S07neptron-boot](../../os/board/common/rootfs-overlay/etc/init.d/S07neptron-boot), [S07neptron-qemu](../../os/board/pc/rootfs-overlay/etc/init.d/S07neptron-qemu), [S99neptron-run](../../os/board/common/rootfs-overlay/etc/init.d/S99neptron-run).
- [launch](../../os/board/common/rootfs-overlay/usr/libexec/neptron/launch), [launch (development)](../../os/board/pc/dev-overlay/usr/libexec/neptron/launch), [stop](../../os/board/common/rootfs-overlay/usr/libexec/neptron/stop), [host-run](../../os/board/common/rootfs-overlay/usr/libexec/neptron/host-run).
- [main.rs](../../apps/neptron-launch/src/main.rs): `main`, `Process::run`.
- [backoff.rs](../../apps/neptron-launch/src/backoff.rs): `Exit::of_code`, `Backoff::after`, `Backoff::relaunch_fits`.
- [supervise.rs](../../apps/neptron-launch/src/supervise.rs): `supervise`.
- [stopping.rs](../../apps/neptron-launch/src/stopping.rs): `Stopping::next`.
- [power.rs](../../apps/neptron-launch/src/power.rs): `request`, `run_command`, `POWER_STOP_WAIT_NS`, `REBOOT_COMMAND`, `POWER_OFF_COMMAND`; `carry_out` in `main.rs`.
- [device.rs](../../apps/neptron-launch/src/device.rs): `Device::open`, `inheritable`.
- [main.rs of the frontend](../../apps/neptron/src/main.rs): `main`, `end`, `relaunch`, `run_booted`.
- [stop.rs](../../apps/neptron/src/stop.rs): `stop_flag`.

## Differences from docs/definition

1. `05-crt-safety-model.md`, "Shortening the 31 kHz window on x86": the launcher blanks the analog output as its first action, on by default. Code: the launcher sets no mode and makes no commit (`apps/neptron-launch/README.md`).
2. `05-crt-safety-model.md`, layer 7 "Supervisor": the init system restarts the frontend on a crash. Code: init restarts the launcher; the launcher restarts the frontend, with a backoff of 250 ms to 8 s.
3. `10-os-layer.md`, "Boot path", step 3: init starts the launcher first, and the other services start afterwards in the background. Code: init runs every `rcS` script to its end before it starts the launcher. This includes `e2fsck`, the first-boot partition and format, the start of DHCP and of the network share (both in the background), and on the development image the SSH key script.
4. `10-os-layer.md`, "Disk layout": a FAT32 boot partition with `neptron.toml`, and root A and root B. Code: one FAT boot partition (64 MiB, label `NEPTRONBOOT`) with GRUB, the kernel and the licences, and one root partition (EROFS, 384 MiB). `S07neptron-boot` mounts the boot partition read-only at `/boot`, and the frontend imports `neptron.toml` at each start (P07). There is no root B.
5. `10-os-layer.md`, "Configuration": the GRUB configuration is written from the settings. Code: `grub.cfg` is fixed. `post-image.sh` puts in only the disk signature, at build time.
6. `10-os-layer.md`, "Updates": A/B updates with RAUC. Code: none.
7. `10-os-layer.md`, "Footprint": BusyBox provides a debug shell. Code: the PC image has no getty and no shell on any console. Only the aarch64 QEMU test image has one.
8. `10-os-layer.md`, "Kernel": one fragment per concern, `video.config`, `input.config`, `fastboot.config`. Code: `video.config`, `console.config`, `input.config`, `sound.config`, `storage.config`, `network.config`, `system.config` and `qemu/host.config`. There is no `fastboot.config`.
9. `10-os-layer.md`, "Network services": SMB and SSH on by default with a default password. Code: every image has DHCP on each wired port and the SMB share of `/share` (`ksmbd`, `mdnsd`, name `neptron.local`), with a guest and one published account, off when `/state/network-share-off` exists. The development image adds SSH with one public key and no password (`DROPBEAR_ARGS="-s"`).
10. `10-os-layer.md`, "Folder layout": the first boot makes an empty folder for every system. Code: `S06neptron-storage` makes them at every boot, also on a RAM folder, and also makes `bios/`.
11. `12-technology-choices.md`, "Logging": `tracing` into a RAM ring buffer, no constant writes to the card. Code: the frontend and the launcher write lines to standard error. On the release image that is the console, `ttyS0`, and nothing is kept. On the development image `svlogd` keeps it in `/state/log/neptron` on the state partition.
12. `05-crt-safety-model.md`, "Unknown monitor on first boot" and `neptron.toml`: a file on the boot partition can preset the profile before the first boot. Code: the frontend imports `neptron.toml` into `global.toml` when the file has changed (`boot_file.rs`). The values are settings: the display follows them through the monitor checks, the guard and the validator. There is no blind probe.
