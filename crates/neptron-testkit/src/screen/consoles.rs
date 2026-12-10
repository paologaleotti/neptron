//! The second reference of the shape: the width that the real console
//! gives its picture. A core says "this frame is 4:3", but a console does
//! not fill the nominal 4:3 line of the TV standard: its dot clock sets
//! the width of each pixel on the line.
//!
//! The clocks are the console timing of `data/timing`, the data that the
//! video policy of the product reads (`neptron_platform::Timings`), so the
//! reference and the product cannot drift. Each source of the simulator
//! names its system, or its arcade set and folder, and finds its timing
//! with the function of the app (`Timings::for_game`). Pure.

use neptron_platform::{TimingFile, TimingOutput, Timings};
use neptron_types::{ConsoleTiming, PAL_GAME_MAX_MHZ};

/// The line rate of the 525-line system, in millihertz: 4.5 MHz / 286.
pub const LINE_525_MHZ: u64 = 15_734_266;
/// The line rate of the 625-line system, in millihertz.
pub const LINE_625_MHZ: u64 = 15_625_000;

/// A rate of a game that reads the PAL row of a timing.
const PAL_GAME_MHZ: u32 = PAL_GAME_MAX_MHZ;

/// Where a simulator source finds its timing, as the app finds that of a
/// game: a console folder by its system, an arcade set by its board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimingKey {
    /// A console folder: its system id.
    System(&'static str),
    /// An arcade set: the folder of boards it is in, and its board in the
    /// arcade index.
    Board {
        /// `arcade`, `neogeo`, `naomi` or `atomiswave`.
        folder: &'static str,
        /// The `board` value of the index.
        board: &'static str,
    },
}

/// The suffix of a source name that puts an arcade set in the `arcade`
/// folder: `neogeo_in_arcade` is the Neo Geo set of `neogeo` in the
/// `arcade` folder.
pub const IN_ARCADE_SUFFIX: &str = "_in_arcade";

/// The timing key of each simulator source, by its name or the prefix of
/// its name. The boards are the `sourcefile` of the FinalBurn Neo DAT of
/// the pinned core (`docs/spec/console-line-width.md`, section 4).
const KEYS: [(&str, TimingKey); 12] = [
    ("nes", TimingKey::System("nes")),
    ("dc_", TimingKey::System("dreamcast")),
    (
        "naomi",
        TimingKey::Board {
            folder: "naomi",
            board: "naomi",
        },
    ),
    (
        "atomiswave",
        TimingKey::Board {
            folder: "atomiswave",
            board: "awbios",
        },
    ),
    ("snes", TimingKey::System("snes")),
    ("md_", TimingKey::System("megadrive")),
    ("ps1_", TimingKey::System("psx")),
    ("psx", TimingKey::System("psx")),
    (
        "neogeo",
        TimingKey::Board {
            folder: "neogeo",
            board: "neogeo/d_neogeo.cpp",
        },
    ),
    (
        "cps2",
        TimingKey::Board {
            folder: "arcade",
            board: "capcom/d_cps2.cpp",
        },
    ),
    (
        "cps1",
        TimingKey::Board {
            folder: "arcade",
            board: "capcom/d_cps1.cpp",
        },
    ),
    (
        "rtype",
        TimingKey::Board {
            folder: "arcade",
            board: "irem/d_m72.cpp",
        },
    ),
];

/// A console: its name and its timing, for a game at a rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Console {
    /// The name in the output.
    pub name: &'static str,
    /// The timing of `data/timing`.
    pub file: &'static TimingFile,
    /// The rate of the game, in millihertz: it picks the NTSC or the PAL
    /// row.
    pub game_mhz: u32,
}

/// The timing key of the simulator source `name`, if it has one.
pub fn key_of(name: &str) -> Option<TimingKey> {
    let (bare, in_arcade) = match name.strip_suffix(IN_ARCADE_SUFFIX) {
        Some(bare) => (bare, true),
        None => (name, false),
    };
    let key = KEYS
        .iter()
        .find(|(prefix, _)| {
            if prefix.ends_with('_') {
                bare.starts_with(prefix)
            } else {
                bare == *prefix || bare.starts_with(&format!("{prefix}_"))
            }
        })
        .map(|(_, key)| *key)?;
    Some(match key {
        TimingKey::Board { board, .. } if in_arcade => TimingKey::Board {
            folder: "arcade",
            board,
        },
        other => other,
    })
}

/// The timing of the simulator source `name`, found as the app finds that
/// of a game: `None` for a source with no key, and for a board with no
/// timing.
pub fn timing_of(name: &str) -> Option<&'static TimingFile> {
    let timings = Timings::shared().ok()?;
    match key_of(name)? {
        TimingKey::System(system) => timings.for_game(system, None, false),
        TimingKey::Board { folder, board } => timings.for_game(folder, Some(board), true),
    }
}

/// The rows that the policy of the source reads.
pub fn console_timing_of(name: &str) -> Option<&'static ConsoleTiming> {
    timing_of(name).map(|f| &f.timing)
}

/// The rows of the 31 kHz output that the policy of the source reads:
/// `None` for a console with no such output.
pub fn console_timing_31khz_of(name: &str) -> Option<&'static ConsoleTiming> {
    timing_of(name).and_then(|f| f.timing_31khz.as_ref())
}

/// The console of the simulator source `name` for a game at `game_mhz`.
pub fn console_of(name: &str, game_mhz: u32) -> Option<Console> {
    timing_of(name).map(|file| Console {
        name: &file.name,
        file,
        game_mhz,
    })
}

