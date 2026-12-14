use std::path::{Path, PathBuf};

use neptron_audio::Resampling;
use neptron_backend::ContextOffer;

use crate::InternalScale;
use crate::rules::RuleOption;
use crate::saves::{KeptFiles, SaveRoots};
use neptron_video::{Monitor, PolicySettings, ScanlineSettings};

/// The game to launch: the core, the content and the folders.
#[derive(Debug, Clone, Copy)]
pub struct GameLaunch<'a> {
    /// The core library.
    pub core: &'a Path,
    /// The content: a plain file or a `.zip` file. `None` for a core that
    /// runs with no content.
    pub content: Option<&'a Path>,
    /// The extensions that the system accepts, without dots.
    pub extensions: &'a [String],
    /// The BIOS folder.
    pub system_dir: &'a Path,
    /// The save folders of the system: the share folder, the internal
    /// folder, the last good copies, and whether the share works
    /// (`docs/spec/saves-on-share.md`). The launch picks the place of the
    /// game's saves, makes its folder when it is missing, and gives it to
    /// the core as its save directory.
    pub saves: SaveRoots<'a>,
    /// The folders of the game below its system's ROM folder, in order:
    /// empty for a game at the top of the system folder. The save file is
    /// `<place>/<folders>/<content stem>.srm`, so two games of one name
    /// in two folders keep two saves. The session makes the folders and
    /// follows no link (see `neptron_libretro::save_folder`).
    pub save_folders: &'a [String],
    /// Before the save followed the folders, a game in a folder used the
    /// flat save `<place>/<content stem>.srm`. When this is true, the
    /// game is in a folder, it has no save file of its own yet, and the
    /// flat save exists, the launch copies the flat save to the game's own
    /// path first, and never changes or removes the flat save. The caller
    /// sets it only when no game of the same name is at the top of the
    /// system folder: the flat save is that game's save.
    pub adopt_flat_save: bool,
    /// Core option values (key, value): the defaults of the core data,
    /// then the values from the settings, so a later pair for a key wins.
    /// The host holds them and applies each one when the core declares its
    /// key, also during the load. A key the core does not declare by the
    /// end of the load, or a value it does not list, is counted in
    /// `Counters::refused_options`; `Host::held_option_report` names them.
    pub core_options: &'a [(String, String)],
    /// Every frame of the system is progressive (the system data key
    /// `always_progressive`): the line count of a frame does not make it
    /// interlaced.
    pub always_progressive: bool,
    /// A frame of 289 lines or more is interlaced only on an interlaced
    /// cable (the system data key `tall_frame_scan = "cable"`). The launch
    /// takes the cable signal of the monitor once, for this rule and for
    /// the cable option of `rule_options`.
    pub scan_by_cable: bool,
    /// The owned core options whose value the launch picks from the cable
    /// signal of the monitor or from `pal`. Their values win over
    /// `core_options`.
    pub rule_options: &'a [RuleOption<'a>],
    /// The file name of the game has the region `pal`.
    pub pal: bool,
    /// The core option that sets the internal resolution of a GL core, from
    /// the core data, with the machine limit and the value of the player.
    /// The session holds its value for the `k` of
    /// [`internal_scale`](crate::internal_scale) with the core options, and
    /// picks `k` again at each change of the screen or of the value.
    /// `None` for a core with no such option.
    pub internal_scale: Option<InternalScale<'a>>,
    /// The discs after the first of a group of disc files, in order. The
    /// launch adds them with the disc control interface of the core after
    /// the load (`docs/spec/disc-games.md`, section 9). Empty for every
    /// other game.
    pub more_discs: &'a [PathBuf],
    /// The name of the save file with no extension, in place of the stem
    /// of the content: the name of a disc game with no disc tag, so that
    /// every disc of a game shares one save, which holds its memory card.
    /// `None` takes the stem of the content.
    pub save_name: Option<&'a str>,
    /// The core gets the save folder of the game, which follows
    /// `save_folders`, as its save directory, in place of the system
    /// folder of the place: a
    /// disc core that writes its own memory card files puts them with the
    /// saves of the game.
    pub core_saves_in_game_folder: bool,
    /// The core falls back to the folder of the content when its system
    /// or save folder is missing or is that folder, and then writes next
    /// to the games. With this, the launch stops before the load unless
    /// both folders are absolute, exist and are not the content folder
    /// ([`check_core_folder`](crate::check_core_folder)).
    pub own_core_folders: bool,
    /// The folders of the player's games and BIOS files (`roms` and
    /// `bios`). With [`GameLaunch::own_core_folders`], the launch stops
    /// before the load when the system or the save folder of the core is
    /// one of them or is inside one.
    pub player_folders: &'a [&'a Path],
    /// The files that the core writes in place in its save and system
    /// folders. Before the load, the launch keeps a `.bak` of each one
    /// whose content differs from its copy.
    pub kept_files: KeptFiles<'a>,
    /// The pad of the game: the device of its ports and the left stick
    /// as the D-pad.
    pub pad: PadSetup,
    /// The save states of the game (`docs/spec/save-states.md`). `None`
    /// gives the game no states.
    pub states: Option<StateSetup<'a>>,
}

