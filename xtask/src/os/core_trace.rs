//! `cargo xtask core-trace`: the tier T4 check of the real cores.
//!
//! It checks the test ROMs against their checksums, builds the example
//! `core_trace` of `neptron-libretro` for the guest, runs every case in the
//! QEMU guest, and compares each trace with the committed one in
//! `tests/traces`. `--bless` writes the traces of this run instead.
//! `--sets DIR` runs the cases of the owner's sets instead ([`owner`]).

mod owner;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Duration;

use super::host::{Cache, MachineLock};
use super::qemu::{Job, QemuArgs};
use super::trace::{self, CASES, Case, Load, Output, Proof, SCALE_CASES};
use super::{Arch, OsError, build, cross, image_cores};
use crate::repo::Repo;
use crate::sha256;

/// The arguments of `core-trace`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceArgs {
    /// The target.
    pub arch: Arch,
    /// The guest deadline: [`DEFAULT_TIMEOUT_SECS`], or
    /// [`SCALE_TIMEOUT_SECS`] with `--scale`, unless `--timeout` gives one.
    pub timeout: Duration,
    /// Write the traces of this run to `tests/traces`.
    pub bless: bool,
    /// Frames of each plain case to write as PNG files.
    pub dumps: Vec<u32>,
    /// A case whose ROM is in neither the repository nor the ROM cache is
    /// reported as skipped and does not fail the run. A ROM with a wrong
    /// checksum still fails it, and so does a run with no case at all.
    pub allow_missing_roms: bool,
    /// Also run the cases at an internal resolution ([`SCALE_CASES`]).
    pub scale: bool,
    /// Run only the cases of the owner's sets ([`owner::OWNER_CASES`]),
    /// with the sets read from this folder.
    pub sets: Option<PathBuf>,
}

impl TraceArgs {
    /// Parses `[--arch A] [--timeout SECS] [--bless] [--dump FRAME[,FRAME...]]
    /// [--allow-missing-roms] [--scale] [--sets DIR]`.
    pub fn parse(args: &[&str], default_arch: Arch) -> Result<Self, OsError> {
        let mut out = Self {
            arch: default_arch,
            timeout: Duration::from_secs(DEFAULT_TIMEOUT_SECS),
            bless: false,
            dumps: Vec::new(),
            allow_missing_roms: false,
            scale: false,
            sets: None,
        };
        let mut timeout_given = false;
        let mut it = args.iter();
        while let Some(&arg) = it.next() {
            let mut value = || {
                it.next()
                    .copied()
                    .ok_or_else(|| OsError::Usage(format!("{arg} needs a value")))
            };
            match arg {
                "--arch" => out.arch = Arch::parse(value()?)?,
                "--timeout" => {
                    timeout_given = true;
                    let text = value()?;
                    out.timeout = match text.parse::<u64>() {
                        Ok(secs) if secs > 0 => Duration::from_secs(secs),
                        _ => return Err(bad_number("--timeout", text)),
                    };
                }
                "--bless" => out.bless = true,
                "--allow-missing-roms" => out.allow_missing_roms = true,
                "--scale" => out.scale = true,
                "--sets" => out.sets = Some(PathBuf::from(value()?)),
                "--dump" => {
                    for frame in value()?.split(',') {
                        match frame.parse::<u32>() {
                            Ok(f) if f < trace::FRAMES => out.dumps.push(f),
                            _ => return Err(bad_number("--dump", frame)),
                        }
                    }
                }
                other => return Err(OsError::Usage(format!("unknown argument {other:?}"))),
            }
        }
        if out.scale && !timeout_given {
            out.timeout = Duration::from_secs(SCALE_TIMEOUT_SECS);
        }
        Ok(out)
    }
}

/// Runs a whole case set and every core in about 30 s on an Apple Silicon
/// Mac; the margin covers a slow CI host.
const DEFAULT_TIMEOUT_SECS: u64 = 600;
/// The deadline with `--scale`: each GL case of the scale runs about a
/// minute under the CPU emulation of an x86_64 guest on an Apple Silicon
/// Mac, and the default deadline ended a run of the cases at 2x during the
/// save state runs.
const SCALE_TIMEOUT_SECS: u64 = 1_500;
const EXAMPLE: &str = "core_trace";
/// The package of the GL trace program, and the feature that gives it the
/// display.
const GL_PACKAGE: (&str, &str) = ("neptron", "kms");

fn bad_number(flag: &'static str, value: &str) -> OsError {
    OsError::BadNumber {
        flag,
        value: value.to_owned(),
    }
}

