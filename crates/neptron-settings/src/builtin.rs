use crate::schema::{AppliesTo, Entry, Kind, Levels, Safety, Schema};

/// The version of the file layout that this build writes into each settings file.
///
/// The layout is how a key maps to TOML tables and which TOML type each kind uses. The
/// version never changes for an added key or an added choice: an older reader reports a new
/// key as unknown, keeps it in the file and uses the level below. The version changes only
/// for a layout change that an older reader would misread, and the append-only rule forbids
/// such a change for the existing keys.
pub const SCHEMA_VERSION: i64 = 1;

/// The top-level key that holds the schema version in each settings file.
///
/// No setting can use it: every setting key has two or more segments.
pub const VERSION_KEY: &str = "schema_version";

/// The picture mode choices, in schema order: the list is append-only, so `sharp`, `speed`
/// and `fit` come after `4x`. The menus show the modes in an order of their own.
pub const PICTURE_STYLES: &[&str] = &["auto", "native", "2x", "3x", "4x", "sharp", "speed", "fit"];

/// The choices of the refresh rate (the Refresh rate row), in menu order.
pub const REFRESH_POLICIES: &[&str] = &["exact", "exact_x2", "force_50", "force_60"];

/// The scanline choices, in menu order. `auto` draws scanlines where the tube cannot show
/// real ones: a whole vertical multiple of at least 2 on a CRT that is not in a 15 kHz mode.
/// Later scanline kinds are appended.
pub const SCANLINE_MODES: &[&str] = &["auto", "off", "on"];

/// The strongest scanline, in percent: black lines.
pub const SCANLINE_STRENGTH_MAX_PERCENT: i64 = 100;

/// The default scanline strength, in percent. MiSTer offers 25, 50 and 75 for VGA monitors
/// and no 100, and users on PC CRTs mostly pick 75. Black lines on every second line halve
/// the light, and an older tube is dim.
pub const SCANLINE_STRENGTH_DEFAULT_PERCENT: i64 = 75;

/// The longest connector name or monitor profile id, in bytes.
pub const NAME_MAX_LEN: usize = 32;

/// The key of the output connector: `auto` or a DRM connector name such as `VGA-1`.
pub const DISPLAY_OUTPUT: &str = "display.output";
/// The key of the monitor profile: `auto` or a profile id such as `generic_15`.
pub const DISPLAY_MONITOR: &str = "display.monitor";
/// The key of the picture mode: one of [`PICTURE_STYLES`].
pub const DISPLAY_STYLE: &str = "display.style";
/// The key of the refresh rate (the Refresh rate row): the rate target that every picture
/// mode works with.
pub const DISPLAY_REFRESH_POLICY: &str = "display.refresh_policy";
/// The key of the Start hold that opens the quick menu, in whole seconds.
///
/// Help text: "Hold Start alone on a controller for this number of seconds to open the quick
/// menu. 0 turns it off. Select and Start held together for half a second still open the
/// quick menu. Use it on an arcade panel that has no Select button."
pub const INPUT_MENU_HOLD_START_SECONDS: &str = "input.menu_hold_start_seconds";

/// The longest Start hold that [`INPUT_MENU_HOLD_START_SECONDS`] allows, in seconds.
pub const MENU_HOLD_START_MAX_SECONDS: i64 = 10;

/// The key of the scanline mode: one of [`SCANLINE_MODES`].
pub const DISPLAY_SCANLINES: &str = "display.scanlines";
/// The key of the scanline strength, in percent.
pub const DISPLAY_SCANLINE_STRENGTH: &str = "display.scanline_strength";

/// The key of the user volume, in whole percent: 100 is the core's own level, 0 is silence.
///
/// Help text: "The volume of the games. 100 plays the sound at the level the game makes it."
pub const AUDIO_VOLUME: &str = "audio.volume";

/// The highest volume, in percent: unity gain.
pub const AUDIO_VOLUME_MAX_PERCENT: i64 = 100;

/// The default volume, in percent: -5.8 dB. The image sets the mixer to 0 dB, so 100 is the
/// full output of the codec, loud for a game whose samples reach full scale; 80 starts lower
/// and leaves the player room to go up.
pub const AUDIO_VOLUME_DEFAULT_PERCENT: i64 = 80;

/// The key of the playback device: `auto` (the automatic choice) or the name of a device as
/// the audio backend lists it: on ALSA a PCM name such as `hw:CARD=PCH,DEV=0`.
pub const AUDIO_OUTPUT: &str = "audio.output";

/// The longest playback device name that [`AUDIO_OUTPUT`] holds, in bytes.
pub const AUDIO_OUTPUT_MAX_LEN: usize = 128;

/// The key of the TV standard of a composite output: `auto` (NTSC) or one of
/// [`TV_STANDARDS`].
pub const DISPLAY_TV: &str = "display.tv";

/// The choices of [`DISPLAY_TV`], in menu order: `auto`, then the keys of the ten
/// standards of the encoder in the order of `TvStandard::ALL`.
pub const TV_STANDARDS: &[&str] = &[
    "auto", "ntsc", "ntsc_j", "ntsc_443", "pal_60", "pal_m", "pal", "pal_n", "secam", "mono_60",
    "mono_50",
];

/// The key of the width of the game on a TV: one of [`TV_WIDTHS`].
pub const DISPLAY_TV_WIDTH: &str = "display.tv_width";

/// The choices of [`DISPLAY_TV_WIDTH`], in menu order. `aspect` gives the console's own
/// shape, `integer` a whole factor of the game width, `fill` the full 4:3 width.
pub const TV_WIDTHS: &[&str] = &["aspect", "integer", "fill"];

/// The key of how a vertical game shows on a horizontal display: one of
/// [`VERTICAL_MODES`]. An expert key: the picture modes `fit` and `sharp` are the menu choices.
///
/// Help text: "How a game shows when it stands across the lines of the screen: a vertical
/// game on a normal screen, or a horizontal game on a turned screen. Exact shows every pixel
/// exact, with black borders, and on a 15 kHz screen or a TV with flicker. Fit fills the
/// height, with a soft picture."
pub const DISPLAY_VERTICAL: &str = "display.vertical";

/// The choices of [`DISPLAY_VERTICAL`], in menu order.
pub const VERTICAL_MODES: &[&str] = &["exact", "fit"];

/// The key of how a flat panel scales a game: one of [`PANEL_SCALES`]. An expert key: the
/// picture modes `sharp` and `fit` are the menu choices.
///
/// Help text: "How a game fills a flat panel. Auto fills the height when the picture is
/// large, and uses whole steps when it is small. Integer always uses whole steps, with
/// black borders."
pub const DISPLAY_PANEL_SCALE: &str = "display.panel_scale";

/// The expert keys that the picture mode covers: setting [`DISPLAY_STYLE`] at a level removes
/// them at that level, so the mode the player picks is what the player gets. A value at another
/// level, or set again in a file, keeps its effect. These are the expert keys of the schema.
pub const PICTURE_MODE_COVERS: [&str; 2] = [DISPLAY_VERTICAL, DISPLAY_PANEL_SCALE];

/// The choices of [`DISPLAY_PANEL_SCALE`], in menu order.
pub const PANEL_SCALES: &[&str] = &["auto", "integer"];

/// The key of the screensaver switch: on or off.
///
/// Help text: "A dark picture with a moving NEPTRON after a time with no input, in the menus
/// and in a paused game. It protects a tube from burn-in."
pub const DISPLAY_SCREENSAVER: &str = "display.screensaver";

/// The key of the time with no input before the screensaver starts: one of
/// [`SCREENSAVER_MINUTES`], in whole minutes.
///
/// Help text of each option: "The time with no input before the screensaver starts."
pub const DISPLAY_SCREENSAVER_MINUTES: &str = "display.screensaver_minutes";

/// The choices of [`DISPLAY_SCREENSAVER_MINUTES`], in minutes, in menu order.
pub const SCREENSAVER_MINUTES: &[&str] = &["1", "5", "10", "30"];

/// The key of the screen orientation: how the display stands, in degrees counter-clockwise,
/// one of [`SCREEN_ORIENTATIONS`]. The menus and the games turn with it.
///
/// Help text: "How the screen stands. Turn the menus and the games for a screen turned on its
/// side, as in a vertical cabinet. Vertical games then fill the screen at their own lines."
pub const DISPLAY_ORIENTATION: &str = "display.orientation";

/// The choices of [`DISPLAY_ORIENTATION`], in menu order: degrees counter-clockwise.
pub const SCREEN_ORIENTATIONS: &[&str] = &["0", "90", "180", "270"];

