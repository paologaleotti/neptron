//! `cargo xtask os share-check`: the tier T3 check of the share partition.
//! Each case boots its own copy of the x86-64 disk image, with the writes of
//! the guest kept in the copy, one boot after the other.
//!
//! `rewrite`, a stick that is written again:
//!
//! 1. `fresh`: the free space after the state partition is empty. The
//!    first boot makes partition 4, formats it exFAT and mounts it; the
//!    guest writes a file to the share.
//! 2. `rewritten`: the host writes the image again over the start of the
//!    copy, as a new image written to a used stick. The table has no
//!    partition 4 and the state partition is new, but the old share is on
//!    the disk at the planned start. The boot must make partition 4 around
//!    it, mount it with no format, and the file must be there.
//! 3. `again`: a normal boot with partition 4 in the table.
//!
//! `offer`, an empty partition 4 with no marker, which the script may not
//! format by its own rules (the host writes its entry, type 7 at the
//! planned start):
//!
//! 1. `offered`: `/share` is a RAM folder and `storage.toml` offers the
//!    format. The guest writes the request file as the frontend does.
//! 2. `formatted`: the script formats, mounts and removes the request; the
//!    guest writes a file to the share.
//! 3. `kept`: a normal boot mounts with no format. The guest plants a
//!    request for the partition, which now holds a filesystem.
//! 4. `refused`: the script removes the request, formats nothing and says
//!    why; the file is there.
//!
//! `retype`, the same with a partition 4 of type 0x83:
//!
//! 1. `retype-offered`: the offer names type 83; the guest writes the
//!    request.
//! 2. `retyped`: the script sets type 7 with sfdisk, formats and mounts.
//! 3. `retype-again`: the disk still boots after sfdisk wrote its MBR, and
//!    the share mounts with no format.
//!
//! `address`, the run file of the addresses with a network card (QEMU
//! user network, whose DHCP server gives 10.0.2.15):
//!
//! 1. `address`: `/run/neptron/network.toml` holds 10.0.2.15. The guest
//!    removes the PCI device of `eth0`: the file lists no address. A PCI
//!    rescan brings the port back late, as a USB port of a Pi: mdev starts
//!    its DHCP client, and the file holds the address again. The share
//!    must hold no `neptron-ip.txt`.
//!
//! `saves`, the saves on the share (`docs/spec/saves-on-share.md`):
//!
//! 1. `saves-seed`: the first boot makes the share. The guest leaves saves
//!    in the internal folder as an older version did, a save of the same
//!    name on the share, and a NES game whose cartridge has a battery.
//! 2. `saves-moved`: the frontend runs. Its start moves the internal saves
//!    to the share, and keeps the internal file of the clash beside the
//!    share file. The guest then starts the game through the relaunch
//!    file, lets it write its save RAM, and stops the launcher, so the
//!    game quits and writes its save.
//! 3. `saves-kept`: after the reboot the save of the game is on the share
//!    partition, with its last good copy on the state partition. The guest
//!    then leaves the state of a write that a power cut stopped: a set
//!    write-intent note and other bytes in the share file.
//! 4. `saves-restored`: the frontend runs the game again. It starts with
//!    the last good copy, keeps the suspect share file beside it, writes
//!    the save whole and clears the note. A real power cut is a hardware
//!    check.
//!
//! Each boot checks `/run/neptron/storage.toml`, `/proc/mounts` and the
//! lines of the storage script in `/var/log/messages`.
//!
//! The two boots with the frontend write the relaunch file only after the
//! boot run serves its control socket. The run takes the file at its start,
//! so an earlier file goes to the run that the launcher stop ends. A failed
//! boot prints the end of the log of the launcher and the frontend.

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use super::boot_check::{X86_64_DISK, disk_with_share_room};
use super::host::{self, Cache};
use super::qemu::{Job, QemuArgs};
use super::{Arch, OsError, transcript};
use crate::repo::Repo;

/// The arguments of `os share-check`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareCheckArgs {
    /// The guest deadline of each boot.
    pub timeout_secs: u64,
    /// An images directory that replaces the build output.
    pub images: Option<PathBuf>,
    /// The cases to run, in order.
    pub cases: Vec<Case>,
}

impl ShareCheckArgs {
    /// Parses `[--arch x86_64] [--timeout SECS] [--images DIR] [--case NAME]...`.
    pub fn parse(args: &[&str]) -> Result<Self, OsError> {
        let mut out = Self {
            timeout_secs: DEFAULT_TIMEOUT_SECS,
            images: None,
            cases: Vec::new(),
        };
        let mut it = args.iter();
        while let Some(&arg) = it.next() {
            let value = it
                .next()
                .copied()
                .ok_or_else(|| OsError::Usage(format!("{arg} needs a value")))?;
            match arg {
                "--arch" if Arch::parse(value)? == Arch::X86_64 => {}
                "--arch" => {
                    return Err(OsError::Usage(
                        "share-check boots the PC disk image: --arch x86_64 only".to_owned(),
                    ));
                }
                "--timeout" => {
                    out.timeout_secs = match value.parse::<u64>() {
                        Ok(secs) if secs > 0 => secs,
                        _ => {
                            return Err(OsError::BadNumber {
                                flag: "--timeout",
                                value: value.to_owned(),
                            });
                        }
                    }
                }
                "--images" => out.images = Some(PathBuf::from(value)),
                "--case" => {
                    let case = CASES
                        .into_iter()
                        .find(|c| c.name() == value)
                        .ok_or_else(|| {
                            OsError::Usage(format!(
                                "unknown case {value:?}; the cases are rewrite, offer, retype, reused, address and saves"
                            ))
                        })?;
                    out.cases.push(case);
                }
                other => return Err(OsError::Usage(format!("unknown argument {other:?}"))),
            }
        }
        if out.cases.is_empty() {
            out.cases = CASES.to_vec();
        }
        Ok(out)
    }
}

/// A disk copy and the boots on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Case {
    /// A stick that is written again over its share.
    Rewrite,
    /// An empty partition 4 with no marker, formatted on the request.
    Offer,
    /// An empty partition 4 of type 0x83, given type 7 and formatted on the
    /// request.
    Retype,
    /// A card that held another system: an old ext4 backup superblock in the
    /// free space. The first boot formats over it.
    Reused,
    /// The run file of the addresses with a network card, and a port that
    /// comes late.
    Address,
    /// The saves move to the share, and a game writes its save there.
    Saves,
}

/// Every case, in the order of a full run.
pub const CASES: [Case; 6] = [
    Case::Rewrite,
    Case::Offer,
    Case::Retype,
    Case::Reused,
    Case::Address,
    Case::Saves,
];