/// `cargo xtask core-trace`.
pub fn run(args: &[&str]) -> Result<ExitCode, OsError> {
    let args = TraceArgs::parse(args, Arch::default_for(std::env::consts::ARCH))?;
    let repo = Repo::discover()?;
    let cache = Cache::from_env()?;
    super::host::require_tool(
        "docker",
        "install Docker (macOS: Docker Desktop) to build for the guest",
    )?;
    super::check_docker_daemon()?;
    if let Some(sets) = &args.sets {
        return owner::run(&args, &repo, &cache, sets);
    }
    let work = repo.root.join("target").join("core-trace");
    let share = work.join("share");
    recreate(&share)?;

    let roms = repo.root.join("tests").join("roms");
    let rom_cache = rom_cache_dir(&cache, std::env::var_os(ROM_CACHE_ENV).as_deref());
    // A case of a core that the image does not hold does not run. A core
    // that the image holds and that does not load still fails its case.
    let libraries = image_cores::read(&repo.root, args.arch)?;
    let list = case_list(args.scale);
    let absent: Vec<&Case> = list
        .iter()
        .filter(|c| !libraries.contains(c.library))
        .collect();
    for case in &absent {
        eprintln!(
            "xtask: NOT IN THE IMAGE {}: {} has no core package in {}",
            case.name,
            case.library,
            args.arch.defconfig()
        );
    }
    let (cases, skipped) = stage_content(&list, &roms, &rom_cache, &share, &libraries)?;
    for skip in &skipped {
        eprintln!("xtask: SKIPPED {}: {}", skip.case, skip.reason);
    }

    let gl = cases.iter().any(|c| c.load == Load::RunsWithGl);
    build_program(&repo.root, &cache, args.arch, &share, gl)?;
    let script = work.join("run.sh");
    let gl_options = gl_options(&repo.root, &cases)?;
    let mut text = trace::guest_script(&cases, &args.dumps, &gl_options);
    text.push_str(&trace::state_script(
        &cases,
        trace::STATE_AT + after_load_rule().silent_frames,
    ));
    super::write_file(&script, &text)?;
    let timeout = args.timeout;
    let qemu = QemuArgs {
        arch: args.arch,
        images: None,
        timeout,
        share: Some(share.clone()),
        disk: None,
        ssh_port: None,
        nic: false,
        beside_launcher: false,
        job: Job::Script(script),
    };
    let mut console = Vec::new();
    let code = super::boot(&qemu, &mut console)?;
    let lines: Vec<String> = String::from_utf8_lossy(&console)
        .lines()
        .map(str::to_owned)
        .collect();
    let output = Output::parse(&lines);
    for line in &output.other {
        eprintln!("xtask: guest: {line}");
    }
    write_dumps(&work.join("frames"), &output)?;

    let traces = repo.root.join("tests").join("traces");
    let mut failures = skip_failures(&skipped, cases.len(), args.allow_missing_roms);
    if args.allow_missing_roms && cases.is_empty() {
        eprintln!("xtask: no case has its ROM, so nothing ran");
    }
    if code != Some(0) {
        eprintln!("xtask: the guest script exited with {code:?}");
        failures += 1;
    }
    for case in &cases {
        failures += usize::from(!check_case(
            case, &output, &work, &traces, args.arch, args.bless,
        )?);
    }
    for case in cases.iter().filter(|c| c.has_state_run()) {
        failures += usize::from(!check_states(case, &output, &work, &traces, args.bless)?);
    }
    eprintln!(
        "xtask: core-trace on {}: {} cases, {} not in the image, {} ran, {} skipped, {} failures{}",
        args.arch.name(),
        list.len(),
        absent.len(),
        cases.len(),
        skipped.len(),
        failures,
        if args.bless { " (traces written)" } else { "" }
    );
    Ok(super::exit_code(failures == 0))
}

/// The cases of a run: [`CASES`], and with `scale` also [`SCALE_CASES`].
fn case_list(scale: bool) -> Vec<Case> {
    let extra: &[Case] = if scale { &SCALE_CASES } else { &[] };
    CASES.iter().chain(extra).copied().collect()
}

/// The rule of the session after a load, the same for every core.
fn after_load_rule() -> trace::AfterLoadRule {
    trace::AfterLoadRule {
        hidden_frames: neptron_session::AFTER_LOAD_HIDDEN_FRAMES,
        silent_frames: neptron_session::AFTER_LOAD_SILENT_FRAMES,
    }
}

