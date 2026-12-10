//! The pure parts of `cargo xtask core-trace`: the cases, the guest script,
//! the split of the guest output into traces, the comparison with the
//! committed traces, the ROM checksums, and the zip and image files that
//! the check writes.

use std::collections::BTreeMap;
use std::path::Path;

use super::Arch;

/// Frames that each case runs: 15 s of a 60 Hz system. The input scripts
/// reach the audio sync test at about frame 450, and it beeps a few times
/// before the end.
pub const FRAMES: u32 = 900;
/// A frame hash and an audio hash every this many frames.
pub const HASH_EVERY: u32 = 30;
/// Where the image installs the cores.
pub const CORE_DIR: &str = "/usr/lib/libretro";
/// Where the guest finds the shared directory.
pub const GUEST_SHARE: &str = "/mnt/host";
/// The program that the guest runs, in the shared directory.
pub const PROGRAM: &str = "core_trace";
/// The program that the guest runs for a case with a GL context: the
/// example `core_trace_gl` of `apps/neptron`, which hosts the core on the
/// display as the session does.
pub const PROGRAM_GL: &str = "core_trace_gl";
/// Frames of a case with a GL context: software GL in the guest draws a
/// Dreamcast frame in about a tenth of a second.
pub const GL_FRAMES: u32 = 240;
/// The trace lines that depend on the machine, as the arch line does: the
/// time of a run, and the facts of the GL driver of the guest
/// (`HOST_PREFIX` of `neptron_libretro::trace`, which `xtask` does not
/// depend on). The comparison skips them.
pub const HOST_PREFIX: &str = "host ";
/// The frame of the state of the save state round trip: after the input
/// of every case.
pub const STATE_AT: u32 = 450;
/// The frame where the round trip stops: 3 s of frames after the state.
pub const STATE_TO: u32 = 630;
/// The suffix of the case name of the save run of a round trip.
pub const STATE_SAVE_SUFFIX: &str = ".state";
/// The suffix of the case name of the fresh run of a round trip.
pub const STATE_FRESH_SUFFIX: &str = ".fresh";
/// The trace line that names the architecture. The comparison skips it:
/// the traces must be equal on every architecture.
pub const ARCH_PREFIX: &str = "arch ";

/// One core, one content file and one input script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Case {
    /// The case name, also the trace file name.
    pub name: &'static str,
    /// The core library in [`CORE_DIR`].
    pub library: &'static str,
    /// The ROM, relative to `tests/roms`.
    pub rom: &'static str,
    /// The extensions of the system, as in `data/systems`.
    pub extensions: &'static str,
    /// Load the ROM from a zip file that holds it, not from the plain file.
    pub zip: bool,
    /// Button presses on port 0: `FRAME:BUTTON[+BUTTON...]:FRAMES`.
    pub presses: &'static [&'static str],
    /// What the load of the content does in the trace host.
    pub load: Load,
    /// The case draws at an internal resolution above native; `None` for
    /// a case at the default of the core, which is native.
    pub scaled: Option<Scaled>,
    /// The options that a GL case holds after the options of its core
    /// file, each in place of the value of the core file
    /// ([`held_options`]).
    pub held: &'static [(&'static str, &'static str)],
    /// The trace is stored once for each guest architecture
    /// ([`Case::trace_file`]), not once for all, because the case is exact
    /// on each architecture but not equal between them. For `flycast-gl`
    /// and `flycast-gl-2x` the sound count of three windows differs by one
    /// or two stereo frames. An x86\_64 run with the GL driver of the
    /// aarch64 guest (`GALLIUM_DRIVER=softpipe`) gave the same counts as
    /// with `llvmpipe`, so the cause is code of the host architecture in
    /// the core, likely its SH4 recompiler, which can end a frame at
    /// another emulated cycle (`tests/traces/README.md`).
    pub per_arch: bool,
}

/// A case at an internal resolution: the option of the core file
/// (`[internal_resolution]` in `data/cores`) set to the value of scale `k`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scaled {
    /// The case of the same core and content at native.
    pub native: &'static str,
    /// The scale: each side of a frame is `k` times the side at native.
    pub k: u8,
    /// The core option and its value for `k`.
    pub option: (&'static str, &'static str),
    /// The frame before which the value goes to the core, as a live change
    /// of a core option page; `None` to hold it from the open. Only
    /// [`PROGRAM_GL`] takes a live change.
    pub at: Option<u32>,
    /// What in the trace shows that the core took the value.
    pub proof: Proof,
}

/// What in a trace shows that a core took its internal resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Proof {
    /// The steady frames are `k` times the size of the frames at native.
    Frames,
    /// The maximum size of the `av` line is `k` times the one at native.
    /// Flycast draws a frame at its internal resolution only for a 3D
    /// frame of the PowerVR. The test program writes the frame buffer
    /// itself, which Flycast shows at the size that the frame buffer
    /// registers give, at every scale (`renderFramebuffer` in
    /// `core/hw/pvr/Renderer_if.cpp`). The maximum of its AV info comes
    /// from the internal resolution (`retro_get_system_av_info`).
    AvMax,
}

/// The frame of the live change of the scale: half the frames of a GL case.
pub const LIVE_SCALE_AT: u32 = GL_FRAMES / 2;

/// What the load of the content of a case does in the trace host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Load {
    /// The core loads the content and runs [`FRAMES`] frames.
    Runs,
    /// The core asks for a GL context, which the trace host does not
    /// offer, and refuses the load: the trace ends with `exit 1` and has
    /// no frames and no save state run.
    RefusedWithNoGl,
    /// The core draws with GL: [`PROGRAM_GL`] runs it for [`GL_FRAMES`]
    /// frames on the display of the guest, with no save state run.
    RunsWithGl,
}

const NES_PRESSES: &[&str] = &[
    "120:b:6",
    "240:right:6",
    "260:down:4",
    "272:down:4",
    "284:down:4",
    "296:down:4",
    "308:down:4",
    "320:down:4",
    "332:down:4",
    "344:down:4",
    "356:down:4",
    "368:down:4",
    "400:a:6",
    "460:a:6",
];
const SNES_PRESSES: &[&str] = &[
    "240:down:6",
    "270:down:6",
    "300:a:6",
    "340:down:6",
    "380:a:6",
];
const MD_PRESSES: &[&str] = &[
    "240:down:6",
    "270:down:6",
    "300:y:6",
    "340:down:6",
    "380:y:6",
];
/// FinalBurn Neo maps the coin to Select. A coin and a start leave the
/// attract mode, so the trace holds game frames and their audio too.
const ARCADE_PRESSES: &[&str] = &["300:select:6", "360:start:6"];

/// The PlayStation cores get no input: the test program only draws.
const PSX_PRESSES: &[&str] = &[];

/// Every case. A zip case runs the same script as the plain case of its
/// core, so its frames and audio must be the same.
pub const CASES: [Case; 11] = [
    Case {
        name: "fceumm",
        library: "fceumm_libretro.so",
        rom: "nes/240pee.nes",
        extensions: "nes,zip",
        zip: false,
        presses: NES_PRESSES,
        load: Load::Runs,
        scaled: None,
        held: &[],
        per_arch: false,
    },
    Case {
        name: "fceumm-zip",
        library: "fceumm_libretro.so",
        rom: "nes/240pee.nes",
        extensions: "nes,zip",
        zip: true,
        presses: NES_PRESSES,
        load: Load::Runs,
        scaled: None,
        held: &[],
        per_arch: false,
    },
    Case {
        name: "snes9x",
        library: "snes9x_libretro.so",
        rom: "snes/240pSuite.sfc",
        extensions: "bs,fig,sfc,smc,swc,zip",
        zip: false,
        presses: SNES_PRESSES,
        load: Load::Runs,
        scaled: None,
        held: &[],
        per_arch: false,
    },
    Case {
        name: "snes9x-zip",
        library: "snes9x_libretro.so",
        rom: "snes/240pSuite.sfc",
        extensions: "bs,fig,sfc,smc,swc,zip",
        zip: true,
        presses: SNES_PRESSES,
        load: Load::Runs,
        scaled: None,
        held: &[],
        per_arch: false,
    },
    Case {
        name: "genesis_plus_gx",
        library: "genesis_plus_gx_libretro.so",
        rom: "megadrive/240pSuite-1.32.bin",
        extensions: "bin,gen,md,sg,smd,zip",
        zip: false,
        presses: MD_PRESSES,
        load: Load::Runs,
        scaled: None,
        held: &[],
        per_arch: false,
    },
    Case {
        name: "genesis_plus_gx-zip",
        library: "genesis_plus_gx_libretro.so",
        rom: "megadrive/240pSuite-1.32.bin",
        extensions: "bin,gen,md,sg,smd,zip",
        zip: true,
        presses: MD_PRESSES,
        load: Load::Runs,
        scaled: None,
        held: &[],
        per_arch: false,
    },
    // An arcade set is a zip file that the core opens itself, so the
    // plain case already loads a zip and has no zip twin.
    Case {
        name: "fbneo",
        library: "fbneo_libretro.so",
        rom: "arcade/robby.zip",
        extensions: "zip",
        zip: false,
        presses: ARCADE_PRESSES,
        load: Load::Runs,
        scaled: None,
        held: &[],
        per_arch: false,
    },
    // The PlayStation program is written by `xtask` (`psx_exe`), so it is
    // in no checksum list. With no BIOS file each core runs it with its
    // own fall-back BIOS.
    Case {
        name: "pcsx_rearmed",
        library: "pcsx_rearmed_libretro.so",
        rom: super::psx_exe::PATH,
        extensions: "exe",
        zip: false,
        presses: PSX_PRESSES,
        load: Load::Runs,
        scaled: None,
        held: &[],
        per_arch: false,
    },
    Case {
        name: "beetle_psx_hw",
        library: "mednafen_psx_hw_libretro.so",
        rom: super::psx_exe::PATH,
        extensions: "exe",
        zip: false,
        presses: PSX_PRESSES,
        load: Load::Runs,
        scaled: None,
        held: &[],
        per_arch: false,
    },
    // Flycast reads only the extension of the content before it asks for
    // a GL context, and with no GL it refuses the load, so the content is
    // a stub that `xtask` writes and no Dreamcast program.
    Case {
        name: "flycast",
        library: "flycast_libretro.so",
        rom: DREAMCAST_STUB_PATH,
        extensions: "chd,cdi,gdi,cue,m3u,elf",
        zip: false,
        presses: &[],
        load: Load::RefusedWithNoGl,
        scaled: None,
        held: &[],
        per_arch: false,
    },
    // The program is written by `xtask` (`dc_elf`). An ELF boots with the
    // own BIOS of the core, so the case needs no BIOS file.
    Case {
        name: "flycast-gl",
        library: "flycast_libretro.so",
        rom: super::dc_elf::PATH,
        extensions: "chd,cdi,gdi,cue,m3u,elf",
        zip: false,
        presses: &[],
        load: Load::RunsWithGl,
        scaled: None,
        held: NO_EMULATOR_THREAD,
        per_arch: true,
    },
];