impl Case {
    /// The name in the output, on the command line and in the folder name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Rewrite => "rewrite",
            Self::Offer => "offer",
            Self::Retype => "retype",
            Self::Reused => "reused",
            Self::Address => "address",
            Self::Saves => "saves",
        }
    }

    /// The boots of the case, in order.
    pub fn steps(self) -> &'static [Step] {
        match self {
            Self::Rewrite => &[Step::Fresh, Step::Rewritten, Step::Again],
            Self::Offer => &[Step::Offered, Step::Formatted, Step::Kept, Step::Refused],
            Self::Retype => &[Step::RetypeOffered, Step::Retyped, Step::RetypeAgain],
            Self::Reused => &[Step::Fresh, Step::Again],
            Self::Address => &[Step::Address],
            Self::Saves => &[
                Step::SavesSeed,
                Step::SavesMoved,
                Step::SavesKept,
                Step::SavesRestored,
            ],
        }
    }

    /// An old ext superblock that the host writes before the first boot:
    /// its byte after the planned start of the share, and its block group
    /// number, which places it in a file system at another start.
    pub fn stale_ext(self) -> Option<(u64, u16)> {
        match self {
            Self::Rewrite | Self::Retype | Self::Address | Self::Saves => None,
            Self::Offer => Some((STALE_EXT_BYTE, 3)),
            Self::Reused => Some((STALE_EXT_BYTE, 7)),
        }
    }

    /// The MBR type of the empty partition 4 that the host writes before
    /// the first boot, `None` for none.
    pub fn partition_4_type(self) -> Option<u8> {
        match self {
            Self::Rewrite => None,
            Self::Offer => Some(0x07),
            Self::Retype => Some(0x83),
            Self::Reused | Self::Address | Self::Saves => None,
        }
    }
}

/// One boot of a case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The first boot on empty free space.
    Fresh,
    /// The first boot after the image is written again over the copy.
    Rewritten,
    /// A normal boot after that.
    Again,
    /// The offer of a format of the empty partition 4 of type 7.
    Offered,
    /// The boot after the request: formatted and mounted.
    Formatted,
    /// A normal boot; the guest plants a request.
    Kept,
    /// The request for a partition with a filesystem formats nothing.
    Refused,
    /// The offer of a format of the empty partition 4 of type 0x83.
    RetypeOffered,
    /// The boot after that request: type 7, formatted and mounted.
    Retyped,
    /// A normal boot after the type change.
    RetypeAgain,
    /// A boot with a network card: the address files, a removed port and a
    /// port that comes back.
    Address,
    /// The first boot of `saves`: the share, the internal saves of an
    /// older version, and a game with a battery.
    SavesSeed,
    /// The frontend moves the saves; a game writes its save.
    SavesMoved,
    /// After the reboot, the save of the game is on the share; the guest
    /// leaves a cut write.
    SavesKept,
    /// The game restores the last good copy of the cut write.
    SavesRestored,
}

impl Step {
    /// The name in the output and in the file names.
    pub fn name(self) -> &'static str {
        match self {
            Self::Fresh => "fresh",
            Self::Rewritten => "rewritten",
            Self::Again => "again",
            Self::Offered => "offered",
            Self::Formatted => "formatted",
            Self::Kept => "kept",
            Self::Refused => "refused",
            Self::RetypeOffered => "retype-offered",
            Self::Retyped => "retyped",
            Self::RetypeAgain => "retype-again",
            Self::Address => "address",
            Self::SavesSeed => "saves-seed",
            Self::SavesMoved => "saves-moved",
            Self::SavesKept => "saves-kept",
            Self::SavesRestored => "saves-restored",
        }
    }

    /// True when `/share` must be partition 4 after the boot.
    fn mounts(self) -> bool {
        !matches!(self, Self::Offered | Self::RetypeOffered)
    }

    /// True when the boot runs the launcher and the frontend, with the
    /// guest script beside them.
    pub fn beside_launcher(self) -> bool {
        matches!(self, Self::SavesMoved | Self::SavesRestored)
    }
}

/// The guest script of `step`. `nonce` is the text of the file that a boot
/// writes to the share and the later boots read.
pub fn guest_script(step: Step, nonce: &str) -> String {
    let mut s = String::from(PRELUDE);
    if step.mounts() {
        s.push_str(MOUNTED);
    }
    let file = format!("/share/{FILE}");
    let write = format!("echo \"{nonce}\" > {file} && sync || fail \"{file} cannot be written\"\n");
    let read_back = format!(
        "[ \"$(cat {file})\" = \"{nonce}\" ] || fail \"{file} of the first boot is not there\"\n"
    );
    match step {
        Step::Fresh => {
            s.push_str(
                "logged '/dev/sda4 holds no filesystem; formatting it exFAT' || fail \"the empty space was not formatted\"\n",
            );
            s.push_str(FLUSHED);
            s.push_str(&write);
        }
        Step::Rewritten => {
            s.push_str(
                "logged 'an old exFAT share starts at sector' || fail \"the old share was not found at the planned start\"\n\
                 mentioned 'formatting it exFAT' && fail \"the old share was formatted\"\n\
                 [ ! -e /state/share-pending ] || fail \"the marker /state/share-pending stays after the mount\"\n",
            );
            s.push_str(FLUSHED);
            s.push_str(&read_back);
        }
        Step::Again | Step::RetypeAgain => {
            s.push_str(
                "logged 'making partition 4' && fail \"partition 4 was made again\"\n\
                 mentioned 'formatting it exFAT' && fail \"the share was formatted\"\n",
            );
            s.push_str(&read_back);
        }
        Step::Offered | Step::RetypeOffered => {
            let kind = if step == Step::Offered { "7" } else { "83" };
            s.push_str(OFFERED);
            s.push_str(&format!(
                "status 'share_fix_type = \"{kind}\"' || fail \"the offer does not name type {kind}\"\n"
            ));
            s.push_str(WRITE_REQUEST);
        }
        Step::Formatted | Step::Retyped => {
            s.push_str(FORMATTED);
            if step == Step::Retyped {
                s.push_str(
                    "logged 'sfdisk --part-type /dev/sda 4 7 exit' || fail \"the type was not set\"\n\
                     [ \"$(sfdisk --part-type /dev/sda 4 | tr -d ' ')\" = 7 ] || fail \"partition 4 is not type 7 in the table\"\n",
                );
            }
            s.push_str(&write);
        }
        Step::Kept => {
            s.push_str(
                "mentioned 'formatting it exFAT' && fail \"the share was formatted\"\n\
                 mentioned 'is formatted exFAT on the request' && fail \"the share was formatted\"\n\
                 grep -q '^share_format' /run/neptron/storage.toml && fail \"a request result with no request\"\n",
            );
            s.push_str(&read_back);
            s.push_str(PLANT_REQUEST);
        }
        Step::Refused => {
            s.push_str(
                "mentioned 'is formatted exFAT on the request' && fail \"the share was formatted\"\n\
                 mentioned 'formatting it exFAT' && fail \"the share was formatted\"\n\
                 status 'share_format = \"refused\"' || fail \"the request was not refused\"\n\
                 grep -q '^share_format_reason = \".*it holds a filesystem or a partition table\"$' /run/neptron/storage.toml || fail \"the refusal does not name the filesystem\"\n\
                 [ ! -e /state/share-format-request ] || fail \"the request file stays\"\n",
            );
            s.push_str(&read_back);
        }
        Step::Address => s.push_str(ADDRESS),
        Step::SavesSeed => {
            s.push_str(&nes_battery_rom_script(SAVES_ROM));
            s.push_str(SAVES_SEED);
        }
        Step::SavesMoved => {
            s.push_str(SERVES);
            s.push_str(&SAVES_MOVED.replace("\"ROM\"", &format!("\"{SAVES_ROM}\"")));
        }
        Step::SavesKept => s.push_str(SAVES_KEPT),
        Step::SavesRestored => {
            s.push_str(SERVES);
            s.push_str(&SAVES_RESTORED.replace("\"ROM\"", &format!("\"{SAVES_ROM}\"")));
        }
    }
    s.push_str("grep neptron-storage /var/log/messages\necho \"share-check: STEP PASS\"\nexit 0\n");
    s.replace("STEP", step.name())
}

