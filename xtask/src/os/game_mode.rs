//! `cargo xtask os game-mode-check`: starts real games with the real cores
//! in the QEMU guest of the development image, reads the mode on the wire
//! and compares it with the stored case of the screen simulator. The game
//! sets are the owner's files: the command reads them from the folder the
//! user names, copies each case's files to a stage folder outside the
//! repository, and removes the stage after the boot of the case.
//! `docs/spec/game-mode-check.md` states the rules.

mod cases;
mod stage;
mod verdict;

pub use cases::{GameCase, Need, Planned};
pub use stage::{RELAUNCH_FILE, Stage};
pub use verdict::{Counts, Expected, GuestOutput, Verdict};

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{Duration, UNIX_EPOCH};

use super::host::{self, Cache};
use super::qemu::{HOST_MARGIN, Job, QemuArgs};
use super::{Arch, OsError};
use crate::repo::Repo;

/// The environment variable that names the sets folder when `--sets` is
/// not given.
pub const SETS_ENV: &str = "NEPTRON_GAME_SETS";
/// The guest deadline of each boot when `--timeout` is not given, in
/// seconds: the boot, the start of the game and [`DISC_FRAME`] frames of a
/// disc game at a few frames a second under software GL.
pub const DEFAULT_TIMEOUT_SECS: u64 = 600;

/// The arguments of `os game-mode-check`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameModeArgs {
    /// The sets folder, if any.
    pub sets: Option<PathBuf>,
    /// The guest.
    pub arch: Arch,
    /// The guest deadline of each boot, in seconds.
    pub timeout_secs: u64,
    /// The ids of the cases to run; every case when empty.
    pub cases: Vec<String>,
}

impl GameModeArgs {
    /// Parses `[--sets DIR] [--arch A] [--timeout SECS] [--case ID]...`.
    /// `env_sets` is the value of [`SETS_ENV`], used without `--sets`; an
    /// empty value is no folder.
    pub fn parse(
        args: &[&str],
        default_arch: Arch,
        env_sets: Option<PathBuf>,
    ) -> Result<Self, OsError> {
        let mut out = Self {
            sets: None,
            arch: default_arch,
            timeout_secs: DEFAULT_TIMEOUT_SECS,
            cases: Vec::new(),
        };
        let mut it = args.iter();
        while let Some(&arg) = it.next() {
            let value = it
                .next()
                .copied()
                .ok_or_else(|| OsError::Usage(format!("{arg} needs a value")))?;
            match arg {
                "--sets" => out.sets = Some(PathBuf::from(value)),
                "--arch" => out.arch = Arch::parse(value)?,
                "--case" => out.cases.push(value.to_owned()),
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
                other => return Err(OsError::Usage(format!("unknown argument {other:?}"))),
            }
        }
        if out.sets.is_none() {
            out.sets = env_sets.filter(|p| !p.as_os_str().is_empty());
        }
        Ok(out)
    }
}

/// Runs the check. The exit code is 0 when no case failed, also when every
/// case was skipped.
pub fn run(args: &[&str]) -> Result<ExitCode, OsError> {
    let args = GameModeArgs::parse(
        args,
        Arch::default_for(std::env::consts::ARCH),
        std::env::var_os(SETS_ENV).map(PathBuf::from),
    )?;
    let repo = Repo::discover()?;
    if let Some(sets) = &args.sets
        && stage::is_inside(sets, &repo.root)
    {
        return Err(OsError::Usage(format!(
            "the sets folder {} is inside the repository; keep the game sets outside it",
            sets.display()
        )));
    }
    let selected = cases::select(&args.cases)?;
    let planned = cases::plan(&selected, args.arch, args.sets.as_deref())?;
    let runs: Vec<&str> = planned
        .iter()
        .filter_map(|p| match p {
            Planned::Run { screen_case, .. } => Some(*screen_case),
            Planned::Skip { .. } => None,
        })
        .collect();
    let expected = if runs.is_empty() {
        Vec::new()
    } else {
        let names = &runs;
        let text = crate::screen::modelines(&repo, names)?;
        verdict::parse_expected(&text).map_err(|line| {
            OsError::Usage(format!(
                "the screen simulator printed {line:?}, not a mode line"
            ))
        })?
    };
    if !runs.is_empty() {
        let cache = Cache::from_env()?;
        print_image(&images_dir(&cache, args.arch));
        stage::remove_left_stages(&std::env::temp_dir(), process_alive);
    }
    let script = repo
        .root
        .join("target")
        .join("game-mode-check")
        .join("run.sh");
    let mut verdicts = Vec::new();
    for item in &planned {
        let verdict = match item {
            Planned::Skip { case, reason } => {
                let v = Verdict::Skip(reason.clone());
                print_line(case, case.screen_case(args.arch), &v);
                v
            }
            Planned::Run {
                case,
                screen_case,
                files,
            } => {
                let Some(stored) = expected.iter().find(|e| e.case == *screen_case) else {
                    return Err(OsError::Usage(format!(
                        "the screen simulator gave no line for {screen_case}"
                    )));
                };
                let (v, details) = run_case(&repo, &args, &script, case, files, stored)?;
                print_line(case, Some(screen_case), &v);
                for line in details {
                    println!("  {line}");
                }
                v
            }
        };
        verdicts.push(verdict);
    }
    let counts = Counts::of(&verdicts);
    println!("{}", counts.line(args.arch.name()));
    Ok(super::exit_code(counts.success()))
}

