//! The trace of a GL core (tier T4): `cargo xtask core-trace` builds this
//! program for the guest and runs the cases of a core that asks for a GL
//! context. It hosts the core as the session does: the offer of the
//! display before the load, the context that the core asks for on the
//! display (`KmsDisplay`, software GL in the guest), and every core call
//! inside it. It writes the lines of `neptron_libretro::trace`.
//!
//! It also gives the facts that the GL path needs: the offer, the request,
//! the GL version that the core logs, the frame rate of each mode, the
//! size of a save state, the controllers of `SET_CONTROLLER_INFO`, the
//! device of each port, and the files that the core makes. The content
//! is a copy in a folder of its own, and the system folder holds an
//! invented file in place of the BIOS. Each file and folder of both
//! folders is listed before the open and after the unload, each file with
//! its hash: the run fails when an entry of the content folder changes,
//! goes or is new, or when a file of the system folder that was there
//! before changes or goes.
//!
//! Usage: `core_trace_gl --case NAME --core PATH --content PATH --ext
//! LIST --frames N --hash-every N --work DIR [--dump FRAME]...
//! [--option KEY=VALUE]... [--set-at FRAME:KEY=VALUE]... [--device PATH]`.
//! The options are held from the open, as the session holds the options
//! of the core file. A `--set-at` value goes to the core before the run
//! of frame `FRAME`, as a live change of a core option page does, and
//! writes a `set` line. Lines that start with `host ` depend on the
//! machine (the time of the frames, the GL versions of the offer and what
//! the core logs of the GL driver in `context_reset`), and `xtask` does
//! not compare them.

#![forbid(unsafe_code)]

use std::process::ExitCode;