/// The cases at an internal resolution, with the core file options that
/// the session holds, as the product runs them: Beetle PSX HW with its GL
/// renderer at native, at 2x from the open and with a live change to 2x,
/// and Flycast at 2x from the open. They run only with
/// `core-trace --scale`. Each Beetle case has one committed trace, of
/// aarch64; Flycast has one for each architecture, as `flycast-gl`. They
/// stay out of the plain run for two reasons: the GL driver of the x86_64
/// guest (llvmpipe, not softpipe) gives other pictures, so the Beetle
/// traces differ between the architectures, and the three Beetle cases
/// take about seven minutes of software GL.
///
/// Beetle runs with GL, as on the PC: with the renderer `hardware_gl`
/// and no GL context it falls back to software, which takes the scale
/// only at a later options update. Flycast has no live case: its frames
/// of the test program never show the scale (see [`Proof::AvMax`]), and
/// it announces a new size only at a 3D frame.
pub const SCALE_CASES: [Case; 4] = [
    Case {
        name: "beetle_psx_hw-gl",
        library: "mednafen_psx_hw_libretro.so",
        rom: super::psx_exe::PATH,
        extensions: "exe",
        zip: false,
        presses: PSX_PRESSES,
        load: Load::RunsWithGl,
        scaled: None,
        held: &[],
        per_arch: false,
    },
    Case {
        name: "beetle_psx_hw-gl-2x",
        library: "mednafen_psx_hw_libretro.so",
        rom: super::psx_exe::PATH,
        extensions: "exe",
        zip: false,
        presses: PSX_PRESSES,
        load: Load::RunsWithGl,
        scaled: Some(Scaled {
            native: "beetle_psx_hw-gl",
            k: 2,
            option: ("beetle_psx_hw_internal_resolution", "2x"),
            at: None,
            proof: Proof::Frames,
        }),
        held: &[],
        per_arch: false,
    },
    Case {
        name: "beetle_psx_hw-gl-live",
        library: "mednafen_psx_hw_libretro.so",
        rom: super::psx_exe::PATH,
        extensions: "exe",
        zip: false,
        presses: PSX_PRESSES,
        load: Load::RunsWithGl,
        scaled: Some(Scaled {
            native: "beetle_psx_hw-gl",
            k: 2,
            option: ("beetle_psx_hw_internal_resolution", "2x"),
            at: Some(LIVE_SCALE_AT),
            proof: Proof::Frames,
        }),
        held: &[],
        per_arch: false,
    },
    Case {
        name: "flycast-gl-2x",
        library: "flycast_libretro.so",
        rom: super::dc_elf::PATH,
        extensions: "chd,cdi,gdi,cue,m3u,elf",
        zip: false,
        presses: &[],
        load: Load::RunsWithGl,
        scaled: Some(Scaled {
            native: "flycast-gl",
            k: 2,
            option: ("reicast_internal_resolution", "1280x960"),
            at: None,
            proof: Proof::AvMax,
        }),
        held: NO_EMULATOR_THREAD,
        per_arch: true,
    },
];

/// The content of the Flycast case, relative to `tests/roms`: a stub that
/// the core never reads, since it refuses the load first.
pub const DREAMCAST_STUB_PATH: &str = "dreamcast/neptron-stub.elf";

/// The bytes of the Dreamcast stub: an ELF magic and no program.
const DREAMCAST_STUB: &[u8] = b"\x7fELF neptron trace stub\n";

/// The content of a case that `xtask` writes itself, not a file of
/// `tests/roms` or the cache.
pub fn generated_content(rom: &str) -> Option<Vec<u8>> {
    match rom {
        super::psx_exe::PATH => Some(super::psx_exe::program()),
        super::dc_elf::PATH => Some(super::dc_elf::program()),
        DREAMCAST_STUB_PATH => Some(DREAMCAST_STUB.to_vec()),
        _ => None,
    }
}

impl Case {
    /// The case at native of a case at an internal resolution.
    pub fn native(&self) -> Option<&'static Case> {
        let scaled = self.scaled?;
        CASES
            .iter()
            .chain(&SCALE_CASES)
            .find(|c| c.name == scaled.native)
    }

    /// The name of the core file in `data/cores`: the case name up to its
    /// first `-`.
    pub fn core_file(&self) -> &'static str {
        self.name.split('-').next().unwrap_or(self.name)
    }

    /// The case has a save state round trip: a plain case that runs with
    /// no GL context, at native. The scale does not change the rule after
    /// a load, so a case at an internal resolution has none.
    pub fn has_state_run(&self) -> bool {
        !self.zip && self.load == Load::Runs && self.scaled.is_none()
    }

    /// The file name of the committed trace of the case on `arch`, in
    /// `tests/traces`: `<name>.<arch>.trace` for a [`Case::per_arch`]
    /// case, `<name>.trace` for every other case, which must be equal on
    /// every architecture.
    pub fn trace_file(&self, arch: Arch) -> String {
        if self.per_arch {
            format!("{}.{}.trace", self.name, arch.name())
        } else {
            format!("{}.trace", self.name)
        }
    }

    /// The plain case of a zip case.
    pub fn plain(&self) -> Option<&'static Case> {
        if !self.zip {
            return None;
        }
        CASES.iter().find(|c| !c.zip && c.rom == self.rom)
    }

    /// The zip file of this case in the shared directory.
    pub fn zip_name(&self) -> String {
        format!("zips/{}.zip", self.name)
    }

    /// The content path in the guest.
    pub fn guest_content(&self) -> String {
        if self.zip {
            format!("{GUEST_SHARE}/{}", self.zip_name())
        } else {
            format!("{GUEST_SHARE}/roms/{}", self.rom)
        }
    }

    /// The last line of the trace of a run that went as the case expects.
    pub fn exit_line(&self) -> &'static str {
        match self.load {
            Load::Runs | Load::RunsWithGl => "exit 0",
            Load::RefusedWithNoGl => "exit 1",
        }
    }

    /// The file name of the ROM.
    pub fn rom_file(&self) -> &'static str {
        self.rom.rsplit('/').next().unwrap_or(self.rom)
    }
}

/// The values of the `[options]` table of a core file of `data/cores`,
/// which the session holds for every game of the core. A GL case runs
/// with them, so the files that the core makes are the files of the
/// product. A value with a single quote cannot go into the guest script
/// and is an error.
///
/// # Errors
///
/// The text of the parse error, or the key whose value has a quote.
pub fn core_options(core_file: &str) -> Result<Vec<(String, String)>, String> {
    let table: toml::Table = core_file.parse().map_err(|e| format!("{e}"))?;
    let Some(options) = table.get("options").and_then(toml::Value::as_table) else {
        return Ok(Vec::new());
    };
    options
        .iter()
        .map(|(key, value)| {
            let value = value
                .as_str()
                .ok_or_else(|| format!("option {key} is not a string"))?;
            if key.contains('\'') || value.contains('\'') {
                return Err(format!("option {key} has a single quote"));
            }
            Ok((key.clone(), value.to_owned()))
        })
        .collect()
}

/// The options of a Flycast case that runs the emulator on the frame
/// thread.
///
/// Flycast runs the emulator on a thread of its own by default
/// (`config::ThreadedRendering` in `core/cfg/option.cpp`). The thread
/// starts in `retro_load_game` and writes the sound into a buffer that
/// `retro_run` takes, so the sound of each frame depends on the race
/// between that thread and the frame thread: on aarch64, where the GL
/// context takes long to make, the first 30 frames hold 23868 stereo
/// frames, on a fast x86\_64 guest 22659. With the option disabled,
/// `retro_run` runs the emulator to the next frame itself, and the trace
/// is the same at every speed.
pub const NO_EMULATOR_THREAD: &[(&str, &str)] = &[("reicast_threaded_rendering", "disabled")];

/// The options that `case` holds from the open: none for a case with no
/// GL context; else `core_file` ([`core_options`] of its core file), then
/// [`Case::held`], then the option of a [`Scaled`] case that holds its
/// scale from the open. A later option replaces an earlier one with the
/// same key, so the scale option wins over a `held` entry of its key.
pub fn held_options<'a>(
    case: &'a Case,
    core_file: &'a [(String, String)],
) -> Vec<(&'a str, &'a str)> {
    if case.load != Load::RunsWithGl {
        return Vec::new();
    }
    let opened = case.scaled.filter(|s| s.at.is_none()).map(|s| s.option);
    let later: Vec<(&str, &str)> = case
        .held
        .iter()
        .copied()
        .filter(|(key, _)| opened.is_none_or(|(k, _)| k != *key))
        .chain(opened)
        .collect();
    core_file
        .iter()
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .filter(|(key, _)| later.iter().all(|(k, _)| k != key))
        .chain(later.iter().copied())
        .collect()
}

/// The shell script that the guest runs: one process for each case, since
/// a process hosts one core. Each case ends with its exit code in the trace.
/// A GL case also holds the options of its core file in `gl_options`, by
/// [`Case::core_file`] ([`core_options`]).
pub fn guest_script(
    cases: &[Case],
    dumps: &[u32],
    gl_options: &BTreeMap<String, Vec<(String, String)>>,
) -> String {
    let mut s = String::from("#!/bin/sh\ncd /\nrm -rf /tmp/core-trace\n");
    for case in cases {
        let (program, frames) = match case.load {
            Load::RunsWithGl => (PROGRAM_GL, GL_FRAMES),
            Load::Runs | Load::RefusedWithNoGl => (PROGRAM, FRAMES),
        };
        let mut words = vec![
            format!("{GUEST_SHARE}/{program}"),
            "--case".to_owned(),
            case.name.to_owned(),
            "--core".to_owned(),
            format!("{CORE_DIR}/{}", case.library),
            "--content".to_owned(),
            case.guest_content(),
            "--ext".to_owned(),
            case.extensions.to_owned(),
            "--frames".to_owned(),
            frames.to_string(),
            "--hash-every".to_owned(),
            HASH_EVERY.to_string(),
            "--work".to_owned(),
            format!("/tmp/core-trace/{}", case.name),
        ];
        for press in case.presses {
            words.push("--press".to_owned());
            words.push((*press).to_owned());
        }
        let core_file = gl_options
            .get(case.core_file())
            .map_or(&[][..], Vec::as_slice);
        for (key, value) in held_options(case, core_file) {
            words.push("--option".to_owned());
            words.push(format!("'{key}={value}'"));
        }
        if let Some(Scaled {
            option: (key, value),
            at: Some(at),
            ..
        }) = case.scaled
        {
            words.push("--set-at".to_owned());
            words.push(format!("'{at}:{key}={value}'"));
        }
        if !case.zip {
            for frame in dumps {
                words.push("--dump".to_owned());
                words.push(frame.to_string());
            }
        }
        s.push_str(&words.join(" "));
        s.push_str(&format!("\necho \"TRACE {} exit $?\"\n", case.name));
    }
    s
}