/// Writes `image` over the start of `disk` and keeps the rest of `disk`,
/// as a new image written with `dd` to a used stick. Fails when the image
/// has a partition 4: the check needs a table with no share partition.
pub fn rewrite_image(image: &Path, disk: &Path) -> Result<(), OsError> {
    let io = |path: &Path| {
        let path = path.to_owned();
        move |source| OsError::Io { path, source }
    };
    let mut source = std::fs::File::open(image).map_err(io(image))?;
    let mut target = std::fs::OpenOptions::new()
        .write(true)
        .read(true)
        .open(disk)
        .map_err(io(disk))?;
    std::io::copy(&mut source, &mut target).map_err(io(disk))?;
    target.flush().map_err(io(disk))?;
    let mut entry = [0_u8; 16];
    target
        .seek(SeekFrom::Start(MBR_ENTRY_4_OFFSET))
        .map_err(io(disk))?;
    target.read_exact(&mut entry).map_err(io(disk))?;
    if entry != [0; 16] {
        return Err(OsError::Usage(format!(
            "{} has a partition 4 in its table; the share check needs an image with none",
            image.display()
        )));
    }
    Ok(())
}

/// Writes an MBR entry 4 of `kind` into `disk`: from the first 1 MiB
/// boundary after partition 3, where the storage script plans the share,
/// to the end of the disk. The space stays as it is (zeros in a fresh
/// copy), so partition 4 is empty and no marker names it. Returns the start
/// and the size, in sectors.
pub fn add_partition_4(disk: &Path, kind: u8) -> Result<(u64, u64), OsError> {
    let io = |source| OsError::Io {
        path: disk.to_owned(),
        source,
    };
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .read(true)
        .open(disk)
        .map_err(io)?;
    let (start, disk_sectors) = planned_start(&mut file, disk)?;
    let size = disk_sectors - start;
    let too_large = |_| OsError::Usage(format!("{} is too large for an MBR entry", disk.display()));
    let mut entry = [0_u8; 16];
    // CHS fields that say "use the LBA fields", as libfdisk writes them
    // for a partition past the CHS range.
    entry[1..4].copy_from_slice(&[0xfe, 0xff, 0xff]);
    entry[4] = kind;
    entry[5..8].copy_from_slice(&[0xfe, 0xff, 0xff]);
    entry[8..12].copy_from_slice(&u32::try_from(start).map_err(too_large)?.to_le_bytes());
    entry[12..16].copy_from_slice(&u32::try_from(size).map_err(too_large)?.to_le_bytes());
    file.seek(SeekFrom::Start(MBR_ENTRY_4_OFFSET)).map_err(io)?;
    file.write_all(&entry).map_err(io)?;
    file.flush().map_err(io)?;
    Ok((start, size))
}

/// Writes an ext superblock magic and block group number `group` at byte
/// `byte` after the planned start of the share in `disk`, as an older
/// system left it there. Returns its byte on the disk.
pub fn write_stale_ext(disk: &Path, byte: u64, group: u16) -> Result<u64, OsError> {
    let io = |source| OsError::Io {
        path: disk.to_owned(),
        source,
    };
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .read(true)
        .open(disk)
        .map_err(io)?;
    let (start, _) = planned_start(&mut file, disk)?;
    let at = start * SECTOR_BYTES + byte;
    let mut superblock = [0_u8; 1024];
    superblock[56..58].copy_from_slice(&[0x53, 0xef]);
    superblock[0x5a..0x5c].copy_from_slice(&group.to_le_bytes());
    file.seek(SeekFrom::Start(at)).map_err(io)?;
    file.write_all(&superblock).map_err(io)?;
    file.flush().map_err(io)?;
    Ok(at)
}

/// The first 1 MiB boundary after partition 3 of `file`, where the
/// storage script plans the share, and the size of the disk, in sectors.
fn planned_start(file: &mut std::fs::File, disk: &Path) -> Result<(u64, u64), OsError> {
    let io = |source| OsError::Io {
        path: disk.to_owned(),
        source,
    };
    file.seek(SeekFrom::Start(0)).map_err(io)?;
    let mut mbr = [0_u8; 512];
    file.read_exact(&mut mbr).map_err(io)?;
    let entry_3 = &mbr[MBR_ENTRY_3_OFFSET as usize..MBR_ENTRY_3_OFFSET as usize + 16];
    let word =
        |bytes: &[u8]| u64::from(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]));
    let state_end = word(&entry_3[8..12]) + word(&entry_3[12..16]);
    let disk_sectors = file.metadata().map_err(io)?.len() / SECTOR_BYTES;
    let start = state_end.div_ceil(ALIGN_SECTORS) * ALIGN_SECTORS;
    if state_end == 0 || start >= disk_sectors {
        return Err(OsError::Usage(format!(
            "{} has no partition 3 with room after it",
            disk.display()
        )));
    }
    Ok((start, disk_sectors))
}