/// The guest script of `case`: the read-only share bound over the ROM and
/// BIOS folders, the relaunch file, the launcher, the waits, and the
/// replies after their markers. Each wait asks in slices of
/// [`WAIT_SLICE_MS`] until `wait_ms` is over.
pub fn guest_script(case: &GameCase, wait_ms: u64) -> String {
    format!(
        r#"waits() {{
	n=0
	until neptronctl wait $1 --within-ms {slice} > /dev/null; do
		n=$((n + 1))
		[ "$n" -lt {slices} ] || fail "$2"
	done
}}
fail() {{
	echo "{fail} $1"
	printf '{session} '; neptronctl session state
	printf '{log} '; neptronctl log tail {log_lines}
	tail -n 20 /tmp/game-mode-launch.log | sed 's/^/launch: /'
	exit 1
}}
mount --bind /mnt/host/roms /share/roms || fail "the ROM folder cannot be bound"
mount --bind /mnt/host/bios /share/bios || fail "the BIOS folder cannot be bound"
mkdir -p /run/neptron && cp /mnt/host/{relaunch} /run/neptron/next.toml || fail "the relaunch file cannot be written"
/usr/libexec/neptron/launch > /tmp/game-mode-launch.log 2>&1 &
waits "state running" "the game did not start"
waits "frame {frame}" "the game did not reach frame {frame}"
printf '{session} '; neptronctl session state
printf '{video} '; neptronctl video state
printf '{log} '; neptronctl log tail {log_lines}
"#,
        fail = verdict::FAIL_LINE,
        session = verdict::SESSION_LINE,
        video = verdict::VIDEO_LINE,
        log = verdict::LOG_LINE,
        relaunch = RELAUNCH_FILE,
        frame = case.frame,
        log_lines = LOG_LINES,
        slice = WAIT_SLICE_MS,
        slices = wait_ms.div_ceil(WAIT_SLICE_MS).max(1),
    )
}

/// The longest wait that one `neptronctl wait` gets, in milliseconds: the
/// frontend cuts a longer one to this (`WAIT_TIMEOUT_MAX_MS` of its
/// control server).
pub const WAIT_SLICE_MS: u64 = 60_000;

/// The log lines the guest prints: the launch writes about 20 before the
/// mode, and a game can add a notice each second.
const LOG_LINES: u32 = 400;