/// Checks the save state round trip of `case` against the rule after a
/// load, and compares the differences inside the rule with
/// `tests/traces/<case>.state`; `bless` writes that file instead.
fn check_states(
    case: &Case,
    output: &Output,
    work: &Path,
    traces: &Path,
    bless: bool,
) -> Result<bool, OsError> {
    let lines = |suffix: &str| {
        output
            .traces
            .get(&format!("{}{suffix}", case.name))
            .cloned()
            .unwrap_or_default()
    };
    for suffix in [trace::STATE_SAVE_SUFFIX, trace::STATE_FRESH_SUFFIX] {
        super::write_file(
            &work
                .join("actual")
                .join(format!("{}{suffix}.trace", case.name)),
            &trace::trace_text(&lines(suffix)),
        )?;
    }
    let check = trace::state_check(
        &lines(trace::STATE_SAVE_SUFFIX),
        &lines(trace::STATE_FRESH_SUFFIX),
        after_load_rule(),
    );
    let size = |v: Option<u64>| v.map_or_else(|| "?".to_owned(), |n| n.to_string());
    eprintln!(
        "xtask: state {}: size={} deflate={} frames={} {}",
        case.name,
        size(check.size),
        size(check.deflate),
        check.frames,
        check.summary.join("; ")
    );
    for fault in &check.faults {
        eprintln!("xtask: state {}: {fault}", case.name);
    }
    let mut passed = check.exact();
    let text = trace::trace_text(&check.summary);
    super::write_file(
        &work.join("actual").join(format!("{}.state", case.name)),
        &text,
    )?;
    let path = traces.join(format!("{}.state", case.name));
    if bless {
        super::write_file(&path, &text)?;
        eprintln!("xtask: wrote {}", path.display());
    } else {
        let expected = std::fs::read_to_string(&path).unwrap_or_default();
        if expected != text {
            eprintln!(
                "xtask: state {}: the differences inside the rule after a load differ from {}",
                case.name,
                path.display()
            );
            passed = false;
        }
    }
    if !passed {
        eprintln!(
            "xtask: FAIL {}: the save state round trip does not keep the rule after a load",
            case.name
        );
    }
    Ok(passed)
}

/// The directory under the machine cache that holds the test ROMs that the
/// repository cannot hold. `tests/roms/README.md` says how to fill it.
pub const ROM_CACHE_SUBDIR: &str = "test-roms";
/// Environment variable that names another directory for those ROMs.
pub const ROM_CACHE_ENV: &str = "NEPTRON_TEST_ROMS";

/// The directory of the cached test ROMs: `env` when it is set and not
/// empty, else [`ROM_CACHE_SUBDIR`] in the machine cache.
fn rom_cache_dir(cache: &Cache, env: Option<&std::ffi::OsStr>) -> PathBuf {
    match env {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => cache.root.join(ROM_CACHE_SUBDIR),
    }
}

/// A case that does not run.
#[derive(Debug)]
struct Skipped {
    /// The name of the case.
    case: &'static str,
    /// Why it does not run.
    reason: String,
    /// The ROM is in neither the repository nor the ROM cache. A ROM that is
    /// there but cannot be read or has a wrong checksum is not missing.
    missing: bool,
}

impl Skipped {
    fn new(case: &'static str, reason: String, missing: bool) -> Self {
        Self {
            case,
            reason,
            missing,
        }
    }
}

/// The failures that the skipped cases give: each skipped case, except a
/// missing ROM when `allow_missing` is set. With `allow_missing`, a run in
/// which no case ran (`ran` is 0) is one more failure, so the option never
/// turns an empty run green.
fn skip_failures(skipped: &[Skipped], ran: usize, allow_missing: bool) -> usize {
    let counted = skipped
        .iter()
        .filter(|s| !(allow_missing && s.missing))
        .count();
    counted + usize::from(allow_missing && ran == 0)
}

/// Where the ROM of `case` is: in `roms` at its path when the repository
/// holds it, else in `rom_cache` by its file name.
fn find_rom(case: &Case, roms: &Path, rom_cache: &Path) -> Option<PathBuf> {
    [roms.join(case.rom), rom_cache.join(case.rom_file())]
        .into_iter()
        .find(|p| p.is_file())
}