/// `cargo xtask os share-check`.
pub fn run(args: &[&str]) -> Result<ExitCode, OsError> {
    let args = ShareCheckArgs::parse(args)?;
    let repo = Repo::discover()?;
    let cache = Cache::from_env()?;
    let images = match (&args.images, std::env::var_os(host::IMAGES_ENV)) {
        (Some(dir), _) => dir.clone(),
        (None, Some(dir)) if !dir.is_empty() => PathBuf::from(dir),
        _ => cache.images(Arch::X86_64),
    };
    let image = images.join(X86_64_DISK);
    if !image.is_file() {
        return Err(OsError::NoImage {
            missing: image,
            arch: Arch::X86_64.name(),
            kernel: Arch::X86_64.kernel_image(),
        });
    }
    let nonce = transcript::new_nonce();
    let total: usize = args.cases.iter().map(|c| c.steps().len()).sum();
    let mut passed = 0;
    'cases: for case in &args.cases {
        let out_dir = repo
            .root
            .join("target")
            .join("os")
            .join("share-check")
            .join(case.name());
        let disk = disk_with_share_room(&image, &out_dir)?;
        if let Some(kind) = case.partition_4_type() {
            let (start, size) = add_partition_4(&disk, kind)?;
            println!(
                "share-check {}: partition 4 of type {kind:x} at sector {start} with {size} sectors, empty, no marker",
                case.name()
            );
        }
        if let Some((byte, group)) = case.stale_ext() {
            let at = write_stale_ext(&disk, byte, group)?;
            println!(
                "share-check {}: an old ext superblock of block group {group} at byte {at} of the disk",
                case.name()
            );
        }
        for &step in case.steps() {
            if step == Step::Rewritten {
                rewrite_image(&image, &disk)?;
            }
            let script = out_dir.join(format!("{}.sh", step.name()));
            super::write_file(&script, &guest_script(step, &nonce))?;
            let qemu = QemuArgs {
                arch: Arch::X86_64,
                images: Some(images.clone()),
                timeout: Duration::from_secs(args.timeout_secs),
                share: None,
                disk: Some(disk.clone()),
                ssh_port: None,
                nic: step == Step::Address,
                beside_launcher: step.beside_launcher(),
                job: Job::Script(script),
            };
            let mut console = Vec::new();
            let code = super::boot(&qemu, &mut console)?;
            let text = String::from_utf8_lossy(&console);
            for line in text.lines().filter(|l| is_report_line(l)) {
                println!("{line}");
            }
            if code != Some(0) {
                println!(
                    "share-check {} {}: the guest script exited with {code:?}",
                    case.name(),
                    step.name()
                );
                break 'cases;
            }
            passed += 1;
        }
    }
    let ok = passed == total;
    println!(
        "share-check x86_64: {passed} of {total} boots pass: {}",
        if ok { "PASS" } else { "FAIL" }
    );
    Ok(super::exit_code(ok))
}

/// The guest deadline of each boot when `--timeout` is not given: a boot
/// under CPU emulation takes about a minute.
const DEFAULT_TIMEOUT_SECS: u64 = 300;
/// The helpers of every guest script.
const PRELUDE: &str = r#"fail() {
	echo "share-check: FAIL STEP: $1"
	echo "share-check: /run/neptron/storage.toml:"; sed 's/^/share-check:   /' /run/neptron/storage.toml
	echo "share-check: storage lines in /var/log/messages:"; grep neptron-storage /var/log/messages
	if [ -f /state/log/neptron/current ]; then
		echo "share-check: the log of the launcher and the frontend:"; tail -n 60 /state/log/neptron/current | sed 's/^/share-check:   /'
	fi
	exit 1
}
# A line of the storage script that starts with $1.
logged() {
	grep -q "neptron-storage: $1" /var/log/messages
}
# A line of the storage script that holds $1 anywhere.
mentioned() {
	grep -q "neptron-storage: .*$1" /var/log/messages
}
status() {
	grep -qx "$1" /run/neptron/storage.toml
}
# The lines of this boot in the storage log: those after its last
# "== boot" line, so a line of an earlier boot never passes a check.
this_boot() {
	awk '/^== boot / { n = NR } { line[NR] = $0 } END { if (n) for (i = n + 1; i <= NR; i++) print line[i] }' /state/log/storage.log
}
"#;
/// The checks of a boot that mounts partition 4 at `/share`.
const MOUNTED: &str = r#"status 'share = "partition"' || fail "/share is not the share partition"
grep -q '^/dev/sda4 /share exfat ' /proc/mounts || fail "/share is not partition 4 as exFAT"
logged '/dev/sda4 mounted at /share' || fail "/var/log/messages has no line of the storage script"
this_boot | grep -q '/dev/sda4 mounted at /share' || fail "/state/log/storage.log has no line of this boot"
"#;
/// The checks of a boot that offers the format of an empty partition 4.
const OFFERED: &str = r#"status 'share = "ram"' || fail "/share is not a RAM folder"
grep -q '^share /share tmpfs ' /proc/mounts || fail "/share is not a RAM folder in /proc/mounts"
grep -q '^/dev/sda4 ' /proc/mounts && fail "partition 4 is mounted"
mentioned 'formatting it exFAT' && fail "partition 4 was formatted with no request"
logged 'the share partition /dev/sda4 holds no file system that blkid finds and has no /state/share-pending, so it is left untouched' || fail "the reason is not that of an empty partition 4 with no marker"
status 'share_fix = "format"' || fail "no format is offered"
status 'share_fix_device = "/dev/sda4"' || fail "the offer does not name /dev/sda4"
status "share_fix_start = $(cat /sys/class/block/sda4/start)" || fail "the offer does not name the start of partition 4"
status "share_fix_size = $(cat /sys/class/block/sda4/size)" || fail "the offer does not name the size of partition 4"
this_boot | grep -q 'is offered in Settings > Machine' || fail "/state/log/storage.log has no line of the offer"
"#;
/// Writes the request file from the offer, as the frontend writes it: a
/// temporary file, a sync, a rename.
const WRITE_REQUEST: &str = r#"value() {
	sed -n "s/^$1 = \"\{0,1\}\([^\"]*\)\"\{0,1\}$/\1/p" /run/neptron/storage.toml
}
printf 'device=%s\nstart=%s\nsize=%s\ntype=%s\n' "$(value share_fix_device)" "$(value share_fix_start)" "$(value share_fix_size)" "$(value share_fix_type)" > /state/share-format-request.tmp &&
	sync && mv /state/share-format-request.tmp /state/share-format-request && sync || fail "the request cannot be written"