/// The guest script of the save state round trips: two processes for each
/// plain case of `cases`. The sound of a run from frame `stream_from` on
/// is also hashed as one stream.
pub fn state_script(cases: &[Case], stream_from: u32) -> String {
    let mut s = String::new();
    for case in cases.iter().filter(|c| c.has_state_run()) {
        let file = format!("/tmp/core-trace/{}-state/state.bin", case.name);
        for (suffix, mode) in [
            (STATE_SAVE_SUFFIX, "--state-save"),
            (STATE_FRESH_SUFFIX, "--state-load"),
        ] {
            let name = format!("{}{suffix}", case.name);
            let mut words = vec![
                format!("{GUEST_SHARE}/{PROGRAM}"),
                "--case".to_owned(),
                name.clone(),
                "--core".to_owned(),
                format!("{CORE_DIR}/{}", case.library),
                "--content".to_owned(),
                case.guest_content(),
                "--ext".to_owned(),
                case.extensions.to_owned(),
                "--frames".to_owned(),
                STATE_TO.to_string(),
                "--hash-every".to_owned(),
                HASH_EVERY.to_string(),
                "--work".to_owned(),
                format!("/tmp/core-trace/{}-state", case.name),
                "--state-at".to_owned(),
                STATE_AT.to_string(),
                "--state-stream-from".to_owned(),
                stream_from.to_string(),
                mode.to_owned(),
                file.clone(),
            ];
            for press in case.presses {
                words.push("--press".to_owned());
                words.push((*press).to_owned());
            }
            s.push_str(&words.join(" "));
            s.push_str(&format!("\necho \"TRACE {name} exit $?\"\n"));
        }
    }
    s
}

/// The rule of the session after a load, which hides what a core does in
/// its first frames: core-trace takes it from `neptron-session`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct AfterLoadRule {
    /// Core frames after a load whose picture is not shown.
    pub hidden_frames: u32,
    /// Core frames after a load whose sound is silent.
    pub silent_frames: u32,
}

/// One frame of a run: picture hash, sound hash, stereo frames, peak.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RunFrame {
    picture: String,
    sound: String,
    peak: u32,
}

/// What the save state round trip of one core gave against the rule
/// after a load (`docs/spec/save-states.md`, section 12).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct StateCheck {
    /// The size of the state, raw and deflated at level 1.
    pub size: Option<u64>,
    pub deflate: Option<u64>,
    /// The frames of the first run.
    pub frames: usize,
    /// Why the run does not keep the rule; empty when it does.
    pub faults: Vec<String>,
    /// The differences before the settle points, for
    /// `tests/traces/<case>.state`.
    pub summary: Vec<String>,
}

impl StateCheck {
    /// The runs keep the rule.
    pub fn exact(&self) -> bool {
        self.faults.is_empty() && self.frames > 0
    }
}

fn run_frames(lines: &[String], what: &str) -> BTreeMap<u32, RunFrame> {
    lines
        .iter()
        .filter_map(|l| {
            let mut words = l.strip_prefix(what)?.strip_prefix(' ')?.split(' ');
            let frame = words.next()?.parse().ok()?;
            let picture = words.next()?.to_owned();
            let sound = words.next()?.to_owned();
            let _samples = words.next()?;
            let peak = words.next()?.parse().ok()?;
            Some((
                frame,
                RunFrame {
                    picture,
                    sound,
                    peak,
                },
            ))
        })
        .collect()
}

fn stream(lines: &[String], what: &str) -> Vec<String> {
    let key = format!("{what}_stream ");
    lines
        .iter()
        .filter_map(|l| Some(l.strip_prefix(&key)?.split_once(' ')?.1.to_owned()))
        .collect()
}

fn stream_frames(lines: &[String], what: &str) -> Option<u64> {
    let key = format!("{what}_stream_frames ");
    lines
        .iter()
        .find_map(|l| l.strip_prefix(&key)?.parse().ok())
}

/// The sound stream of a core whose sound after the silent frames is not
/// the sound of the reference: a fixed stream of its own, the same sound
/// at another phase of the synthesis. The same-process stream and the
/// fresh stream are equal block for block, and the summary keeps them
/// with their difference from the reference, so the stored file holds
/// them exactly.
fn phase_check(save: &[String], fresh: &[String], check: &mut StateCheck) {
    let first = stream(save, "first");
    let again = stream(save, "again");
    let fresh_blocks = stream(fresh, "fresh");
    if again.is_empty() || again != fresh_blocks {
        check
            .faults
            .push("the sound stream of the fresh run differs from the same-process run".to_owned());
    }
    let (reference, after) = (stream_frames(save, "first"), stream_frames(save, "again"));
    if stream_frames(fresh, "fresh") != after {
        check
            .faults
            .push("the stereo frames of the fresh stream differ".to_owned());
    }
    let differ = (0..first.len().max(again.len()))
        .filter(|&i| first.get(i) != again.get(i))
        .count();
    if differ == 0 && reference == after {
        check
            .faults
            .push("the sound differs per frame, but its stream equals the reference".to_owned());
    }
    let show = |n: Option<u64>| n.map_or_else(|| "?".to_owned(), |n| n.to_string());
    check.summary.push(format!(
        "phase blocks={} differ_from_reference={differ} reference_frames={} after_frames={}",
        again.len(),
        show(reference),
        show(after)
    ));
    for (i, chunk) in again.chunks(8).enumerate() {
        check
            .summary
            .push(format!("phase stream {} {}", i * 8, chunk.join(" ")));
    }
}

/// Checks the `first`, `again` and `fresh` lines of the save run and the
/// fresh run of one core against `rule`. The pictures that the rule
/// hides and the sounds that it silences may differ, and the summary
/// lists them. A sound that differs after the silent frames must be a
/// fixed stream of its own ([`phase_check`]).
pub fn state_check(save: &[String], fresh: &[String], rule: AfterLoadRule) -> StateCheck {
    let mut check = StateCheck::default();
    for line in save.iter().chain(fresh) {
        if let Some(rest) = line.strip_prefix("state size=") {
            let (size, deflate) = rest.split_once(" deflate=").unwrap_or((rest, ""));
            check.size = size.parse().ok();
            check.deflate = deflate.parse().ok();
        }
        if line.starts_with("error ") || line.starts_with("state_load_retry ") {
            check.faults.push(line.clone());
        }
    }
    for (lines, name) in [(save, "save"), (fresh, "fresh")] {
        if lines.last().map(String::as_str) != Some("exit 0") {
            check
                .faults
                .push(format!("the {name} run did not end with exit 0"));
        }
    }
    let first = run_frames(save, "first");
    check.frames = first.len();
    if first.is_empty() {
        check.faults.push("no frames".to_owned());
        return check;
    }
    let picture_from = STATE_AT + rule.hidden_frames;
    let sound_from = STATE_AT + rule.silent_frames;
    check.summary.push(format!(
        "rule hidden_frames={} silent_frames={}",
        rule.hidden_frames, rule.silent_frames
    ));
    let mut late_sounds = Vec::new();
    for (lines, what) in [(save, "again"), (fresh, "fresh")] {
        let after = run_frames(lines, what);
        let mut pictures = Vec::new();
        let mut sounds = Vec::new();
        for (frame, want) in &first {
            let got = after.get(frame);
            let picture_differs = got.is_none_or(|g| g.picture != want.picture);
            let sound_differs = got.is_none_or(|g| g.sound != want.sound);
            if *frame < picture_from {
                if picture_differs {
                    pictures.push(frame.to_string());
                }
            } else if picture_differs {
                check
                    .faults
                    .push(format!("{what}: the picture of frame {frame} differs"));
            }
            if *frame < sound_from {
                if sound_differs {
                    let peak = got.map_or(0, |g| g.peak);
                    sounds.push(format!("{frame}:peak={peak}"));
                }
            } else if sound_differs {
                late_sounds.push(format!("{what}: the sound of frame {frame} differs"));
            }
        }
        check.summary.push(
            format!("{what} picture {}", pictures.join(" "))
                .trim_end()
                .to_owned(),
        );
        check.summary.push(
            format!("{what} sound {}", sounds.join(" "))
                .trim_end()
                .to_owned(),
        );
    }
    if !late_sounds.is_empty() {
        let before = check.faults.len();
        phase_check(save, fresh, &mut check);
        if check.faults.len() > before {
            check.faults.extend(late_sounds);
        }
    }
    check
}

/// The guest output, split by case.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Output {
    /// The trace lines of each case, without the `TRACE <case> ` prefix.
    pub traces: BTreeMap<String, Vec<String>>,
    /// The frame dumps of each case and frame.
    pub dumps: BTreeMap<(String, u32), Dump>,
    /// Lines that belong to no case: kernel messages and the like.
    pub other: Vec<String>,
}

/// What a memory address in a `log` line becomes.
pub const ADDRESS_MASK: &str = "0x<address>";

/// The fewest hex digits of a value that [`mask_addresses`] takes as a
/// memory address. A CRC-32 or an environment call number has at most 8;
/// a user-space pointer on aarch64 and x86_64 has 12.
const MIN_ADDRESS_DIGITS: usize = 9;

/// A `log` line with each memory address replaced by [`ADDRESS_MASK`].
/// A core can log a pointer (FinalBurn Neo logs the address of its RAM),
/// and address space layout randomisation changes it in every run. Other
/// lines are returned as they are.
pub fn mask_addresses(line: &str) -> String {
    if !line.starts_with("log ") {
        return line.to_owned();
    }
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find("0x") {
        let (head, tail) = rest.split_at(at);
        out.push_str(head);
        let digits = tail[2..].bytes().take_while(u8::is_ascii_hexdigit).count();
        if digits >= MIN_ADDRESS_DIGITS {
            out.push_str(ADDRESS_MASK);
        } else {
            out.push_str(&tail[..2 + digits]);
        }
        rest = &tail[2 + digits..];
    }
    out.push_str(rest);
    out
}