/// The key of the game orientation: `auto` takes the turn that the game asks for, a value in
/// degrees replaces it. One of [`GAME_ORIENTATIONS`]. A setting of one game only.
///
/// Help text: "How the game picture turns to stand upright. Auto takes it from the game.
/// Change it only when a game shows on its side or upside down."
pub const DISPLAY_ROTATION: &str = "display.rotation";

/// The choices of [`DISPLAY_ROTATION`], in menu order.
pub const GAME_ORIENTATIONS: &[&str] = &["auto", "0", "90", "180", "270"];

/// The key of the flicker filter: one of [`FLICKER_FILTERS`]. On an interlaced mode of a
/// CRT or a TV, `on` blends each line of the game picture with its neighbours, so a detail
/// one line high does not flash at the frame rate.
///
/// Help text of `off`: "Thin lines on an interlaced picture can flicker." Help text of `on`:
/// "Blends each line with its neighbours: less flicker, a softer picture." On a flat panel the row is disabled with the reason of every row that does not
/// apply there.
pub const DISPLAY_FLICKER_FILTER: &str = "display.flicker_filter";

/// The choices of [`DISPLAY_FLICKER_FILTER`], in menu order.
pub const FLICKER_FILTERS: &[&str] = &["off", "on"];

/// The key of what a 60 Hz game gets on a PAL TV: one of [`TV_60HZ_GAMES`]. With `60hz` a
/// game of 60 Hz on the standard `pal` gets the 525-line modes at 60 Hz with PAL colour
/// (`pal_60`); with `50hz` it gets the 50 Hz modes of `pal`. The menu always stays at 50 Hz.
/// The value applies at the next start of a game. No value in the global file means that the
/// TV has not answered yet: the first 60 Hz game asks with the keep prompt, and the answer is
/// written here (`docs/spec/raspberry-pi.md`, "60 Hz games on a PAL TV").
///
/// Help text of `60hz`: "Games made for 60 Hz run at full speed and full height. The TV must
/// show 60 Hz." Help text of `50hz`: "Every game uses 50 Hz. A 60 Hz game runs slower, with
/// black bars." With another TV standard the row is disabled: "Only with PAL".
pub const DISPLAY_TV_60HZ_GAMES: &str = "display.tv_60hz_games";

/// The choices of [`DISPLAY_TV_60HZ_GAMES`], in menu order.
pub const TV_60HZ_GAMES: &[&str] = &["60hz", "50hz"];

/// The key of the pad that a game plays on (ADR 0024): one of [`PAD_TYPES`]. `analog` is the
/// analog pad that the data file of the core names (on PlayStation the DualShock, which starts
/// in digital mode as the real pad does), `digital` the plain pad of the console. A core that
/// names no analog pad always plays on the plain pad. A game reads it at its start.
pub const INPUT_PAD_TYPE: &str = "input.pad_type";

/// The key of the layout of the controls of a game (`docs/spec/controls.md`, section 8):
/// `auto` for the default of the kind of each controller, `none` for the letters of the
/// controller as they are, or the id of a layout of `data/input/layouts.toml`. The app
/// knows the ids; an id that it does not know acts as `auto`.
pub const CONTROLS_LAYOUT: &str = "controls.layout";

/// The largest length of an id in [`CONTROLS_LAYOUT`], in bytes.
pub const CONTROLS_LAYOUT_MAX_LEN: usize = 32;

/// The key of the name of the machine on the network (`docs/spec/machine-name.md`): `auto`
/// for the automatic name `neptron-xxxx`, or a custom name. The boot checks a custom name
/// (`neptron_platform::check_name`: 1 to 14 characters of `a-z`, `0-9` and `-`, no `-` first
/// or last) and uses the automatic name for a bad one, so the schema keeps any text and the
/// frontend can tell the user. The new name comes at the next start.
///
/// Help text: "The name of this machine on the network. A new name comes at the next start."
pub const NETWORK_NAME: &str = "network.name";

/// The longest value of [`NETWORK_NAME`], in bytes: a DNS label.
pub const NETWORK_NAME_MAX_LEN: usize = 63;

/// The key of "Continue next time" (`docs/spec/save-states.md`, OP-131): on, "Quit game" keeps
/// a save state of the moment, and the next start of the game continues from it. A game and
/// a system can set it; there is no global value, as the owner decided.
pub const GAME_RESUME_ON_START: &str = "game.resume_on_start";

/// The choices of [`INPUT_PAD_TYPE`], in menu order.
pub const PAD_TYPES: &[&str] = &["analog", "digital"];

/// The key of the horizontal picture position, in steps to the right. The levels add
/// (OP-123). The global level lives in the file of the monitor profile
/// ([`crate::Target::Monitor`]); a value in `global.toml` is not read. An expert key: the
/// "Picture position" screens set it.
pub const DISPLAY_PICTURE_H: &str = "display.picture_h";

/// The key of the vertical picture position, in lines down. As [`DISPLAY_PICTURE_H`].
pub const DISPLAY_PICTURE_V: &str = "display.picture_v";

/// The key of the picture width, in steps wider. As [`DISPLAY_PICTURE_H`]. A TV ignores it.
pub const DISPLAY_PICTURE_WIDTH: &str = "display.picture_width";

/// The key of the internal resolution of a 3D core (`docs/spec/internal-resolution.md`): one
/// of [`INTERNAL_RESOLUTIONS`]. `native` draws at the resolution of the console; `2x`, `3x`
/// and `4x` ask for that many times its lines. The session gives the core the largest scale
/// that the core offers, the machine allows and the screen shows, at most this value, and
/// native on a CRT, on a TV and with scanlines on a flat panel. A game and a system can set
/// it; there is no global value, as the owner decided. A change in a game applies at once.
///
/// Help text: "Native: the lines of the console. Higher: sharper 3D, slower."
pub const DISPLAY_INTERNAL_RESOLUTION: &str = "display.internal_resolution";

/// The choices of [`DISPLAY_INTERNAL_RESOLUTION`], in menu order: the wanted scale is 1 to 4.
pub const INTERNAL_RESOLUTIONS: &[&str] = &["native", "2x", "3x", "4x"];

/// The scale of a value of [`DISPLAY_INTERNAL_RESOLUTION`]: 1 for `native`, 2 to 4 for `2x`
/// to `4x`; `None` for a text that is not in [`INTERNAL_RESOLUTIONS`].
pub fn internal_resolution_scale(value: &str) -> Option<u8> {
    INTERNAL_RESOLUTIONS
        .iter()
        .zip(1..)
        .find_map(|(choice, k)| (*choice == value).then_some(k))
}

/// The key of the layout of the scanout buffers (`docs/spec/gpu-frame.md`): one of
/// [`SCANOUT_LAYOUTS`]. `auto` takes the layouts that the plane offers, with a walk to
/// linear when a mode refuses them; `linear` asks for linear buffers on every driver. The
/// buffers belong to the machine, so the key is global only. The app reads it when it opens
/// the display, so a change applies at the next start.
///
/// Help text: "Linear can fix a faulty picture. It applies at the next start."
pub const DISPLAY_SCANOUT: &str = "display.scanout";

/// The choices of [`DISPLAY_SCANOUT`], in menu order.
pub const SCANOUT_LAYOUTS: &[&str] = &["auto", "linear"];

/// The key of the interlace switch of a GPIO video board: one of [`INTERLACE_CHOICES`].
/// The value lives as `interlace` in the `[video]` section of `neptron.toml` on the boot
/// partition, as the video output does; a value in `global.toml` is not read. `off` takes
/// every interlaced mode away from the board, so a game with 480 or 576 lines gets a
/// progressive mode. The menu always stays progressive. The row shows only while a board
/// is the video output on a model that offers interlace with it.
pub const DISPLAY_INTERLACE: &str = "display.interlace";

/// The choices of [`DISPLAY_INTERLACE`], in menu order.
pub const INTERLACE_CHOICES: &[&str] = &["on", "off"];

/// The picture position keys, in the order of the values on the screen.
pub const PICTURE_KEYS: [&str; 3] = [DISPLAY_PICTURE_H, DISPLAY_PICTURE_V, DISPLAY_PICTURE_WIDTH];

/// The most steps of a picture key at one level, either way.
pub const PICTURE_STEPS_MAX: i64 = 20;