fn main() -> ExitCode {
    #[cfg(target_os = "linux")]
    {
        linux::main()
    }
    #[cfg(not(target_os = "linux"))]
    {
        println!("core_trace_gl needs Linux and a DRM device; run it with cargo xtask core-trace");
        ExitCode::FAILURE
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::BTreeMap;
    use std::fs::OpenOptions;
    use std::os::fd::OwnedFd;
    use std::path::{Path, PathBuf};
    use std::process::ExitCode;
    use std::time::Instant;

    use neptron_backend::{ContextRequest, CoreRender, CoreRenderError};
    use neptron_kms::{KmsConfig, KmsDisplay};
    use neptron_libretro::trace::{
        AudioWindow, Fnv, TRACE_FORMAT, TraceOut, escape, event_text, file_name,
    };
    use neptron_libretro::{ContentRequest, Host, HostConfig, Video};
    use neptron_session::{CoreFolder, check_core_folder};
    use neptron_types::{Frame, GpuCaps, PixelFormat};

    const USAGE: &str = "usage: core_trace_gl --case NAME --core PATH --content PATH --ext LIST \
                         --frames N --hash-every N --work DIR [--dump FRAME]... \
                         [--option KEY=VALUE]... [--set-at FRAME:KEY=VALUE]... \
                         [--device PATH]";
    const DEVICE: &str = "/dev/dri/card0";
    /// The limits of a virtual display; the trace sets no mode.
    const CAPS: GpuCaps = GpuCaps {
        pclock_min_hz: 1_000_000,
        pclock_max_hz: 400_000_000,
        interlace: true,
        flip_per_field: false,
        pclock_grid: None,
        max_width: 3840,
        max_height: 2160,
    };
    /// The scan-out buffers, which the trace never shows.
    const BUFFER_WIDTH: u16 = 640;
    const BUFFER_HEIGHT: u16 = 480;
    /// The folder of the system folder that holds the Dreamcast BIOS.
    const BIOS_FOLDER: &str = "dc";
    /// An invented file in place of the BIOS, so the hash covers a file
    /// with the name of the real one. The core boots an ELF with its own
    /// BIOS and does not read it.
    const BIOS_STAND_IN: (&str, &[u8]) = ("dc_boot.bin", b"NEPTRON invented test bytes\n");

    struct Args {
        case: String,
        core: PathBuf,
        content: PathBuf,
        extensions: Vec<String>,
        frames: u32,
        hash_every: u32,
        work: PathBuf,
        dumps: Vec<u32>,
        options: Vec<(String, String)>,
        sets: Vec<(u32, String, String)>,
        device: PathBuf,
    }

    impl Args {
        fn parse(mut it: impl Iterator<Item = String>) -> Result<Self, String> {
            let mut case = None;
            let mut core = None;
            let mut content = None;
            let mut extensions = Vec::new();
            let mut frames = None;
            let mut hash_every = None;
            let mut work = None;
            let mut dumps = Vec::new();
            let mut options = Vec::new();
            let mut sets = Vec::new();
            let mut device = PathBuf::from(DEVICE);
            while let Some(arg) = it.next() {
                let mut value = || it.next().ok_or_else(|| format!("{arg} needs a value"));
                let number = |text: String| {
                    text.parse::<u32>()
                        .map_err(|_| format!("{arg} {text:?} is not a number"))
                };
                match arg.as_str() {
                    "--case" => case = Some(value()?),
                    "--core" => core = Some(PathBuf::from(value()?)),
                    "--content" => content = Some(PathBuf::from(value()?)),
                    "--ext" => extensions = value()?.split(',').map(str::to_owned).collect(),
                    "--frames" => frames = Some(number(value()?)?),
                    "--hash-every" => hash_every = Some(number(value()?)?.max(1)),
                    "--work" => work = Some(PathBuf::from(value()?)),
                    "--dump" => dumps.push(number(value()?)?),
                    "--device" => device = PathBuf::from(value()?),
                    "--option" => {
                        let text = value()?;
                        let (key, value) = text
                            .split_once('=')
                            .ok_or_else(|| format!("--option {text:?} is not KEY=VALUE"))?;
                        options.push((key.to_owned(), value.to_owned()));
                    }
                    "--set-at" => {
                        let text = value()?;
                        let bad = || format!("--set-at {text:?} is not FRAME:KEY=VALUE");
                        let (frame, pair) = text.split_once(':').ok_or_else(bad)?;
                        let (key, value) = pair.split_once('=').ok_or_else(bad)?;
                        let frame = frame.parse::<u32>().map_err(|_| bad())?;
                        sets.push((frame, key.to_owned(), value.to_owned()));
                    }
                    other => return Err(format!("unknown argument {other:?}")),
                }
            }
            let need = |name: &str| format!("{name} is missing");
            Ok(Self {
                case: case.ok_or_else(|| need("--case"))?,
                core: core.ok_or_else(|| need("--core"))?,
                content: content.ok_or_else(|| need("--content"))?,
                extensions,
                frames: frames.ok_or_else(|| need("--frames"))?,
                hash_every: hash_every.ok_or_else(|| need("--hash-every"))?,
                work: work.ok_or_else(|| need("--work"))?,
                dumps,
                options,
                sets,
                device,
            })
        }
    }

    pub fn main() -> ExitCode {
        let args = match Args::parse(std::env::args().skip(1)) {
            Ok(args) => args,
            Err(message) => {
                eprintln!("core_trace_gl: {message}\n{USAGE}");
                return ExitCode::from(2);
            }
        };
        let out = TraceOut::new(&args.case);
        if run(&args, &out) {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        }
    }

    /// The folders of a run.
    struct Folders {
        content: PathBuf,
        system: PathBuf,
        saves: PathBuf,
    }

    /// Makes the folders, copies the content and writes the stand-in of the
    /// BIOS. Returns the folders and the path of the copy.
    fn prepare(args: &Args) -> Result<(Folders, PathBuf), String> {
        let folders = Folders {
            content: args.work.join("content"),
            system: args.work.join("system"),
            saves: args.work.join("saves"),
        };
        let bios = folders.system.join(BIOS_FOLDER);
        for dir in [&folders.content, &bios, &folders.saves] {
            std::fs::create_dir_all(dir).map_err(|e| format!("make {}: {e}", dir.display()))?;
        }
        let copy = folders.content.join(file_name(&args.content));
        std::fs::copy(&args.content, &copy).map_err(|e| format!("copy the content: {e}"))?;
        std::fs::write(bios.join(BIOS_STAND_IN.0), BIOS_STAND_IN.1)
            .map_err(|e| format!("write the BIOS stand-in: {e}"))?;
        for (which, folder) in [
            (CoreFolder::System, &folders.system),
            (CoreFolder::Save, &folders.saves),
        ] {
            check_core_folder(which, folder, Some(&copy), &[]).map_err(|e| e.to_string())?;
        }
        Ok((folders, copy))
    }

    /// The length and the hash of each file below `root`, by its path from
    /// `root`. A folder is in the list too, as its path with a trailing
    /// `/` and zero for both, so an empty folder that the core makes shows.
    fn hashes(root: &Path) -> BTreeMap<String, (u64, u64)> {
        let mut files = BTreeMap::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let name = path
                    .strip_prefix(root)
                    .map_or_else(|_| path.clone(), Path::to_path_buf)
                    .display()
                    .to_string();
                if path.is_dir() {
                    files.insert(format!("{name}/"), (0, 0));
                    stack.push(path);
                } else if let Ok(bytes) = std::fs::read(&path) {
                    let mut h = Fnv::default();
                    h.bytes(&bytes);
                    files.insert(name, (bytes.len() as u64, h.0));
                }
            }
        }
        files
    }

    /// Prints one `file` line for each file of either list, and returns
    /// whether every file of `before` is still there with the same bytes.
    fn compare_files(
        out: &TraceOut<'_>,
        folder: &str,
        before: &BTreeMap<String, (u64, u64)>,
        after: &BTreeMap<String, (u64, u64)>,
    ) -> bool {
        let mut kept = true;
        let names: std::collections::BTreeSet<&String> =
            before.keys().chain(after.keys()).collect();
        for name in names {
            let state = match (before.get(name), after.get(name)) {
                (Some(b), Some(a)) if a == b => "kept",
                (Some(_), Some(_)) => "changed",
                (Some(_), None) => "removed",
                (None, _) => "new",
            };
            kept &= matches!(state, "kept" | "new");
            let size = after.get(name).map_or(0, |(size, _)| *size);
            out.line(&format!("file {folder}/{name} {state} bytes={size}"));
        }
        kept
    }

    fn open_display(path: &Path) -> Result<KmsDisplay, String> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|e| format!("open {}: {e}", path.display()))?;
        KmsDisplay::open(
            OwnedFd::from(file),
            KmsConfig {
                caps: CAPS,
                output: None,
                crt: false,
                buffer_width: BUFFER_WIDTH,
                buffer_height: BUFFER_HEIGHT,
                writeback: false,
                scanout: neptron_kms::ScanoutLayout::Auto,
            },
        )
        .map_err(|e| e.to_string())
    }

    fn run(args: &Args, out: &TraceOut<'_>) -> bool {
        out.line(&format!("format {TRACE_FORMAT}"));
        out.line(&format!("arch {}", std::env::consts::ARCH));
        out.line(&format!("core {}", file_name(&args.core)));
        out.line(&format!("content {}", file_name(&args.content)));
        out.line(&format!(
            "run frames={} hash_every={}",
            args.frames, args.hash_every
        ));
        let (folders, content) = match prepare(args) {
            Ok(prepared) => prepared,
            Err(e) => {
                out.line(&format!("error {}", escape(&e)));
                return false;
            }
        };
        let before = (hashes(&folders.content), hashes(&folders.system));
        let mut display = match open_display(&args.device) {
            Ok(display) => display,
            Err(e) => {
                out.line(&format!("error display {}", escape(&e)));
                return false;
            }
        };
        let ran = run_core(args, out, &mut display, &folders, &content);
        display.destroy();
        drop(display);
        let after = (hashes(&folders.content), hashes(&folders.system));
        let content_kept = compare_files(out, "content", &before.0, &after.0);
        // A new entry in the content folder is a fault too: the core must
        // write nothing next to the game.
        let content_same = content_kept && before.0 == after.0;
        let bios_kept = compare_files(out, "system", &before.1, &after.1);
        out.line(&format!("folder content unchanged={content_same}"));
        out.line(&format!("folder bios unchanged={bios_kept}"));
        for (name, (size, _)) in hashes(&folders.saves) {
            out.line(&format!("file saves/{name} new bytes={size}"));
        }
        out.line("end");
        ran && content_same && bios_kept
    }

    /// Opens the core, loads the content with the context it asks for,
    /// runs the frames and unloads it. Returns whether every step worked.
    fn run_core(
        args: &Args,
        out: &TraceOut<'_>,
        display: &mut KmsDisplay,
        folders: &Folders,
        content: &Path,
    ) -> bool {
        let offer = display.offer();
        out.offer(&offer);
        let config = HostConfig {
            system_dir: folders.system.clone(),
            save_dir: folders.saves.clone(),
        };
        // Held from the open, as the session holds them: a core can read
        // an option in `retro_init`.
        let mut host = match Host::open_holding(&args.core, config, &args.options) {
            Ok(host) => host,
            Err(e) => {
                out.line(&format!("open error {}", escape(&e.to_string())));
                return false;
            }
        };
        out.system(host.system_info());
        out.logs("open", host.logs());
        host.set_hw_offer(offer);
        let loaded = host.load_game(Some(ContentRequest {
            path: content,
            extensions: &args.extensions,
        }));
        out.logs("load", host.logs());
        out.line(&format!("options held={}", args.options.len()));
        for error in host.held_option_report() {
            out.line(&format!("option error {}", escape(&error.to_string())));
        }
        if let Some(refusal) = host.hw_refusal() {
            out.line(&format!("hw_refusal {refusal:?}"));
        }
        let av = match loaded {
            Ok(av) => av,
            Err(e) => {
                out.line(&format!("load error {}", escape(&e.to_string())));
                return false;
            }
        };
        out.av(&av);
        out.line(&format!("pixel_format {:?}", host.pixel_format()));
        out.controllers(host.controllers(), &host.port_devices());
        let Some(request) = host.hw_request() else {
            out.line("error the core asked for no GL context");
            return false;
        };
        out.line(&format!("hw_request {request:?}"));
        let max = (av.geometry.max_width, av.geometry.max_height);
        let ran = match start(display, &mut host, &request, max) {
            Ok(()) => {
                out.driver_logs("context_reset", host.logs());
                run_frames(args, out, display, &mut host, request)
            }
            Err(e) => {
                out.line(&format!("error context {}", escape(&e)));
                false
            }
        };
        if ran {
            state_size(out, display, &mut host);
        }
        if display.begin().is_ok() {
            // The run ends; a core that fails here still unloads next.
            let _ = host.context_destroy();
        }
        drop(host);
        ran
    }

    /// Makes the context and calls `context_reset` inside it.
    fn start(
        display: &mut KmsDisplay,
        host: &mut Host,
        request: &ContextRequest,
        (width, height): (u16, u16),
    ) -> Result<(), String> {
        let target = display
            .create(request, width, height)
            .map_err(|e| e.to_string())?;
        host.set_hw_target(target.framebuffer, target.lookup);
        display.begin().map_err(|e| e.to_string())?;
        let reset = host.context_reset().map_err(|e| e.to_string());
        let status = display.end().map_err(|e| e.to_string())?;
        reset?;
        if status.context_lost {
            return Err("the context was lost in context_reset".to_owned());
        }
        Ok(())
    }

    fn state_size(out: &TraceOut<'_>, display: &mut KmsDisplay, host: &mut Host) {
        if display.begin().is_err() {
            out.line("state_size error the context does not begin");
            return;
        }
        let size = host.state_size();
        // The size is read; a fault of the end shows in the next call.
        let _ = display.end();
        match size {
            Ok(size) => out.line(&format!("state_size {size}")),
            Err(e) => out.line(&format!("state_size error {}", escape(&e.to_string()))),
        }
    }

    fn run_frames(
        args: &Args,
        out: &TraceOut<'_>,
        display: &mut KmsDisplay,
        host: &mut Host,
        request: ContextRequest,
    ) -> bool {
        let mut audio = AudioWindow::default();
        let mut shown: Option<(u32, String)> = None;
        let mut last: Option<(u16, u16)> = None;
        let mut pixels = Vec::new();
        let mut gl_errors = 0u32;
        let started = Instant::now();
        for frame_no in 0..args.frames {
            if let Err(e) = display.begin() {
                out.line(&format!(
                    "error begin {frame_no} {}",
                    escape(&e.to_string())
                ));
                return false;
            }
            for (_, key, value) in args.sets.iter().filter(|(at, _, _)| *at == frame_no) {
                match host.set_option(key, value) {
                    Ok(()) => out.line(&format!("set {frame_no} {key}={}", escape(value))),
                    Err(e) => out.line(&format!(
                        "set {frame_no} {key} error {}",
                        escape(&e.to_string())
                    )),
                }
            }
            let output = match host.run_frame() {
                Ok(output) => output,
                Err(e) => {
                    out.line(&format!("error run_frame {frame_no} {e}"));
                    return false;
                }
            };
            for event in output.events {
                out.line(&format!("event {frame_no} {}", event_text(event)));
            }
            out.logs(&frame_no.to_string(), output.logs);
            audio.add(output.audio);
            let now = match output.video {
                Video::Hardware { width, height } => {
                    last = Some((width, height));
                    format!("hardware {width}x{height}")
                }
                Video::Duplicate(_) => "duplicate".to_owned(),
                Video::Missing => "missing".to_owned(),
                Video::Frame(f) => format!("memory frame {}x{}", f.width, f.height),
                Video::Rejected(fault) => format!("rejected {}", escape(&fault.to_string())),
            };
            match display.end() {
                Ok(status) if status.context_lost => {
                    out.line(&format!("error context lost {frame_no}"));
                    return false;
                }
                Ok(status) => gl_errors = gl_errors.saturating_add(status.gl_errors),
                Err(e) => {
                    out.line(&format!("error end {frame_no} {}", escape(&e.to_string())));
                    return false;
                }
            }
            match &shown {
                Some((_, kind)) if *kind == now => {}
                _ => {
                    if let Some((start, kind)) = shown.take() {
                        out.line(&format!("video {start}-{} {kind}", frame_no - 1));
                    }
                    shown = Some((frame_no, now));
                }
            }
            let hash_point = (frame_no + 1) % args.hash_every == 0;
            if hash_point || args.dumps.contains(&frame_no) {
                picture(
                    out,
                    display,
                    (frame_no, hash_point),
                    last,
                    request,
                    &mut pixels,
                    &args.dumps,
                );
            }
            if hash_point {
                out.line(&audio.finish(frame_no));
            }
        }
        if let Some((start, kind)) = shown {
            out.line(&format!(
                "video {start}-{} {kind}",
                args.frames.saturating_sub(1)
            ));
        }
        out.line(&format!("gl_errors {gl_errors}"));
        out.line(&format!(
            "host timing frames={} elapsed_ms={}",
            args.frames,
            started.elapsed().as_millis()
        ));
        true
    }

    /// Reads the last picture of the core back and prints its hash, its
    /// dump, or both. The read back stalls the GPU, so it runs only at a
    /// hash point or a dump.
    fn picture(
        out: &TraceOut<'_>,
        display: &mut KmsDisplay,
        (frame_no, hash_point): (u32, bool),
        last: Option<(u16, u16)>,
        request: ContextRequest,
        pixels: &mut Vec<u8>,
        dumps: &[u32],
    ) {
        let Some((width, height)) = last else {
            if hash_point {
                out.line(&format!("picture {frame_no} none"));
            }
            return;
        };
        pixels.resize(usize::from(width) * usize::from(height) * 4, 0);
        if let Err(e) = read_back(display, pixels, (width, height), request) {
            out.line(&format!(
                "picture {frame_no} error {}",
                escape(&e.to_string())
            ));
            return;
        }
        let frame = Frame {
            data: pixels,
            width,
            height,
            pitch: usize::from(width) * 4,
            format: PixelFormat::Xrgb8888,
        };
        if hash_point {
            let mut h = Fnv::default();
            h.bytes(frame.data);
            out.line(&format!("picture {frame_no} {width}x{height} {:016x}", h.0));
        }
        if dumps.contains(&frame_no) {
            out.dump(frame_no, &frame);
        }
    }

    fn read_back(
        display: &mut KmsDisplay,
        pixels: &mut [u8],
        (width, height): (u16, u16),
        request: ContextRequest,
    ) -> Result<(), CoreRenderError> {
        display.read_back(pixels, width, height, request.origin)
    }
}