/// A frame from the dump lines.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Dump {
    /// Width in pixels.
    pub width: u32,
    /// Height in lines.
    pub height: u32,
    /// The pixel format, as the program prints it.
    pub format: String,
    /// The hex chunks, by index.
    pub chunks: BTreeMap<usize, String>,
    /// The number of chunks.
    pub count: usize,
}

impl Output {
    /// Sorts the console lines of the command.
    pub fn parse(lines: &[String]) -> Self {
        let mut out = Self::default();
        for line in lines {
            if let Some(rest) = line.strip_prefix("TRACE ")
                && let Some((case, text)) = rest.split_once(' ')
            {
                out.traces
                    .entry(case.to_owned())
                    .or_default()
                    .push(mask_addresses(text));
                continue;
            }
            if let Some(rest) = line.strip_prefix("FRAME ")
                && out.add_dump(rest).is_some()
            {
                continue;
            }
            out.other.push(line.clone());
        }
        out
    }

    fn add_dump(&mut self, rest: &str) -> Option<()> {
        let f: Vec<&str> = rest.split(' ').collect();
        let [case, frame, width, height, format, part, hex] = f[..] else {
            return None;
        };
        let (index, count) = part.split_once('/')?;
        let dump = self
            .dumps
            .entry((case.to_owned(), frame.parse().ok()?))
            .or_default();
        dump.width = width.parse().ok()?;
        dump.height = height.parse().ok()?;
        format.clone_into(&mut dump.format);
        dump.count = count.parse().ok()?;
        dump.chunks.insert(index.parse().ok()?, hex.to_owned());
        Some(())
    }
}

impl Dump {
    /// The frame as 8-bit RGB, or `None` when a chunk is missing or damaged.
    pub fn rgb(&self) -> Option<Vec<u8>> {
        if self.chunks.len() != self.count {
            return None;
        }
        let hex: String = self.chunks.values().map(String::as_str).collect();
        let bytes = decode_hex(&hex)?;
        let pixels = usize::try_from(self.width.checked_mul(self.height)?).ok()?;
        let mut rgb = Vec::with_capacity(pixels * 3);
        match self.format.as_str() {
            "Xrgb8888" => {
                for px in bytes.chunks_exact(4) {
                    rgb.extend_from_slice(&[px[2], px[1], px[0]]);
                }
            }
            "Rgb565" => {
                for px in bytes.chunks_exact(2) {
                    let v = u16::from_le_bytes([px[0], px[1]]);
                    rgb.extend_from_slice(&[
                        expand(v >> 11, 5),
                        expand((v >> 5) & 0x3f, 6),
                        expand(v & 0x1f, 5),
                    ]);
                }
            }
            "Xrgb1555" => {
                for px in bytes.chunks_exact(2) {
                    let v = u16::from_le_bytes([px[0], px[1]]);
                    rgb.extend_from_slice(&[
                        expand((v >> 10) & 0x1f, 5),
                        expand((v >> 5) & 0x1f, 5),
                        expand(v & 0x1f, 5),
                    ]);
                }
            }
            _ => return None,
        }
        (rgb.len() == pixels * 3).then_some(rgb)
    }
}

fn expand(value: u16, bits: u32) -> u8 {
    let max = (1u32 << bits) - 1;
    u8::try_from(u32::from(value) * 255 / max).unwrap_or(u8::MAX)
}

fn decode_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

/// The failure of a case whose committed trace `path` cannot be read on
/// `arch`: the file, the reason and the command that records it.
pub fn missing_trace_text(case: &Case, path: &Path, arch: Arch, reason: &str) -> String {
    format!(
        "FAIL {}: no committed trace {} ({reason}); read the trace of this run in \
         target/core-trace/actual and record it with cargo xtask core-trace --arch {} --bless",
        case.name,
        path.display(),
        arch.name()
    )
}

/// The text of a trace file: the lines, each ended by a newline.
pub fn trace_text(lines: &[String]) -> String {
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

/// How a trace differs from the committed one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Difference {
    /// Line number in the committed trace, from 1.
    pub line: usize,
    /// The committed line, if any.
    pub expected: Option<String>,
    /// The line of this run, if any.
    pub actual: Option<String>,
}

/// The text that a core log line has before its build time. A core that
/// logs the time of its build (PCSX ReARMed) gives a new line at each
/// build of the core with the same source.
pub const BUILD_TIME_MARK: &str = "Core build time: ";

/// The lines that differ, the `arch` and [`HOST_PREFIX`] lines excluded.
/// Empty means equal. A line is compared as [`normalised`] gives it.
pub fn compare(expected: &str, actual: &[String]) -> Vec<Difference> {
    let keep = |l: &&str| !l.starts_with(ARCH_PREFIX) && !l.starts_with(HOST_PREFIX);
    let e: Vec<&str> = expected.lines().filter(keep).collect();
    let a: Vec<&str> = actual.iter().map(String::as_str).filter(keep).collect();
    (0..e.len().max(a.len()))
        .filter_map(|i| {
            let (x, y) = (e.get(i).copied(), a.get(i).copied());
            (x.map(normalised) != y.map(normalised)).then(|| Difference {
                line: i + 1,
                expected: x.map(str::to_owned),
                actual: y.map(str::to_owned),
            })
        })
        .collect()
}

/// `line` with the text after [`BUILD_TIME_MARK`] removed, so two builds
/// of one source compare equal; any other line as it is.
pub fn normalised(line: &str) -> &str {
    line.find(BUILD_TIME_MARK)
        .map_or(line, |at| &line[..at + BUILD_TIME_MARK.len()])
}

/// The lines of a trace that the content path cannot change: the frame
/// and audio hashes, and the video, event, save RAM and exit lines.
pub fn emulation_lines(trace: &str) -> Vec<&str> {
    trace
        .lines()
        .filter(|l| {
            [
                "hash ",
                "audio ",
                "video ",
                "event ",
                "save_ram size",
                "av ",
                "exit ",
            ]
            .iter()
            .any(|p| l.starts_with(p))
        })
        .collect()
}

/// Checks that a zip trace and its plain trace show the same emulation.
pub fn zip_matches_plain(plain: &str, zip: &str) -> Result<(), String> {
    let (p, z) = (emulation_lines(plain), emulation_lines(zip));
    if p.is_empty() {
        return Err("the plain trace has no frame hashes".to_owned());
    }
    match p.iter().zip(&z).position(|(a, b)| a != b) {
        Some(i) => Err(format!("plain {:?}, zip {:?}", p[i], z[i])),
        None if p.len() != z.len() => Err(format!(
            "plain has {} emulation lines, zip has {}",
            p.len(),
            z.len()
        )),
        None => Ok(()),
    }
}

/// Checks that a trace at scale `k` shows the frames of its trace at
/// native at `k` times the size: the last `video` line of each, which
/// holds the steady frames of the content, has the same kind and its
/// width and height are `k` times those at native. With `same_start`
/// (a scale held from the open), it also starts at the same frame.
pub fn scaled_matches_native(
    native: &str,
    scaled: &str,
    k: u8,
    same_start: bool,
) -> Result<(), String> {
    let n = last_video(native).ok_or("the trace at native has no video line")?;
    let s = last_video(scaled).ok_or("the scaled trace has no video line")?;
    let k = u32::from(k);
    let want = (n.size.0 * k, n.size.1 * k);
    if n.kind != s.kind || (same_start && n.first != s.first) || s.size != want {
        return Err(format!(
            "native {} {} {}x{}, scaled {} {} {}x{}, expected {}x{} at {k}x",
            n.first,
            n.kind,
            n.size.0,
            n.size.1,
            s.first,
            s.kind,
            s.size.0,
            s.size.1,
            want.0,
            want.1
        ));
    }
    Ok(())
}

/// Checks that the maximum size of the `av` line of a trace at scale `k`
/// is `k` times the one of its trace at native.
pub fn av_max_matches_native(native: &str, scaled: &str, k: u8) -> Result<(), String> {
    let n = av_max(native).ok_or("the trace at native has no av line")?;
    let s = av_max(scaled).ok_or("the scaled trace has no av line")?;
    let k = u32::from(k);
    let want = (n.0 * k, n.1 * k);
    if s != want {
        return Err(format!(
            "native av max {}x{}, scaled {}x{}, expected {}x{} at {k}x",
            n.0, n.1, s.0, s.1, want.0, want.1
        ));
    }
    Ok(())
}

/// The `max=WxH` of the `av` line of `trace`.
fn av_max(trace: &str) -> Option<(u32, u32)> {
    let line = trace.lines().find(|l| l.starts_with("av "))?;
    let size = line.split(' ').find_map(|w| w.strip_prefix("max="))?;
    let (w, h) = size.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

/// Checks that `trace` has an `event` line with `geometry` or `av_info` at
/// frame `at` or later: the core announced the sizes of a live change.
pub fn announced_after(trace: &str, at: u32) -> Result<(), String> {
    let announced = trace.lines().any(|line| {
        let mut words = line.split(' ');
        words.next() == Some("event")
            && words
                .next()
                .and_then(|frame| frame.parse::<u32>().ok())
                .is_some_and(|frame| frame >= at)
            && matches!(words.next(), Some("geometry" | "av_info"))
    });
    if announced {
        Ok(())
    } else {
        Err(format!(
            "no geometry or av_info event at frame {at} or later"
        ))
    }
}

/// A `video FIRST-LAST KIND WxH` line of a trace.
struct VideoLine<'a> {
    first: &'a str,
    kind: &'a str,
    size: (u32, u32),
}

/// The last `video` line of `trace` with a size: `hardware` or `frame`.
fn last_video(trace: &str) -> Option<VideoLine<'_>> {
    trace.lines().rev().find_map(|line| {
        let mut words = line.strip_prefix("video ")?.split(' ');
        let range = words.next()?;
        let kind = words.next()?;
        let (w, h) = words.next()?.split_once('x')?;
        let first = range.split('-').next()?;
        Some(VideoLine {
            first,
            kind,
            size: (w.parse().ok()?, h.parse().ok()?),
        })
    })
}

/// The entries of a `SHA256SUMS` file: hash and relative path.
pub fn parse_sums(text: &str) -> Result<Vec<(String, String)>, String> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| {
            let (hash, path) = line
                .split_once("  ")
                .ok_or_else(|| format!("{line:?} is not \"<sha256>  <path>\""))?;
            if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(format!("{hash:?} is not a SHA-256"));
            }
            if path.starts_with('/') || path.split('/').any(|p| p == "..") {
                return Err(format!("{path:?} leaves the folder"));
            }
            Ok((hash.to_ascii_lowercase(), path.to_owned()))
        })
        .collect()
}

