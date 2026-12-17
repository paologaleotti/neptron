//! `cargo xtask os boot-check`: the tier T3 gate of the image. It boots the
//! image in QEMU as a PC boots it, waits until the frontend shows the game
//! list, takes the `vkms` writeback picture of the display, and compares it
//! with the golden image, byte for byte outside the version in the home
//! title ([`version_area`]). It records the boot time.
//!
//! On x86-64 the firmware (BIOS or UEFI) boots the USB disk image through
//! GRUB. On aarch64 QEMU loads the kernel of the test image directly.
//! In the guest, init starts the launcher as on a PC, and the check script
//! runs beside it (`host-run check`). The guest tool `neptron-capture` waits
//! for the screen on the control socket, then prints the picture.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use neptron_ui::golden::Image;
use neptron_ui::{Form, Metrics, Rect, Size, Theme, font};

use super::host::{self, Accel, Cache, MachineLock};
use super::qemu::{self, Boot, Firmware, GuestJob, QemuPlan};
use super::{Arch, OsError, RunScript, transcript};
use crate::load::LoadPolicy;
use crate::repo::Repo;

/// The screen that the check waits for: the home screen of the game list.
/// `vkms` reports no EDID on a `Virtual` connector, which has no wire, so
/// `display.monitor = auto` gives `generic_15`, which is also the safe
/// default: the guard opens no boot prompt and shows no notice (ADR 0013,
/// ADR 0037). The home screen has no timer, so the golden
/// image is the same on every run.
pub const GAME_LIST_SCREEN: &str = "home";
/// The screen of a notice: the check waits for it before it dismisses the
/// notice of a RAM folder.
pub const NOTICE_SCREEN: &str = "notice";
/// The golden image of the game list, relative to the checkout.
pub const GOLDEN: &str = "os/tests/golden/boot-game-list.ppm";
/// The marker line before the picture.
pub const CAPTURE_BEGIN: &str = "NEPTRON-CAPTURE-BEGIN";
/// The marker line after the picture. An image of this tree adds the size
/// of the PPM file and its CRC-32 in 8 hex digits.
pub const CAPTURE_END: &str = "NEPTRON-CAPTURE-END";
/// What `neptron-capture` prints, then the uptime, when the screen is on
/// show.
pub const SCREEN_LINE: &str = "screen home uptime ";
/// What `neptron-capture` prints, then the uptime, at the first frame.
pub const FIRST_FRAME_LINE: &str = "frame 1 uptime ";
/// The disk image of the x86-64 target in the images directory.
pub const X86_64_DISK: &str = "neptron-x86_64.img";
/// The most characters of the version text in the home title, with its
/// `v`, that the comparison leaves out: `v10.20.30-beta.4`.
pub const VERSION_TEXT_CHARS_MAX: u32 = 16;
/// The text of the home title before the version.
pub const HOME_TITLE: &str = "NEPTRON";
/// The form of the menu in the guest: `vkms` gives a landscape output.
pub const GUEST_FORM: Form = Form::Landscape;

/// The area of the canvas where the home screen draws its version: after
/// the title and one space, in the title band, [`VERSION_TEXT_CHARS_MAX`]
/// glyphs wide at most, with the default theme of the image. The version changes at each release, so the
/// comparison leaves this area out and the golden image stays valid.
pub fn version_area() -> Rect {
    let theme = Theme::default();
    let band = Metrics::of(GUEST_FORM, &theme).title_band;
    let pad = theme.padding_px();
    let skip = font::text_width(HOME_TITLE).saturating_add(font::ADVANCE);
    let room = band.w.saturating_sub(2 * pad).saturating_sub(skip);
    let x = i64::from(band.x) + i64::from(pad) + i64::from(skip);
    Rect::new(
        i32::try_from(x).unwrap_or(i32::MAX),
        band.y,
        (VERSION_TEXT_CHARS_MAX * font::ADVANCE).min(room),
        band.h,
    )
}

/// `area` of a canvas of `canvas` size on a picture of `width` x `height`
/// pixels. The output scales the menu canvas by an integer on each axis,
/// so a picture that is not such a multiple gives `None`, and the
/// comparison then leaves nothing out.
pub fn picture_area(area: Rect, canvas: Size, width: u32, height: u32) -> Option<Rect> {
    let (cw, ch) = (canvas.width(), canvas.height());
    if cw == 0 || ch == 0 || !width.is_multiple_of(cw) || !height.is_multiple_of(ch) {
        return None;
    }
    let (sx, sy) = (width / cw, height / ch);
    Some(Rect::new(
        area.x.checked_mul(i32::try_from(sx).ok()?)?,
        area.y.checked_mul(i32::try_from(sy).ok()?)?,
        area.w.checked_mul(sx)?,
        area.h.checked_mul(sy)?,
    ))
}

/// The arguments of `os boot-check`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootCheckArgs {
    /// The target.
    pub arch: Arch,
    /// The firmware of an x86-64 boot.
    pub firmware: FirmwareKind,
    /// The guest deadline.
    pub timeout_secs: u64,
    /// An images directory that replaces the build output.
    pub images: Option<PathBuf>,
    /// Write the picture of this run as the golden image.
    pub bless: bool,
}

/// The firmware that `--firmware` names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirmwareKind {
    /// Legacy BIOS.
    Bios,
    /// UEFI.
    Uefi,
}

impl FirmwareKind {
    /// The name on the command line and in the report.
    pub fn name(self) -> &'static str {
        match self {
            Self::Bios => "bios",
            Self::Uefi => "uefi",
        }
    }
}