cat /state/share-format-request
"#;
/// The checks of a boot that formatted partition 4 on the request.
const FORMATTED: &str = r#"logged 'format request of the user for /dev/sda4' || fail "the request was not read"
logged '/dev/sda4 is formatted exFAT on the request of the user' || fail "partition 4 was not formatted on the request"
status 'share_format = "done"' || fail "storage.toml does not say that the format is done"
grep -q '^share_fix' /run/neptron/storage.toml && fail "a format is still offered"
[ ! -e /state/share-format-request ] || fail "the request file stays"
"#;
/// Plants a request for partition 4, which holds a filesystem now.
const PLANT_REQUEST: &str = r#"printf 'device=/dev/sda4\nstart=%s\nsize=%s\ntype=7\n' "$(cat /sys/class/block/sda4/start)" "$(cat /sys/class/block/sda4/size)" > /state/share-format-request && sync || fail "the request cannot be planted"
"#;
/// The checks of the run file of the addresses: a lease, a removed port,
/// and a port that comes back after the boot. The QEMU user network gives
/// 10.0.2.15. Each of the three waits polls once a second for at most
/// 60 s, so the waits end within 180 s of the default 300 s of the boot:
/// a lease comes within seconds, and `udhcpc` asks again 20 s after a
/// lost discover.
const ADDRESS: &str = r#"# 0 when the run file says $1: an address, or none.
says() {
	[ -f /run/neptron/network.toml ] || return 1
	if [ "$1" = none ]; then
		! grep -q '^ipv4 = ' /run/neptron/network.toml
	else
		grep -qx "ipv4 = \"$1\"" /run/neptron/network.toml
	fi
}
await() {
	n=0
	until says "$1"; do
		n=$((n + 1))
		[ "$n" -le 60 ] || return 1
		sleep 1
	done
}
report() {
	sed 's/^/share-check: network.toml: /' /run/neptron/network.toml
	grep -e neptron-address -e udhcpc -e neptron-network /var/log/messages | sed 's/^/share-check: /'
}
await 10.0.2.15 || { report; fail "the run file does not hold the lease 10.0.2.15"; }
port=$(readlink -f /sys/class/net/eth0/device) || fail "eth0 has no device"
echo 1 > "$port/remove" || fail "the device of eth0 cannot be removed"
await none || { report; fail "the removed port keeps its address in the run file"; }
echo 1 > /sys/bus/pci/rescan || fail "the PCI bus cannot be scanned again"
await 10.0.2.15 || { report; fail "the port that came back has no address in the run file"; }
[ ! -e /share/neptron-ip.txt ] || fail "/share/neptron-ip.txt is there; nothing writes the address to the share"
report
"#;
/// The NES game of the `saves` case, below `/share/roms`.
const SAVES_ROM: &str = "nes/saves-check.nes";
/// The guest lines that write a NES game of mapper 0 whose cartridge has a
/// battery: 16 KiB of program and 8 KiB of characters. The program writes
/// 0x5A and 0xA5 to the first two bytes of the battery RAM at 0x6000, and
/// then loops. FCEUmm gives such a cartridge 8 KiB of save RAM
/// (`src/boards/datalatch.c`, `NROM_Init`).
fn nes_battery_rom_script(rom: &str) -> String {
    let octal = |bytes: &[u8]| {
        bytes
            .iter()
            .map(|b| format!("\\{b:03o}"))
            .collect::<String>()
    };
    // iNES: one 16 KiB program bank, one 8 KiB character bank, flags 6 bit
    // 1 (battery), mapper 0.
    let header = [
        b'N', b'E', b'S', 0x1a, 1, 1, 0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    // At 0xC000: SEI; CLD; LDA #$5A; STA $6000; LDA #$A5; STA $6001;
    // JMP $C00C (itself).
    let program = [
        0x78, 0xd8, 0xa9, 0x5a, 0x8d, 0x00, 0x60, 0xa9, 0xa5, 0x8d, 0x01, 0x60, 0x4c, 0x0c, 0xc0,
    ];
    // NMI, reset and IRQ at 0xFFFA: the loop, the start, the loop.
    let vectors = [0x0c, 0xc0, 0x00, 0xc0, 0x0c, 0xc0];
    let path = format!("/share/roms/{rom}");
    format!(
        "mkdir -p \"$(dirname {path})\" || fail \"the ROM folder cannot be made\"\n\
         dd if=/dev/zero of={path} bs=24592 count=1 2>/dev/null || fail \"{path} cannot be made\"\n\
         printf '{h}' | dd of={path} bs=1 seek=0 conv=notrunc 2>/dev/null &&\n\
         \tprintf '{p}' | dd of={path} bs=1 seek=16 conv=notrunc 2>/dev/null &&\n\
         \tprintf '{v}' | dd of={path} bs=1 seek={vector_at} conv=notrunc 2>/dev/null || fail \"{path} cannot be written\"\n",
        h = octal(&header),
        p = octal(&program),
        v = octal(&vectors),
        vector_at = 16 + 0x3ffa,
    )
}
/// The first boot of `saves`: the saves of an older version in the
/// internal folder, a save state, a clash with a share file, and the
/// game.
const SAVES_SEED: &str = r#"mkdir -p /state/saves/nes/Old.states /share/saves/nes || fail "the save folders cannot be made"
printf 'old save' > /state/saves/nes/Old.srm &&
	printf 'old backup' > /state/saves/nes/Old.srm.bak &&
	printf 'old state' > /state/saves/nes/Old.states/slot-01.state &&
	printf 'inside' > /state/saves/nes/Clash.srm &&
	printf 'share' > /share/saves/nes/clash.srm &&
	sync || fail "the saves of the older version cannot be written"
"#;
/// The frontend boot of `saves`: the move at its start, then a game that
/// writes its save RAM and quits when the launcher stops.
const SAVES_MOVED: &str = r#"# Waits at most $2 s for the shell test $1.
await() {
	n=0
	until eval "$1"; do
		n=$((n + 1))
		[ "$n" -le "$2" ] || return 1
		sleep 1
	done
}
saves_report() {
	find /share/saves /state/saves /state/last-good -type f 2>/dev/null | sed 's/^/share-check: file /'
}
await '[ -f /share/saves/nes/Old.srm ] && [ ! -e /state/saves/nes/Old.srm ]' 120 || { saves_report; fail "the frontend did not move the internal saves"; }
[ "$(cat /share/saves/nes/Old.srm)" = 'old save' ] || fail "the moved save has other bytes"
[ "$(cat /share/saves/nes/Old.srm.bak)" = 'old backup' ] || fail "the backup did not move"
[ "$(cat /share/saves/nes/Old.states/slot-01.state)" = 'old state' ] || fail "the state did not move"
[ "$(cat /state/last-good/nes/Old.srm)" = 'old save' ] || fail "the last good copy of the moved save is missing"
[ "$(cat /share/saves/nes/clash.srm)" = 'share' ] || fail "the share file of the clash changed"
[ "$(cat /share/saves/nes/Clash.srm.kept-1)" = 'inside' ] || { saves_report; fail "the internal file of the clash is not kept beside"; }
[ -z "$(find /state/saves -type f)" ] || { saves_report; fail "files stay in the internal folder"; }
printf 'version = 1\n\n[game]\nsystem = "nes"\npath = "ROM"\n' > /run/neptron/next.toml || fail "the relaunch file cannot be written"
kill -TERM "$(pidof neptron-launch)" || fail "the launcher cannot be stopped"
await 'pid=$(pidof neptron) && grep -q fceumm "/proc/$pid/maps"' 120 || fail "the game did not start"
# The program writes its save RAM in its first frames.
sleep 10
kill -TERM "$(pidof neptron-launch)" || fail "the launcher cannot be stopped in the game"
await '[ -f /share/saves/nes/saves-check.srm ]' 60 || { saves_report; fail "the game wrote no save on the share"; }
[ "$(od -An -tx1 -N2 /share/saves/nes/saves-check.srm | tr -d ' ')" = 5aa5 ] || fail "the save of the game has other bytes"
[ ! -e /state/saves/nes/saves-check.srm ] || fail "the save of the game is in the internal folder"
sync
saves_report
"#;
/// The boot after the reboot: the save of the game is on the share
/// partition, and its last good copy on the state partition.
const SAVES_KEPT: &str = r#"[ "$(od -An -tx1 -N2 /share/saves/nes/saves-check.srm | tr -d ' ')" = 5aa5 ] || fail "the save of the game is not on the share after the reboot"
cmp -s /share/saves/nes/saves-check.srm /state/last-good/nes/saves-check.srm || fail "the last good copy is not the save of the share"
[ ! -e /state/last-good/nes/saves-check.srm.write ] || fail "the write record stays"
[ "$(cat /share/saves/nes/Old.srm)" = 'old save' ] || fail "the moved save is not there after the reboot"
# The state of a write that a power cut stopped: the note set (magic,
# version 1, a CRC-32 and a length that match nothing) and other bytes in
# the share file.
printf 'NEPWRITE\001\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000' > /state/last-good/nes/saves-check.srm.write &&
	printf 'cut' > /share/saves/nes/saves-check.srm &&
	sync || fail "the cut write cannot be left"
"#;
/// Waits until the boot run of the frontend serves its control socket. The
/// run takes the relaunch file at its start, before it binds the socket, so
/// a relaunch file written after this wait is for the next run. `neptronctl
/// wait` connects again within its time while no socket is there.
const SERVES: &str = "neptronctl wait frame 1 --within-ms 120000 > /dev/null || fail \"the frontend does not serve its control socket\"\n";
/// The frontend boot after a cut write: the game restores the last good
/// copy, keeps the suspect file, writes the save whole and clears the note.
const SAVES_RESTORED: &str = r#"await() {
	n=0
	until eval "$1"; do
		n=$((n + 1))
		[ "$n" -le "$2" ] || return 1
		sleep 1
	done
}
printf 'version = 1\n\n[game]\nsystem = "nes"\npath = "ROM"\n' > /run/neptron/next.toml || fail "the relaunch file cannot be written"
kill -TERM "$(pidof neptron-launch)" || fail "the launcher cannot be stopped"
await 'pid=$(pidof neptron) && grep -q fceumm "/proc/$pid/maps"' 120 || fail "the game did not start"
sleep 10
kill -TERM "$(pidof neptron-launch)" || fail "the launcher cannot be stopped in the game"
await '[ ! -e /state/last-good/nes/saves-check.srm.write ]' 60 || fail "the note did not clear"
[ "$(cat /share/saves/nes/saves-check.srm.kept-1)" = cut ] || fail "the suspect share file is not kept beside"
cmp -s /share/saves/nes/saves-check.srm /state/last-good/nes/saves-check.srm || fail "the restored save is not on the share"
[ "$(od -An -tx1 -N2 /share/saves/nes/saves-check.srm | tr -d ' ')" = 5aa5 ] || fail "the restored save has other bytes"
sync
"#;
/// The check of a boot that made partition 4: the table was read back
/// from the device.
const FLUSHED: &str = "logged 'blockdev --flushbufs exit 0: the table is read back after a flush of the cache' || fail \"the table was not read back after a flush of the cache\"\n";
/// Where the cases write an old ext superblock, in bytes after the planned
/// start of the share: the backup of block group 1 for blocks of 1 KiB, a
/// place that the checks read, inside the 128 MiB of free space.
const STALE_EXT_BYTE: u64 = 8_389_632;
/// The file that a boot writes to the share.
const FILE: &str = "share-check.txt";
/// The byte offset of the third primary entry of an MBR.
const MBR_ENTRY_3_OFFSET: u64 = 446 + 2 * 16;
/// The byte offset of the fourth primary entry of an MBR.
const MBR_ENTRY_4_OFFSET: u64 = 446 + 3 * 16;
/// The sector of the MBR numbers, in bytes.
const SECTOR_BYTES: u64 = 512;
/// The storage script starts partition 4 on the next 1 MiB boundary, in
/// sectors.
const ALIGN_SECTORS: u64 = 2048;