/// A zip file with one stored entry, as a ROM collection holds it.
pub fn stored_zip(name: &str, data: &[u8]) -> Option<Vec<u8>> {
    let name_len = u16::try_from(name.len()).ok()?;
    let size = u32::try_from(data.len()).ok()?;
    let crc = crc32(data);
    let mut out = Vec::with_capacity(data.len() + 2 * name.len() + 100);
    let common = |out: &mut Vec<u8>| {
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&0u16.to_le_bytes()); // method: stored
        out.extend_from_slice(&0u16.to_le_bytes()); // time
        out.extend_from_slice(&0x21u16.to_le_bytes()); // date: 1980-01-01
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra length
    };
    out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
    common(&mut out);
    out.extend_from_slice(name.as_bytes());
    out.extend_from_slice(data);
    let central = u32::try_from(out.len()).ok()?;
    out.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
    out.extend_from_slice(&20u16.to_le_bytes()); // version made by
    common(&mut out);
    out.extend_from_slice(&[0; 14]); // comment, disk, attributes, offset 0
    out.extend_from_slice(name.as_bytes());
    let central_len = u32::try_from(out.len()).ok()? - central;
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0, 1, 0, 1, 0]); // disks, entries
    out.extend_from_slice(&central_len.to_le_bytes());
    out.extend_from_slice(&central.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // comment length
    Some(out)
}