impl BootCheckArgs {
    /// Parses `[--arch A] [--firmware bios|uefi] [--timeout SECS]
    /// [--images DIR] [--bless]`.
    pub fn parse(args: &[&str], default_arch: Arch) -> Result<Self, OsError> {
        let mut out = Self {
            arch: default_arch,
            firmware: FirmwareKind::Bios,
            timeout_secs: DEFAULT_TIMEOUT_SECS,
            images: None,
            bless: false,
        };
        let mut it = args.iter();
        while let Some(&arg) = it.next() {
            if arg == "--bless" {
                out.bless = true;
                continue;
            }
            let value = it
                .next()
                .copied()
                .ok_or_else(|| OsError::Usage(format!("{arg} needs a value")))?;
            match arg {
                "--arch" => out.arch = Arch::parse(value)?,
                "--firmware" => {
                    out.firmware = match value {
                        "bios" => FirmwareKind::Bios,
                        "uefi" => FirmwareKind::Uefi,
                        other => {
                            return Err(OsError::Usage(format!(
                                "--firmware takes bios or uefi, not {other:?}"
                            )));
                        }
                    }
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
                other => return Err(OsError::Usage(format!("unknown argument {other:?}"))),
            }
        }
        if out.arch == Arch::Aarch64 && out.firmware == FirmwareKind::Uefi {
            return Err(OsError::Usage(
                "the aarch64 test image boots its kernel directly; --firmware is for x86_64"
                    .to_owned(),
            ));
        }
        Ok(out)
    }
}

/// The guest script: check the storage of the disk, wait until the SMB
/// server of the network share listens, check that the kernel has no IPv6
/// and that the packet filter of the share is loaded, check that `/run`
/// and a RAM share are tmpfs with a size, check that every CPU with a
/// cpufreq driver runs the `performance` governor, on x86-64 check that
/// the kernel enumerates USB with the old scheme first, dismiss the notice
/// of each RAM folder, wait for the game list, then print the picture. The
/// capture tool gets the deadline less a margin, so it reports a missing
/// screen itself before the guest deadline kills it. When it fails, the
/// script asks the frontend what it shows, for the console log.
///
/// A disk of the check can have RAM folders, and the frontend then shows a
/// notice for each one over the game list, after the notice of the saves
/// when the share is one of them. The check states what it expects
/// ([`expected_storage`], [`expected_notices`]) and dismisses each notice
/// in turn: another storage, or a missing notice, fails it. After the notices the game list shows with nothing over it.
///
/// The script starts with the launcher, before the frontend, so it first
/// waits for the control socket and the storage status. One deadline
/// covers every wait, so a late hang still leaves the margin for the dump.
pub fn guest_script(timeout_secs: u64, arch: Arch) -> String {
    let wait_secs = timeout_secs.saturating_sub(GUEST_MARGIN_SECS).max(1);
    let [state, share] = expected_storage(arch);
    let ram_sizes = if share == "ram" {
        "/proc/mounts /run /share"
    } else {
        "/proc/mounts /run"
    };
    let mut steps = format!(
        "ready && heartbeat {RUN_DIR} && storage state {state} && storage share {share} && network_share && machine_name && share_limits /proc/net/if_inet6 && ram_sizes {ram_sizes} && governor {CPU_SYSFS} && "
    );
    if arch == Arch::X86_64 {
        steps.push_str(&format!("usb_scheme {USB_OLD_SCHEME_FIRST} && "));
        steps.push_str(&format!("mitigations {KERNEL_CMDLINE} && "));
    }
    if [state, share].contains(&"ram") {
        steps.push_str("controlled && ");
    }
    for (text, name) in expected_notices([state, share]) {
        steps.push_str(&format!("dismiss \"{text}\" {name} && "));
    }
    let template = r#"deadline=$(($(date +%s) + WAIT_SECS))
left_ms() {
	left=$((deadline - $(date +%s)))
	[ "$left" -gt 0 ] || left=1
	echo $((left * 1000))
}
in_time() {
	[ "$(date +%s)" -lt "$deadline" ] && return 0
	echo "neptron-check: the time of the check is over: $1"; return 1
}
ready() {
	while [ ! -S SOCKET ] || [ ! -r STORAGE ]; do
		in_time "no control socket or no storage status" || return 1
		sleep 1
	done
}
heartbeat() {
	# The launcher binds the socket of its watchdog in TMPDIR, which the
	# launch script sets to $1, before it starts the frontend.
	for socket in "$1"/neptron-launch-*.heartbeat; do
		[ -S "$socket" ] && return 0
	done
	echo "neptron-check: no heartbeat socket of the launcher in $1: the watchdog of a hung game is off"; return 1
}
resumed() {
	# The capture tool stops the launcher and the frontend for the picture
	# and must let them go on: the frontend answers again.
	neptronctl hello > /dev/null && return 0
	echo "neptron-check: the frontend does not answer after the picture"; return 1
}
controlled() {
	# A release of a button that is up changes nothing; it only asks
	# whether the frontend serves input_send (the control feature).
	neptronctl input send 0 a 0 2>&1 | grep -q 'this server does not serve' || return 0
	echo "neptron-check: this image has no control feature: the check cannot dismiss the notice of a RAM folder (input_send)"; return 1
}
storage() {
	grep -qx "$1 = \"$2\"" STORAGE && return 0
	echo "neptron-check: /$1 is not $2:"; cat STORAGE; return 1
}
network_share() {
	# The share starts in the background at boot: wait for a socket of the
	# SMB server that listens on port 445 (hex 01BD, state 0A) and for the
	# mDNS responder.
	until cat /proc/net/tcp /proc/net/tcp6 2>/dev/null | awk '$2 ~ /:01BD$/ && $4 == "0A" { found = 1 } END { exit !found }' && pidof mdnsd > /dev/null; do
		in_time "the network share does not listen on port 445, or mdnsd does not run; was the image built before the network share? rebuild it" || return 1
		sleep 1
	done
}
machine_name() {
	# S39neptron-name set the host name that neptronctl decided, and the
	# share runs the Windows discovery with it (docs/spec/machine-name.md).
	name=$(sed -n 's/^name = "\(.*\)"$/\1/p' /run/neptron/name.toml 2>/dev/null)
	if [ -z "$name" ] || [ "$(hostname)" != "$name" ]; then
		echo "neptron-check: the host name $(hostname) is not the name of /run/neptron/name.toml ($name)"; return 1
	fi
	grep -qx '[0-9a-f]\{32\}' /etc/machine-id 2>/dev/null || {
		echo "neptron-check: /etc/machine-id holds no machine id"; return 1
	}
	until pidof wsdd2 > /dev/null; do
		in_time "wsdd2 does not run; was the image built before the machine name? rebuild it" || return 1
		sleep 1
	done
}
share_limits() {
	# The guest share is for the local network only: no IPv6 ($1 is the
	# address list of IPv6), and the filter that drops every other source
	# is in place.
	if [ -e "$1" ]; then
		echo "neptron-check: the kernel has IPv6 ($1); the network share must not be reachable over IPv6"; return 1
	fi
	iptables-legacy -S neptron-lan 2>/dev/null | grep -qx -e '-A neptron-lan -j DROP' && return 0
	echo "neptron-check: the packet filter of the network share is not loaded (iptables-legacy -S neptron-lan)"; return 1
}
ram_sizes() {
	# $1 is the mount table. It shows size= for a tmpfs only when the size
	# is not the default, half of the memory.
	mounts=$1
	shift
	for point in "$@"; do
		awk -v p="$point" '$2 == p && $3 == "tmpfs" && ("," $4 ",") ~ /,size=/ { found = 1 } END { exit !found }' "$mounts" && continue
		echo "neptron-check: $point is not a tmpfs with a size in $mounts"; return 1
	done
}
governor() {
	# A QEMU guest has no cpufreq driver, and then no file matches.
	for file in "$1"/cpu[0-9]*/cpufreq/scaling_governor; do
		[ -r "$file" ] || continue
		name=$(cat "$file")
		[ "$name" = performance ] && continue
		echo "neptron-check: $file is $name, not performance; a lower clock makes a heavy core miss fields"; return 1
	done
}
usb_scheme() {
	value=$(cat "$1" 2>/dev/null)
	[ "$value" = Y ] && return 0
	echo "neptron-check: $1 is '${value:-missing}', not Y; without usbcore.old_scheme_first=1 on the kernel command line, some controllers give no input"; return 1
}
mitigations() {
	line=$(cat "$1" 2>/dev/null)
	case " $line " in *" mitigations=off "*) return 0 ;; esac
	echo "neptron-check: $1 is '${line:-missing}', with no mitigations=off; the CPU protections of the kernel cost a 3D core most of its speed"; return 1
}
dismiss() {
	# $1 is a part of the text of the notice, $2 its name for the log. The
	# frontend shows one notice at a time, in the order it queued them.
	neptronctl wait screen NOTICE --within-ms "$(left_ms)" > /dev/null || return 1
	neptronctl ui tree | grep -qF "$1" || { echo "neptron-check: no notice for $2"; return 1; }
	neptronctl input send 0 a 1 > /dev/null && neptronctl input send 0 a 0 > /dev/null || return 1
	n=0
	while neptronctl ui tree | grep -qF "$1"; do
		n=$((n + 1)); [ "$n" -lt POLLS ] || { echo "neptron-check: the notice for $2 stays"; return 1; }
		in_time "the notice for $2 stays" || return 1
	done
}
STEPSneptron-capture --screen GAME_LIST --timeout-ms "$(left_ms)" --settle-ms SETTLE && resumed && exit 0
for command in 'ui tree' 'video state' 'session state' stats 'log tail 40'; do
	echo "neptronctl $command:"; neptronctl $command
done
exit 1
"#;
    template
        .replace("WAIT_SECS", &wait_secs.to_string())
        .replace("SOCKET", CONTROL_SOCKET)
        .replace("STORAGE", STORAGE_STATUS)
        .replace("NOTICE", NOTICE_SCREEN)
        .replace("GAME_LIST", GAME_LIST_SCREEN)
        .replace("POLLS", &DISMISS_POLLS.to_string())
        .replace("SETTLE", &SETTLE_MS.to_string())
        .replace("STEPS", &steps)
}

/// What the guest output of a boot check holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckOutput {
    /// Guest uptime when the frontend reported its first frame, in ms.
    pub first_frame_uptime_ms: Option<u64>,
    /// Guest uptime when the frontend showed the home screen of the game
    /// list with nothing over it, in ms.
    pub screen_uptime_ms: Option<u64>,
    /// The picture, a binary PPM file.
    pub picture: Option<Vec<u8>>,
    /// The mode line of the capture tool.
    pub mode: Option<String>,
    /// Lines inside the picture that are not base64, such as kernel
    /// messages on the same console. Only a picture with a CRC skips them.
    pub foreign_lines: usize,
}

/// An error in the picture that the guest printed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CaptureError {
    /// A begin marker with no end marker.
    #[error("the picture has no end marker")]
    Unterminated,
    /// A character that is not base64.
    #[error("line {line} of the picture is not base64")]
    NotBase64 {
        /// The line number in the picture, from 1.
        line: usize,
    },
    /// An end marker whose fields are not a size and 8 hex digits.
    #[error("the end marker of the picture is not \"{CAPTURE_END} <bytes> <crc32>\": {line:?}")]
    BadEnd {
        /// The end marker line.
        line: String,
    },
    /// The decoded picture does not have the size or the CRC-32 of its end
    /// marker: a foreign line on the console cut a picture line.
    #[error(
        "the picture is damaged: the end marker gives {bytes} bytes with CRC-32 {crc:08x}, \
         the decoded picture has {got_bytes} bytes with CRC-32 {got_crc:08x}"
    )]
    Damaged {
        /// The size in the end marker.
        bytes: usize,
        /// The CRC-32 in the end marker.
        crc: u32,
        /// The size of the decoded picture.
        got_bytes: usize,
        /// The CRC-32 of the decoded picture.
        got_crc: u32,
    },
}

/// Reads the output lines of the guest script.
pub fn parse_output(lines: &[String]) -> Result<CheckOutput, CaptureError> {
    let mut out = CheckOutput {
        first_frame_uptime_ms: None,
        screen_uptime_ms: None,
        picture: None,
        mode: None,
        foreign_lines: 0,
    };
    let mut picture: Option<Vec<String>> = None;
    for line in lines {
        let line = line.trim_end();
        if let Some(text) = picture.as_mut() {
            if let Some(fields) = line.strip_prefix(CAPTURE_END) {
                let (bytes, foreign) = end_picture(line, fields, text)?;
                out.picture = Some(bytes);
                out.foreign_lines += foreign;
                picture = None;
            } else {
                text.push(line.to_owned());
            }
            continue;
        }
        if line.starts_with(CAPTURE_BEGIN) {
            picture = Some(Vec::new());
        } else if let Some(rest) = line.strip_prefix("mode ") {
            out.mode = Some(rest.to_owned());
        } else if let Some(uptime) = after(line, FIRST_FRAME_LINE) {
            out.first_frame_uptime_ms = transcript::parse_uptime_ms(uptime);
        } else if let Some(uptime) = after(line, SCREEN_LINE) {
            out.screen_uptime_ms = transcript::parse_uptime_ms(uptime);
        }
    }
    if picture.is_some() {
        return Err(CaptureError::Unterminated);
    }
    Ok(out)
}