/// Copies each ROM whose checksum matches into the shared directory, and
/// writes the zip file of each zip case. Only the cases whose core is in
/// `libraries` count. Returns the cases to run and the skipped ones.
fn stage_content(
    list: &[Case],
    roms: &Path,
    rom_cache: &Path,
    share: &Path,
    libraries: &BTreeSet<String>,
) -> Result<(Vec<Case>, Vec<Skipped>), OsError> {
    let sums_path = roms.join("SHA256SUMS");
    let sums = std::fs::read_to_string(&sums_path)
        .map_err(|source| OsError::Io {
            path: sums_path.clone(),
            source,
        })
        .and_then(|text| {
            trace::parse_sums(&text)
                .map_err(|e| OsError::Usage(format!("{}: {e}", sums_path.display())))
        })?;
    let mut cases = Vec::new();
    let mut skipped = Vec::new();
    for &case in list.iter().filter(|c| libraries.contains(c.library)) {
        if let Some(bytes) = trace::generated_content(case.rom) {
            write_bytes(&share.join("roms").join(case.rom), &bytes)?;
            cases.push(case);
            continue;
        }
        let Some((expected, _)) = sums.iter().find(|(_, p)| p == case.rom) else {
            skipped.push(Skipped::new(
                case.name,
                format!("{} is not in SHA256SUMS", case.rom),
                false,
            ));
            continue;
        };
        let Some(path) = find_rom(&case, roms, rom_cache) else {
            skipped.push(Skipped::new(
                case.name,
                format!(
                    "{} is missing; get it as tests/roms/README.md says and put it at {}",
                    case.rom_file(),
                    rom_cache.join(case.rom_file()).display()
                ),
                true,
            ));
            continue;
        };
        let data = match std::fs::read(&path) {
            Ok(data) => data,
            Err(e) => {
                skipped.push(Skipped::new(
                    case.name,
                    format!("{}: {e}", path.display()),
                    false,
                ));
                continue;
            }
        };
        let found = sha256::hex(&data);
        if &found != expected {
            skipped.push(Skipped::new(
                case.name,
                format!("{} has SHA-256 {found}, not {expected}", path.display()),
                false,
            ));
            continue;
        }
        let (target, bytes) = if case.zip {
            let zip = trace::stored_zip(case.rom_file(), &data).ok_or_else(|| {
                OsError::Usage(format!("{} is too large for a zip file", path.display()))
            })?;
            (share.join(case.zip_name()), zip)
        } else {
            (share.join("roms").join(case.rom), data)
        };
        write_bytes(&target, &bytes)?;
        cases.push(case);
    }
    Ok((cases, skipped))
}

/// The options of the core file of each GL case, by core file, which the
/// session holds for each game of the core. Empty when no GL case runs.
fn gl_options(
    repo: &Path,
    cases: &[Case],
) -> Result<BTreeMap<String, Vec<(String, String)>>, OsError> {
    let mut out = BTreeMap::new();
    for case in cases.iter().filter(|c| c.load == Load::RunsWithGl) {
        let file = case.core_file();
        if out.contains_key(file) {
            continue;
        }
        let path = repo.join("data").join("cores").join(format!("{file}.toml"));
        let text = std::fs::read_to_string(&path).map_err(|source| OsError::Io {
            path: path.clone(),
            source,
        })?;
        let options = trace::core_options(&text)
            .map_err(|reason| OsError::Usage(format!("{}: {reason}", path.display())))?;
        out.insert(file.to_owned(), options);
    }
    Ok(out)
}

/// Builds the example for the guest and puts it in the shared directory;
/// with `gl`, the GL trace program too.
fn build_program(
    repo: &Path,
    cache: &Cache,
    arch: Arch,
    share: &Path,
    gl: bool,
) -> Result<(), OsError> {
    let dockerfile = repo.join("Dockerfile");
    let text = std::fs::read_to_string(&dockerfile).map_err(|source| OsError::Io {
        path: dockerfile.clone(),
        source,
    })?;
    let plan = cross::CrossPlan {
        arch,
        output: arch.name().to_owned(),
        container: build::container_image(&text),
        repo: repo.to_path_buf(),
        export: share.to_path_buf(),
        package: "neptron-libretro".to_owned(),
        features: String::new(),
        example: EXAMPLE.to_owned(),
        lint: false,
        filtered_linker: false,
        run_id: cross::run_id(),
    };
    // The build reads the toolchains in the Buildroot output, which an os
    // build changes.
    let _lock = MachineLock::take(&cache.build_lock(), "Buildroot build")?;
    build::build_container(&build::container_build(&plan.container), &dockerfile)?;
    super::prune_cross_targets(&plan)?;
    for step in plan.steps() {
        super::run_step(Command::new("docker").args(step))?;
    }
    if gl {
        // The frontend with the kms feature links SDL3, so it links through
        // the filter of the image packages.
        let gl_plan = cross::CrossPlan {
            package: GL_PACKAGE.0.to_owned(),
            features: GL_PACKAGE.1.to_owned(),
            example: trace::PROGRAM_GL.to_owned(),
            filtered_linker: true,
            run_id: cross::run_id(),
            ..plan
        };
        for step in gl_plan.steps() {
            super::run_step(Command::new("docker").args(step))?;
        }
    }
    Ok(())
}