static BUILTIN: [Entry; 29] = [
    Entry {
        key: DISPLAY_OUTPUT,
        label: "Video output",
        kind: Kind::Name {
            max_len: NAME_MAX_LEN,
            default: "auto",
        },
        levels: Levels::GLOBAL,
        live: true,
        safety: Safety::ConfirmOrRevert,
        applies_to: AppliesTo::Every,
        expert: false,
    },
    Entry {
        key: DISPLAY_MONITOR,
        label: "Screen type",
        kind: Kind::Name {
            max_len: NAME_MAX_LEN,
            default: "auto",
        },
        levels: Levels::GLOBAL,
        live: true,
        safety: Safety::ConfirmOrRevert,
        applies_to: AppliesTo::NotTv,
        expert: false,
    },
    Entry {
        key: DISPLAY_STYLE,
        label: "Picture style",
        kind: Kind::Choice {
            choices: PICTURE_STYLES,
            default: "auto",
        },
        levels: Levels::ALL,
        live: true,
        safety: Safety::Validated,
        applies_to: AppliesTo::Every,
        expert: false,
    },
    Entry {
        key: DISPLAY_REFRESH_POLICY,
        label: "Refresh rate",
        kind: Kind::Choice {
            choices: REFRESH_POLICIES,
            default: "exact",
        },
        levels: Levels::ALL,
        live: true,
        safety: Safety::Validated,
        applies_to: AppliesTo::CrtNotTv,
        expert: false,
    },
    Entry {
        key: INPUT_MENU_HOLD_START_SECONDS,
        label: "Hold Start for menu",
        kind: Kind::Int {
            min: 0,
            max: MENU_HOLD_START_MAX_SECONDS,
            default: 0,
        },
        levels: Levels::GLOBAL,
        live: true,
        safety: Safety::None,
        applies_to: AppliesTo::Every,
        expert: false,
    },
    Entry {
        key: DISPLAY_SCANLINES,
        label: "Scanlines",
        kind: Kind::Choice {
            choices: SCANLINE_MODES,
            default: "auto",
        },
        levels: Levels::ALL,
        live: true,
        safety: Safety::None,
        applies_to: AppliesTo::Every,
        expert: false,
    },
    Entry {
        key: DISPLAY_SCANLINE_STRENGTH,
        label: "Scanline strength",
        kind: Kind::Int {
            min: 0,
            max: SCANLINE_STRENGTH_MAX_PERCENT,
            default: SCANLINE_STRENGTH_DEFAULT_PERCENT,
        },
        levels: Levels::ALL,
        live: true,
        safety: Safety::None,
        applies_to: AppliesTo::Every,
        expert: false,
    },
    Entry {
        key: AUDIO_VOLUME,
        label: "Volume",
        kind: Kind::Int {
            min: 0,
            max: AUDIO_VOLUME_MAX_PERCENT,
            default: AUDIO_VOLUME_DEFAULT_PERCENT,
        },
        levels: Levels::ALL,
        live: true,
        safety: Safety::None,
        applies_to: AppliesTo::Every,
        expert: false,
    },
    Entry {
        key: AUDIO_OUTPUT,
        label: "Audio output",
        kind: Kind::Text {
            max_len: AUDIO_OUTPUT_MAX_LEN,
            default: "auto",
        },
        levels: Levels::GLOBAL,
        live: false,
        safety: Safety::None,
        applies_to: AppliesTo::Every,
        expert: false,
    },
    // The standard is the monitor of a TV, so it is global as the monitor is: the guard
    // keeps the monitor of the boot for every game, and a per-game standard would revert.
    Entry {
        key: DISPLAY_TV,
        label: "TV standard",
        kind: Kind::Choice {
            choices: TV_STANDARDS,
            default: "auto",
        },
        levels: Levels::GLOBAL,
        live: true,
        safety: Safety::ConfirmOrRevert,
        applies_to: AppliesTo::Tv,
        expert: false,
    },
    Entry {
        key: DISPLAY_TV_WIDTH,
        label: "Picture shape",
        kind: Kind::Choice {
            choices: TV_WIDTHS,
            default: "aspect",
        },
        levels: Levels::ALL,
        live: true,
        safety: Safety::Validated,
        applies_to: AppliesTo::Tv,
        expert: false,
    },
    Entry {
        key: DISPLAY_VERTICAL,
        label: "Vertical games",
        kind: Kind::Choice {
            choices: VERTICAL_MODES,
            default: "exact",
        },
        levels: Levels::ALL,
        live: true,
        safety: Safety::Validated,
        applies_to: AppliesTo::Every,
        expert: true,
    },
    Entry {
        key: DISPLAY_PANEL_SCALE,
        label: "Flat panel scaling",
        kind: Kind::Choice {
            choices: PANEL_SCALES,
            default: "auto",
        },
        levels: Levels::ALL,
        live: true,
        safety: Safety::Validated,
        applies_to: AppliesTo::FlatPanel,
        expert: true,
    },
    Entry {
        key: DISPLAY_SCREENSAVER,
        label: "Screensaver",
        kind: Kind::Bool { default: true },
        levels: Levels::GLOBAL,
        live: true,
        safety: Safety::None,
        applies_to: AppliesTo::Every,
        expert: false,
    },
    Entry {
        key: DISPLAY_SCREENSAVER_MINUTES,
        label: "Screensaver after",
        kind: Kind::Choice {
            choices: SCREENSAVER_MINUTES,
            default: "5",
        },
        levels: Levels::GLOBAL,
        live: true,
        safety: Safety::None,
        applies_to: AppliesTo::Every,
        expert: false,
    },
    Entry {
        key: DISPLAY_ORIENTATION,
        label: "Orientation",
        kind: Kind::Choice {
            choices: SCREEN_ORIENTATIONS,
            default: "0",
        },
        levels: Levels::GLOBAL,
        live: true,
        safety: Safety::Validated,
        applies_to: AppliesTo::Every,
        expert: false,
    },
    Entry {
        key: DISPLAY_ROTATION,
        label: "Game rotation",
        kind: Kind::Choice {
            choices: GAME_ORIENTATIONS,
            default: "auto",
        },
        levels: Levels::new(true, false, false),
        live: true,
        safety: Safety::Validated,
        applies_to: AppliesTo::Every,
        expert: false,
    },
    // The filter changes the scene only, never the mode, so it has no safety class.
    Entry {
        key: DISPLAY_FLICKER_FILTER,
        label: "Flicker filter",
        kind: Kind::Choice {
            choices: FLICKER_FILTERS,
            default: "off",
        },
        levels: Levels::ALL,
        live: true,
        safety: Safety::None,
        applies_to: AppliesTo::Crt,
        expert: false,
    },
    // Global only, as the TV standard: it belongs to the TV. It changes no mode of the menu,
    // and a game asks with the keep prompt before its first 60 Hz picture stays.
    Entry {
        key: DISPLAY_TV_60HZ_GAMES,
        label: "60 Hz games",
        kind: Kind::Choice {
            choices: TV_60HZ_GAMES,
            default: "60hz",
        },
        levels: Levels::GLOBAL,
        live: false,
        safety: Safety::None,
        applies_to: AppliesTo::Tv,
        expert: false,
    },
    picture_entry(DISPLAY_PICTURE_H, "Picture position, horizontal"),
    picture_entry(DISPLAY_PICTURE_V, "Picture position, vertical"),
    picture_entry(DISPLAY_PICTURE_WIDTH, "Picture width"),
    // A pad belongs to a console, so the key has the game and the system levels and no
    // global one. The core gets its device at the load, so a change waits for the next game.
    Entry {
        key: INPUT_PAD_TYPE,
        label: "Controller type",
        kind: Kind::Choice {
            choices: PAD_TYPES,
            default: "analog",
        },
        levels: Levels::new(true, true, false),
        live: false,
        safety: Safety::None,
        applies_to: AppliesTo::Every,
        expert: false,
    },
    // The machine has one name, so the key is global only. The boot reads it; the DHCP
    // client, mDNS, the SMB server and the Windows discovery take it at the next start.
    Entry {
        key: NETWORK_NAME,
        label: "Machine name",
        kind: Kind::Text {
            max_len: NETWORK_NAME_MAX_LEN,
            default: "auto",
        },
        levels: Levels::GLOBAL,
        live: false,
        safety: Safety::None,
        applies_to: AppliesTo::Every,
        expert: false,
    },
    // The owner asked for it for each system and each game. The quit and the start read it,
    // so a change is live: the next quit follows it.
    Entry {
        key: GAME_RESUME_ON_START,
        label: "Continue next time",
        kind: Kind::Bool { default: false },
        levels: Levels::new(true, true, false),
        live: true,
        safety: Safety::None,
        applies_to: AppliesTo::Every,
        expert: false,
    },
    // The owner asked for a value of each system with an override of each game. The scale
    // changes the pixels that the core draws, never the mode or the place of the picture, so
    // it has no safety class. The row shows on every display: on a CRT or a TV its values
    // above native are greyed, and the value stays for a machine that also drives a panel.
    Entry {
        key: DISPLAY_INTERNAL_RESOLUTION,
        label: "Internal resolution",
        kind: Kind::Choice {
            choices: INTERNAL_RESOLUTIONS,
            default: "native",
        },
        levels: Levels::new(true, true, false),
        live: true,
        safety: Safety::None,
        applies_to: AppliesTo::Every,
        expert: false,
    },
    // The layout changes no timing: every mode still passes the validator and its test-only
    // commit, so the key has no safety class. A change makes no buffers in a run: only the
    // next open of the display reads it.
    Entry {
        key: DISPLAY_SCANOUT,
        label: "Screen buffer",
        kind: Kind::Choice {
            choices: SCANOUT_LAYOUTS,
            default: "auto",
        },
        levels: Levels::GLOBAL,
        live: false,
        safety: Safety::None,
        applies_to: AppliesTo::Every,
        expert: false,
    },
    // Each mode that interlace gives passes the validator, and the menu stays progressive,
    // so the switch needs no confirm.
    Entry {
        key: DISPLAY_INTERLACE,
        label: "Interlace",
        kind: Kind::Choice {
            choices: INTERLACE_CHOICES,
            default: "on",
        },
        levels: Levels::GLOBAL,
        live: true,
        safety: Safety::Validated,
        applies_to: AppliesTo::Every,
        expert: false,
    },
    // A layout belongs to a system, so the key has no global level.
    Entry {
        key: CONTROLS_LAYOUT,
        label: "Layout",
        kind: Kind::Name {
            max_len: CONTROLS_LAYOUT_MAX_LEN,
            default: "auto",
        },
        levels: Levels::new(true, true, false),
        live: true,
        safety: Safety::None,
        applies_to: AppliesTo::Every,
        expert: false,
    },
];