/// The rest of `line` after `mark`. The frontend writes its log to the same
/// console, and a log line without its end can come before the mark.
fn after<'a>(line: &'a str, mark: &str) -> Option<&'a str> {
    line.find(mark).map(|at| &line[at + mark.len()..])
}

/// Decodes the lines of a picture at its end marker `line`, whose text
/// after the marker is `fields`. With a size and a CRC-32 there, the lines
/// that are not base64 are foreign and skipped, and the content must match
/// both; with no fields every line must be base64. Returns the picture and
/// the number of skipped lines.
fn end_picture(
    line: &str,
    fields: &str,
    text: &[String],
) -> Result<(Vec<u8>, usize), CaptureError> {
    if fields.is_empty() {
        return Ok((decode_base64(text)?, 0));
    }
    let bad = || CaptureError::BadEnd {
        line: line.to_owned(),
    };
    let fields: Vec<&str> = fields.split_whitespace().collect();
    let [bytes, crc] = fields.as_slice() else {
        return Err(bad());
    };
    let bytes: usize = bytes.parse().map_err(|_| bad())?;
    if crc.len() != 8 {
        return Err(bad());
    }
    let crc = u32::from_str_radix(crc, 16).map_err(|_| bad())?;
    let (base64, foreign): (Vec<String>, Vec<String>) =
        text.iter().cloned().partition(|l| is_picture_line(l));
    let picture = decode_base64(&base64)?;
    let got_crc = crc32_ieee(&picture);
    if picture.len() != bytes || got_crc != crc {
        return Err(CaptureError::Damaged {
            bytes,
            crc,
            got_bytes: picture.len(),
            got_crc,
        });
    }
    Ok((picture, foreign.len()))
}

/// CRC-32 of IEEE 802.3, as zlib computes it.
pub fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    !crc
}

/// Decodes standard base64 lines with `=` padding.
pub fn decode_base64(lines: &[String]) -> Result<Vec<u8>, CaptureError> {
    let mut out = Vec::new();
    let mut acc: u32 = 0;
    let mut bits = 0;
    for (index, line) in lines.iter().enumerate() {
        for byte in line.bytes() {
            let value = match byte {
                b'A'..=b'Z' => byte - b'A',
                b'a'..=b'z' => byte - b'a' + 26,
                b'0'..=b'9' => byte - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                b'=' => continue,
                _ => return Err(CaptureError::NotBase64 { line: index + 1 }),
            };
            acc = (acc << 6) | u32::from(value);
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push(((acc >> bits) & 0xff) as u8);
            }
        }
    }
    Ok(out)
}

/// The UEFI flash images next to the QEMU of `qemu_binary`: QEMU installs
/// them in `<prefix>/share/qemu`. Debian and Fedora put them there too.
pub fn uefi_candidates(qemu_binary: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut dirs = Vec::new();
    if let Some(prefix) = qemu_binary.parent().and_then(Path::parent) {
        dirs.push(prefix.join("share").join("qemu"));
    }
    dirs.push(PathBuf::from("/usr/share/qemu"));
    dirs.push(PathBuf::from("/usr/local/share/qemu"));
    dirs.into_iter()
        .map(|d| (d.join("edk2-x86_64-code.fd"), d.join("edk2-i386-vars.fd")))
        .collect()
}

/// `cargo xtask os boot-check`.
pub fn run(args: &[&str]) -> Result<ExitCode, OsError> {
    let args = BootCheckArgs::parse(args, Arch::default_for(std::env::consts::ARCH))?;
    let repo = Repo::discover()?;
    let cache = Cache::from_env()?;
    let images = match (&args.images, std::env::var_os(host::IMAGES_ENV)) {
        (Some(dir), _) => dir.clone(),
        (None, Some(dir)) if !dir.is_empty() => PathBuf::from(dir),
        _ => cache.images(args.arch),
    };
    let qemu_path = host::require_tool(
        args.arch.qemu_binary(),
        "install QEMU (macOS: brew install qemu; Debian: apt install qemu-system)",
    )?;
    let qemu_path = std::fs::canonicalize(&qemu_path).unwrap_or(qemu_path);
    let out_dir = repo.root.join("target").join("os").join("boot-check");
    let label = match args.arch {
        Arch::X86_64 => format!("{}-{}", args.arch.name(), args.firmware.name()),
        Arch::Aarch64 => args.arch.name().to_owned(),
    };
    let boot = match args.arch {
        Arch::X86_64 => {
            let image = images.join(X86_64_DISK);
            require_file(&image, args.arch)?;
            let image = disk_with_share_room(&image, &out_dir)?;
            let firmware = match args.firmware {
                FirmwareKind::Bios => Firmware::Bios,
                FirmwareKind::Uefi => uefi_firmware(&qemu_path, &out_dir)?,
            };
            Boot::UsbDisk {
                image,
                firmware,
                keep_writes: false,
            }
        }
        Arch::Aarch64 => {
            for file in [args.arch.kernel_image(), qemu::ROOTFS] {
                require_file(&images.join(file), args.arch)?;
            }
            Boot::Kernel
        }
    };
    let accel = Accel::choose(
        args.arch,
        std::env::consts::OS,
        std::env::consts::ARCH,
        host::kvm_available(),
    );
    if accel == Accel::Tcg {
        eprintln!(
            "xtask: no hardware acceleration for an {} guest on this host; QEMU emulates \
             the CPU, and the boot time is an emulated time",
            args.arch.name()
        );
    }

    let _lock = MachineLock::take(&cache.qemu_lock(), "QEMU guest")?;
    let run_dir = repo.root.join("target").join("qemu");
    super::remove_stale_scripts(&run_dir);
    let script = RunScript::write(&run_dir, &guest_script(args.timeout_secs, args.arch))?;
    let nonce = transcript::new_nonce();
    let plan = QemuPlan {
        arch: args.arch,
        accel,
        images,
        boot,
        job: Some(GuestJob {
            entry: qemu::CHECK_ENTRY,
            script: script.path.clone(),
            nonce: nonce.clone(),
            timeout_secs: args.timeout_secs,
        }),
        share: None,
        ssh_port: None,
        nic: false,
    };
    let policy = LoadPolicy::from_env().map_err(|e| OsError::Usage(e.to_string()))?;
    let mut cmd = super::under_load_policy(&policy, args.arch.qemu_binary());
    cmd.args(plan.args());
    let stop = super::guest::StopFlag::register()?;
    let log = out_dir.join(format!("{label}-console.log"));
    let deadline = Duration::from_secs(args.timeout_secs) + qemu::HOST_MARGIN;
    let mut output = TimedLines::new();
    let code = super::guest::run(&mut cmd, &plan, &nonce, deadline, &log, &stop, &mut output)?;
    drop(script);

    let lines: Vec<String> = output.lines.iter().map(|(_, l)| l.clone()).collect();
    let host_time = |prefix: &str| {
        output
            .lines
            .iter()
            .find(|(_, l)| l.contains(prefix))
            .map(|(at, _)| *at)
    };
    let first_frame_host = host_time(FIRST_FRAME_LINE);
    let screen_host = host_time(SCREEN_LINE);
    for line in lines.iter().filter(|l| !is_picture_line(l)) {
        println!("{line}");
    }
    let parsed = parse_output(&lines).map_err(|e| OsError::Usage(format!("boot-check: {e}")))?;
    if parsed.foreign_lines > 0 {
        println!(
            "boot-check: {} foreign lines inside the picture were skipped; its size and CRC-32 match",
            parsed.foreign_lines
        );
    }
    let verdict = judge(&repo.root, &out_dir, &label, &parsed, args.bless)?;
    let report = Report {
        label: &label,
        accel,
        first_frame_host,
        screen_host,
        parsed: &parsed,
        verdict: &verdict,
        code,
    };
    let text = report.text();
    super::write_file(&out_dir.join(format!("{label}.txt")), &text)?;
    print!("{text}");
    Ok(super::exit_code(code == 0 && verdict.passed()))
}

/// The outcome of the picture comparison.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The guest printed no picture.
    NoPicture,
    /// The picture is not a valid PPM file.
    BadPicture(String),
    /// No golden image exists yet.
    NoGolden,
    /// The picture equals the golden image outside the version area.
    Same {
        /// The size of the picture.
        width: u32,
        /// The size of the picture.
        height: u32,
    },
    /// The picture differs, with the summary of the difference.
    Differs(String),
    /// `--bless` wrote the picture as the golden image.
    Blessed,
}

impl Verdict {
    /// Whether the gate passes.
    pub fn passed(&self) -> bool {
        matches!(self, Self::Same { .. })
    }

    fn summary(&self) -> String {
        match self {
            Self::NoPicture => "no picture".to_owned(),
            Self::BadPicture(e) => format!("the picture is not a PPM file: {e}"),
            Self::NoGolden => {
                format!("no golden image at {GOLDEN}; look at the picture, then run with --bless")
            }
            Self::Same { width, height } => {
                format!(
                    "the writeback picture ({width}x{height}) equals the golden image outside the version in the title"
                )
            }
            Self::Differs(diff) => {
                format!("the writeback picture differs from the golden image: {diff}")
            }
            Self::Blessed => format!(
                "the picture is now the golden image {GOLDEN}; read it before you commit it"
            ),
        }
    }
}