/// Compares or writes the trace of one case on `arch`, the file
/// [`Case::trace_file`] in `traces`. Returns whether it passed.
fn check_case(
    case: &Case,
    output: &Output,
    work: &Path,
    traces: &Path,
    arch: Arch,
    bless: bool,
) -> Result<bool, OsError> {
    let Some(actual) = output.traces.get(case.name) else {
        eprintln!("xtask: FAIL {}: the guest printed no trace", case.name);
        return Ok(false);
    };
    let text = trace::trace_text(actual);
    super::write_file(
        &work.join("actual").join(format!("{}.trace", case.name)),
        &text,
    )?;
    let mut passed = actual.last().is_some_and(|l| l == case.exit_line());
    if !passed {
        eprintln!(
            "xtask: FAIL {}: the program did not end with {}",
            case.name,
            case.exit_line()
        );
    }
    if let Some(plain) = case.plain()
        && let Some(plain_lines) = output.traces.get(plain.name)
        && let Err(e) = trace::zip_matches_plain(&trace::trace_text(plain_lines), &text)
    {
        eprintln!(
            "xtask: FAIL {}: differs from {}: {e}",
            case.name, plain.name
        );
        passed = false;
    }
    if let Some(scaled) = case.scaled
        && let Err(e) = check_scaled(case, scaled, output, &text)
    {
        eprintln!("xtask: FAIL {}: {e}", case.name);
        passed = false;
    }
    let path = traces.join(case.trace_file(arch));
    if bless {
        super::write_file(&path, &text)?;
        eprintln!("xtask: wrote {}", path.display());
        return Ok(passed);
    }
    let expected = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) => {
            eprintln!(
                "xtask: {}",
                trace::missing_trace_text(case, &path, arch, &e.to_string())
            );
            return Ok(false);
        }
    };
    let differences = trace::compare(&expected, actual);
    if differences.is_empty() {
        eprintln!("xtask: ok {}", case.name);
        return Ok(passed);
    }
    eprintln!(
        "xtask: FAIL {}: {} lines differ from {}",
        case.name,
        differences.len(),
        path.display()
    );
    for d in differences.iter().take(SHOWN_DIFFERENCES) {
        eprintln!(
            "  line {}: expected {:?}\n  {:width$}  actual   {:?}",
            d.line,
            d.expected.as_deref().unwrap_or("<none>"),
            "",
            d.actual.as_deref().unwrap_or("<none>"),
            width = d.line.to_string().len() + 5
        );
    }
    Ok(false)
}

const SHOWN_DIFFERENCES: usize = 10;

/// The checks of a case at an internal resolution against its case at
/// native, which must have run, and for a live change, the announce of the
/// new sizes after the change.
fn check_scaled(
    case: &Case,
    scaled: trace::Scaled,
    output: &Output,
    text: &str,
) -> Result<(), String> {
    let native = case
        .native()
        .ok_or_else(|| format!("no case {} in CASES or SCALE_CASES", scaled.native))?;
    let native_lines = output.traces.get(native.name).ok_or_else(|| {
        format!(
            "its case at native {} did not run, so the scale is not checked",
            native.name
        )
    })?;
    let native_text = trace::trace_text(native_lines);
    match scaled.proof {
        Proof::Frames => {
            trace::scaled_matches_native(&native_text, text, scaled.k, scaled.at.is_none())
                .map_err(|e| {
                    format!(
                        "the frames are not {}x those of {}: {e}",
                        scaled.k, native.name
                    )
                })?;
        }
        Proof::AvMax => {
            trace::av_max_matches_native(&native_text, text, scaled.k).map_err(|e| {
                format!(
                    "the av max is not {}x that of {}: {e}",
                    scaled.k, native.name
                )
            })?
        }
    }
    match scaled.at {
        Some(at) => trace::announced_after(text, at),
        None => Ok(()),
    }
}