/// A picture position key: a whole number of steps at every level, applied at once, by
/// the timing of the mode on a CRT, so every mode passes the validator. A flat panel
/// ignores it.
const fn picture_entry(key: &'static str, label: &'static str) -> Entry {
    Entry {
        key,
        label,
        kind: Kind::Int {
            min: -PICTURE_STEPS_MAX,
            max: PICTURE_STEPS_MAX,
            default: 0,
        },
        levels: Levels::ALL,
        live: true,
        safety: Safety::Validated,
        applies_to: AppliesTo::Crt,
        expert: true,
    }
}

impl Schema {
    /// The built-in schema: every setting that NEPTRON knows, in menu order.
    pub fn builtin() -> Self {
        // The test `builtin_entries_pass_the_schema_check` proves these entries valid.
        Schema::from_entries_unchecked(BUILTIN.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{DisplayClass, Invalid, Level, Source, Value, ValueType};
    use crate::{Change, Issue, IssueKind, Layer, Layers, edit, parse_layer, resolve_key};

    #[test]
    fn each_internal_resolution_gives_its_scale_and_another_text_none() {
        for (value, k) in [("native", 1), ("2x", 2), ("3x", 3), ("4x", 4)] {
            assert_eq!(internal_resolution_scale(value), Some(k), "{value}");
        }
        for value in ["8x", "1x", "", "Native"] {
            assert_eq!(internal_resolution_scale(value), None, "{value}");
        }
    }

    /// One line per key, with the parts that a file depends on: type, levels and choices.
    fn describe(entry: &Entry) -> String {
        let levels: Vec<_> = entry.levels.iter().map(Level::name).collect();
        let kind = match entry.kind {
            Kind::Bool { .. } => "bool".to_owned(),
            Kind::Int { .. } => "int".to_owned(),
            Kind::Choice { choices, .. } => format!("choice {}", choices.join("|")),
            Kind::Name { .. } => "name".to_owned(),
            Kind::Text { .. } => "text".to_owned(),
        };
        format!("{} {} {}", entry.key, levels.join(","), kind)
    }

    #[test]
    fn builtin_entries_pass_the_schema_check() {
        assert_eq!(
            Schema::from_entries(BUILTIN.to_vec()),
            Ok(Schema::builtin())
        );
    }

    #[test]
    fn builtin_keys_match_the_append_only_key_list() {
        let fixture = include_str!("../tests/fixtures/keys.txt");
        let mut lines = fixture
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'));
        assert_eq!(
            lines.next(),
            Some(format!("{VERSION_KEY} {SCHEMA_VERSION}").as_str()),
            "SCHEMA_VERSION changed. It changes only with the file layout, never for an \
             added key or choice. If the layout really changed, update the first line of \
             tests/fixtures/keys.txt."
        );
        let expected: Vec<_> = lines.collect();
        let actual: Vec<_> = Schema::builtin().entries().iter().map(describe).collect();
        assert_eq!(
            actual, expected,
            "The schema does not match tests/fixtures/keys.txt. Keys and choices are \
             append-only: to add a key, append its line; to add a choice, append it to the \
             end of its line. Never rename or remove a key or a choice, and do not change \
             SCHEMA_VERSION for an addition."
        );
    }

    #[test]
    fn builtin_defaults_are_the_first_boot_defaults() {
        let schema = Schema::builtin();
        let default = |key| schema.get(key).unwrap().kind.default_value().to_string();
        assert_eq!(default(DISPLAY_OUTPUT), "auto");
        assert_eq!(default(DISPLAY_MONITOR), "auto");
        assert_eq!(default(DISPLAY_STYLE), "auto");
        assert_eq!(default(DISPLAY_REFRESH_POLICY), "exact");
        assert_eq!(default(INPUT_MENU_HOLD_START_SECONDS), "0");
        assert_eq!(default(DISPLAY_SCANLINES), "auto");
        assert_eq!(default(DISPLAY_SCANLINE_STRENGTH), "75");
        assert_eq!(default(AUDIO_VOLUME), "80");
        assert_eq!(default(AUDIO_OUTPUT), "auto");
        assert_eq!(default(DISPLAY_TV), "auto");
        assert_eq!(default(DISPLAY_TV_WIDTH), "aspect");
        assert_eq!(default(DISPLAY_SCREENSAVER), "true");
        assert_eq!(default(DISPLAY_SCREENSAVER_MINUTES), "5");
        assert_eq!(default(DISPLAY_ORIENTATION), "0");
        assert_eq!(default(DISPLAY_ROTATION), "auto");
        assert_eq!(default(DISPLAY_FLICKER_FILTER), "off");
        assert_eq!(default(DISPLAY_TV_60HZ_GAMES), "60hz");
        assert_eq!(default(DISPLAY_PICTURE_H), "0");
        assert_eq!(default(DISPLAY_PICTURE_V), "0");
        assert_eq!(default(DISPLAY_PICTURE_WIDTH), "0");
        assert_eq!(default(GAME_RESUME_ON_START), "false");
        assert_eq!(default(DISPLAY_INTERNAL_RESOLUTION), "native");
        assert_eq!(default(DISPLAY_SCANOUT), "auto");
        assert_eq!(default(DISPLAY_INTERLACE), "on");
    }

    #[test]
    fn interlace_is_a_global_switch_of_a_board_that_the_validator_guards() {
        let schema = Schema::builtin();
        let entry = schema.get(DISPLAY_INTERLACE).unwrap();
        assert_eq!(entry.label, "Interlace");
        assert_eq!(entry.levels, Levels::GLOBAL);
        assert_eq!(entry.safety, Safety::Validated);
        assert!(entry.live && !entry.expert);
        assert_eq!(entry.kind.default_value(), Value::Text("on".to_owned()));
        assert!(entry.kind.check(&Value::Text("off".to_owned())).is_ok());
        assert!(entry.kind.check(&Value::Text("auto".to_owned())).is_err());
    }

    #[test]
    fn the_screen_buffer_belongs_to_the_machine_and_applies_at_the_next_start() {
        let schema = Schema::builtin();
        let entry = schema.get(DISPLAY_SCANOUT).unwrap();
        assert_eq!(entry.label, "Screen buffer");
        assert_eq!(entry.levels, Levels::GLOBAL);
        assert_eq!(entry.safety, Safety::None);
        assert_eq!(entry.applies_to, AppliesTo::Every);
        assert!(!entry.live && !entry.expert);
        assert_eq!(
            entry.kind,
            Kind::Choice {
                choices: &["auto", "linear"],
                default: "auto"
            }
        );
    }

    #[test]
    fn the_internal_resolution_belongs_to_a_game_or_a_system_and_is_live() {
        let schema = Schema::builtin();
        let entry = schema.get(DISPLAY_INTERNAL_RESOLUTION).unwrap();
        assert_eq!(entry.label, "Internal resolution");
        assert_eq!(entry.levels, Levels::new(true, true, false));
        assert_eq!(entry.safety, Safety::None);
        assert!(entry.live && !entry.expert);
        assert_eq!(
            entry.kind,
            Kind::Choice {
                choices: &["native", "2x", "3x", "4x"],
                default: "native",
            }
        );
        for class in [DisplayClass::Crt, DisplayClass::Tv, DisplayClass::FlatPanel] {
            assert!(entry.shown(class), "{class:?}");
            assert!(entry.applies_to.applies(class), "{class:?}");
        }
    }

    #[test]
    fn a_game_internal_resolution_wins_over_the_system_one() {
        let schema = Schema::builtin();
        let system = parse_layer(
            &schema,
            Level::System,
            "[display]\ninternal_resolution = \"2x\"\n",
        );
        let game = parse_layer(
            &schema,
            Level::Game,
            "[display]\ninternal_resolution = \"4x\"\n",
        );
        assert_eq!(system.issues, []);
        assert_eq!(game.issues, []);
        let both = Layers::try_new(None, Some(&system.layer), Some(&game.layer)).unwrap();
        let resolved = resolve_key(&schema, &both, DISPLAY_INTERNAL_RESOLUTION).unwrap();
        assert_eq!(
            (resolved.value, resolved.source),
            (Value::Text("4x".into()), Source::Game)
        );
        let system_only = Layers::try_new(None, Some(&system.layer), None).unwrap();
        let resolved = resolve_key(&schema, &system_only, DISPLAY_INTERNAL_RESOLUTION).unwrap();
        assert_eq!(
            (resolved.value, resolved.source),
            (Value::Text("2x".into()), Source::System)
        );
    }

    #[test]
    fn with_no_file_the_internal_resolution_is_native() {
        let schema = Schema::builtin();
        let none = Layers::try_new(None, None, None).unwrap();
        let resolved = resolve_key(&schema, &none, DISPLAY_INTERNAL_RESOLUTION).unwrap();
        assert_eq!(
            (resolved.value, resolved.source),
            (Value::Text("native".into()), Source::Default)
        );
    }

    #[test]
    fn the_internal_resolution_refuses_a_global_value_and_a_value_out_of_the_choices() {
        let schema = Schema::builtin();
        let global = parse_layer(
            &schema,
            Level::Global,
            "[display]\ninternal_resolution = \"2x\"\n",
        );
        assert_eq!(global.layer.get(DISPLAY_INTERNAL_RESOLUTION), None);
        assert_eq!(
            global.issues[0].kind,
            IssueKind::LevelNotAllowed {
                level: Level::Global
            }
        );
        let mut layer = Layer::new(Level::Global);
        assert!(
            layer
                .set(
                    &schema,
                    DISPLAY_INTERNAL_RESOLUTION,
                    Value::Text("2x".into())
                )
                .is_err()
        );
        for value in ["\"8x\"", "\"1x\"", "\"auto\"", "2"] {
            let src = format!("[display]\ninternal_resolution = {value}\n");
            let parsed = parse_layer(&schema, Level::Game, &src);
            assert_eq!(parsed.layer.get(DISPLAY_INTERNAL_RESOLUTION), None, "{src}");
            assert_eq!(parsed.issues.len(), 1, "{src}");
            assert!(
                matches!(parsed.issues[0].kind, IssueKind::Invalid { .. }),
                "{src}: {:?}",
                parsed.issues
            );
        }
    }

    #[test]
    fn the_internal_resolution_round_trips_through_a_system_file() {
        let schema = Schema::builtin();
        let text = edit(
            &schema,
            Level::System,
            "",
            &[Change::Set {
                key: DISPLAY_INTERNAL_RESOLUTION,
                value: Value::Text("3x".into()),
            }],
        )
        .unwrap();
        assert_eq!(
            text,
            "schema_version = 1\n\n[display]\ninternal_resolution = \"3x\"\n"
        );
        let parsed = parse_layer(&schema, Level::System, &text);
        assert_eq!(parsed.issues, []);
        assert_eq!(
            parsed.layer.get(DISPLAY_INTERNAL_RESOLUTION),
            Some(&Value::Text("3x".into()))
        );
    }

    #[test]
    fn a_layout_belongs_to_a_game_or_a_system_and_acts_at_once() {
        let schema = Schema::builtin();
        let entry = schema.get(CONTROLS_LAYOUT).unwrap();
        assert_eq!(entry.levels, Levels::new(true, true, false));
        assert_eq!(entry.safety, Safety::None);
        assert!(entry.live && !entry.expert);
        let text = edit(
            &schema,
            Level::Game,
            "",
            &[Change::Set {
                key: CONTROLS_LAYOUT,
                value: Value::Text("box".into()),
            }],
        )
        .unwrap();
        assert_eq!(text, "schema_version = 1\n\n[controls]\nlayout = \"box\"\n");
        let parsed = parse_layer(&schema, Level::Game, &text);
        assert_eq!(parsed.issues, []);
        assert_eq!(
            parsed.layer.get(CONTROLS_LAYOUT),
            Some(&Value::Text("box".into()))
        );
        let global = parse_layer(&schema, Level::Global, &text);
        assert_eq!(global.layer.get(CONTROLS_LAYOUT), None);
        assert_eq!(global.issues.len(), 1);
    }

    #[test]
    fn resume_on_start_is_for_games_and_systems_only() {
        let schema = Schema::builtin();
        let entry = schema.get(GAME_RESUME_ON_START).unwrap();
        assert_eq!(entry.levels, Levels::new(true, true, false));
        assert_eq!(entry.safety, Safety::None);
        assert!(entry.live && !entry.expert);
    }

    #[test]
    fn the_picture_keys_are_expert_steps_at_every_level() {
        let schema = Schema::builtin();
        for key in [DISPLAY_PICTURE_H, DISPLAY_PICTURE_V, DISPLAY_PICTURE_WIDTH] {
            let entry = schema.get(key).unwrap();
            assert_eq!(entry.levels, Levels::ALL, "{key}");
            assert_eq!(entry.safety, Safety::Validated, "{key}");
            assert!(entry.live && entry.expert, "{key}");
            assert!(!entry.applies_to.applies(DisplayClass::FlatPanel), "{key}");
            assert!(entry.kind.check(&Value::Int(-20)).is_ok(), "{key}");
            assert!(entry.kind.check(&Value::Int(21)).is_err(), "{key}");
        }
    }

    #[test]
    fn the_flicker_filter_is_live_at_every_level_and_does_nothing_on_a_panel() {
        let schema = Schema::builtin();
        let entry = schema.get(DISPLAY_FLICKER_FILTER).unwrap();
        assert_eq!(entry.label, "Flicker filter");
        assert_eq!(entry.levels, Levels::ALL);
        assert_eq!(entry.safety, Safety::None);
        assert!(entry.live && !entry.expert);
        assert!(entry.applies_to.applies(DisplayClass::Crt));
        assert!(entry.applies_to.applies(DisplayClass::Tv));
        assert!(!entry.applies_to.applies(DisplayClass::FlatPanel));
        for class in [DisplayClass::Crt, DisplayClass::Tv, DisplayClass::FlatPanel] {
            assert!(entry.applies_to.shown(class), "{class:?}: the row shows");
        }
    }

    #[test]
    fn the_pad_type_belongs_to_a_game_or_a_system_and_waits_for_the_next_game() {
        let schema = Schema::builtin();
        let entry = schema.get(INPUT_PAD_TYPE).unwrap();
        assert_eq!(entry.label, "Controller type");
        assert!(entry.levels.allows(Level::Game));
        assert!(entry.levels.allows(Level::System));
        assert!(!entry.levels.allows(Level::Global));
        assert!(!entry.live && !entry.expert);
        assert_eq!(entry.safety, Safety::None);
        assert_eq!(entry.kind.default_value().to_string(), "analog");
        for class in [DisplayClass::Crt, DisplayClass::Tv, DisplayClass::FlatPanel] {
            assert!(entry.shown(class), "{class:?}");
        }
    }

    #[test]
    fn the_screen_orientation_is_global_and_the_game_orientation_is_of_a_game() {
        let schema = Schema::builtin();
        let screen = schema.get(DISPLAY_ORIENTATION).unwrap();
        assert_eq!(screen.levels, Levels::GLOBAL);
        assert_eq!(screen.label, "Orientation");
        let game = schema.get(DISPLAY_ROTATION).unwrap();
        assert_eq!(game.levels, Levels::new(true, false, false));
        assert_eq!(game.label, "Game rotation");
        for entry in [screen, game] {
            assert_eq!(entry.safety, Safety::Validated, "{}", entry.key);
            assert_eq!(entry.applies_to, AppliesTo::Every, "{}", entry.key);
            assert!(entry.live && !entry.expert, "{}", entry.key);
        }
    }

    #[test]
    fn the_orientations_round_trip_through_a_file_at_their_levels() {
        let schema = Schema::builtin();
        let global = edit(
            &schema,
            Level::Global,
            "",
            &[Change::Set {
                key: DISPLAY_ORIENTATION,
                value: Value::Text("270".into()),
            }],
        )
        .unwrap();
        assert_eq!(
            global,
            "schema_version = 1\n\n[display]\norientation = \"270\"\n"
        );
        let parsed = parse_layer(&schema, Level::Global, &global);
        assert_eq!(parsed.issues, []);
        let game = edit(
            &schema,
            Level::Game,
            "",
            &[Change::Set {
                key: DISPLAY_ROTATION,
                value: Value::Text("90".into()),
            }],
        )
        .unwrap();
        let game = parse_layer(&schema, Level::Game, &game);
        assert_eq!(game.issues, []);
        let layers = Layers::try_new(Some(&parsed.layer), None, Some(&game.layer)).unwrap();
        for (key, value, source) in [
            (DISPLAY_ORIENTATION, "270", Source::Global),
            (DISPLAY_ROTATION, "90", Source::Game),
        ] {
            let resolved = resolve_key(&schema, &layers, key).unwrap();
            assert_eq!(resolved.value, Value::Text(value.into()), "{key}");
            assert_eq!(resolved.source, source, "{key}");
        }
    }

    #[test]
    fn the_orientations_refuse_another_level_and_a_value_out_of_the_choices() {
        let schema = Schema::builtin();
        for level in [Level::System, Level::Game] {
            let parsed = parse_layer(&schema, level, "[display]\norientation = \"90\"\n");
            assert_eq!(parsed.layer.get(DISPLAY_ORIENTATION), None);
            assert_eq!(parsed.issues[0].kind, IssueKind::LevelNotAllowed { level });
        }
        for level in [Level::System, Level::Global] {
            let parsed = parse_layer(&schema, level, "[display]\nrotation = \"90\"\n");
            assert_eq!(parsed.layer.get(DISPLAY_ROTATION), None);
            assert_eq!(parsed.issues[0].kind, IssueKind::LevelNotAllowed { level });
        }
        for (level, src) in [
            (Level::Global, "[display]\norientation = \"45\"\n"),
            (Level::Global, "[display]\norientation = \"auto\"\n"),
            (Level::Game, "[display]\nrotation = \"360\"\n"),
        ] {
            let parsed = parse_layer(&schema, level, src);
            assert!(parsed.layer.get(DISPLAY_ORIENTATION).is_none());
            assert!(parsed.layer.get(DISPLAY_ROTATION).is_none());
            assert!(
                matches!(
                    parsed.issues[0].kind,
                    IssueKind::Invalid {
                        reason: Invalid::NotAChoice { .. }
                    }
                ),
                "{src}"
            );
        }
    }

    #[test]
    fn the_screensaver_settings_are_global_and_round_trip_through_a_file() {
        let schema = Schema::builtin();
        for key in [DISPLAY_SCREENSAVER, DISPLAY_SCREENSAVER_MINUTES] {
            let entry = schema.get(key).unwrap();
            assert_eq!(entry.levels, Levels::GLOBAL);
            assert_eq!(entry.safety, Safety::None);
            assert!(entry.live && !entry.expert);
        }
        let text = edit(
            &schema,
            Level::Global,
            "",
            &[
                Change::Set {
                    key: DISPLAY_SCREENSAVER,
                    value: Value::Bool(false),
                },
                Change::Set {
                    key: DISPLAY_SCREENSAVER_MINUTES,
                    value: Value::Text("30".into()),
                },
            ],
        )
        .unwrap();
        let parsed = parse_layer(&schema, Level::Global, &text);
        assert_eq!(parsed.issues, []);
        assert_eq!(
            parsed.layer.get(DISPLAY_SCREENSAVER),
            Some(&Value::Bool(false))
        );
        assert_eq!(
            parsed.layer.get(DISPLAY_SCREENSAVER_MINUTES),
            Some(&Value::Text("30".into()))
        );
        let game = parse_layer(&schema, Level::Game, &text);
        assert_eq!(game.layer.get(DISPLAY_SCREENSAVER), None);
        let bad = parse_layer(
            &schema,
            Level::Global,
            "[display]\nscreensaver_minutes = \"7\"\n",
        );
        assert_eq!(bad.layer.get(DISPLAY_SCREENSAVER_MINUTES), None);
        assert_eq!(bad.issues.len(), 1);
    }

    #[test]
    fn the_60_hz_games_row_is_global_on_a_tv_and_applies_at_the_next_game() {
        let schema = Schema::builtin();
        let entry = schema.get(DISPLAY_TV_60HZ_GAMES).unwrap();
        assert_eq!(entry.label, "60 Hz games");
        assert_eq!(entry.levels, Levels::GLOBAL);
        assert_eq!(entry.safety, Safety::None);
        assert!(!entry.live && !entry.expert);
        assert_eq!(entry.applies_to, AppliesTo::Tv);
        let Kind::Choice { choices, default } = entry.kind else {
            panic!("a choice");
        };
        assert_eq!(choices, ["60hz", "50hz"]);
        assert_eq!(default, "60hz");
        let text = "[display]\ntv_60hz_games = \"50hz\"\n";
        let global = parse_layer(&schema, Level::Global, text);
        assert_eq!(global.issues, []);
        assert_eq!(
            global.layer.get(DISPLAY_TV_60HZ_GAMES),
            Some(&Value::Text("50hz".into()))
        );
        let system = parse_layer(&schema, Level::System, text);
        assert_eq!(system.layer.get(DISPLAY_TV_60HZ_GAMES), None);
        assert_eq!(system.issues.len(), 1, "a system file cannot set it");
        let bad = parse_layer(
            &schema,
            Level::Global,
            "[display]\ntv_60hz_games = \"55hz\"\n",
        );
        assert_eq!(bad.layer.get(DISPLAY_TV_60HZ_GAMES), None);
        assert_eq!(bad.issues.len(), 1);
    }

    #[test]
    fn the_tv_standard_is_global_and_the_width_is_at_every_level() {
        let schema = Schema::builtin();
        let tv = schema.get(DISPLAY_TV).unwrap();
        assert_eq!(tv.levels, Levels::GLOBAL);
        assert_eq!(tv.safety, Safety::ConfirmOrRevert);
        assert_eq!(tv.applies_to, AppliesTo::Tv);
        let width = schema.get(DISPLAY_TV_WIDTH).unwrap();
        assert_eq!(width.levels, Levels::ALL);
        assert_eq!(width.safety, Safety::Validated);
        assert_eq!(width.applies_to, AppliesTo::Tv);
        let parsed = parse_layer(
            &schema,
            Level::Global,
            "[display]\ntv = \"pal_60\"\ntv_width = \"integer\"\n",
        );
        assert_eq!(parsed.issues, []);
        assert_eq!(
            parsed.layer.get(DISPLAY_TV),
            Some(&Value::Text("pal_60".into()))
        );
        let game = parse_layer(
            &schema,
            Level::Game,
            "[display]\ntv = \"pal\"\ntv_width = \"fill\"\n",
        );
        assert_eq!(game.layer.get(DISPLAY_TV), None);
        assert_eq!(
            game.issues[0].kind,
            IssueKind::LevelNotAllowed { level: Level::Game }
        );
        assert_eq!(
            game.layer.get(DISPLAY_TV_WIDTH),
            Some(&Value::Text("fill".into()))
        );
        let bad = parse_layer(&schema, Level::Global, "[display]\ntv = \"pal_70\"\n");
        assert_eq!(bad.layer.get(DISPLAY_TV), None);
        assert!(matches!(
            bad.issues[0].kind,
            IssueKind::Invalid {
                reason: Invalid::NotAChoice { .. }
            }
        ));
    }

    #[test]
    fn a_tv_setting_shows_only_on_a_tv_and_the_monitor_and_the_rate_never_apply_there() {
        let schema = Schema::builtin();
        for entry in schema.entries() {
            let tv_only =
                [DISPLAY_TV, DISPLAY_TV_WIDTH, DISPLAY_TV_60HZ_GAMES].contains(&entry.key);
            // The row of an expert key never shows; this test reads where a row would show.
            let panel_only = entry.key == DISPLAY_PANEL_SCALE;
            for class in [DisplayClass::Crt, DisplayClass::FlatPanel] {
                let panel = class == DisplayClass::FlatPanel;
                assert_eq!(
                    entry.applies_to.shown(class),
                    !tv_only && (!panel_only || panel),
                    "{} {class:?}",
                    entry.key
                );
            }
            assert_eq!(
                entry.applies_to.shown(DisplayClass::Tv),
                !panel_only,
                "{}",
                entry.key
            );
            assert_eq!(
                entry.applies_to.applies(DisplayClass::Tv),
                ![DISPLAY_MONITOR, DISPLAY_REFRESH_POLICY, DISPLAY_PANEL_SCALE]
                    .contains(&entry.key),
                "{}: the monitor and the rate come from the TV standard, and a TV is no panel",
                entry.key
            );
        }
    }

    #[test]
    fn the_volume_is_a_whole_percent_at_every_level_and_live() {
        let schema = Schema::builtin();
        let entry = schema.get(AUDIO_VOLUME).unwrap();
        assert_eq!(
            entry.kind,
            Kind::Int {
                min: 0,
                max: 100,
                default: 80
            }
        );
        assert_eq!(entry.levels, Levels::ALL);
        assert_eq!(entry.safety, Safety::None);
        assert!(entry.live);
        for level in Level::ORDER {
            let parsed = parse_layer(&schema, level, "[audio]\nvolume = 35\n");
            assert_eq!(parsed.issues, [], "{level}");
            assert_eq!(parsed.layer.get(AUDIO_VOLUME), Some(&Value::Int(35)));
        }
        for (value, reason) in [
            (
                "101",
                Invalid::OutOfRange {
                    value: 101,
                    min: 0,
                    max: 100,
                },
            ),
            (
                "-5",
                Invalid::OutOfRange {
                    value: -5,
                    min: 0,
                    max: 100,
                },
            ),
            (
                "\"loud\"",
                Invalid::WrongType {
                    expected: ValueType::Int,
                    found: "string",
                },
            ),
        ] {
            let src = format!("[audio]\nvolume = {value}\n");
            let parsed = parse_layer(&schema, Level::Game, &src);
            assert_eq!(parsed.layer.get(AUDIO_VOLUME), None);
            assert_eq!(
                parsed.issues,
                [Issue {
                    line: Some(2),
                    key: Some(AUDIO_VOLUME.to_owned()),
                    kind: IssueKind::Invalid { reason },
                }],
                "{src}"
            );
        }
    }

    #[test]
    fn a_game_volume_wins_over_the_system_and_the_global_one() {
        let schema = Schema::builtin();
        let global = parse_layer(&schema, Level::Global, "[audio]\nvolume = 80\n");
        let system = parse_layer(&schema, Level::System, "[audio]\nvolume = 60\n");
        let game = parse_layer(&schema, Level::Game, "[audio]\nvolume = 40\n");
        let layers =
            Layers::try_new(Some(&global.layer), Some(&system.layer), Some(&game.layer)).unwrap();
        let resolved = resolve_key(&schema, &layers, AUDIO_VOLUME).unwrap();
        assert_eq!(resolved.value, Value::Int(40));
        assert_eq!(resolved.source, Source::Game);
        let layers = Layers::try_new(Some(&global.layer), Some(&system.layer), None).unwrap();
        let resolved = resolve_key(&schema, &layers, AUDIO_VOLUME).unwrap();
        assert_eq!(resolved.value, Value::Int(60));
        let none = Layers::try_new(None, None, None).unwrap();
        let resolved = resolve_key(&schema, &none, AUDIO_VOLUME).unwrap();
        assert_eq!(
            (resolved.value, resolved.source),
            (Value::Int(80), Source::Default)
        );
    }

    #[test]
    fn the_output_holds_a_device_name_as_the_backend_lists_it() {
        let schema = Schema::builtin();
        let entry = schema.get(AUDIO_OUTPUT).unwrap();
        assert_eq!(entry.levels, Levels::GLOBAL);
        assert!(!entry.live, "a new device opens at the next start");
        assert_eq!(entry.safety, Safety::None);
        let change = Change::Set {
            key: AUDIO_OUTPUT,
            value: Value::Text("hw:CARD=PCH,DEV=0".into()),
        };
        let out = edit(&schema, Level::Global, "", &[change]).unwrap();
        assert_eq!(
            out,
            "schema_version = 1\n\n[audio]\noutput = \"hw:CARD=PCH,DEV=0\"\n"
        );
        let parsed = parse_layer(&schema, Level::Global, &out);
        assert_eq!(parsed.issues, []);
        assert_eq!(
            parsed.layer.get(AUDIO_OUTPUT),
            Some(&Value::Text("hw:CARD=PCH,DEV=0".into()))
        );
        for level in [Level::System, Level::Game] {
            let parsed = parse_layer(&schema, level, "[audio]\noutput = \"auto\"\n");
            assert_eq!(parsed.layer.get(AUDIO_OUTPUT), None);
            assert_eq!(parsed.issues[0].kind, IssueKind::LevelNotAllowed { level });
        }
        let long = "x".repeat(AUDIO_OUTPUT_MAX_LEN + 1);
        for bad in [String::new(), long, "a\\u0007b".to_owned()] {
            let src = format!("[audio]\noutput = \"{bad}\"\n");
            let parsed = parse_layer(&schema, Level::Global, &src);
            assert_eq!(parsed.layer.get(AUDIO_OUTPUT), None, "{src}");
            assert!(
                matches!(
                    parsed.issues[..],
                    [Issue {
                        kind: IssueKind::Invalid {
                            reason: Invalid::BadText { .. }
                        },
                        ..
                    }]
                ),
                "{src}: {:?}",
                parsed.issues
            );
        }
        let unknown = parse_layer(&schema, Level::Global, "[audio]\nbalance = 3\n");
        assert_eq!(unknown.issues[0].kind, IssueKind::UnknownKey);
    }

    #[test]
    fn scanline_settings_change_no_signal_and_take_whole_percent() {
        let schema = Schema::builtin();
        for key in [DISPLAY_SCANLINES, DISPLAY_SCANLINE_STRENGTH] {
            let entry = schema.get(key).unwrap();
            assert_eq!(entry.safety, Safety::None, "{key}");
            assert_eq!(entry.levels, Levels::ALL, "{key}");
            assert!(entry.live, "{key}");
        }
        let strength = schema.get(DISPLAY_SCANLINE_STRENGTH).unwrap();
        assert_eq!(strength.kind.check(&Value::Int(0)), Ok(()));
        assert_eq!(strength.kind.check(&Value::Int(100)), Ok(()));
        assert!(strength.kind.check(&Value::Int(101)).is_err());
        assert!(strength.kind.check(&Value::Int(-1)).is_err());
        let mode = schema.get(DISPLAY_SCANLINES).unwrap();
        assert!(mode.kind.check(&Value::Text("black".into())).is_err());
    }

    #[test]
    fn the_start_hold_is_a_global_whole_number_of_seconds_from_0_to_10() {
        let schema = Schema::builtin();
        let entry = schema
            .entries()
            .iter()
            .find(|entry| entry.key == INPUT_MENU_HOLD_START_SECONDS)
            .unwrap();
        assert_eq!(
            entry.kind,
            Kind::Int {
                min: 0,
                max: 10,
                default: 0
            }
        );
        assert_eq!(entry.levels, Levels::GLOBAL);
        assert_eq!(entry.safety, Safety::None);
        assert!(entry.live);
        assert!(!entry.label.is_empty());
    }

    #[test]
    fn the_start_hold_accepts_0_to_10_seconds_in_a_global_file() {
        let schema = Schema::builtin();
        for seconds in [0, 1, 2, MENU_HOLD_START_MAX_SECONDS] {
            let src = format!("[input]\nmenu_hold_start_seconds = {seconds}\n");
            let parsed = parse_layer(&schema, Level::Global, &src);
            assert_eq!(parsed.issues, [], "{src}");
            assert_eq!(
                parsed.layer.get(INPUT_MENU_HOLD_START_SECONDS),
                Some(&Value::Int(seconds))
            );
        }
    }

    #[test]
    fn the_start_hold_rejects_values_out_of_range_or_of_another_type() {
        let schema = Schema::builtin();
        for (value, reason) in [
            (
                "-1",
                Invalid::OutOfRange {
                    value: -1,
                    min: 0,
                    max: 10,
                },
            ),
            (
                "11",
                Invalid::OutOfRange {
                    value: 11,
                    min: 0,
                    max: 10,
                },
            ),
            (
                "\"2\"",
                Invalid::WrongType {
                    expected: ValueType::Int,
                    found: "string",
                },
            ),
            (
                "true",
                Invalid::WrongType {
                    expected: ValueType::Int,
                    found: "boolean",
                },
            ),
        ] {
            let src = format!("[input]\nmenu_hold_start_seconds = {value}\n");
            let parsed = parse_layer(&schema, Level::Global, &src);
            assert_eq!(parsed.layer.get(INPUT_MENU_HOLD_START_SECONDS), None);
            assert_eq!(
                parsed.issues,
                [Issue {
                    line: Some(2),
                    key: Some(INPUT_MENU_HOLD_START_SECONDS.to_owned()),
                    kind: IssueKind::Invalid { reason },
                }],
                "{src}"
            );
        }
    }

    #[test]
    fn the_start_hold_cannot_be_set_for_a_system_or_a_game() {
        let schema = Schema::builtin();
        for level in [Level::System, Level::Game] {
            let parsed = parse_layer(&schema, level, "[input]\nmenu_hold_start_seconds = 2\n");
            assert_eq!(parsed.layer.get(INPUT_MENU_HOLD_START_SECONDS), None);
            assert_eq!(parsed.issues.len(), 1);
            assert_eq!(parsed.issues[0].kind, IssueKind::LevelNotAllowed { level });
            let mut layer = Layer::new(level);
            assert!(
                layer
                    .set(&schema, INPUT_MENU_HOLD_START_SECONDS, Value::Int(2))
                    .is_err()
            );
        }
    }

    #[test]
    fn the_start_hold_survives_an_edit_and_a_parse() {
        let schema = Schema::builtin();
        let change = Change::Set {
            key: INPUT_MENU_HOLD_START_SECONDS,
            value: Value::Int(2),
        };
        let out = edit(&schema, Level::Global, "", &[change]).unwrap();
        assert_eq!(
            out,
            "schema_version = 1\n\n[input]\nmenu_hold_start_seconds = 2\n"
        );
        let parsed = parse_layer(&schema, Level::Global, &out);
        assert_eq!(parsed.issues, []);
        assert_eq!(
            parsed.layer.get(INPUT_MENU_HOLD_START_SECONDS),
            Some(&Value::Int(2))
        );
        let layers = Layers::try_new(Some(&parsed.layer), None, None).unwrap();
        let resolved = resolve_key(&schema, &layers, INPUT_MENU_HOLD_START_SECONDS).unwrap();
        assert_eq!(resolved.value, Value::Int(2));
        assert_eq!(resolved.source, Source::Global);
    }

    #[test]
    fn the_vertical_games_and_the_panel_scale_are_choices_of_every_level() {
        let schema = Schema::builtin();
        let vertical = schema.get(DISPLAY_VERTICAL).unwrap();
        assert_eq!(vertical.levels, Levels::ALL);
        assert_eq!(vertical.safety, Safety::Validated);
        assert_eq!(vertical.applies_to, AppliesTo::Every);
        assert!(matches!(
            vertical.kind,
            Kind::Choice {
                choices: ["exact", "fit"],
                default: "exact"
            }
        ));
        let panel = schema.get(DISPLAY_PANEL_SCALE).unwrap();
        assert_eq!(panel.levels, Levels::ALL);
        assert_eq!(panel.applies_to, AppliesTo::FlatPanel);
        assert!(panel.applies_to.applies(DisplayClass::FlatPanel));
        assert!(!panel.applies_to.applies(DisplayClass::Crt));
        assert!(!panel.applies_to.applies(DisplayClass::Tv));
        let game = parse_layer(
            &schema,
            Level::Game,
            "[display]\npanel_scale = \"integer\"\n",
        );
        assert!(game.issues.is_empty(), "{:?}", game.issues);
    }

    #[test]
    fn only_the_refresh_policy_the_flicker_filter_and_the_picture_keys_skip_a_flat_panel() {
        let schema = Schema::builtin();
        for entry in schema.entries() {
            if [AppliesTo::Tv, AppliesTo::FlatPanel].contains(&entry.applies_to) {
                continue;
            }
            let crt_only = [DISPLAY_REFRESH_POLICY, DISPLAY_FLICKER_FILTER].contains(&entry.key)
                || PICTURE_KEYS.contains(&entry.key);
            assert!(entry.applies_to.applies(DisplayClass::Crt), "{}", entry.key);
            assert_eq!(
                entry.applies_to.applies(DisplayClass::FlatPanel),
                !crt_only,
                "{}",
                entry.key
            );
        }
    }

    #[test]
    fn the_picture_mode_applies_to_every_display_and_appends_its_new_modes() {
        let schema = Schema::builtin();
        let mode = schema.get(DISPLAY_STYLE).unwrap();
        assert_eq!(mode.label, "Picture style");
        assert_eq!(mode.applies_to, AppliesTo::Every);
        assert_eq!(mode.levels, Levels::ALL);
        assert!(!mode.expert);
        for class in [DisplayClass::Crt, DisplayClass::Tv, DisplayClass::FlatPanel] {
            assert!(mode.shown(class), "{class:?}");
        }
        assert_eq!(&PICTURE_STYLES[..5], ["auto", "native", "2x", "3x", "4x"]);
        assert_eq!(&PICTURE_STYLES[5..], ["sharp", "speed", "fit"]);
        for level in Level::ORDER {
            for value in PICTURE_STYLES {
                let src = format!("[display]\nstyle = \"{value}\"\n");
                let parsed = parse_layer(&schema, level, &src);
                assert_eq!(parsed.issues, [], "{src}");
                assert_eq!(
                    parsed.layer.get(DISPLAY_STYLE),
                    Some(&Value::Text((*value).into()))
                );
            }
        }
    }

    #[test]
    fn the_keys_the_picture_mode_covers_are_expert_keys_that_keep_their_values() {
        let schema = Schema::builtin();
        for entry in schema.entries() {
            let expert = PICTURE_MODE_COVERS.contains(&entry.key);
            // The picture position screens set the picture keys.
            assert_eq!(
                entry.expert,
                expert || PICTURE_KEYS.contains(&entry.key),
                "{}",
                entry.key
            );
            let expert = expert || PICTURE_KEYS.contains(&entry.key);
            for class in [DisplayClass::Crt, DisplayClass::Tv, DisplayClass::FlatPanel] {
                if expert {
                    assert!(!entry.shown(class), "{} {class:?}", entry.key);
                } else {
                    assert_eq!(entry.shown(class), entry.applies_to.shown(class));
                }
            }
        }
        // A file of the picture style era: every value keeps its meaning.
        let old = "schema_version = 1\n\n[display]\nstyle = \"2x\"\nrefresh_policy = \"force_60\"\n\
                   vertical = \"fit\"\npanel_scale = \"integer\"\n";
        let parsed = parse_layer(&schema, Level::Game, old);
        assert_eq!(parsed.issues, []);
        let layers = Layers::try_new(None, None, Some(&parsed.layer)).unwrap();
        for (key, value) in [
            (DISPLAY_STYLE, "2x"),
            (DISPLAY_REFRESH_POLICY, "force_60"),
            (DISPLAY_VERTICAL, "fit"),
            (DISPLAY_PANEL_SCALE, "integer"),
        ] {
            let resolved = resolve_key(&schema, &layers, key).unwrap();
            assert_eq!(resolved.value, Value::Text(value.into()), "{key}");
            assert_eq!(resolved.source, Source::Game, "{key}");
        }
    }

    #[test]
    fn output_and_profile_changes_need_confirm_or_revert() {
        let schema = Schema::builtin();
        for key in [DISPLAY_OUTPUT, DISPLAY_MONITOR] {
            assert_eq!(schema.get(key).unwrap().safety, Safety::ConfirmOrRevert);
            assert_eq!(schema.get(key).unwrap().levels, Levels::GLOBAL);
        }
        for key in [DISPLAY_STYLE, DISPLAY_REFRESH_POLICY] {
            assert_eq!(schema.get(key).unwrap().safety, Safety::Validated);
            assert_eq!(schema.get(key).unwrap().levels, Levels::ALL);
        }
    }
}