impl Console {
    /// The dot clock for frames `width` pixels wide, in hertz, on a screen
    /// of the 625-line system when `pal_screen`: the PAL console there, the
    /// console of the game's region elsewhere.
    pub fn dot_clock_hz(&self, width: u16, pal_screen: bool) -> Option<u32> {
        self.file.dot_clock_hz(width, self.rate(pal_screen))
    }

    /// The dot clock of the 31 kHz output for frames `width` pixels wide,
    /// in hertz: `None` for a console with no such output.
    pub fn dot_clock_31khz_hz(&self, width: u16) -> Option<u32> {
        self.file
            .dot_clock_hz_on(TimingOutput::Khz31, width, self.game_mhz)
    }

    /// The line rate of the console, in millihertz, as for
    /// [`Self::dot_clock_hz`].
    pub fn line_rate_mhz(&self, pal_screen: bool) -> u64 {
        let pal = self.rate(pal_screen) <= PAL_GAME_MAX_MHZ;
        self.file
            .line_mhz
            .unwrap_or(if pal { LINE_625_MHZ } else { LINE_525_MHZ })
    }

    fn rate(&self, pal_screen: bool) -> u32 {
        if pal_screen {
            PAL_GAME_MHZ
        } else {
            self.game_mhz
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snes_31khz() -> Option<u32> {
        console_of("snes", 60_099)?.dot_clock_31khz_hz(256)
    }

    #[test]
    fn the_sources_name_their_console() {
        let name = |source: &str| console_of(source, 60_000).map(|c| c.name);
        assert_eq!(name("ps1_480i"), Some("PlayStation"));
        assert_eq!(name("psx_480i"), Some("PlayStation"));
        assert_eq!(name("md_256"), Some("Mega Drive"));
        assert_eq!(name("snes"), Some("SNES"));
        assert_eq!(name("snes_512"), Some("SNES"));
        assert_eq!(name("neogeo"), Some("Neo Geo"));
        assert_eq!(name("neogeo_in_arcade"), Some("Neo Geo"));
        assert_eq!(name("cps2"), Some("CPS"));
        assert_eq!(name("rtype"), None, "a board with no timing");
        assert_eq!(name("ddonpach"), None);
        assert_eq!(name("vga_480p"), None);
        assert_eq!(name("snesx"), None);
        assert_eq!(name("dc_480i"), Some("Dreamcast"));
        assert_eq!(name("naomi_480p_r270"), Some("Dreamcast"));
        assert_eq!(name("naomix"), None);
        let dc = console_of("dc_480p", 59_944).unwrap();
        assert_eq!(dc.dot_clock_hz(640, false), Some(13_500_000));
        assert_eq!(dc.dot_clock_hz(320, true), Some(6_750_000));
        assert_eq!(dc.dot_clock_31khz_hz(640), Some(27_000_000));
        assert_eq!(dc.dot_clock_31khz_hz(320), Some(13_500_000));
        assert_eq!(dc.line_rate_mhz(false), LINE_525_MHZ);
        assert_eq!(snes_31khz(), None);
        assert_eq!(
            console_of("nes_pal", 50_007).and_then(|c| c.dot_clock_hz(256, false)),
            Some(5_320_342)
        );
        let snes = console_of("snes", 60_099).unwrap();
        assert_eq!(snes.dot_clock_hz(320, false), None);
        assert_eq!(snes.dot_clock_hz(256, true), Some(5_320_343));
        assert_eq!(snes.line_rate_mhz(false), LINE_525_MHZ);
        assert_eq!(snes.line_rate_mhz(true), LINE_625_MHZ);
        let neogeo = console_of("neogeo", 59_185).unwrap();
        assert_eq!(neogeo.line_rate_mhz(false), 15_625_000);
        assert_eq!(neogeo.dot_clock_hz(304, false), Some(6_000_000));
    }

    /// Every key of the table names a system or a board of `data/timing`,
    /// except the board that a case keeps with no timing on purpose; a
    /// misspelt system or board resolves to nothing, so a wrong name
    /// cannot pass as a timing.
    #[test]
    fn every_key_names_a_timing_and_a_wrong_name_names_none() {
        let timings = Timings::shared().unwrap();
        let untimed = ["irem/d_m72.cpp"];
        for (prefix, key) in KEYS {
            let found = match key {
                TimingKey::System(system) => timings.for_game(system, None, false),
                TimingKey::Board { folder, board } => timings.for_game(folder, Some(board), true),
            };
            let expected =
                !matches!(key, TimingKey::Board { board, .. } if untimed.contains(&board));
            assert_eq!(found.is_some(), expected, "{prefix}");
        }
        assert!(timings.for_game("megadriv", None, false).is_none());
        assert!(
            timings.for_game("neogeo", None, false).is_none(),
            "a folder of boards"
        );
        assert!(
            timings
                .for_game("neogeo", Some("neogeo/d_neogeo.c"), true)
                .is_none()
        );
        assert!(
            timings
                .for_game("arcade", Some("capcom/d_cps3.cpp"), true)
                .is_none()
        );
    }

    /// The Neo Geo set gets one timing from the `neogeo` and the `arcade`
    /// folder: the board decides.
    #[test]
    fn a_board_gets_one_timing_from_both_folders() {
        assert_eq!(
            key_of("neogeo_in_arcade"),
            Some(TimingKey::Board {
                folder: "arcade",
                board: "neogeo/d_neogeo.cpp"
            })
        );
        let a = timing_of("neogeo").unwrap();
        let b = timing_of("neogeo_in_arcade").unwrap();
        assert!(std::ptr::eq(a, b));
    }
}