/// CRC-32 (IEEE), the checksum of zip entries.
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn repo_dir() -> &'static Path {
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
    }

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_owned).collect()
    }

    #[test]
    fn every_case_has_a_plain_twin_and_a_unique_name() {
        let mut names: Vec<&str> = CASES.iter().map(|c| c.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), CASES.len());
        for case in CASES.iter().filter(|c| c.zip) {
            let plain = case.plain().unwrap();
            assert_eq!(plain.library, case.library);
            assert_eq!(plain.presses, case.presses, "{}", case.name);
            assert_eq!(format!("{}-zip", plain.name), case.name);
        }
    }

    #[test]
    fn the_cases_match_the_core_and_system_files() {
        for case in CASES.into_iter().chain(SCALE_CASES) {
            let core = std::fs::read_to_string(
                repo_dir()
                    .join("data/cores")
                    .join(format!("{}.toml", case.core_file())),
            )
            .unwrap();
            assert!(
                core.contains(&format!("library = \"{}\"", case.library)),
                "{}",
                case.name
            );
            if generated_content(case.rom).is_some() {
                // A test program, not a game format of the system.
                continue;
            }
            let system = case.rom.split('/').next().unwrap();
            let text =
                std::fs::read_to_string(repo_dir().join(format!("data/systems/{system}.toml")))
                    .unwrap();
            let listed: Vec<String> = case
                .extensions
                .split(',')
                .map(|e| format!("\"{e}\""))
                .collect();
            assert!(
                text.contains(&format!("extensions = [{}]", listed.join(", "))),
                "{}",
                case.name
            );
        }
    }

    #[test]
    fn the_guest_script_runs_each_case_in_its_own_process() {
        let case = Case {
            presses: &["10:a+b:2"],
            ..CASES[0]
        };
        let zip = Case {
            presses: &[],
            ..CASES[1]
        };
        let script = guest_script(&[case, zip], &[59], &BTreeMap::new());
        assert!(script.starts_with("#!/bin/sh\n"));
        assert!(script.contains(
            "/mnt/host/core_trace --case fceumm --core /usr/lib/libretro/fceumm_libretro.so \
             --content /mnt/host/roms/nes/240pee.nes --ext nes,zip --frames 900 \
             --hash-every 30 --work /tmp/core-trace/fceumm --press 10:a+b:2 --dump 59\n\
             echo \"TRACE fceumm exit $?\"\n"
        ));
        assert!(script.contains(
            "--content /mnt/host/zips/fceumm-zip.zip --ext nes,zip --frames 900 \
             --hash-every 30 --work /tmp/core-trace/fceumm-zip\n"
        ));
    }

    #[test]
    fn output_is_split_by_case_and_other_lines_are_kept() {
        let out = Output::parse(&lines(
            "TRACE a format 1\n[   1.0] random: crng init\nTRACE b format 1\nTRACE a end\n\
             FRAME a 5 2 1 Xrgb8888 0/2 00000000\nFRAME a 5 2 1 Xrgb8888 1/2 ffffff00\n\
             FRAME broken",
        ));
        assert_eq!(out.traces["a"], ["format 1", "end"]);
        assert_eq!(out.traces["b"], ["format 1"]);
        assert_eq!(out.other, ["[   1.0] random: crng init", "FRAME broken"]);
        let dump = &out.dumps[&("a".to_owned(), 5)];
        assert_eq!(dump.rgb().unwrap(), [0, 0, 0, 255, 255, 255]);
    }

    #[test]
    fn a_dump_with_a_lost_chunk_gives_no_image() {
        let out = Output::parse(&lines("FRAME a 5 2 1 Xrgb8888 0/2 00000000"));
        assert_eq!(out.dumps[&("a".to_owned(), 5)].rgb(), None);
    }

    #[test]
    fn sixteen_bit_pixels_expand_to_full_range() {
        let dump = Dump {
            width: 2,
            height: 1,
            format: "Rgb565".to_owned(),
            chunks: BTreeMap::from([(0, "ffff1f00".to_owned())]),
            count: 1,
        };
        assert_eq!(dump.rgb().unwrap(), [255, 255, 255, 0, 0, 255]);
        let dump = Dump {
            format: "Xrgb1555".to_owned(),
            chunks: BTreeMap::from([(0, "007c1f00".to_owned())]),
            ..dump
        };
        assert_eq!(dump.rgb().unwrap(), [255, 0, 0, 0, 0, 255]);
    }

    #[test]
    fn compare_skips_the_arch_line_and_reports_each_difference() {
        let expected = "format 1\narch aarch64\nhash 29 1\nend\n";
        assert!(compare(expected, &lines("format 1\narch x86_64\nhash 29 1\nend")).is_empty());
        let d = compare(expected, &lines("format 1\narch aarch64\nhash 29 2"));
        assert_eq!(
            d,
            [
                Difference {
                    line: 2,
                    expected: Some("hash 29 1".to_owned()),
                    actual: Some("hash 29 2".to_owned()),
                },
                Difference {
                    line: 3,
                    expected: Some("end".to_owned()),
                    actual: None,
                },
            ]
        );
    }

    #[test]
    fn a_build_time_is_not_compared_and_the_rest_of_its_line_is() {
        let expected = "log open Info Core build time: Dec  1 2026 09:54:21\nexit 0\n";
        let rebuilt = lines("log open Info Core build time: Dec  9 2026 17:02:11\nexit 0");
        assert!(compare(expected, &rebuilt).is_empty());
        let d = compare(
            expected,
            &lines("log load Info Core build time: Dec  1 2026 09:54:21\nexit 0"),
        );
        assert_eq!(d.len(), 1, "the text before the time still counts");
        assert_eq!(d[0].line, 1);
        assert_eq!(
            d[0].expected.as_deref(),
            Some("log open Info Core build time: Dec  1 2026 09:54:21"),
            "the report shows the lines as they are"
        );
        assert_eq!(normalised("hash 29 x 1"), "hash 29 x 1");
        assert_eq!(
            normalised("log open Info Core build time: Dec  1 2026"),
            "log open Info Core build time: "
        );
    }

    /// The limit of a save state of the session, `MAX_CORE_STATE_BYTES` of
    /// `neptron-libretro`, which `xtask` does not depend on.
    const STATE_LIMIT_BYTES: u64 = 64 * 1024 * 1024;

    #[test]
    fn the_gl_trace_agrees_with_the_core_file() {
        let core = std::fs::read_to_string(repo_dir().join("data/cores/flycast.toml")).unwrap();
        let file = core_options(&core).unwrap();
        let flycast_gl = CASES
            .iter()
            .chain(&SCALE_CASES)
            .filter(|c| c.core_file() == "flycast" && c.load == Load::RunsWithGl);
        for case in flycast_gl {
            for arch in [Arch::Aarch64, Arch::X86_64] {
                let path = repo_dir().join("tests/traces").join(case.trace_file(arch));
                let trace = std::fs::read_to_string(&path)
                    .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                gl_trace_agrees(&trace, &core, held_options(case, &file).len());
            }
        }
    }

    fn gl_trace_agrees(trace: &str, core: &str, held: usize) {
        // The core file names no analog pad, so every port keeps the joypad.
        assert!(!core.contains("[pad_device]"));
        assert!(trace.contains("\nport_devices 1 1 1 1\n"));
        let size: u64 = trace
            .lines()
            .find_map(|l| l.strip_prefix("state_size "))
            .unwrap()
            .parse()
            .unwrap();
        assert!(
            size < STATE_LIMIT_BYTES,
            "a Dreamcast game has save states: {size}"
        );
        assert!(trace.contains(&format!("\noptions held={held}\n")));
        assert!(!trace.contains("\noption error "));
    }

    #[test]
    fn a_flycast_gl_case_runs_the_core_on_the_frame_thread() {
        let off = ("reicast_threaded_rendering", "disabled");
        let gl = CASES.iter().find(|c| c.name == "flycast-gl").unwrap();
        let file = vec![
            ("a".to_owned(), "1".to_owned()),
            (off.0.to_owned(), "enabled".to_owned()),
        ];
        assert_eq!(held_options(gl, &file), [("a", "1"), off]);
        let scaled = SCALE_CASES
            .iter()
            .find(|c| c.name == "flycast-gl-2x")
            .unwrap();
        assert_eq!(
            held_options(scaled, &file),
            [("a", "1"), off, ("reicast_internal_resolution", "1280x960")]
        );
        for case in CASES.iter().chain(&SCALE_CASES) {
            let flycast_gl = case.core_file() == "flycast" && case.load == Load::RunsWithGl;
            let expected: &[(&str, &str)] = if flycast_gl { NO_EMULATOR_THREAD } else { &[] };
            assert_eq!(case.held, expected, "{}", case.name);
        }
        assert_eq!(held_options(&CASES[0], &file), []);
        const SCALE_KEY_HELD: &[(&str, &str)] =
            &[("reicast_internal_resolution", "640x480"), ("b", "2")];
        let both = Case {
            held: SCALE_KEY_HELD,
            ..*scaled
        };
        assert_eq!(
            held_options(&both, &file),
            [
                ("a", "1"),
                (off.0, "enabled"),
                ("b", "2"),
                ("reicast_internal_resolution", "1280x960")
            ],
            "the scale option drops the held value of its key"
        );
        let flycast = std::fs::read_to_string(repo_dir().join("data/cores/flycast.toml")).unwrap();
        let file = core_options(&flycast).unwrap();
        assert!(file.iter().all(|(k, _)| k != off.0));
        assert_eq!(held_options(gl, &file).len(), file.len() + 1);
    }

    #[test]
    fn a_gl_case_holds_the_options_of_the_core_file_in_quotes() {
        let options =
            core_options("library = \"x\"\n[options]\na = \"All VMUs\"\nb = \"200\"\n").unwrap();
        assert_eq!(
            options,
            [
                ("a".to_owned(), "All VMUs".to_owned()),
                ("b".to_owned(), "200".to_owned())
            ]
        );
        let gl = CASES.iter().find(|c| c.load == Load::RunsWithGl).unwrap();
        let by_core = BTreeMap::from([("flycast".to_owned(), options.clone())]);
        let script = guest_script(&[*gl, CASES[0]], &[], &by_core);
        let lines: Vec<&str> = script.lines().collect();
        let gl_line = lines.iter().find(|l| l.contains(PROGRAM_GL)).unwrap();
        assert!(gl_line.contains("--frames 240 "), "{gl_line}");
        assert!(
            gl_line.ends_with(
                "--option 'a=All VMUs' --option 'b=200' \
                 --option 'reicast_threaded_rendering=disabled'"
            ),
            "{gl_line}"
        );
        let plain = lines.iter().find(|l| l.contains("--case fceumm ")).unwrap();
        assert!(!plain.contains("--option"), "{plain}");
        assert!(core_options("[options]\na = \"it's\"\n").is_err());
        assert!(core_options("[options]\na = 1\n").is_err());
        assert_eq!(core_options("library = \"x\"\n").unwrap(), []);
        let flycast = std::fs::read_to_string(repo_dir().join("data/cores/flycast.toml")).unwrap();
        assert!(
            core_options(&flycast)
                .unwrap()
                .contains(&("reicast_per_content_vmus".to_owned(), "All VMUs".to_owned()))
        );
    }

    /// Each case at 2x names its case at native, which runs the same core
    /// and content, and sets the option of the scale table of its core
    /// file to the value of 2x. Its line holds the options of its own core
    /// file and then that option, in place of a held value of the same
    /// key; a live case holds the value of the core file and sets the
    /// option before its frame.
    #[test]
    fn a_case_at_2x_sets_the_option_of_its_core_file_after_the_held_options() {
        assert!(CASES.iter().all(|c| c.scaled.is_none()));
        let names: Vec<&str> = SCALE_CASES.iter().map(|c| c.name).collect();
        assert_eq!(
            names,
            [
                "beetle_psx_hw-gl",
                "beetle_psx_hw-gl-2x",
                "beetle_psx_hw-gl-live",
                "flycast-gl-2x"
            ]
        );
        for case in SCALE_CASES.iter().filter(|c| c.scaled.is_some()) {
            let s = case.scaled.unwrap();
            let native = case.native().unwrap();
            assert_eq!(s.k, 2);
            assert_eq!(
                (native.library, native.rom, native.load, native.scaled),
                (case.library, case.rom, Load::RunsWithGl, None),
                "{}",
                case.name
            );
            let file = std::fs::read_to_string(
                repo_dir().join(format!("data/cores/{}.toml", case.core_file())),
            )
            .unwrap();
            let table: toml::Table = file.parse().unwrap();
            let scales = table["internal_resolution"].as_table().unwrap();
            assert_eq!(scales["option"].as_str(), Some(s.option.0), "{}", case.name);
            assert_eq!(
                scales["values"]["2"].as_str(),
                Some(s.option.1),
                "{}",
                case.name
            );
            assert!(!case.has_state_run(), "{}", case.name);
        }
        let held = BTreeMap::from([
            (
                "flycast".to_owned(),
                vec![
                    ("a".to_owned(), "1".to_owned()),
                    (
                        "reicast_internal_resolution".to_owned(),
                        "640x480".to_owned(),
                    ),
                ],
            ),
            (
                "beetle_psx_hw".to_owned(),
                vec![(
                    "beetle_psx_hw_renderer".to_owned(),
                    "hardware_gl".to_owned(),
                )],
            ),
        ]);
        let flycast = guest_script(&[SCALE_CASES[3]], &[], &held);
        assert!(
            flycast.contains(
                "--work /tmp/core-trace/flycast-gl-2x --option 'a=1' \
                 --option 'reicast_threaded_rendering=disabled' \
                 --option 'reicast_internal_resolution=1280x960'\n"
            ),
            "{flycast}"
        );
        let beetle = guest_script(&[SCALE_CASES[1]], &[], &held);
        assert!(
            beetle.contains(
                "--work /tmp/core-trace/beetle_psx_hw-gl-2x \
                 --option 'beetle_psx_hw_renderer=hardware_gl' \
                 --option 'beetle_psx_hw_internal_resolution=2x'\n"
            ),
            "each case holds the options of its own core file: {beetle}"
        );
        let live = guest_script(&[SCALE_CASES[2]], &[], &held);
        assert!(
            live.contains(
                "--work /tmp/core-trace/beetle_psx_hw-gl-live \
                 --option 'beetle_psx_hw_renderer=hardware_gl' \
                 --set-at '120:beetle_psx_hw_internal_resolution=2x'\n"
            ),
            "a live change starts from the held value: {live}"
        );
        assert!(state_script(&SCALE_CASES, 451).is_empty());
        assert_eq!(CASES[0].core_file(), "fceumm");
        assert_eq!(SCALE_CASES[0].core_file(), "beetle_psx_hw");
        assert_eq!(SCALE_CASES[3].core_file(), "flycast");
    }

    #[test]
    fn the_av_max_at_2x_is_twice_the_av_max_at_native() {
        let native = "format 1\nav base=640x480 max=853x853 aspect_milli=1333 fps_mhz=59945\n";
        let twice = "av base=640x480 max=1706x1706 aspect_milli=1333 fps_mhz=59945\n";
        assert_eq!(av_max_matches_native(native, twice, 2), Ok(()));
        assert!(av_max_matches_native(native, native, 2).is_err());
        assert!(av_max_matches_native("format 1\n", twice, 2).is_err());
        assert!(av_max_matches_native(native, "av base=640x480 max=x\n", 2).is_err());
    }

    #[test]
    fn a_live_change_needs_an_announce_at_or_after_its_frame() {
        let trace = "event 3 geometry base=640x480 max=640x480 aspect_milli=1333\n\
                     set 120 reicast_internal_resolution=1280x960\n\
                     event 121 av_info base=1280x960 max=1280x960 aspect_milli=1333 \
                     fps_mhz=59940 sample_rate_mhz=44100000\n";
        assert_eq!(announced_after(trace, 120), Ok(()));
        assert_eq!(announced_after(trace, 121), Ok(()));
        assert!(announced_after(trace, 122).is_err());
        assert!(announced_after("event 130 message frames=60 x\n", 120).is_err());
        assert!(announced_after("", 0).is_err());
    }

    #[test]
    fn the_frames_at_2x_are_twice_the_frames_at_native() {
        let native = "format 1\nvideo 0-17 hardware 640x480\nvideo 18-239 hardware 640x240\nend\n";
        let twice = "format 1\nvideo 0-17 hardware 1280x960\nvideo 18-239 hardware 1280x480\nend\n";
        assert_eq!(scaled_matches_native(native, twice, 2, true), Ok(()));
        assert!(
            scaled_matches_native(native, native, 2, true).is_err(),
            "no scale"
        );
        let later = "video 18-119 hardware 640x240\nvideo 120-239 hardware 1280x480\n";
        assert!(
            scaled_matches_native(native, later, 2, true).is_err(),
            "the steady frames start at another frame"
        );
        assert_eq!(
            scaled_matches_native(native, later, 2, false),
            Ok(()),
            "a live change"
        );
        let memory = "video 18-239 frame 1280x480\n";
        assert!(
            scaled_matches_native(native, memory, 2, false).is_err(),
            "another kind"
        );
        assert!(scaled_matches_native("format 1\n", twice, 2, true).is_err());
        assert!(scaled_matches_native(native, "video 18-239 hardware 1280\n", 2, true).is_err());
    }

    #[test]
    fn compare_skips_the_host_lines_and_nothing_else_of_the_gl_driver() {
        let expected = "format 1\nhost timing frames=240 elapsed_ms=9\n\
                        host log context_reset Info Core Vendor \\'Mesa\\' Renderer \\'softpipe\\'\n\
                        log context_reset Warn Core Vendor 'Mesa' Renderer 'softpipe'\nend\n";
        let other_host = lines(
            "format 1\nhost timing frames=240 elapsed_ms=31\n\
             host log context_reset Info Core Vendor \\'Mesa\\' Renderer \\'llvmpipe\\'\n\
             log context_reset Warn Core Vendor 'Mesa' Renderer 'softpipe'\nend",
        );
        assert!(compare(expected, &other_host).is_empty());
        let other_warning =
            lines("format 1\nlog context_reset Warn Core Vendor 'Mesa' Renderer 'llvmpipe'\nend");
        assert_eq!(
            compare(expected, &other_warning).len(),
            1,
            "a line of the core that is not a host line is compared in full"
        );
        assert_eq!(
            compare(expected, &lines("format 1\nlog other\nend")).len(),
            1
        );
    }

    #[test]
    fn a_zip_trace_must_show_the_same_emulation() {
        let plain = "content a.nes\nhash 29 x 1\naudio 0-29 2\nexit 0\n";
        let zip = "content a.zip\nhash 29 x 1\naudio 0-29 2\nexit 0\n";
        assert_eq!(zip_matches_plain(plain, zip), Ok(()));
        assert!(zip_matches_plain(plain, "hash 29 x 2\naudio 0-29 2\nexit 0\n").is_err());
        assert!(zip_matches_plain(plain, "hash 29 x 1\n").is_err());
        assert!(zip_matches_plain("content a.nes\n", zip).is_err());
    }

    #[test]
    fn sums_are_parsed_and_unsafe_paths_refused() {
        let h = "04f01d7372f66ea2befe325b9bd655a9fcc395a31fa46d9466286bb8f9d2e62e";
        assert_eq!(
            parse_sums(&format!("{h}  nes/a.nes\n\n")).unwrap(),
            [(h.to_owned(), "nes/a.nes".to_owned())]
        );
        for bad in [
            format!("{h} one-space"),
            "abc  a.nes".to_owned(),
            format!("{h}  ../a.nes"),
            format!("{h}  /a.nes"),
        ] {
            assert!(parse_sums(&bad).is_err(), "{bad}");
        }
    }

    /// The ROMs that the repository holds. The others have art of other
    /// owners and stay in the machine cache; see `tests/roms/README.md`.
    const COMMITTED_ROMS: [&str; 1] = ["nes/240pee.nes"];

    #[test]
    fn only_the_cleared_roms_are_committed_and_they_match_their_checksums() {
        let dir = repo_dir().join("tests/roms");
        let sums = parse_sums(&std::fs::read_to_string(dir.join("SHA256SUMS")).unwrap()).unwrap();
        assert_eq!(sums.len(), 4);
        for case in CASES.iter().filter(|c| generated_content(c.rom).is_none()) {
            assert!(sums.iter().any(|(_, p)| p == case.rom), "{}", case.rom);
        }
        for (hash, path) in sums {
            if COMMITTED_ROMS.contains(&path.as_str()) {
                let data = std::fs::read(dir.join(&path)).unwrap();
                assert_eq!(crate::sha256::hex(&data), hash, "{path}");
            } else {
                assert!(!dir.join(&path).exists(), "{path} must not be committed");
            }
        }
    }

    #[test]
    fn a_recompiler_case_names_a_trace_for_each_architecture() {
        let gl = CASES.iter().find(|c| c.name == "flycast-gl").unwrap();
        assert!(gl.per_arch);
        assert_eq!(gl.trace_file(Arch::Aarch64), "flycast-gl.aarch64.trace");
        assert_eq!(gl.trace_file(Arch::X86_64), "flycast-gl.x86_64.trace");
        let shared: Vec<&str> = CASES
            .iter()
            .filter(|c| !c.per_arch)
            .map(|c| c.name)
            .collect();
        assert!(shared.contains(&"fceumm") && shared.contains(&"flycast"));
        assert_eq!(CASES[0].trace_file(Arch::X86_64), "fceumm.trace");
        assert_eq!(CASES[0].trace_file(Arch::Aarch64), "fceumm.trace");
    }

    /// The most that the count of stereo frames of one `audio` window may
    /// differ between the two traces of a `per_arch` case: the measured
    /// differences of `flycast-gl` and `flycast-gl-2x` are 1 and 2.
    const ARCH_STEREO_FRAMES_DIFF_MAX: u64 = 2;

    /// The `audio` windows whose count differs between the two traces of
    /// each `per_arch` case, as `tests/traces/README.md` lists them.
    const ARCH_AUDIO_WINDOWS: &[(&str, &[&str])] = &[
        ("flycast-gl", &["0-29", "30-59", "150-179"]),
        ("flycast-gl-2x", &["0-29", "30-59", "150-179"]),
    ];

    /// The fields of an `audio` line: the window, the count of stereo
    /// frames and the count of samples that are not 0.
    fn audio_fields(line: &str) -> Option<(&str, u64, &str)> {
        let mut words = line.strip_prefix("audio ")?.split(' ');
        let window = words.next()?;
        let frames = words.next()?.strip_prefix("stereo_frames=")?.parse().ok()?;
        let nonzero = words.next()?.strip_prefix("nonzero_samples=")?;
        let _hash = words.next()?;
        words.next().is_none().then_some((window, frames, nonzero))
    }

    /// The faults of an `audio` line `x` of one trace against `y` of the
    /// other: the window and `nonzero_samples` are equal, and the counts
    /// are at most [`ARCH_STEREO_FRAMES_DIFF_MAX`] apart; the hash may
    /// differ. `None` when either line is no `audio` line.
    fn audio_faults(x: &str, y: &str) -> Option<Vec<String>> {
        let (a, b) = (audio_fields(x)?, audio_fields(y)?);
        let mut faults = Vec::new();
        if a.0 != b.0 {
            faults.push(format!("the windows of {x:?} and {y:?} differ"));
        }
        if a.2 != b.2 {
            faults.push(format!("the nonzero_samples of {x:?} and {y:?} differ"));
        }
        if a.1.abs_diff(b.1) > ARCH_STEREO_FRAMES_DIFF_MAX {
            faults.push(format!(
                "the stereo_frames of {x:?} and {y:?} are more than \
                 {ARCH_STEREO_FRAMES_DIFF_MAX} apart"
            ));
        }
        Some(faults)
    }

    /// The lines in which the traces of one `per_arch` case on two
    /// architectures differ, beyond those that the reason of `per_arch`
    /// allows: the `host` lines, the `arch` line of each file (which must
    /// name its own architecture) and the stereo frame count and hash of
    /// the `audio` lines of exactly the windows `windows`
    /// ([`audio_faults`]).
    fn arch_differences(files: [(Arch, &str); 2], windows: &[&str]) -> Vec<String> {
        let mut faults = Vec::new();
        let kept: Vec<Vec<&str>> = files
            .iter()
            .map(|(arch, text)| {
                let own = format!("{ARCH_PREFIX}{}", arch.name());
                if !text.lines().any(|l| l == own) {
                    faults.push(format!("the {} trace has no line {own:?}", arch.name()));
                }
                text.lines()
                    .filter(|l| !l.starts_with(HOST_PREFIX) && !l.starts_with(ARCH_PREFIX))
                    .collect()
            })
            .collect();
        let (a, b) = (&kept[0], &kept[1]);
        let mut differing = Vec::new();
        for i in 0..a.len().max(b.len()) {
            let (x, y) = (a.get(i).copied(), b.get(i).copied());
            if x == y {
                continue;
            }
            match x.zip(y).and_then(|(x, y)| Some((x, audio_faults(x, y)?))) {
                Some((x, audio)) => {
                    differing.extend(audio_fields(x).map(|(window, _, _)| window));
                    faults.extend(audio);
                }
                None => faults.push(format!("{x:?} against {y:?}")),
            }
        }
        if differing != windows {
            faults.push(format!(
                "the audio windows {differing:?} differ, not the listed {windows:?}"
            ));
        }
        faults
    }

    #[test]
    fn the_traces_of_a_recompiler_case_differ_only_in_sound_counts() {
        let aarch64 = "format 2\narch aarch64\nhost offer 3.1\nhost log softpipe\n\
                       picture 29 1\naudio 0-29 stereo_frames=2 nonzero_samples=0 a\n\
                       audio 30-59 stereo_frames=5 nonzero_samples=0 c\nend\n";
        let x86 = "format 2\narch x86_64\nhost offer 3.2\n\
                   picture 29 1\naudio 0-29 stereo_frames=4 nonzero_samples=0 b\n\
                   audio 30-59 stereo_frames=5 nonzero_samples=0 c\nend\n";
        let pair = |x86: &str| {
            arch_differences([(Arch::Aarch64, aarch64), (Arch::X86_64, x86)], &["0-29"])
        };
        assert_eq!(pair(x86), Vec::<String>::new());
        let other_picture = x86.replace("picture 29 1", "picture 29 2");
        assert_eq!(
            pair(&other_picture),
            ["Some(\"picture 29 1\") against Some(\"picture 29 2\")"]
        );
        let one_arch = arch_differences([(Arch::Aarch64, aarch64), (Arch::X86_64, aarch64)], &[]);
        assert_eq!(one_arch, ["the x86_64 trace has no line \"arch x86_64\""]);
        assert_eq!(pair(&x86.replace("end\n", "")).len(), 1);

        let other_window = x86.replace("audio 0-29", "audio 0-28");
        assert!(
            pair(&other_window)[0].contains("the windows of"),
            "{:?}",
            pair(&other_window)
        );
        let other_nonzero = x86.replace(
            "stereo_frames=4 nonzero_samples=0",
            "stereo_frames=4 nonzero_samples=2",
        );
        assert_eq!(pair(&other_nonzero).len(), 1, "{:?}", pair(&other_nonzero));
        assert!(pair(&other_nonzero)[0].contains("nonzero_samples"));
        let three_apart = x86.replace("stereo_frames=4", "stereo_frames=5");
        assert_eq!(pair(&three_apart).len(), 1, "{:?}", pair(&three_apart));
        assert!(pair(&three_apart)[0].contains("more than 2 apart"));
        let fourth = x86.replace(
            "stereo_frames=5 nonzero_samples=0 c",
            "stereo_frames=6 nonzero_samples=0 d",
        );
        assert_eq!(
            pair(&fourth),
            ["the audio windows [\"0-29\", \"30-59\"] differ, not the listed [\"0-29\"]"]
        );
        let none = arch_differences(
            [
                (Arch::Aarch64, aarch64),
                (Arch::X86_64, &aarch64.replace("aarch64", "x86_64")),
            ],
            &["0-29"],
        );
        assert_eq!(
            none,
            ["the audio windows [] differ, not the listed [\"0-29\"]"]
        );

        let per_arch: Vec<&str> = CASES
            .iter()
            .chain(&SCALE_CASES)
            .filter(|c| c.per_arch)
            .map(|c| c.name)
            .collect();
        let listed: Vec<&str> = ARCH_AUDIO_WINDOWS.iter().map(|(name, _)| *name).collect();
        assert_eq!(per_arch, listed);
        let dir = repo_dir().join("tests/traces");
        for &(name, windows) in ARCH_AUDIO_WINDOWS {
            let case = CASES
                .iter()
                .chain(&SCALE_CASES)
                .find(|c| c.name == name)
                .unwrap();
            let read = |arch: Arch| {
                let path = dir.join(case.trace_file(arch));
                std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
            };
            let (a, x) = (read(Arch::Aarch64), read(Arch::X86_64));
            let faults = arch_differences([(Arch::Aarch64, &a), (Arch::X86_64, &x)], windows);
            assert!(faults.is_empty(), "{name}: {faults:#?}");
        }
    }

    #[test]
    fn a_missing_trace_names_the_file_and_the_bless_command() {
        let gl = CASES.iter().find(|c| c.per_arch).unwrap();
        let path = Path::new("/r/tests/traces").join(gl.trace_file(Arch::X86_64));
        let text = missing_trace_text(gl, &path, Arch::X86_64, "No such file");
        assert!(text.starts_with(&format!("FAIL {}: ", gl.name)), "{text}");
        assert!(
            text.contains("/r/tests/traces/flycast-gl.x86_64.trace"),
            "{text}"
        );
        assert!(text.contains("No such file"), "{text}");
        assert!(
            text.contains("cargo xtask core-trace --arch x86_64 --bless"),
            "{text}"
        );
    }

    #[test]
    fn every_case_has_a_committed_trace_that_ran_to_the_end() {
        let dir = repo_dir().join("tests/traces");
        let files = CASES.iter().chain(&SCALE_CASES).flat_map(|case| {
            [Arch::Aarch64, Arch::X86_64]
                .into_iter()
                .map(move |arch| (case, case.trace_file(arch)))
        });
        for (case, file) in files {
            let text =
                std::fs::read_to_string(dir.join(&file)).unwrap_or_else(|e| panic!("{file}: {e}"));
            assert!(text.starts_with("format 2\n"), "{}", case.name);
            if case.load == Load::RefusedWithNoGl {
                assert!(text.ends_with("exit 1\n"), "{}", case.name);
                assert!(
                    text.lines().any(|l| l.starts_with("load error ")),
                    "{}",
                    case.name
                );
                assert!(
                    !text.lines().any(|l| l.starts_with("hash ")),
                    "{}",
                    case.name
                );
                continue;
            }
            assert!(text.ends_with("end\nexit 0\n"), "{}", case.name);
            if case.load == Load::RunsWithGl {
                let pictures = text.lines().filter(|l| l.starts_with("picture ")).count();
                assert_eq!(pictures, usize::try_from(GL_FRAMES / HASH_EVERY).unwrap());
                assert!(text.contains("\nfolder content unchanged=true\n"));
                assert!(text.contains("\nfolder bios unchanged=true\n"));
                continue;
            }
            let hashes = text.lines().filter(|l| l.starts_with("hash ")).count();
            assert_eq!(
                hashes,
                usize::try_from(FRAMES / HASH_EVERY).unwrap(),
                "{}",
                case.name
            );
            for press in case.presses {
                let (start, rest) = press.split_once(':').unwrap();
                let (buttons, frames) = rest.split_once(':').unwrap();
                let line = format!("press {start} {buttons} frames={frames}");
                assert!(text.lines().any(|l| l == line), "{}: {line}", case.name);
            }
            if let Some(plain) = case.plain() {
                let plain =
                    std::fs::read_to_string(dir.join(format!("{}.trace", plain.name))).unwrap();
                assert_eq!(zip_matches_plain(&plain, &text), Ok(()), "{}", case.name);
            }
        }
    }

    #[test]
    fn crc32_and_the_stored_zip_follow_the_format() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        let zip = stored_zip("a.nes", b"NES").unwrap();
        assert_eq!(&zip[..4], b"PK\x03\x04");
        assert_eq!(&zip[30..35], b"a.nes");
        assert_eq!(&zip[35..38], b"NES");
        let end = zip.len() - 22;
        assert_eq!(&zip[end..end + 4], b"PK\x05\x06");
        let central = u32::from_le_bytes(zip[end + 16..end + 20].try_into().unwrap());
        assert_eq!(central, 38);
        assert_eq!(&zip[38..42], b"PK\x01\x02");
    }

    #[test]
    fn addresses_in_log_lines_are_masked() {
        assert_eq!(
            mask_addresses("log load Info Core RAM set to 0xaaaab5d92710, size is 34852"),
            "log load Info Core RAM set to 0x<address>, size is 34852"
        );
        assert_eq!(
            mask_addresses("log 3 Info Core 0x55d0c0ffee00 and 0x7fffdeadbeef0000."),
            "log 3 Info Core 0x<address> and 0x<address>."
        );
        for kept in [
            "log load Warn Host unknown environment call 0x10048",
            "log load Info Core Using ROM with known crc 0x1c43539e",
            "log load Info Core 0x",
            "log load Info Core 0xg",
            "hash 29 256x240 Xrgb8888 0xaaaab5d92710",
        ] {
            assert_eq!(mask_addresses(kept), kept);
        }
    }

    #[test]
    fn parse_masks_addresses_in_the_traces() {
        let output = Output::parse(&lines("TRACE fbneo log load Info Core at 0xaaaadab24710\n"));
        assert_eq!(
            output.traces["fbneo"],
            ["log load Info Core at 0x<address>"]
        );
    }

    fn owned(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    fn run(what: &str, sounds: &[(&str, u32)]) -> Vec<String> {
        sounds
            .iter()
            .enumerate()
            .map(|(i, (sound, peak))| format!("{what} {} p{i} {sound} 800 {peak}", 450 + i))
            .collect()
    }

    fn with_exit(mut v: Vec<String>, head: &[&str]) -> Vec<String> {
        let mut out = owned(head);
        out.append(&mut v);
        out.push("exit 0".to_owned());
        out
    }

    #[test]
    fn an_exact_core_is_exact_in_both_runs() {
        let frames = [("a", 0), ("b", 0)];
        let mut save = run("first", &frames);
        save.extend(run("again", &frames));
        let save = with_exit(save, &["state size=1000 deflate=200"]);
        let fresh = with_exit(run("fresh", &frames), &[]);
        let check = state_check(&save, &fresh, AfterLoadRule::default());
        assert!(check.exact(), "{check:?}");
        assert_eq!(
            (check.size, check.deflate, check.frames),
            (Some(1000), Some(200), 2)
        );
        assert_eq!(
            check.summary,
            [
                "rule hidden_frames=0 silent_frames=0",
                "again picture",
                "again sound",
                "fresh picture",
                "fresh sound"
            ]
        );
    }

    #[test]
    fn a_sound_difference_after_the_silent_frames_fails_and_one_before_is_stored() {
        let mut save = run("first", &[("a", 0), ("b", 0), ("c", 0)]);
        save.extend(run("again", &[("x", 770), ("y", 185), ("c", 0)]));
        let save = with_exit(save, &[]);
        let fresh = with_exit(run("fresh", &[("x", 770), ("y", 185), ("c", 0)]), &[]);
        let two = AfterLoadRule {
            silent_frames: 2,
            ..AfterLoadRule::default()
        };
        let check = state_check(&save, &fresh, two);
        assert!(check.exact(), "{check:?}");
        assert_eq!(check.summary[2], "again sound 450:peak=770 451:peak=185");
        let one = AfterLoadRule {
            silent_frames: 1,
            ..AfterLoadRule::default()
        };
        let short = state_check(&save, &fresh, one);
        assert!(!short.exact(), "the core needs more than the rule");
        assert!(
            short
                .faults
                .contains(&"again: the sound of frame 451 differs".to_owned()),
            "{short:?}"
        );
        let three = AfterLoadRule {
            silent_frames: 3,
            ..AfterLoadRule::default()
        };
        assert!(
            state_check(&save, &fresh, three).exact(),
            "a core that settles inside the rule keeps it"
        );
    }

    #[test]
    fn a_picture_difference_after_the_hidden_frames_fails() {
        let mut save = owned(&["first 450 a s 800 0", "first 451 b s 800 0"]);
        save.extend(owned(&["again 450 x s 800 0", "again 451 y s 800 0"]));
        let save = with_exit(save, &[]);
        let fresh = with_exit(owned(&["fresh 450 x s 800 0", "fresh 451 b s 800 0"]), &[]);
        let one = AfterLoadRule {
            hidden_frames: 1,
            ..AfterLoadRule::default()
        };
        let check = state_check(&save, &fresh, one);
        assert_eq!(check.faults, ["again: the picture of frame 451 differs"]);
        assert_eq!(check.summary[1], "again picture 450");
        let two = AfterLoadRule {
            hidden_frames: 2,
            ..AfterLoadRule::default()
        };
        assert!(state_check(&save, &fresh, two).exact());
    }

    fn swap(lines: &[String], from: &str, to: &str) -> Vec<String> {
        lines.iter().map(|l| l.replace(from, to)).collect()
    }

    #[test]
    fn a_phase_core_keeps_its_own_stream_in_both_runs() {
        let mut save = run("first", &[("a", 0), ("b", 0), ("c", 0)]);
        save.extend(run("again", &[("x", 9), ("q", 0), ("r", 0)]));
        save.extend(owned(&[
            "first_stream 0 s0",
            "first_stream 1 s1",
            "first_stream_frames 2100",
            "again_stream 0 s0",
            "again_stream 1 t1",
            "again_stream_frames 2101",
        ]));
        let save = with_exit(save, &[]);
        let mut fresh = run("fresh", &[("x", 9), ("q", 0), ("r", 0)]);
        fresh.extend(owned(&[
            "fresh_stream 0 s0",
            "fresh_stream 1 t1",
            "fresh_stream_frames 2101",
        ]));
        let fresh = with_exit(fresh, &[]);
        let rule = AfterLoadRule {
            silent_frames: 1,
            ..AfterLoadRule::default()
        };
        let check = state_check(&save, &fresh, rule);
        assert!(check.exact(), "{check:?}");
        let line = "phase blocks=2 differ_from_reference=1 reference_frames=2100 after_frames=2101";
        assert!(check.summary.contains(&line.to_owned()), "{check:?}");
        assert!(check.summary.contains(&"phase stream 0 s0 t1".to_owned()));
        let other = swap(&fresh, "fresh_stream 1 t1", "fresh_stream 1 u1");
        assert!(
            !state_check(&save, &other, rule).exact(),
            "the fresh stream differs"
        );
        let exact_save = swap(
            &swap(&save, "again_stream 1 t1", "again_stream 1 s1"),
            "again_stream_frames 2101",
            "again_stream_frames 2100",
        );
        let exact_fresh = swap(
            &swap(&fresh, "fresh_stream 1 t1", "fresh_stream 1 s1"),
            "fresh_stream_frames 2101",
            "fresh_stream_frames 2100",
        );
        assert!(
            !state_check(&exact_save, &exact_fresh, rule).exact(),
            "a sound that differs per frame has a stream that differs"
        );
        let exact = AfterLoadRule {
            silent_frames: 3,
            ..rule
        };
        let inside = state_check(&save, &fresh, exact);
        assert!(inside.exact(), "{inside:?}");
        assert!(
            !inside.summary.iter().any(|l| l.starts_with("phase")),
            "a sound that settles inside the rule has no stream"
        );
    }

    #[test]
    fn a_retry_an_error_or_no_frames_fail() {
        let save = with_exit(run("first", &[("a", 0)]), &[]);
        let fresh = with_exit(run("fresh", &[("a", 0)]), &["state_load_retry 0 refused"]);
        assert!(!state_check(&save, &fresh, AfterLoadRule::default()).exact());
        assert!(!state_check(&[], &[], AfterLoadRule::default()).exact());
    }

    #[test]
    fn the_guest_script_runs_a_round_trip_for_each_plain_case() {
        let script = state_script(&CASES, 451);
        for case in CASES.iter().filter(|c| c.has_state_run()) {
            assert!(
                script.contains(&format!("--case {}.state ", case.name)),
                "{}",
                case.name
            );
            assert!(
                script.contains(&format!("--case {}.fresh ", case.name)),
                "{}",
                case.name
            );
        }
        assert!(!script.contains("fceumm-zip.state"));
        assert!(
            !script.contains("flycast.state"),
            "a refused load has no state to make"
        );
        assert!(script.contains("--state-at 450 --state-stream-from 451"));
    }
}