/// What the save states of a game need from the app.
#[derive(Debug, Clone, Copy)]
pub struct StateSetup<'a> {
    /// The game identity of the state files: the system folder, `/`, and
    /// the game key of the settings file.
    pub game: &'a str,
    /// "Resume on start" is on: the launch loads `resume.state` after the
    /// settle frames.
    pub resume: bool,
    /// The time now in Unix seconds, or 0 when the clock of the machine is
    /// not known. The state worker calls it at each write.
    pub now_s: fn() -> u64,
}

/// The pad of a game (ADR 0024), from the core data and the setting
/// `input.pad_type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PadSetup {
    /// The device that ports 0 to 3 get after the load, when the core
    /// lists it: its analog pad. `None` gives the joypad.
    pub device: Option<u32>,
    /// The consoles of the core have no stick: the left stick of each
    /// port also presses the D-pad.
    pub stick_dpad: bool,
}

/// The display and the resolved video settings.
#[derive(Debug, Clone)]
pub struct VideoSetup<D> {
    /// The display backend.
    pub display: D,
    /// The monitor.
    pub monitor: Monitor,
    /// From `display.style` and `display.refresh_policy`.
    pub policy: PolicySettings,
    /// From `display.scanlines` and `display.scanline_strength`. The engine
    /// draws no scanlines until it gets them, so they are part of the
    /// launch.
    pub scanlines: ScanlineSettings,
    /// From `display.flicker_filter`: true for `on`. The engine blends no
    /// line until it gets it, so it is part of the launch.
    pub flicker_filter: bool,
    /// False when the output allows no interlaced mode: the Interlace row
    /// of a GPIO board at Off. The engine takes it at its construction.
    pub interlace_allowed: bool,
    /// The context types that the display offers to a GL core, as the app
    /// keeps them from an earlier probe of the same display. `None` asks
    /// the display, which probes its GPU once per process: a cost that a
    /// software core should not pay at each launch.
    pub core_offer: Option<ContextOffer>,
}

/// The audio, input and time of the session.
#[derive(Debug, Clone)]
pub struct Devices<S, I, C> {
    /// The audio sink.
    pub audio: S,
    /// The input source. The session polls it once per frame.
    pub input: I,
    /// The clock of the hotkey holds and the save RAM timer.
    pub clock: C,
}

/// Choices of the session that come from the backend and the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionOptions {
    /// The resampler of the audio pipeline.
    pub resampling: Resampling,
    /// Where the run rate for audio rate control comes from.
    pub run_rate: RunRateSource,
    /// From `input.menu_hold_start_seconds`, in nanoseconds. 0 is off.
    pub start_hold_ns: u64,
    /// From `audio.volume`, in percent: 100 is the core's own level, 0 is
    /// silence. The pipeline starts at it with no ramp.
    pub volume_percent: u32,
}

/// Where the session takes the run rate (core frames per second of real
/// time) for audio rate control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunRateSource {
    /// The field rate of the mode read back, over the flips per core frame.
    /// For KMS: the display flips at the rate of the mode.
    ReadBack,
    /// The flip rate measured from the flip times, over the flips per core
    /// frame. For the desktop window, which flips at the desktop rate.
    Measured,
}

impl Default for SessionOptions {
    fn default() -> Self {
        Self {
            resampling: Resampling::Sinc,
            run_rate: RunRateSource::ReadBack,
            start_hold_ns: 0,
            volume_percent: neptron_audio::VOLUME_MAX_PERCENT,
        }
    }
}