fn judge(
    root: &Path,
    out_dir: &Path,
    label: &str,
    parsed: &CheckOutput,
    bless: bool,
) -> Result<Verdict, OsError> {
    let Some(bytes) = &parsed.picture else {
        return Ok(Verdict::NoPicture);
    };
    let actual = match Image::from_ppm(bytes) {
        Ok(image) => image,
        Err(e) => return Ok(Verdict::BadPicture(e.to_string())),
    };
    let ppm = out_dir.join(format!("{label}.ppm"));
    write_bytes(&ppm, bytes)?;
    let png = neptron_ui::png::encode(actual.width(), actual.height(), actual.rgb())?;
    write_bytes(&out_dir.join(format!("{label}.png")), &png)?;
    eprintln!("xtask: the picture is in {}", ppm.display());
    let golden = root.join(GOLDEN);
    if bless {
        write_bytes(&golden, &actual.to_ppm())?;
        return Ok(Verdict::Blessed);
    }
    let expected = match std::fs::read(&golden) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Verdict::NoGolden),
        Err(source) => {
            return Err(OsError::Io {
                path: golden,
                source,
            });
        }
    };
    let expected = Image::from_ppm(&expected)
        .map_err(|e| OsError::Usage(format!("{}: {e}", golden.display())))?;
    let (expected, actual) = without_version(&expected, &actual)?;
    Ok(match expected.diff(&actual) {
        None => Verdict::Same {
            width: actual.width(),
            height: actual.height(),
        },
        Some(diff) => {
            let base = out_dir.join(label);
            crate::ui::write_report_images(&base, &expected, &actual)
                .map_err(|e| OsError::Usage(e.to_string()))?;
            Verdict::Differs(diff.to_string())
        }
    })
}

/// Both pictures with the [`version_area`] filled black, when they have the
/// same size and that size is an integer multiple of the canvas; else the
/// pictures as they are, which then differ in size.
fn without_version(expected: &Image, actual: &Image) -> Result<(Image, Image), OsError> {
    let (width, height) = (expected.width(), expected.height());
    let same_size = (width, height) == (actual.width(), actual.height());
    let area = if same_size {
        picture_area(version_area(), GUEST_FORM.size(), width, height)
    } else {
        None
    };
    match area {
        Some(area) => Ok((blacked(expected, area)?, blacked(actual, area)?)),
        None => Ok((expected.clone(), actual.clone())),
    }
}

/// `image` with `area` filled black.
fn blacked(image: &Image, area: Rect) -> Result<Image, OsError> {
    let width = image.width();
    let mut rgb = image.rgb().to_vec();
    let x0 = u32::try_from(area.x).unwrap_or(0).min(width);
    let x1 = x0.saturating_add(area.w).min(width);
    let y0 = u32::try_from(area.y).unwrap_or(0).min(image.height());
    let y1 = y0.saturating_add(area.h).min(image.height());
    for y in y0..y1 {
        let row = (y as usize) * (width as usize) * 3;
        let span = row + (x0 as usize) * 3..row + (x1 as usize) * 3;
        rgb[span].fill(0);
    }
    let mut ppm = format!("P6\n{width} {}\n255\n", image.height()).into_bytes();
    ppm.extend_from_slice(&rgb);
    Image::from_ppm(&ppm).map_err(|e| OsError::Usage(format!("the masked picture: {e}")))
}

struct Report<'a> {
    label: &'a str,
    accel: Accel,
    first_frame_host: Option<Duration>,
    screen_host: Option<Duration>,
    parsed: &'a CheckOutput,
    verdict: &'a Verdict,
    code: i32,
}

impl Report<'_> {
    fn text(&self) -> String {
        let ms = |d: Option<u64>| d.map_or_else(|| "unknown".to_owned(), format_secs);
        let host =
            |d: Option<Duration>| ms(d.map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX)));
        let mut text = String::new();
        let kind = match self.accel {
            Accel::Tcg => "emulated CPU: emulated times, not hardware times",
            Accel::Hvf | Accel::Kvm => {
                "virtual machine: times of a virtual machine, not hardware times"
            }
        };
        text.push_str(&format!(
            "boot-check {}: QEMU {} ({kind})\n",
            self.label,
            self.accel.name()
        ));
        text.push_str(&format!(
            "  first frame of the frontend: {} after QEMU start, guest uptime {}\n",
            host(self.first_frame_host),
            ms(self.parsed.first_frame_uptime_ms)
        ));
        text.push_str(&format!(
            "  game list on screen: {} after QEMU start, guest uptime {}\n",
            host(self.screen_host),
            ms(self.parsed.screen_uptime_ms)
        ));
        if let Some(mode) = &self.parsed.mode {
            text.push_str(&format!("  mode: {mode}\n"));
        }
        text.push_str(&format!("  picture: {}\n", self.verdict.summary()));
        text.push_str(&format!("  guest script exit code: {}\n", self.code));
        let result = if self.code == 0 && self.verdict.passed() {
            "PASS"
        } else {
            "FAIL"
        };
        text.push_str(&format!("boot-check {}: {result}\n", self.label));
        text
    }
}

fn format_secs(ms: u64) -> String {
    format!("{}.{:03} s", ms / 1000, ms % 1000)
}

fn is_picture_line(line: &str) -> bool {
    !line.is_empty()
        && !line.contains(' ')
        && line
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=')
}

fn require_file(path: &Path, arch: Arch) -> Result<(), OsError> {
    if path.is_file() {
        Ok(())
    } else {
        Err(OsError::NoImage {
            missing: path.to_path_buf(),
            arch: arch.name(),
            kernel: arch.kernel_image(),
        })
    }
}

fn uefi_firmware(qemu_binary: &Path, out_dir: &Path) -> Result<Firmware, OsError> {
    let candidates = uefi_candidates(qemu_binary);
    let Some((code, vars)) = candidates
        .iter()
        .find(|(code, vars)| code.is_file() && vars.is_file())
    else {
        return Err(OsError::ToolMissing {
            tool: "edk2-x86_64-code.fd".to_owned(),
            hint: "install the UEFI firmware of QEMU (it comes with QEMU on macOS; Debian: apt install qemu-efi or ovmf)",
        });
    };
    // QEMU opens the variable store for writing, also under -snapshot; a
    // copy keeps the installed file unchanged.
    let copy = out_dir.join("uefi-vars.fd");
    std::fs::create_dir_all(out_dir).map_err(|source| OsError::Io {
        path: out_dir.to_path_buf(),
        source,
    })?;
    std::fs::copy(vars, &copy).map_err(|source| OsError::Io {
        path: copy.clone(),
        source,
    })?;
    Ok(Firmware::Uefi {
        code: code.clone(),
        vars: copy,
    })
}

fn write_bytes(path: &Path, bytes: &[u8]) -> Result<(), OsError> {
    let io_err = |source| OsError::Io {
        path: path.to_path_buf(),
        source,
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io_err)?;
    }
    std::fs::write(path, bytes).map_err(io_err)
}

/// The output lines of the guest script, each with the time since this
/// value was made.
struct TimedLines {
    start: Instant,
    partial: Vec<u8>,
    lines: Vec<(Duration, String)>,
}

impl TimedLines {
    fn new() -> Self {
        Self {
            start: Instant::now(),
            partial: Vec::new(),
            lines: Vec::new(),
        }
    }
}