/// Boots the guest of `case` and judges it. A failure comes with the lines
/// that show it: both modelines, the choice of the frontend and the other
/// lines of the guest.
fn run_case(
    repo: &Repo,
    args: &GameModeArgs,
    script: &Path,
    case: &GameCase,
    files: &[(Need, PathBuf)],
    stored: &Expected,
) -> Result<(Verdict, Vec<String>), OsError> {
    let stage = Stage::make(&std::env::temp_dir(), &repo.root, case, files)?;
    let wait = Duration::from_secs(args.timeout_secs).saturating_sub(HOST_MARGIN);
    let wait_ms = u64::try_from(wait.as_millis()).unwrap_or(u64::MAX).max(1);
    super::write_file(script, &guest_script(case, wait_ms))?;
    let qemu = QemuArgs {
        arch: args.arch,
        images: None,
        timeout: Duration::from_secs(args.timeout_secs),
        share: Some(stage.path().to_path_buf()),
        disk: None,
        ssh_port: None,
        nic: false,
        beside_launcher: false,
        job: Job::Script(script.to_path_buf()),
    };
    eprintln!("xtask: game-mode-check: {} boots", case.id);
    let mut console = Vec::new();
    let booted = super::boot(&qemu, &mut console);
    drop(stage);
    let code = match booted {
        Ok(Some(code)) => code,
        Ok(None) => {
            return Ok((
                Verdict::Fail(vec!["the guest gave no exit code".to_owned()]),
                Vec::new(),
            ));
        }
        Err(e @ (OsError::Timeout { .. } | OsError::NoResult { .. })) => {
            return Ok((Verdict::Fail(vec![e.to_string()]), Vec::new()));
        }
        Err(e) => return Err(e),
    };
    let guest = GuestOutput::parse(&String::from_utf8_lossy(&console));
    let v = verdict::judge(case, code, &guest, stored);
    let mut details = Vec::new();
    if let Verdict::Fail(_) = v {
        let wire = guest
            .video
            .as_ref()
            .map_or(&serde_json::Value::Null, |v| &v["mode"]);
        let simulator = stored.mode.as_ref().unwrap_or(&serde_json::Value::Null);
        details.push(format!("wire:      {}", verdict::modeline_text(wire)));
        details.push(format!("simulator: {}", verdict::modeline_text(simulator)));
        details.extend(guest.mode_lines.iter().map(|l| format!("frontend:  {l}")));
        details.extend(guest.other.iter().map(|l| format!("guest:     {l}")));
    }
    Ok((v, details))
}

fn print_line(case: &GameCase, screen_case: Option<&str>, v: &Verdict) {
    println!(
        "{} {} ({}, screen case {})",
        v.word(),
        case.id,
        case.rom_path(),
        screen_case.unwrap_or("none")
    );
    match v {
        Verdict::Pass => {}
        Verdict::Fail(reasons) => {
            for reason in reasons {
                println!("  {reason}");
            }
        }
        Verdict::Skip(reason) => println!("  {reason}"),
    }
}

/// The images folder that `boot` uses for `arch`.
fn images_dir(cache: &Cache, arch: Arch) -> PathBuf {
    match std::env::var_os(host::IMAGES_ENV) {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => cache.images(arch),
    }
}

/// Prints the images folder and the date of its root file system: the
/// guest runs the frontend of the image, the simulator the checkout.
fn print_image(dir: &Path) {
    let rootfs = dir.join(super::qemu::ROOTFS);
    let date = std::fs::metadata(&rootfs)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or_else(|| "unknown".to_owned(), |d| utc_date(d.as_secs()));
    println!("image: {} (root file system of {date})", dir.display());
}

/// The UTC date and time of `secs` after the Unix epoch, as
/// `YYYY-MM-DD HH:MM UTC`.
fn utc_date(secs: u64) -> String {
    let days = secs / 86_400;
    let rest = secs % 86_400;
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02} UTC",
        rest / 3600,
        rest % 3600 / 60
    )
}

/// The proleptic Gregorian date of a day count from 1970-01-01, after
/// Howard Hinnant's `civil_from_days`.
fn civil_from_days(days: u64) -> (u64, u64, u64) {
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + u64::from(m <= 2);
    (y, m, d)
}

fn process_alive(pid: u32) -> bool {
    // A process that cannot be asked counts as alive, so its stage stays.
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .map_or(true, |s| s.success())
}

#[cfg(test)]
mod tests {
    use super::cases::{ARCADE_FRAME, CASES, DISC_FRAME};
    use super::*;