/// Writes each dumped frame as a PNG file.
fn write_dumps(dir: &Path, output: &Output) -> Result<(), OsError> {
    for ((case, frame), dump) in &output.dumps {
        let path = dir.join(format!("{case}-{frame:04}.png"));
        match dump.rgb() {
            Some(rgb) => {
                write_bytes(
                    &path,
                    &neptron_ui::png::encode(dump.width, dump.height, &rgb)?,
                )?;
                eprintln!("xtask: frame {frame} of {case} in {}", path.display());
            }
            None => eprintln!("xtask: frame {frame} of {case} arrived damaged; no image"),
        }
    }
    Ok(())
}

fn recreate(dir: &Path) -> Result<(), OsError> {
    if let Err(source) = std::fs::remove_dir_all(dir)
        && source.kind() != std::io::ErrorKind::NotFound
    {
        return Err(OsError::Io {
            path: dir.to_path_buf(),
            source,
        });
    }
    std::fs::create_dir_all(dir).map_err(|source| OsError::Io {
        path: dir.to_path_buf(),
        source,
    })
}

fn write_bytes(path: &Path, bytes: &[u8]) -> Result<(), OsError> {
    let io_err = |source| OsError::Io {
        path: PathBuf::from(path),
        source,
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io_err)?;
    }
    std::fs::write(path, bytes).map_err(io_err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_parse() {
        let a = TraceArgs::parse(&[], Arch::Aarch64).unwrap();
        assert_eq!(a.arch, Arch::Aarch64);
        assert_eq!(a.timeout, Duration::from_secs(600));
        assert!(!a.bless);
        assert!(!a.allow_missing_roms);
        assert!(!a.scale);
        assert!(a.dumps.is_empty());
        let a = TraceArgs::parse(
            &[
                "--arch",
                "x86_64",
                "--bless",
                "--dump",
                "59,899",
                "--timeout",
                "90",
                "--allow-missing-roms",
                "--scale",
            ],
            Arch::Aarch64,
        )
        .unwrap();
        assert_eq!(a.arch, Arch::X86_64);
        assert!(a.bless);
        assert_eq!(a.dumps, [59, 899]);
        assert_eq!(a.timeout, Duration::from_secs(90));
        assert!(a.allow_missing_roms);
        assert!(a.scale);
        assert_eq!(a.sets, None);
        let a = TraceArgs::parse(&["--sets", "/owner/sets"], Arch::Aarch64).unwrap();
        assert_eq!(a.sets.as_deref(), Some(Path::new("/owner/sets")));
        let a = TraceArgs::parse(&["--scale"], Arch::Aarch64).unwrap();
        assert_eq!(a.timeout, Duration::from_secs(SCALE_TIMEOUT_SECS));
        for bad in [
            &["--dump", "900"][..],
            &["--dump", "x"],
            &["--timeout", "0"],
            &["--arch"],
            &["--sets"],
            &["--images", "x"],
        ] {
            assert!(TraceArgs::parse(bad, Arch::Aarch64).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_scaled_case_fails_when_its_native_case_did_not_run() {
        let lines = |text: &str| -> Vec<String> { text.lines().map(str::to_owned).collect() };
        let scaled_case = SCALE_CASES[1];
        let scaled = scaled_case.scaled.unwrap();
        let alone = Output::parse(&lines(
            "TRACE beetle_psx_hw-gl-2x video 0-239 hardware 1280x960",
        ));
        let err = check_scaled(
            &scaled_case,
            scaled,
            &alone,
            "video 0-239 hardware 1280x960\n",
        )
        .unwrap_err();
        assert!(err.contains("beetle_psx_hw-gl did not run"), "{err}");
        let both = Output::parse(&lines(
            "TRACE beetle_psx_hw-gl video 0-239 hardware 640x480\n\
             TRACE beetle_psx_hw-gl-2x video 0-239 hardware 1280x960",
        ));
        assert_eq!(
            check_scaled(
                &scaled_case,
                scaled,
                &both,
                "video 0-239 hardware 1280x960\n"
            ),
            Ok(())
        );
        assert!(
            check_scaled(
                &scaled_case,
                scaled,
                &both,
                "video 0-239 hardware 640x480\n"
            )
            .is_err()
        );
        let live_case = SCALE_CASES[2];
        let live = live_case.scaled.unwrap();
        let unannounced = "video 0-120 hardware 640x480\nvideo 121-239 hardware 1280x960\n";
        assert!(check_scaled(&live_case, live, &both, unannounced).is_err());
        let announced = "video 0-120 hardware 640x480\nevent 121 av_info base=1280x960\n\
                         video 121-239 hardware 1280x960\n";
        assert_eq!(check_scaled(&live_case, live, &both, announced), Ok(()));
    }

    #[test]
    fn the_flycast_case_at_2x_is_checked_by_its_av_max() {
        let lines = |text: &str| -> Vec<String> { text.lines().map(str::to_owned).collect() };
        let case = SCALE_CASES[3];
        let scaled = case.scaled.unwrap();
        let output = Output::parse(&lines(
            "TRACE flycast-gl av base=640x480 max=853x853 aspect_milli=1333\n\
             TRACE flycast-gl video 1-239 hardware 640x480",
        ));
        let twice = "av base=640x480 max=1706x1706 aspect_milli=1333\n\
                     video 1-239 hardware 640x480\n";
        assert_eq!(check_scaled(&case, scaled, &output, twice), Ok(()));
        let same = "av base=640x480 max=853x853 aspect_milli=1333\n";
        assert!(check_scaled(&case, scaled, &output, same).is_err());
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("xtask-trace-{name}-{}", std::process::id()));
        recreate(&dir).unwrap();
        dir
    }

    #[test]
    fn roms_come_from_the_repository_or_the_cache_and_bad_ones_are_skipped() {
        let roms = temp_dir("roms");
        let rom_cache = temp_dir("rom-cache");
        let share = temp_dir("share");
        let nes = b"NES\x1a";
        let snes = b"SNES";
        let set = b"PK\x05\x06";
        write_bytes(&roms.join("nes/240pee.nes"), nes).unwrap();
        write_bytes(&rom_cache.join("240pSuite.sfc"), snes).unwrap();
        write_bytes(&rom_cache.join("robby.zip"), set).unwrap();
        write_bytes(&rom_cache.join("240pSuite-1.32.bin"), b"other").unwrap();
        let sums = format!(
            "{}  nes/240pee.nes\n{}  snes/240pSuite.sfc\n{}  megadrive/240pSuite-1.32.bin\n\
             {}  arcade/robby.zip\n",
            sha256::hex(nes),
            sha256::hex(snes),
            sha256::hex(b"md"),
            sha256::hex(set)
        );
        write_bytes(&roms.join("SHA256SUMS"), sums.as_bytes()).unwrap();
        let (cases, skipped) =
            stage_content(&CASES, &roms, &rom_cache, &share, &every_core()).unwrap();
        let names: Vec<&str> = cases.iter().map(|c| c.name).collect();
        assert_eq!(
            names,
            [
                "fceumm",
                "fceumm-zip",
                "snes9x",
                "snes9x-zip",
                "fbneo",
                "pcsx_rearmed",
                "beetle_psx_hw",
                "flycast",
                "flycast-gl"
            ]
        );
        assert_eq!(
            std::fs::read(share.join("roms/psx/neptron-bars.exe")).unwrap(),
            crate::os::psx_exe::program(),
            "the program that xtask writes needs no file and no checksum"
        );
        let names: Vec<&str> = skipped.iter().map(|s| s.case).collect();
        assert_eq!(names, ["genesis_plus_gx", "genesis_plus_gx-zip"]);
        assert!(
            skipped[0].reason.contains("has SHA-256"),
            "{}",
            skipped[0].reason
        );
        assert!(!skipped[0].missing, "a wrong ROM is not a missing ROM");
        assert_eq!(skip_failures(&skipped, cases.len(), true), 2);
        assert_eq!(
            std::fs::read(share.join("roms/nes/240pee.nes")).unwrap(),
            nes
        );
        assert_eq!(
            std::fs::read(share.join("roms/snes/240pSuite.sfc")).unwrap(),
            snes
        );
        assert_eq!(
            std::fs::read(share.join("roms/arcade/robby.zip")).unwrap(),
            set,
            "an arcade set is copied as it is, not packed again"
        );
        let zip = std::fs::read(share.join("zips/fceumm-zip.zip")).unwrap();
        assert_eq!(zip, trace::stored_zip("240pee.nes", nes).unwrap());

        std::fs::remove_dir_all(&rom_cache).unwrap();
        let (cases, skipped) =
            stage_content(&CASES, &roms, &rom_cache, &share, &every_core()).unwrap();
        assert_eq!(cases.len(), 6, "the generated programs need no ROM");
        assert_eq!(skipped.len(), 5);
        assert!(skipped.iter().all(|s| s.missing));
        assert_eq!(skip_failures(&skipped, cases.len(), false), 5);
        assert_eq!(skip_failures(&skipped, cases.len(), true), 0);
        let reason = &skipped[0].reason;
        assert!(
            reason.starts_with("240pSuite.sfc is missing")
                && reason.contains(&rom_cache.join("240pSuite.sfc").display().to_string()),
            "{reason}"
        );
        std::fs::remove_dir_all(&roms).unwrap();
        std::fs::remove_dir_all(&share).unwrap();
    }

    fn every_core() -> BTreeSet<String> {
        CASES.iter().map(|c| c.library.to_owned()).collect()
    }

    #[test]
    fn only_the_cases_of_the_cores_of_the_image_run() {
        let roms = temp_dir("image-roms");
        let rom_cache = temp_dir("image-rom-cache");
        let share = temp_dir("image-share");
        write_bytes(&roms.join("SHA256SUMS"), b"").unwrap();
        let pc = image_cores::read(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join(".."),
            Arch::X86_64,
        )
        .unwrap();
        let (cases, skipped) = stage_content(&CASES, &roms, &rom_cache, &share, &pc).unwrap();
        let names: Vec<&str> = cases.iter().map(|c| c.name).collect();
        assert_eq!(
            names,
            ["beetle_psx_hw", "flycast", "flycast-gl"],
            "pcsx_rearmed is not on the PC"
        );
        assert!(
            skipped.iter().all(|s| s.case != "pcsx_rearmed"),
            "a core that is not in the image is no skipped case"
        );
        let (cases, _) = stage_content(&case_list(true), &roms, &rom_cache, &share, &pc).unwrap();
        let names: Vec<&str> = cases.iter().map(|c| c.name).collect();
        assert_eq!(
            names,
            [
                "beetle_psx_hw",
                "flycast",
                "flycast-gl",
                "beetle_psx_hw-gl",
                "beetle_psx_hw-gl-2x",
                "beetle_psx_hw-gl-live",
                "flycast-gl-2x"
            ],
            "--scale adds the cases at 2x and their native case"
        );
        let fceumm: BTreeSet<String> = ["fceumm_libretro.so".to_owned()].into();
        let (cases, skipped) = stage_content(&CASES, &roms, &rom_cache, &share, &fceumm).unwrap();
        assert!(cases.is_empty());
        let names: Vec<&str> = skipped.iter().map(|s| s.case).collect();
        assert_eq!(names, ["fceumm", "fceumm-zip"]);
        for dir in [roms, rom_cache, share] {
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn missing_roms_are_allowed_only_with_the_option_and_never_for_an_empty_run() {
        let missing = |case| Skipped::new(case, "missing".to_owned(), true);
        let wrong = Skipped::new("fceumm", "wrong".to_owned(), false);
        let skipped = [missing("snes9x"), missing("genesis_plus_gx")];
        assert_eq!(skip_failures(&skipped, 2, false), 2);
        assert_eq!(skip_failures(&skipped, 2, true), 0);
        assert_eq!(skip_failures(&skipped, 0, true), 1, "nothing ran");
        assert_eq!(skip_failures(&[], 6, true), 0);
        assert_eq!(skip_failures(&[wrong], 2, true), 1, "a wrong ROM fails");
    }

    #[test]
    fn the_nes_rom_is_in_the_repository() {
        let roms = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/roms");
        assert!(roms.join("nes/240pee.nes").is_file());
        let share = temp_dir("repo-share");
        let no_cache = temp_dir("no-cache");
        let (cases, _) = stage_content(&CASES, &roms, &no_cache, &share, &every_core()).unwrap();
        let names: Vec<&str> = cases.iter().map(|c| c.name).collect();
        assert!(
            names.contains(&"fceumm") && names.contains(&"fceumm-zip"),
            "{names:?}"
        );
        std::fs::remove_dir_all(&share).unwrap();
        std::fs::remove_dir_all(&no_cache).unwrap();
    }

    #[test]
    fn the_rom_cache_is_in_the_machine_cache_unless_the_variable_names_one() {
        let cache = Cache {
            root: PathBuf::from("/c"),
        };
        assert_eq!(rom_cache_dir(&cache, None), Path::new("/c/test-roms"));
        let empty = std::ffi::OsString::new();
        assert_eq!(
            rom_cache_dir(&cache, Some(&empty)),
            Path::new("/c/test-roms")
        );
        let other = std::ffi::OsString::from("/roms");
        assert_eq!(rom_cache_dir(&cache, Some(&other)), Path::new("/roms"));
    }
}