impl Write for TimedLines {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        for &byte in buf {
            if byte == b'\n' {
                let line = String::from_utf8_lossy(&self.partial).into_owned();
                self.lines.push((self.start.elapsed(), line));
                self.partial.clear();
            } else {
                self.partial.push(byte);
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Five minutes of emulated x86-64 boot under TCG, with room to spare.
const DEFAULT_TIMEOUT_SECS: u64 = 900;
/// The capture tool reports a missing screen this long before the guest
/// deadline.
const GUEST_MARGIN_SECS: u64 = 30;
/// The library scan and the first frames settle before the capture.
const SETTLE_MS: u64 = 3000;
/// The RAM folder of the frontend and the temp folder of the launcher in
/// the guest.
const RUN_DIR: &str = "/run/neptron";
/// The control socket of the frontend in the guest. The check calls
/// `neptronctl` only once it exists: the check starts with the launcher,
/// before the frontend.
const CONTROL_SOCKET: &str = "/run/neptron/control.sock";
/// The storage status that `S06neptron-storage` writes in the guest.
const STORAGE_STATUS: &str = "/run/neptron/storage.toml";
/// The CPU folder in sysfs; each CPU with a cpufreq driver has
/// `cpu<N>/cpufreq/scaling_governor` under it.
const CPU_SYSFS: &str = "/sys/devices/system/cpu";
/// The value that `usbcore.old_scheme_first=1` on the kernel command line
/// gives. Only the x86-64 check reads it: that guest boots the command line
/// of the image through GRUB, and the aarch64 guest gets the command line of
/// QEMU.
const USB_OLD_SCHEME_FIRST: &str = "/sys/module/usbcore/parameters/old_scheme_first";
/// The kernel command line of the guest. Only the x86-64 check reads it
/// for `mitigations=off`: only the x86-64 lines carry the word, and the
/// aarch64 guest gets the line of QEMU, which has none.
const KERNEL_CMDLINE: &str = "/proc/cmdline";
/// The calls of `neptronctl ui tree` the check makes, at most, until a
/// dismissed notice is gone. The protocol answers between two frames, so
/// this is at least as many frames: two seconds at 60 Hz.
const DISMISS_POLLS: u32 = 120;

/// What `S06neptron-storage` mounts at `/state` and `/share` in the guest
/// of the check: `partition` or `ram`. The x86-64 check boots a copy of
/// the disk image with free space after the state partition, so the first
/// boot makes and formats the share partition as on a real stick, and no
/// storage notice shows. The aarch64 test image boots its root file system
/// alone, with no state or share partition, so two RAM folders, and the
/// check dismisses their notices; that image has the `control` feature for
/// it. A real PC with a RAM folder shows the same notice, which the player
/// must see.
pub fn expected_storage(arch: Arch) -> [&'static str; 2] {
    match arch {
        Arch::X86_64 => ["partition", "partition"],
        Arch::Aarch64 => ["ram", "ram"],
    }
}

/// The notice of saves that stay in the internal folder, as
/// `apps/neptron/src/share_saves.rs` writes it (`INSIDE_NOTICE`).
const SAVES_INSIDE_NOTICE: &str = "Saves are kept inside the machine until the share works.";

/// The notices that the frontend shows over the game list for the storage
/// `[state, share]` of [`expected_storage`], in the order it queues them:
/// a part of the text of each, and its name for the log. A share in RAM
/// does not take the saves, so the notice of the saves comes first, then
/// the notice of each RAM folder.
fn expected_notices(storage: [&str; 2]) -> Vec<(&'static str, &'static str)> {
    let [state, share] = storage;
    let mut notices = Vec::new();
    if share == "ram" {
        notices.push((SAVES_INSIDE_NOTICE, "saves"));
    }
    if state == "ram" {
        notices.push(("The state partition is not in use", "/state"));
    }
    if share == "ram" {
        notices.push(("The share partition is not in use", "/share"));
    }
    notices
}

/// The free space the x86-64 check adds after the disk image, in bytes:
/// more than the 64 MiB that the storage script needs for a share
/// partition, and small enough to format quickly under an emulated CPU.
const SHARE_ROOM_BYTES: u64 = 128 * 1024 * 1024;

/// A copy of the disk `image` in `out_dir`, with [`SHARE_ROOM_BYTES`] of
/// zeros after its end. The copy is a clone on APFS; the image stays as it
/// is. Returns the path of the copy.
pub(super) fn disk_with_share_room(image: &Path, out_dir: &Path) -> Result<PathBuf, OsError> {
    let io = |path: &Path| {
        let path = path.to_owned();
        move |source| OsError::Io { path, source }
    };
    std::fs::create_dir_all(out_dir).map_err(io(out_dir))?;
    let copy = out_dir.join("disk.img");
    std::fs::copy(image, &copy).map_err(io(&copy))?;
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(&copy)
        .map_err(io(&copy))?;
    let len = file.metadata().map_err(io(&copy))?.len();
    file.set_len(len + SHARE_ROOM_BYTES).map_err(io(&copy))?;
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_bios_and_a_long_deadline() {
        let a = BootCheckArgs::parse(&[], Arch::X86_64).unwrap();
        assert_eq!(a.arch, Arch::X86_64);
        assert_eq!(a.firmware, FirmwareKind::Bios);
        assert_eq!(a.timeout_secs, 900);
        assert!(!a.bless);
        assert_eq!(a.images, None);
    }

    #[test]
    fn flags_parse() {
        let a = BootCheckArgs::parse(
            &[
                "--arch",
                "x86_64",
                "--firmware",
                "uefi",
                "--timeout",
                "60",
                "--images",
                "/i",
                "--bless",
            ],
            Arch::Aarch64,
        )
        .unwrap();
        assert_eq!(a.firmware, FirmwareKind::Uefi);
        assert_eq!(a.timeout_secs, 60);
        assert_eq!(a.images, Some(PathBuf::from("/i")));
        assert!(a.bless);
    }

    #[test]
    fn bad_arguments_are_rejected() {
        for bad in [
            &["--firmware", "coreboot"][..],
            &["--timeout", "0"],
            &["--timeout"],
            &["--bogus", "x"],
            &["--arch", "aarch64", "--firmware", "uefi"],
        ] {
            assert!(BootCheckArgs::parse(bad, Arch::X86_64).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_guest_script_waits_for_the_game_list_inside_the_deadline() {
        let script = guest_script(900, Arch::X86_64);
        assert!(
            script.starts_with("deadline=$(($(date +%s) + 870))\n"),
            "{script}"
        );
        assert!(
            script.contains(
                "neptron-capture --screen home --timeout-ms \"$(left_ms)\" --settle-ms 3000 && resumed && exit 0\n"
            ),
            "{script}"
        );
        assert!(script.contains("neptronctl $command"), "{script}");
        assert!(script.ends_with("exit 1\n"), "{script}");
        assert!(guest_script(10, Arch::X86_64).starts_with("deadline=$(($(date +%s) + 1))\n"));
    }

    /// The check looks for the notices by their text, so the text must be
    /// the one the frontend shows.
    #[test]
    fn the_expected_notices_are_texts_of_the_frontend() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../apps/neptron/src");
        let frontend: String = ["share_saves.rs", "storage.rs"]
            .iter()
            .map(|file| std::fs::read_to_string(src.join(file)).unwrap())
            .collect();
        let notices = expected_notices(["ram", "ram"]);
        assert_eq!(notices.len(), 3, "{notices:?}");
        for (text, _) in notices {
            assert!(frontend.contains(text), "{text}");
        }
        assert!(expected_notices(["partition", "partition"]).is_empty());
    }

    /// The check states the storage of its disk, and dismisses the notice
    /// of each RAM folder before it waits for the picture of the golden.
    /// Every wait takes the time left of one deadline.
    #[test]
    fn the_guest_script_states_the_storage_it_expects() {
        let x86 = guest_script(900, Arch::X86_64);
        let checks = "ready && heartbeat /run/neptron && storage state partition && storage share partition && network_share && machine_name && share_limits /proc/net/if_inet6 && ram_sizes /proc/mounts /run && governor /sys/devices/system/cpu && usb_scheme /sys/module/usbcore/parameters/old_scheme_first && mitigations /proc/cmdline && neptron-capture";
        assert!(x86.contains(checks), "{x86}");
        assert!(!x86.contains("&& dismiss "), "no notice to dismiss: {x86}");
        assert!(!x86.contains("&& controlled "), "no input needed: {x86}");
        let arm = guest_script(900, Arch::Aarch64);
        let checks = "ready && heartbeat /run/neptron && storage state ram && storage share ram && network_share && machine_name && share_limits /proc/net/if_inet6 && ram_sizes /proc/mounts /run /share && governor /sys/devices/system/cpu && controlled && dismiss \"Saves are kept inside the machine until the share works.\" saves && dismiss \"The state partition is not in use\" /state && dismiss \"The share partition is not in use\" /share && neptron-capture";
        assert!(arm.contains(checks), "{arm}");
        assert!(arm.contains("this server does not serve"), "{arm}");
        assert!(!arm.contains("&& usb_scheme "), "{arm}");
        assert!(!arm.contains("&& mitigations "), "{arm}");
        for script in [&x86, &arm] {
            assert!(script.contains("/run/neptron/storage.toml"), "{script}");
            assert!(script.contains("--within-ms \"$(left_ms)\""), "{script}");
            assert!(!script.contains("870000"), "no wait of its own: {script}");
            let share = script
                .split("network_share() {")
                .nth(1)
                .and_then(|rest| rest.split("\n}").next())
                .expect("the network share function");
            for part in [
                "/proc/net/tcp /proc/net/tcp6",
                "$2 ~ /:01BD$/ && $4 == \"0A\"",
                "pidof mdnsd",
                "in_time",
                "was the image built before the network share? rebuild it",
            ] {
                assert!(share.contains(part), "{part}: {share}");
            }
            let name = script
                .split("machine_name() {")
                .nth(1)
                .and_then(|rest| rest.split("\n}").next())
                .expect("the machine name function");
            for part in [
                "/run/neptron/name.toml",
                "\"$(hostname)\" != \"$name\"",
                "/etc/machine-id",
                "pidof wsdd2",
                "in_time",
            ] {
                assert!(name.contains(part), "{part}: {name}");
            }
            let limits = script
                .split("share_limits() {")
                .nth(1)
                .and_then(|rest| rest.split("\n}").next())
                .expect("the share limits function");
            for part in [
                "if [ -e \"$1\" ]; then",
                "iptables-legacy -S neptron-lan 2>/dev/null | grep -qx -e '-A neptron-lan -j DROP' && return 0",
                "return 1",
            ] {
                assert!(limits.contains(part), "{part}: {limits}");
            }
            assert!(script.contains("~ /,size=/"), "{script}");
        }
    }

    /// Runs the shell function `name` of the guest script with `args`, with
    /// `iptables-legacy` on the PATH printing `rules`, in the folder `dir`.
    fn run_guest_function(dir: &Path, name: &str, args: &[&str], rules: &str) -> (bool, String) {
        let script = guest_script(900, Arch::X86_64);
        let body = script
            .split(&format!("{name}() {{"))
            .nth(1)
            .and_then(|rest| rest.split("\n}").next())
            .expect("the function");
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        crate::os::fake_command::install(
            &bin.join("iptables-legacy"),
            &format!("#!/bin/sh\nprintf '%s' '{rules}'\n"),
        );
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
        let out = std::process::Command::new("sh")
            .arg("-c")
            .arg(format!("{name}() {{{body}\n}}\n{name} \"$@\""))
            .arg("sh")
            .args(args)
            .env("PATH", path)
            .output()
            .unwrap();
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
        )
    }

    /// The boot check fails an image with IPv6 or with no filter on the
    /// share, and a `/run` or RAM share with no size.
    #[test]
    fn the_guest_script_checks_the_limits_of_the_share() {
        let dir = std::env::temp_dir().join(format!("xtask-boot-limits-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let inet6 = dir.join("if_inet6");
        let inet6_arg = inet6.to_str().unwrap();
        let loaded =
            "-N neptron-lan\n-A neptron-lan -s 127.0.0.0/8 -j ACCEPT\n-A neptron-lan -j DROP\n";
        let (ok, out) = run_guest_function(&dir, "share_limits", &[inet6_arg], loaded);
        assert!(ok, "{out}");
        let (ok, out) = run_guest_function(&dir, "share_limits", &[inet6_arg], "");
        assert!(!ok);
        assert!(
            out.contains("packet filter of the network share is not loaded"),
            "{out}"
        );
        let (ok, out) = run_guest_function(
            &dir,
            "share_limits",
            &[inet6_arg],
            "-N neptron-lan\n-A neptron-lan -s 127.0.0.0/8 -j ACCEPT\n",
        );
        assert!(!ok, "a chain with no DROP: {out}");
        std::fs::write(&inet6, "fe80000000000000\n").unwrap();
        let (ok, out) = run_guest_function(&dir, "share_limits", &[inet6_arg], loaded);
        assert!(!ok);
        assert!(out.contains("the kernel has IPv6"), "{out}");

        let mounts = dir.join("mounts");
        let mounts_arg = mounts.to_str().unwrap();
        let sized = "tmpfs /run tmpfs rw,nosuid,nodev,size=8192k,mode=755 0 0\n\
                     share /share tmpfs rw,nosuid,nodev,noexec,size=65536k,mode=755,uid=65534,gid=65534 0 0\n";
        std::fs::write(&mounts, sized).unwrap();
        let (ok, out) = run_guest_function(&dir, "ram_sizes", &[mounts_arg, "/run", "/share"], "");
        assert!(ok, "{out}");
        for (name, text, point) in [
            (
                "run",
                "tmpfs /run tmpfs rw,nosuid,nodev,mode=755 0 0\n",
                "/run",
            ),
            (
                "share",
                "tmpfs /run tmpfs rw,size=8192k 0 0\nshare /share tmpfs rw,mode=755 0 0\n",
                "/share",
            ),
            ("missing", "tmpfs /run tmpfs rw,size=8192k 0 0\n", "/share"),
            (
                "notmpfs",
                "tmpfs /run tmpfs rw,size=8192k 0 0\n/dev/sda4 /share exfat rw,size=1 0 0\n",
                "/share",
            ),
        ] {
            std::fs::write(&mounts, text).unwrap();
            let (ok, out) =
                run_guest_function(&dir, "ram_sizes", &[mounts_arg, "/run", "/share"], "");
            assert!(!ok, "{name}");
            assert!(
                out.contains(&format!("{point} is not a tmpfs with a size")),
                "{name}: {out}"
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The script calls `neptronctl` only after the control socket and the
    /// storage status are there: it starts with the launcher, before the
    /// frontend.
    #[test]
    fn the_guest_script_waits_for_the_socket_before_any_call() {
        for arch in [Arch::X86_64, Arch::Aarch64] {
            let script = guest_script(900, arch);
            let main = script
                .lines()
                .find(|l| l.starts_with("ready && "))
                .expect("the steps line");
            assert!(
                main.starts_with("ready && heartbeat /run/neptron && storage "),
                "{main}"
            );
            let ready = script
                .split("ready() {")
                .nth(1)
                .and_then(|rest| rest.split("\n}").next())
                .expect("the ready function");
            assert!(
                ready.contains("[ ! -S /run/neptron/control.sock ]"),
                "{ready}"
            );
            assert!(
                ready.contains("[ ! -r /run/neptron/storage.toml ]"),
                "{ready}"
            );
            assert!(
                ready.contains("in_time"),
                "bounded by the deadline: {ready}"
            );
            assert!(!ready.contains("neptronctl"), "{ready}");
        }
    }

    /// Runs the `governor` function of the guest script on a fake CPU
    /// folder with one entry for each CPU: its governor, or none for a CPU
    /// with no cpufreq driver.
    fn governor(name: &str, cpus: &[Option<&str>]) -> std::process::Output {
        let script = guest_script(900, Arch::X86_64);
        let function = script
            .split("\ngovernor() {")
            .nth(1)
            .and_then(|rest| rest.split("\n}").next())
            .expect("the governor function");
        let dir =
            std::env::temp_dir().join(format!("xtask-governor-{name}-{}", std::process::id()));
        for (n, governor) in cpus.iter().enumerate() {
            let cpu = dir.join(format!("cpu{n}"));
            std::fs::create_dir_all(&cpu).unwrap();
            if let Some(governor) = governor {
                std::fs::create_dir_all(cpu.join("cpufreq")).unwrap();
                std::fs::write(
                    cpu.join("cpufreq/scaling_governor"),
                    format!("{governor}\n"),
                )
                .unwrap();
            }
        }
        std::fs::create_dir_all(dir.join("cpufreq")).unwrap();
        let out = std::process::Command::new("sh")
            .arg("-c")
            .arg(format!("governor() {{{function}\n}}\ngovernor \"$1\""))
            .arg("sh")
            .arg(&dir)
            .output()
            .unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        out
    }

    /// A guest with no cpufreq driver passes; a machine with one passes
    /// only when every CPU runs the `performance` governor.
    #[test]
    fn the_guest_script_checks_the_governor_only_where_a_driver_exists() {
        for (name, cpus) in [
            ("none", &[][..]),
            ("nodriver", &[None, None][..]),
            (
                "performance",
                &[Some("performance"), Some("performance")][..],
            ),
        ] {
            let out = governor(name, cpus);
            assert!(out.status.success(), "{name}: {out:?}");
            assert!(out.stdout.is_empty(), "{name}: {out:?}");
        }
        let out = governor("powersave", &[Some("performance"), Some("powersave")]);
        assert!(!out.status.success(), "{out:?}");
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(
            text.contains("cpu1/cpufreq/scaling_governor is powersave, not performance"),
            "{text}"
        );
        let out = governor("schedutil", &[Some("schedutil")]);
        assert!(!out.status.success(), "{out:?}");
    }

    /// Runs the `heartbeat` function of the guest script on a folder that
    /// holds `file`: a socket when `socket` is true, else a plain file.
    fn heartbeat(name: &str, file: Option<(&str, bool)>) -> std::process::Output {
        let script = guest_script(900, Arch::Aarch64);
        let function = script
            .split("\nheartbeat() {")
            .nth(1)
            .and_then(|rest| rest.split("\n}").next())
            .expect("the heartbeat function");
        // A socket path has at most 104 bytes on macOS, and the temp
        // folder of macOS is long.
        let dir = PathBuf::from("/tmp").join(format!("xtask-hb-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Bound only for the run of the script; it closes at the end of
        // the function.
        let _socket = file.map(|(file, socket)| {
            let path = dir.join(file);
            if socket {
                Some(std::os::unix::net::UnixDatagram::bind(&path).unwrap())
            } else {
                std::fs::write(&path, b"").unwrap();
                None
            }
        });
        let out = std::process::Command::new("sh")
            .arg("-c")
            .arg(format!("heartbeat() {{{function}\n}}\nheartbeat \"$1\""))
            .arg("sh")
            .arg(&dir)
            .output()
            .unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        out
    }

    /// The check passes only when the launcher bound its socket in the
    /// folder that the launch script gives it.
    #[test]
    fn the_guest_script_finds_the_heartbeat_socket_of_the_launcher() {
        let out = heartbeat("socket", Some(("neptron-launch-123.heartbeat", true)));
        assert!(out.status.success(), "{out:?}");
        assert!(out.stdout.is_empty(), "{out:?}");
        for (name, file) in [
            ("empty", None),
            ("plain", Some(("neptron-launch-123.heartbeat", false))),
            ("other", Some(("control.sock", true))),
        ] {
            let out = heartbeat(name, file);
            assert!(!out.status.success(), "{name}: {out:?}");
            let text = String::from_utf8_lossy(&out.stdout).into_owned();
            assert!(
                text.contains("no heartbeat socket of the launcher"),
                "{name}: {text}"
            );
        }
    }

    /// Runs the `usb_scheme` function of the guest script on a fake
    /// parameter file with `value`, or on a missing file for `None`.
    fn usb_scheme(name: &str, value: Option<&str>) -> std::process::Output {
        let script = guest_script(900, Arch::X86_64);
        let function = script
            .split("\nusb_scheme() {")
            .nth(1)
            .and_then(|rest| rest.split("\n}").next())
            .expect("the usb_scheme function");
        let dir =
            std::env::temp_dir().join(format!("xtask-usb-scheme-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("old_scheme_first");
        if let Some(value) = value {
            std::fs::write(&file, format!("{value}\n")).unwrap();
        }
        let out = std::process::Command::new("sh")
            .arg("-c")
            .arg(format!("usb_scheme() {{{function}\n}}\nusb_scheme \"$1\""))
            .arg("sh")
            .arg(&file)
            .output()
            .unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        out
    }

    /// The x86-64 guest passes only when the USB core enumerates with the
    /// old scheme first; a missing parameter file fails too, because the PC
    /// kernel has USB built in.
    #[test]
    fn the_guest_script_checks_the_usb_enumeration_scheme() {
        let out = usb_scheme("on", Some("Y"));
        assert!(out.status.success(), "{out:?}");
        assert!(out.stdout.is_empty(), "{out:?}");
        for (name, value, shown) in [("off", Some("N"), "'N'"), ("missing", None, "'missing'")] {
            let out = usb_scheme(name, value);
            assert!(!out.status.success(), "{name}: {out:?}");
            let text = String::from_utf8_lossy(&out.stdout).into_owned();
            assert!(
                text.contains(&format!("old_scheme_first is {shown}, not Y")),
                "{name}: {text}"
            );
            assert!(
                text.contains("usbcore.old_scheme_first=1"),
                "{name}: {text}"
            );
        }
    }

    /// Runs the `mitigations` function of the guest script on a fake
    /// `/proc/cmdline` with `line`, or on a missing file for `None`.
    fn mitigations(name: &str, line: Option<&str>) -> std::process::Output {
        let script = guest_script(900, Arch::X86_64);
        let function = script
            .split("\nmitigations() {")
            .nth(1)
            .and_then(|rest| rest.split("\n}").next())
            .expect("the mitigations function");
        let dir =
            std::env::temp_dir().join(format!("xtask-mitigations-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("cmdline");
        if let Some(line) = line {
            std::fs::write(&file, format!("{line}\n")).unwrap();
        }
        let out = std::process::Command::new("sh")
            .arg("-c")
            .arg(format!(
                "mitigations() {{{function}\n}}\nmitigations \"$1\""
            ))
            .arg("sh")
            .arg(&file)
            .output()
            .unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        out
    }

    /// The x86-64 guest passes only when the kernel started with the word
    /// `mitigations=off`; a near word or a missing file fails.
    #[test]
    fn the_guest_script_checks_that_the_mitigations_are_off() {
        let out = mitigations("on", Some("ro quiet mitigations=off panic=10"));
        assert!(out.status.success(), "{out:?}");
        assert!(out.stdout.is_empty(), "{out:?}");
        let out = mitigations("last", Some("ro quiet mitigations=off"));
        assert!(out.status.success(), "{out:?}");
        for (name, line) in [
            ("absent", Some("ro quiet panic=10")),
            ("auto", Some("ro mitigations=auto")),
            ("near", Some("ro xmitigations=off")),
            ("missing", None),
        ] {
            let out = mitigations(name, line);
            assert!(!out.status.success(), "{name}: {out:?}");
            let text = String::from_utf8_lossy(&out.stdout).into_owned();
            assert!(text.contains("with no mitigations=off"), "{name}: {text}");
            assert!(text.contains("/cmdline is '"), "{name}: {text}");
        }
    }

    #[test]
    fn base64_decodes_with_and_without_padding() {
        let lines = |s: &[&str]| s.iter().map(|l| (*l).to_owned()).collect::<Vec<_>>();
        assert_eq!(decode_base64(&lines(&["TWFu"])).unwrap(), b"Man");
        assert_eq!(decode_base64(&lines(&["TWE="])).unwrap(), b"Ma");
        assert_eq!(decode_base64(&lines(&["TQ=="])).unwrap(), b"M");
        assert_eq!(
            decode_base64(&lines(&["UDYKMSAx", "CjI1NQr/AAA="])).unwrap(),
            b"P6\n1 1\n255\n\xff\0\0"
        );
        assert_eq!(
            decode_base64(&lines(&["TWFu", "T!=="])),
            Err(CaptureError::NotBase64 { line: 2 })
        );
    }

    fn strings(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|l| (*l).to_owned()).collect()
    }

    #[test]
    fn the_output_gives_the_uptime_the_mode_and_the_picture() {
        let out = parse_output(&strings(&[
            "neptron: some log line",
            "ALSA lib pcm.c:8787:(snd_pcm_recover) [error.pcm] frame 1 uptime 9.87",
            "screen home uptime 12.34",
            "mode 320x240 clock 6700 kHz",
            "NEPTRON-CAPTURE-BEGIN 1 1",
            "UDYKMSAx",
            "CjI1NQr/AAA=",
            "NEPTRON-CAPTURE-END",
        ]))
        .unwrap();
        assert_eq!(out.first_frame_uptime_ms, Some(9_870));
        assert_eq!(out.screen_uptime_ms, Some(12_340));
        assert_eq!(out.mode.as_deref(), Some("320x240 clock 6700 kHz"));
        let picture = out.picture.unwrap();
        let image = Image::from_ppm(&picture).unwrap();
        assert_eq!((image.width(), image.height()), (1, 1));
    }

    #[test]
    fn a_picture_with_no_end_is_an_error_and_no_picture_is_none() {
        assert_eq!(
            parse_output(&strings(&["NEPTRON-CAPTURE-BEGIN 1 1", "UDYK"])),
            Err(CaptureError::Unterminated)
        );
        let out = parse_output(&strings(&["FAIL: no writeback connector"])).unwrap();
        assert_eq!(out.picture, None);
        assert_eq!(out.screen_uptime_ms, None);
    }

    #[test]
    fn the_crc_is_crc32_ieee() {
        assert_eq!(crc32_ieee(b"123456789"), 0xcbf4_3926);
        assert_eq!(crc32_ieee(b""), 0);
    }

    /// The bytes of the 1x1 picture in the tests, and its size and CRC-32.
    const PICTURE: &[u8] = b"P6\n1 1\n255\n\xff\0\0";
    const PICTURE_END: &str = "NEPTRON-CAPTURE-END 14 6687f686";

    #[test]
    fn a_foreign_line_in_a_picture_with_a_crc_is_skipped() {
        let out = parse_output(&strings(&[
            "NEPTRON-CAPTURE-BEGIN 1 1",
            "UDYKMSAx",
            "[   93.513276] rcu: INFO: rcu_preempt detected stalls on CPUs/tasks:",
            "",
            "CjI1NQr/AAA=",
            PICTURE_END,
        ]))
        .unwrap();
        assert_eq!(out.picture.as_deref(), Some(PICTURE));
        assert_eq!(out.foreign_lines, 2);
    }

    #[test]
    fn a_picture_that_does_not_match_its_crc_or_size_is_refused() {
        let damaged = CaptureError::Damaged {
            bytes: 14,
            crc: 0x6687_f686,
            got_bytes: 14,
            got_crc: crc32_ieee(b"P6\n1 1\n255\n\xff\0\x01"),
        };
        assert_eq!(
            parse_output(&strings(&[
                "NEPTRON-CAPTURE-BEGIN 1 1",
                "UDYKMSAx",
                "CjI1NQr/AAE=",
                PICTURE_END,
            ])),
            Err(damaged)
        );
        // A kernel line that cut a picture line in two loses its start.
        let cut = parse_output(&strings(&[
            "NEPTRON-CAPTURE-BEGIN 1 1",
            "UDYK[   93.5] rcu: INFO: rcu_preempt detected stalls",
            "MSAx",
            "CjI1NQr/AAA=",
            PICTURE_END,
        ]));
        assert!(
            matches!(cut, Err(CaptureError::Damaged { got_bytes: 11, .. })),
            "{cut:?}"
        );
        // In a CI run the audio underrun line of a resumed frontend came in
        // parts at the starts of picture lines. A part with a space makes a
        // foreign line, and its picture line is lost. A part of base64
        // letters only reads as picture text. The CRC refuses both.
        for spliced in [
            [
                "ALSA lib pcm.c:8787:(snd_pcm_recover) UDYKMSAx",
                "CjI1NQr/AAA=",
            ],
            ["UDYKMSAx", "underrunoccurredCjI1NQr/AAA="],
        ] {
            let out = parse_output(&strings(&[
                "NEPTRON-CAPTURE-BEGIN 1 1",
                spliced[0],
                spliced[1],
                PICTURE_END,
            ]));
            assert!(
                matches!(out, Err(CaptureError::Damaged { .. })),
                "{spliced:?}: {out:?}"
            );
        }
    }

    #[test]
    fn an_end_marker_with_bad_fields_is_an_error() {
        for end in [
            "NEPTRON-CAPTURE-END 14",
            "NEPTRON-CAPTURE-END 14 6687f686 x",
            "NEPTRON-CAPTURE-END x 6687f686",
            "NEPTRON-CAPTURE-END 14 6687f68",
            "NEPTRON-CAPTURE-END 14 zz87f686",
        ] {
            assert_eq!(
                parse_output(&strings(&["NEPTRON-CAPTURE-BEGIN 1 1", "UDYK", end])),
                Err(CaptureError::BadEnd {
                    line: end.to_owned()
                }),
                "{end}"
            );
        }
    }

    #[test]
    fn a_picture_with_no_crc_takes_no_foreign_line() {
        assert_eq!(
            parse_output(&strings(&[
                "NEPTRON-CAPTURE-BEGIN 1 1",
                "UDYKMSAx",
                "[   93.5] rcu: INFO",
                "CjI1NQr/AAA=",
                "NEPTRON-CAPTURE-END",
            ])),
            Err(CaptureError::NotBase64 { line: 2 })
        );
    }

    #[test]
    fn picture_lines_are_left_out_of_the_printed_output() {
        assert!(is_picture_line("UDYKMSAx"));
        assert!(!is_picture_line("screen home uptime 1.00"));
        assert!(!is_picture_line(""));
    }

    #[test]
    fn uefi_firmware_is_looked_for_next_to_qemu_first() {
        let c = uefi_candidates(Path::new(
            "/opt/homebrew/Cellar/qemu/11/bin/qemu-system-x86_64",
        ));
        assert_eq!(
            c[0],
            (
                PathBuf::from("/opt/homebrew/Cellar/qemu/11/share/qemu/edk2-x86_64-code.fd"),
                PathBuf::from("/opt/homebrew/Cellar/qemu/11/share/qemu/edk2-i386-vars.fd")
            )
        );
        assert_eq!(c[1].0, PathBuf::from("/usr/share/qemu/edk2-x86_64-code.fd"));
    }

    /// A black picture of the size of the golden: the landscape canvas
    /// scaled 4 times across and once down.
    fn black_picture() -> Image {
        let (w, h) = (1280_u32, 240_u32);
        let mut ppm = format!("P6\n{w} {h}\n255\n").into_bytes();
        ppm.resize(ppm.len() + (w * h * 3) as usize, 0);
        Image::from_ppm(&ppm).unwrap()
    }

    /// `image` with the pixel at `(x, y)` white.
    fn with_pixel(image: &Image, x: i64, y: i64) -> Image {
        let (w, h) = (image.width(), image.height());
        let mut rgb = image.rgb().to_vec();
        let at = (usize::try_from(y).unwrap() * w as usize + usize::try_from(x).unwrap()) * 3;
        rgb[at..at + 3].fill(0xff);
        let mut ppm = format!("P6\n{w} {h}\n255\n").into_bytes();
        ppm.extend_from_slice(&rgb);
        Image::from_ppm(&ppm).unwrap()
    }

    fn masked_diff(expected: &Image, actual: &Image) -> bool {
        let (expected, actual) = without_version(expected, actual).unwrap();
        expected.diff(&actual).is_some()
    }

    #[test]
    fn a_difference_in_the_version_area_passes_and_one_pixel_outside_fails() {
        let golden = black_picture();
        let area = picture_area(
            version_area(),
            GUEST_FORM.size(),
            golden.width(),
            golden.height(),
        )
        .unwrap();
        let (x0, y0) = (i64::from(area.x), i64::from(area.y));
        let (x1, y1) = (x0 + i64::from(area.w) - 1, y0 + i64::from(area.h) - 1);
        for (x, y) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
            let actual = with_pixel(&golden, x, y);
            assert!(!masked_diff(&golden, &actual), "inside at {x},{y}");
        }
        for (x, y) in [(x0 - 1, y0), (x1 + 1, y0), (x0, y0 - 1), (x0, y1 + 1)] {
            let actual = with_pixel(&golden, x, y);
            assert!(masked_diff(&golden, &actual), "outside at {x},{y}");
        }
        assert!(masked_diff(&golden, &with_pixel(&golden, 0, 0)));
    }

    #[test]
    fn a_picture_that_is_no_multiple_of_the_canvas_is_compared_whole() {
        let size = GUEST_FORM.size();
        assert_eq!(picture_area(version_area(), size, 1281, 240), None);
        assert_eq!(picture_area(version_area(), size, 1280, 250), None);
        let area = version_area();
        assert_eq!(
            picture_area(area, size, 640, 480),
            Some(Rect::new(area.x * 2, area.y * 2, area.w * 2, area.h * 2))
        );
    }

    /// The home screen of the guest form and theme with `version`.
    fn home(version: &'static str) -> Image {
        let mut screens = neptron_ui::screens::Screens::with_form(Theme::default(), GUEST_FORM);
        let mut snap = neptron_ui::Snapshot::default();
        snap.version = version;
        let mut frame = neptron_ui::UiFrame::new();
        screens.update(&snap, &[], &mut frame);
        let mut canvas = neptron_ui::CpuCanvas::with_size(GUEST_FORM.size());
        frame.render(&mut canvas);
        Image::from_canvas(&canvas)
    }

    /// The area is where the home screen draws the version: every pixel
    /// that a version changes is inside it, the longest version fills it
    /// to its last glyph, and it stays in the title band. A change of the
    /// title or its layout moves the version out of the area and fails
    /// here, so the area cannot hide a real fault.
    #[test]
    fn the_version_area_is_where_the_home_screen_draws_the_version() {
        let area = version_area();
        let band = Metrics::of(GUEST_FORM, &Theme::default()).title_band;
        assert!(area.x >= band.x && area.y >= band.y, "{area:?} in {band:?}");
        assert!(
            i64::from(area.x) + i64::from(area.w) <= i64::from(band.x) + i64::from(band.w)
                && area.y + area.h as i32 <= band.y + band.h as i32,
            "{area:?} in {band:?}"
        );
        let longest = "10.20.30-beta.4";
        assert_eq!(longest.len() + 1, VERSION_TEXT_CHARS_MAX as usize);
        let none = home("");
        for version in ["0.2.0-dev", "1.0.0", longest] {
            let Some(neptron_ui::golden::Diff::Pixels { bounds, .. }) = none.diff(&home(version))
            else {
                panic!("{version} changes no pixel of the home screen");
            };
            assert!(
                bounds.x >= area.x
                    && bounds.y >= area.y
                    && bounds.x + bounds.w as i32 <= area.x + area.w as i32
                    && bounds.y + bounds.h as i32 <= area.y + area.h as i32,
                "{version}: {bounds:?} is not in {area:?}"
            );
            if version == longest {
                assert!(
                    bounds.x + bounds.w as i32 > area.x + (area.w - font::ADVANCE) as i32,
                    "the area is wider than the longest version: {bounds:?} in {area:?}"
                );
            }
        }
    }

    #[test]
    fn the_golden_image_is_a_multiple_of_the_canvas() {
        let golden = std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join(GOLDEN),
        )
        .unwrap();
        let golden = Image::from_ppm(&golden).unwrap();
        assert!(
            picture_area(
                version_area(),
                GUEST_FORM.size(),
                golden.width(),
                golden.height()
            )
            .is_some(),
            "{}x{}",
            golden.width(),
            golden.height()
        );
    }

    #[test]
    fn the_verdict_passes_only_on_an_equal_picture() {
        assert!(
            Verdict::Same {
                width: 1,
                height: 1
            }
            .passed()
        );
        for v in [
            Verdict::NoPicture,
            Verdict::NoGolden,
            Verdict::Blessed,
            Verdict::Differs("1 pixel".into()),
            Verdict::BadPicture("x".into()),
        ] {
            assert!(!v.passed(), "{v:?}");
        }
    }

    #[test]
    fn the_report_says_the_time_is_emulated() {
        let parsed = CheckOutput {
            first_frame_uptime_ms: Some(4_000),
            screen_uptime_ms: Some(5_250),
            picture: None,
            mode: Some("320x240".into()),
            foreign_lines: 0,
        };
        let verdict = Verdict::Same {
            width: 320,
            height: 240,
        };
        let text = Report {
            label: "x86_64-bios",
            accel: Accel::Tcg,
            first_frame_host: Some(Duration::from_millis(59_000)),
            screen_host: Some(Duration::from_millis(61_005)),
            parsed: &parsed,
            verdict: &verdict,
            code: 0,
        }
        .text();
        assert!(
            text.contains("QEMU tcg (emulated CPU: emulated times, not hardware times)"),
            "{text}"
        );
        assert!(
            text.contains("game list on screen: 61.005 s after QEMU start, guest uptime 5.250 s"),
            "{text}"
        );
        assert!(text.ends_with("boot-check x86_64-bios: PASS\n"), "{text}");
    }

    #[test]
    fn timed_lines_split_writes_at_newlines() {
        let mut t = TimedLines::new();
        write!(t, "a").unwrap();
        writeln!(t, "b").unwrap();
        t.write_all(b"c\nd\n").unwrap();
        let lines: Vec<&str> = t.lines.iter().map(|(_, l)| l.as_str()).collect();
        assert_eq!(lines, ["ab", "c", "d"]);
    }

    /// The x86-64 check boots a copy of the disk with room for the share
    /// partition after the state partition, as a real stick has.
    #[test]
    fn the_x86_64_disk_copy_has_room_for_the_share() {
        let dir = std::env::temp_dir().join(format!("xtask-disk-{}", std::process::id()));
        // A leftover of an earlier run with the same process id; absence is fine.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let image = dir.join("image.img");
        std::fs::write(&image, vec![7_u8; 4096]).unwrap();
        let copy = disk_with_share_room(&image, &dir.join("out")).unwrap();
        let bytes = std::fs::read(&copy).unwrap();
        assert_eq!(bytes.len() as u64, 4096 + SHARE_ROOM_BYTES);
        assert!(bytes[..4096].iter().all(|b| *b == 7));
        assert!(bytes[4096..].iter().all(|b| *b == 0));
        assert_eq!(
            std::fs::read(&image).unwrap().len(),
            4096,
            "the image stays"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