    #[test]
    fn the_arguments_parse_and_the_environment_names_the_folder() {
        let a = GameModeArgs::parse(
            &[
                "--sets",
                "/s",
                "--arch",
                "x86_64",
                "--timeout",
                "90",
                "--case",
                "a",
                "--case",
                "b",
            ],
            Arch::Aarch64,
            Some(PathBuf::from("/env")),
        )
        .unwrap();
        assert_eq!(
            a,
            GameModeArgs {
                sets: Some(PathBuf::from("/s")),
                arch: Arch::X86_64,
                timeout_secs: 90,
                cases: vec!["a".into(), "b".into()],
            }
        );
        let env = GameModeArgs::parse(&[], Arch::Aarch64, Some(PathBuf::from("/env"))).unwrap();
        assert_eq!(env.sets, Some(PathBuf::from("/env")));
        assert_eq!(env.timeout_secs, DEFAULT_TIMEOUT_SECS);
        let none = GameModeArgs::parse(&[], Arch::Aarch64, Some(PathBuf::new())).unwrap();
        assert_eq!(none.sets, None);
        assert!(GameModeArgs::parse(&["--timeout", "0"], Arch::Aarch64, None).is_err());
        assert!(GameModeArgs::parse(&["--sets"], Arch::Aarch64, None).is_err());
        assert!(GameModeArgs::parse(&["--bless", "x"], Arch::Aarch64, None).is_err());
    }

    #[test]
    fn the_script_binds_the_share_before_the_launcher_and_waits_for_the_frame() {
        let s = guest_script(&CASES[3], 570_000);
        let at = |part: &str| s.find(part).unwrap_or_else(|| panic!("{part}: {s}"));
        assert!(at("mount --bind /mnt/host/roms /share/roms") < at("/usr/libexec/neptron/launch"));
        assert!(at("mount --bind /mnt/host/bios /share/bios") < at("/usr/libexec/neptron/launch"));
        assert!(
            at("cp /mnt/host/next.toml /run/neptron/next.toml") < at("/usr/libexec/neptron/launch")
        );
        assert!(at("/usr/libexec/neptron/launch") < at("waits \"state running\""));
        assert!(at("waits \"state running\"") < at(&format!("waits \"frame {DISC_FRAME}\"")));
        assert!(at("waits \"frame") < at("printf 'game-mode-video '; neptronctl video state"));
        assert!(s.contains("until neptronctl wait $1 --within-ms 60000 > /dev/null; do"));
        assert!(
            s.contains("[ \"$n\" -lt 10 ] || fail \"$2\""),
            "570 s is 10 slices: {s}"
        );
        assert!(s.contains("printf 'game-mode-session '; neptronctl session state"));
        assert!(s.contains("printf 'game-mode-log '; neptronctl log tail 400"));
        assert!(
            !s.contains("R-Type"),
            "the file names travel in the relaunch file"
        );
    }

    #[test]
    fn a_failed_wait_reports_and_stops_the_script() {
        let s = guest_script(&CASES[0], 1_000);
        assert!(s.contains(&format!(
            "waits \"frame {ARCADE_FRAME}\" \"the game did not reach frame {ARCADE_FRAME}\"\n"
        )));
        assert!(s.contains("[ \"$n\" -lt 1 ] || fail \"$2\""), "{s}");
        let start = s.find("fail() {").unwrap();
        let fail = &s[start..start + s[start..].find("}\n").unwrap()];
        assert!(fail.contains("echo \"game-mode-fail $1\""), "{fail}");
        assert!(fail.contains("exit 1"), "{fail}");
        let out = GuestOutput::parse("game-mode-fail the game did not start\n");
        assert_eq!(out.failure.as_deref(), Some("the game did not start"));
    }

    #[test]
    fn the_image_date_is_a_utc_date() {
        assert_eq!(utc_date(0), "1970-01-01 00:00 UTC");
        assert_eq!(utc_date(951_782_400), "2000-02-29 00:00 UTC");
        assert_eq!(utc_date(1_796_310_447), "2026-12-03 15:07 UTC");
    }

    #[test]
    fn with_no_sets_every_case_is_skipped_and_the_run_succeeds() {
        let planned = cases::plan(&cases::select(&[]).unwrap(), Arch::Aarch64, None).unwrap();
        let verdicts: Vec<Verdict> = planned
            .into_iter()
            .map(|p| match p {
                Planned::Skip { reason, .. } => Verdict::Skip(reason),
                Planned::Run { .. } => Verdict::Pass,
            })
            .collect();
        let counts = Counts::of(&verdicts);
        assert_eq!(counts.skipped, CASES.len());
        assert!(counts.success());
    }
}