fn is_report_line(line: &str) -> bool {
    line.contains("share-check") || line.contains("neptron-storage")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_parse_and_only_x86_64_is_taken() {
        let a = ShareCheckArgs::parse(&[]).unwrap();
        assert_eq!(a.timeout_secs, 300);
        assert_eq!(a.images, None);
        assert_eq!(a.cases, CASES);
        let a = ShareCheckArgs::parse(&["--case", "offer", "--case", "retype"]).unwrap();
        assert_eq!(a.cases, [Case::Offer, Case::Retype]);
        let a = ShareCheckArgs::parse(&["--arch", "x86_64", "--timeout", "60", "--images", "/i"])
            .unwrap();
        assert_eq!(a.timeout_secs, 60);
        assert_eq!(a.images, Some(PathBuf::from("/i")));
        for bad in [
            &["--arch", "aarch64"][..],
            &["--timeout", "0"],
            &["--images"],
            &["--bless", "x"],
            &["--case", "other"],
        ] {
            assert!(ShareCheckArgs::parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn every_boot_checks_the_mount_and_the_syslog_lines() {
        let steps = CASES.iter().flat_map(|c| c.steps()).filter(|s| s.mounts());
        for &step in steps {
            let s = guest_script(step, "n0nce");
            for part in [
                "status 'share = \"partition\"'",
                "grep -q '^/dev/sda4 /share exfat ' /proc/mounts",
                "grep -q \"neptron-storage: $1\" /var/log/messages",
                "logged '/dev/sda4 mounted at /share'",
                "this_boot | grep -q '/dev/sda4 mounted at /share'",
                "awk '/^== boot / { n = NR }",
            ] {
                assert!(s.contains(part), "{}: {part}: {s}", step.name());
            }
            assert!(
                s.contains(&format!("share-check: FAIL {}: $1", step.name())),
                "{s}"
            );
            assert!(
                s.ends_with(&format!(
                    "echo \"share-check: {} PASS\"\nexit 0\n",
                    step.name()
                )),
                "{s}"
            );
        }
    }

    #[test]
    fn the_first_boot_formats_and_the_later_boots_keep_the_file() {
        let fresh = guest_script(Step::Fresh, "n0nce");
        assert!(fresh.contains("formatting it exFAT' || fail"), "{fresh}");
        assert!(fresh.contains(FLUSHED), "{fresh}");
        assert!(guest_script(Step::Rewritten, "n0nce").contains(FLUSHED));
        assert!(!guest_script(Step::Again, "n0nce").contains(FLUSHED));
        assert!(
            fresh.contains("echo \"n0nce\" > /share/share-check.txt && sync"),
            "{fresh}"
        );
        let rewritten = guest_script(Step::Rewritten, "n0nce");
        for part in [
            "logged 'an old exFAT share starts at sector' || fail",
            "mentioned 'formatting it exFAT' && fail",
            "[ ! -e /state/share-pending ]",
            "[ \"$(cat /share/share-check.txt)\" = \"n0nce\" ]",
        ] {
            assert!(rewritten.contains(part), "{part}: {rewritten}");
        }
        let again = guest_script(Step::Again, "n0nce");
        assert!(
            again.contains("logged 'making partition 4' && fail"),
            "{again}"
        );
        assert!(again.contains("= \"n0nce\" ]"), "{again}");
    }

    #[test]
    fn the_offer_boots_write_the_request_and_never_format() {
        for (step, kind) in [(Step::Offered, "7"), (Step::RetypeOffered, "83")] {
            let s = guest_script(step, "n0nce");
            for part in [
                "status 'share = \"ram\"'",
                "mentioned 'formatting it exFAT' && fail",
                "status 'share_fix = \"format\"'",
                &format!("status 'share_fix_type = \"{kind}\"'"),
                "mv /state/share-format-request.tmp /state/share-format-request && sync",
            ] {
                assert!(s.contains(part), "{}: {part}: {s}", step.name());
            }
            assert!(!s.contains(MOUNTED), "{s}");
        }
    }

    #[test]
    fn the_saves_case_moves_the_saves_and_keeps_the_save_of_a_game() {
        assert_eq!(
            Case::Saves.steps(),
            [
                Step::SavesSeed,
                Step::SavesMoved,
                Step::SavesKept,
                Step::SavesRestored
            ]
        );
        assert!(Step::SavesMoved.beside_launcher());
        assert!(!Step::SavesSeed.beside_launcher() && !Step::SavesKept.beside_launcher());
        let seed = guest_script(Step::SavesSeed, "n0nce");
        for part in [
            MOUNTED,
            "dd if=/dev/zero of=/share/roms/nes/saves-check.nes bs=24592 count=1",
            "printf '\\116\\105\\123\\032\\001\\001\\002\\000",
            "seek=16 conv=notrunc",
            "seek=16394 conv=notrunc",
            "printf 'old save' > /state/saves/nes/Old.srm",
            "printf 'share' > /share/saves/nes/clash.srm",
        ] {
            assert!(seed.contains(part), "{part}: {seed}");
        }
        let moved = guest_script(Step::SavesMoved, "n0nce");
        for part in [
            "[ ! -e /state/saves/nes/Old.srm ]",
            "/share/saves/nes/Clash.srm.kept-1",
            "path = \"nes/saves-check.nes\"",
            "kill -TERM \"$(pidof neptron-launch)\"",
            "grep -q fceumm",
            "= 5aa5 ]",
        ] {
            assert!(moved.contains(part), "{part}: {moved}");
        }
        let kept = guest_script(Step::SavesKept, "n0nce");
        assert!(kept.contains(
            "cmp -s /share/saves/nes/saves-check.srm /state/last-good/nes/saves-check.srm"
        ));
        assert!(kept.contains("printf 'NEPWRITE\\001"), "{kept}");
        assert!(Step::SavesRestored.beside_launcher());
        let restored = guest_script(Step::SavesRestored, "n0nce");
        for part in [
            "path = \"nes/saves-check.nes\"",
            "[ ! -e /state/last-good/nes/saves-check.srm.write ]",
            "saves-check.srm.kept-1)\" = cut ]",
        ] {
            assert!(restored.contains(part), "{part}: {restored}");
        }
    }

    #[test]
    fn a_relaunch_file_is_written_only_after_the_boot_run_serves_its_socket() {
        // The boot run takes the relaunch file at its start and then binds
        // its control socket. A file written before that start is taken by
        // the run that the launcher stop ends, and the next run boots to the
        // game list.
        for step in [Step::SavesMoved, Step::SavesRestored] {
            let s = guest_script(step, "n0nce");
            let ready = s.find(SERVES).expect("the script waits for the socket");
            let relaunch = s.find("> /run/neptron/next.toml").expect("a relaunch file");
            assert!(ready < relaunch, "{}: {s}", step.name());
        }
    }

    #[test]
    fn the_request_boots_format_once_and_then_refuse() {
        let formatted = guest_script(Step::Formatted, "n0nce");
        assert!(formatted.contains(FORMATTED), "{formatted}");
        assert!(formatted.contains("echo \"n0nce\" > /share/share-check.txt"));
        let retyped = guest_script(Step::Retyped, "n0nce");
        assert!(retyped.contains("sfdisk --part-type /dev/sda 4 | tr -d ' ')\" = 7 ]"));
        let kept = guest_script(Step::Kept, "n0nce");
        assert!(kept.contains(PLANT_REQUEST), "{kept}");
        assert!(kept.contains("= \"n0nce\" ]"), "{kept}");
        let refused = guest_script(Step::Refused, "n0nce");
        for part in [
            "mentioned 'is formatted exFAT on the request' && fail",
            "status 'share_format = \"refused\"'",
            "it holds a filesystem or a partition table",
            "[ ! -e /state/share-format-request ]",
            "= \"n0nce\" ]",
        ] {
            assert!(refused.contains(part), "{part}: {refused}");
        }
    }

    #[test]
    fn a_stale_ext_superblock_is_written_after_the_planned_start() {
        let dir = std::env::temp_dir().join(format!("xtask-share-ext-{}", std::process::id()));
        // A leftover of an earlier run with the same process id; absence is fine.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let disk = dir.join("disk.img");
        let mut bytes = vec![0_u8; 40_000 * 512];
        let entry_3 = 446 + 32;
        bytes[entry_3 + 8..entry_3 + 12].copy_from_slice(&4096_u32.to_le_bytes());
        bytes[entry_3 + 12..entry_3 + 16].copy_from_slice(&6000_u32.to_le_bytes());
        std::fs::write(&disk, &bytes).unwrap();
        let at = write_stale_ext(&disk, 1024, 7).unwrap();
        assert_eq!(at, 10_240 * 512 + 1024);
        let written = std::fs::read(&disk).unwrap();
        let at = at as usize;
        assert_eq!(&written[at + 56..at + 58], &[0x53, 0xef]);
        assert_eq!(&written[at + 0x5a..at + 0x5c], &7_u16.to_le_bytes());
        assert_eq!(&written[..512], &bytes[..512], "the table stays");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_address_boot_waits_for_the_lease_a_removed_port_and_a_late_port() {
        assert_eq!(Case::Address.steps(), &[Step::Address]);
        assert_eq!(Case::Address.partition_4_type(), None);
        assert_eq!(Case::Address.stale_ext(), None);
        let s = guest_script(Step::Address, "n0nce");
        assert!(s.contains(MOUNTED), "{s}");
        let order = [
            "await 10.0.2.15 ||",
            "echo 1 > \"$port/remove\"",
            "await none ||",
            "echo 1 > /sys/bus/pci/rescan",
            "await 10.0.2.15 || { report; fail \"the port that came back",
        ];
        let mut at = 0;
        for part in order {
            let found = s[at..]
                .find(part)
                .unwrap_or_else(|| panic!("{part} after byte {at}: {s}"));
            at += found + part.len();
        }
        assert!(s.contains("grep -qx \"ipv4 = \\\"$1\\\"\" /run/neptron/network.toml"));
        assert!(s.contains("[ ! -e /share/neptron-ip.txt ] || fail"));
        // The waits must end within the deadline of the boot.
        let waits = ADDRESS.matches("\nawait ").count() as u64;
        let wait_secs: u64 = ADDRESS
            .split("[ \"$n\" -le ")
            .nth(1)
            .and_then(|rest| rest.split(' ').next())
            .and_then(|n| n.parse().ok())
            .unwrap();
        assert_eq!(waits, 3);
        assert!(
            waits * wait_secs < DEFAULT_TIMEOUT_SECS,
            "{waits} x {wait_secs} s"
        );
    }

    #[test]
    fn the_cases_with_an_old_ext_superblock() {
        assert_eq!(Case::Reused.stale_ext(), Some((STALE_EXT_BYTE, 7)));
        assert_eq!(Case::Offer.stale_ext(), Some((STALE_EXT_BYTE, 3)));
        assert_eq!(Case::Reused.partition_4_type(), None);
        assert_eq!(Case::Reused.steps(), &[Step::Fresh, Step::Again]);
    }

    #[test]
    fn partition_4_is_written_at_the_first_1_mib_boundary_after_partition_3() {
        let dir = std::env::temp_dir().join(format!("xtask-share-p4-{}", std::process::id()));
        // A leftover of an earlier run with the same process id; absence is fine.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let disk = dir.join("disk.img");
        let mut bytes = vec![0_u8; 20_000 * 512];
        let entry_3 = 446 + 32;
        bytes[entry_3 + 4] = 0x83;
        bytes[entry_3 + 8..entry_3 + 12].copy_from_slice(&4096_u32.to_le_bytes());
        bytes[entry_3 + 12..entry_3 + 16].copy_from_slice(&6000_u32.to_le_bytes());
        std::fs::write(&disk, &bytes).unwrap();
        assert_eq!(add_partition_4(&disk, 0x83).unwrap(), (10_240, 9_760));
        let written = std::fs::read(&disk).unwrap();
        let entry_4 = &written[446 + 48..446 + 64];
        assert_eq!(entry_4[4], 0x83);
        assert_eq!(&entry_4[8..12], &10_240_u32.to_le_bytes());
        assert_eq!(&entry_4[12..16], &9_760_u32.to_le_bytes());
        assert_eq!(&written[..446 + 48], &bytes[..446 + 48], "the rest stays");

        std::fs::write(&disk, vec![0_u8; 4096]).unwrap();
        let err = add_partition_4(&disk, 7).unwrap_err();
        assert!(err.to_string().contains("no partition 3"), "{err}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_image_is_written_over_the_start_and_the_rest_stays() {
        let dir = std::env::temp_dir().join(format!("xtask-share-check-{}", std::process::id()));
        // A leftover of an earlier run with the same process id; absence is fine.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let image = dir.join("image.img");
        let disk = dir.join("disk.img");
        let mut bytes = vec![1_u8; 1024];
        bytes[494..510].fill(0);
        std::fs::write(&image, &bytes).unwrap();
        std::fs::write(&disk, vec![9_u8; 4096]).unwrap();
        rewrite_image(&image, &disk).unwrap();
        let written = std::fs::read(&disk).unwrap();
        assert_eq!(written.len(), 4096);
        assert_eq!(&written[..1024], &bytes[..]);
        assert!(
            written[1024..].iter().all(|b| *b == 9),
            "the old share stays"
        );

        bytes[498] = 7;
        std::fs::write(&image, &bytes).unwrap();
        let err = rewrite_image(&image, &disk).unwrap_err();
        assert!(err.to_string().contains("has a partition 4"), "{err}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn report_lines_are_those_of_the_check_and_of_the_storage_script() {
        assert!(is_report_line("share-check: fresh PASS"));
        assert!(is_report_line(
            "Nov 13 16:21:34 neptron user.notice neptron-storage: /dev/sda4 mounted at /share"
        ));
        assert!(!is_report_line("[    1.234] usb 2-1: new device"));
    }
}

#[cfg(test)]
mod this_boot {
    use super::*;
    use std::process::Command;

    /// The storage log check reads only the lines after the last boot line.
    #[test]
    fn only_the_lines_of_the_last_boot_count() {
        let script = guest_script(Step::Again, "n0nce");
        let function: String = script
            .split("this_boot() {")
            .nth(1)
            .and_then(|rest| rest.split("\n}").next())
            .expect("the this_boot function")
            .replace("/state/log/storage.log", "\"$1\"");
        let dir = std::env::temp_dir().join(format!("xtask-this-boot-{}", std::process::id()));
        // A leftover of an earlier run with the same process id; absence is fine.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("storage.log");
        let run = |text: &str| {
            std::fs::write(&log, text).unwrap();
            let out = Command::new("sh")
                .arg("-c")
                .arg(format!("f() {{{function}\n}}; f \"$0\""))
                .arg(&log)
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
            String::from_utf8(out.stdout).unwrap()
        };
        assert_eq!(
            run("== boot 1\n/dev/sda4 mounted at /share\n== boot 2\nno share\n"),
            "no share\n"
        );
        assert_eq!(run("== boot 1\na\nb\n"), "a\nb\n");
        assert_eq!(run("no boot line\n"), "");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[cfg(test)]
mod log_helpers {
    use super::*;
    use std::process::Command;

    /// `logged` matches a line that starts with the text, `mentioned` a
    /// line that holds it anywhere: a negative check with `logged` on a
    /// text in the middle of a line could never fail.
    #[test]
    fn logged_is_anchored_and_mentioned_is_not() {
        let dir = std::env::temp_dir().join(format!("xtask-log-helpers-{}", std::process::id()));
        // A leftover of an earlier run with the same process id; absence is fine.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let messages = dir.join("messages");
        std::fs::write(
            &messages,
            "Nov 13 neptron user.notice neptron-storage: /dev/sda4 holds no filesystem; formatting it exFAT\n",
        )
        .unwrap();
        let prelude = PRELUDE.replace("/var/log/messages", &messages.display().to_string());
        let run = |check: &str| {
            Command::new("sh")
                .arg("-c")
                .arg(format!("{prelude}\n{check}"))
                .status()
                .unwrap()
                .success()
        };
        assert!(run("logged '/dev/sda4 holds no filesystem'"));
        assert!(!run("logged 'formatting it exFAT'"));
        assert!(run("mentioned 'formatting it exFAT'"));
        assert!(!run("mentioned 'is formatted exFAT on the request'"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
