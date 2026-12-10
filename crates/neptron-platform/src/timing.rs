use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

use neptron_types::{ActiveTime, ConsoleTiming, TimingRegion, TimingRow, TimingRowsError};

/// The newest format of the files of `data/timing`. Format 1 stays valid.
pub const TIMING_FORMAT: u32 = 2;

/// The first format that knows the key `output`.
const OUTPUT_FORMAT: u32 = 2;

/// The scan that the hardware sends with a row: one frame width can have
/// a clock for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
pub enum TimingOutput {
    /// A TV output: read on a TV and on a CRT below 20 kHz.
    #[serde(rename = "15khz")]
    Khz15,
    /// A VGA output. The video policy reads it on a CRT range that holds
    /// the VGA line (31.469 kHz), for a mode at that line, from 31.2 kHz up
    /// to, not including, 31.7 kHz (`docs/spec/console-line-width.md`,
    /// section 8.4).
    #[serde(rename = "31khz")]
    Khz31,
}

/// The active time of the picture of one console or one family of arcade
/// boards: one file of `data/timing`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimingFile {
    /// The file name without `.toml`.
    pub id: String,
    /// The name in the gate table.
    pub name: String,
    /// The console folders that use it.
    pub systems: Vec<String>,
    /// The `board` values of the arcade index that use it.
    pub boards: Vec<String>,
    /// The line rate of the hardware when it is not that of the standard,
    /// in millihertz.
    pub line_mhz: Option<u64>,
    /// The rows of the 15 kHz output: the rows that the video policy
    /// reads.
    pub timing: ConsoleTiming,
    /// The source of each row, in the order of [`ConsoleTiming::rows`].
    pub sources: Vec<String>,
    /// The rows of the 31 kHz output, when the hardware has one.
    pub timing_31khz: Option<ConsoleTiming>,
    /// The source of each row of [`Self::timing_31khz`].
    pub sources_31khz: Vec<String>,
}

/// Every file of `data/timing`, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timings {
    files: Vec<TimingFile>,
}

/// Why the files of `data/timing` are refused.
#[derive(Debug, thiserror::Error)]
pub enum TimingError {
    /// A file is not valid TOML of the format.
    #[error("data/timing/{id}.toml: {source}")]
    Parse {
        /// The file.
        id: String,
        /// The parser error.
        source: toml::de::Error,
    },
    /// A file has another format.
    #[error("data/timing/{id}.toml: format {found}, this build reads 1 to {TIMING_FORMAT}")]
    Format {
        /// The file.
        id: String,
        /// The format of the file.
        found: u32,
    },
    /// A row has both clock keys, or neither.
    #[error("data/timing/{id}.toml: row {row} needs exactly one of dot_clock_hz and active_ns")]
    OneTime {
        /// The file.
        id: String,
        /// The row, from 0.
        row: usize,
    },
    /// The rows do not make a [`ConsoleTiming`].
    #[error("data/timing/{id}.toml: the rows are refused: {error:?}")]
    Rows {
        /// The file.
        id: String,
        /// The rule the rows break.
        error: TimingRowsError,
    },
    /// A row has the key `output` in a file of format 1.
    #[error(
        "data/timing/{id}.toml: row {row} has the key output, which needs format {OUTPUT_FORMAT}"
    )]
    OutputFormat {
        /// The file.
        id: String,
        /// The row, from 0.
        row: usize,
    },
    /// A file names no system and no board, so nothing reads it.
    #[error("data/timing/{id}.toml names no system and no board")]
    Unused {
        /// The file.
        id: String,
    },
    /// A system or a board is in two files.
    #[error("{what} {value:?} is in data/timing/{first}.toml and in {second}.toml")]
    Twice {
        /// `system` or `board`.
        what: &'static str,
        /// The system id or the board.
        value: String,
        /// The first file.
        first: String,
        /// The second file.
        second: String,
    },
}

impl Timings {
    /// The files that ship in `data/timing`.
    ///
    /// # Errors
    ///
    /// A [`TimingError`] when a shipped file breaks a rule. A test guards
    /// against it.
    pub fn builtin() -> Result<Self, TimingError> {
        Self::parse(BUILTIN)
    }

    /// The shipped files, parsed once for the whole process, so that a
    /// game's `ConsoleTiming` can be held by reference in its policy
    /// settings.
    ///
    /// # Errors
    ///
    /// The [`TimingError`] of [`Self::builtin`], as text.
    pub fn shared() -> Result<&'static Self, &'static str> {
        static SHARED: OnceLock<Result<Timings, String>> = OnceLock::new();
        SHARED
            .get_or_init(|| Self::builtin().map_err(|e| e.to_string()))
            .as_ref()
            .map_err(String::as_str)
    }

    /// Parses and checks files, each as `(id, text)`.
    ///
    /// # Errors
    ///
    /// A [`TimingError`] for a file that does not parse or has another
    /// format, a row with no time or two, a bad list of rows, a file that
    /// names nothing, or a system or board in two files.
    pub fn parse(files: &[(&str, &str)]) -> Result<Self, TimingError> {
        let files = files
            .iter()
            .map(|(id, text)| parse_file(id, text))
            .collect::<Result<Vec<_>, _>>()?;
        check_once(&files, "system", |f| &f.systems)?;
        check_once(&files, "board", |f| &f.boards)?;
        Ok(Self { files })
    }

    /// Every file.
    pub fn files(&self) -> &[TimingFile] {
        &self.files
    }

    /// The file of a console folder.
    pub fn for_system(&self, system: &str) -> Option<&TimingFile> {
        self.files
            .iter()
            .find(|f| f.systems.iter().any(|s| s == system))
    }

    /// The file of a board of the arcade index.
    pub fn for_board(&self, board: &str) -> Option<&TimingFile> {
        self.files
            .iter()
            .find(|f| f.boards.iter().any(|b| b == board))
    }

    /// The file of a game. A folder of arcade boards (`boards_folder`)
    /// gives no timing itself: the board of the set decides, so a set gets
    /// the same timing from every folder. A console folder gives the
    /// timing of its system.
    pub fn for_game(
        &self,
        system: &str,
        board: Option<&str>,
        boards_folder: bool,
    ) -> Option<&TimingFile> {
        if boards_folder {
            board.and_then(|b| self.for_board(b))
        } else {
            self.for_system(system)
        }
    }
}

impl TimingFile {
    /// The dot clock of a frame `width` pixels wide of a game at
    /// `game_mhz` on the 15 kHz output, in hertz, when its row gives a
    /// clock.
    pub fn dot_clock_hz(&self, width: u16, game_mhz: u32) -> Option<u32> {
        self.dot_clock_hz_on(TimingOutput::Khz15, width, game_mhz)
    }

    /// The dot clock as [`Self::dot_clock_hz`], on `output`. `None` on
    /// the 31 kHz output of hardware that has none.
    pub fn dot_clock_hz_on(&self, output: TimingOutput, width: u16, game_mhz: u32) -> Option<u32> {
        match self.timing_on(output)?.time_for(width, game_mhz)? {
            ActiveTime::DotClockHz(hz) => Some(hz),
            ActiveTime::Ns(_) => None,
        }
    }

    /// The rows of `output`.
    pub fn timing_on(&self, output: TimingOutput) -> Option<&ConsoleTiming> {
        match output {
            TimingOutput::Khz15 => Some(&self.timing),
            TimingOutput::Khz31 => self.timing_31khz.as_ref(),
        }
    }
}

const BUILTIN: &[(&str, &str)] = &[
    ("cps", include_str!("../../../data/timing/cps.toml")),
    (
        "dreamcast",
        include_str!("../../../data/timing/dreamcast.toml"),
    ),
    (
        "megadrive",
        include_str!("../../../data/timing/megadrive.toml"),
    ),
    ("neogeo", include_str!("../../../data/timing/neogeo.toml")),
    ("nes", include_str!("../../../data/timing/nes.toml")),
    (
        "playstation",
        include_str!("../../../data/timing/playstation.toml"),
    ),
    ("snes", include_str!("../../../data/timing/snes.toml")),
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileText {
    format: u32,
    name: String,
    #[serde(default)]
    systems: Vec<String>,
    #[serde(default)]
    boards: Vec<String>,
    line_mhz: Option<u64>,
    active: Vec<RowText>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RowText {
    region: TimingRegion,
    output: Option<TimingOutput>,
    widths: Option<Vec<u16>>,
    dot_clock_hz: Option<u32>,
    active_ns: Option<u32>,
    source: String,
}

fn parse_file(id: &str, text: &str) -> Result<TimingFile, TimingError> {
    let file: FileText = toml::from_str(text).map_err(|source| TimingError::Parse {
        id: id.to_owned(),
        source,
    })?;
    if !(1..=TIMING_FORMAT).contains(&file.format) {
        return Err(TimingError::Format {
            id: id.to_owned(),
            found: file.format,
        });
    }
    if file.systems.is_empty() && file.boards.is_empty() {
        return Err(TimingError::Unused { id: id.to_owned() });
    }
    let (mut rows, mut sources) = (Vec::new(), Vec::new());
    let (mut rows_31khz, mut sources_31khz) = (Vec::new(), Vec::new());
    for (index, row) in file.active.iter().enumerate() {
        if row.output.is_some() && file.format < OUTPUT_FORMAT {
            return Err(TimingError::OutputFormat {
                id: id.to_owned(),
                row: index,
            });
        }
        let (rows, sources) = match row.output.unwrap_or(TimingOutput::Khz15) {
            TimingOutput::Khz15 => (&mut rows, &mut sources),
            TimingOutput::Khz31 => (&mut rows_31khz, &mut sources_31khz),
        };
        let time = match (row.dot_clock_hz, row.active_ns) {
            (Some(hz), None) => ActiveTime::DotClockHz(hz),
            (None, Some(ns)) => ActiveTime::Ns(ns),
            _ => {
                return Err(TimingError::OneTime {
                    id: id.to_owned(),
                    row: index,
                });
            }
        };
        let widths: Vec<Option<u16>> = match &row.widths {
            Some(widths) => widths.iter().copied().map(Some).collect(),
            None => vec![None],
        };
        for width in widths {
            rows.push(TimingRow {
                region: row.region,
                width,
                time,
            });
            sources.push(row.source.clone());
        }
    }
    let checked = |rows: &[TimingRow]| {
        ConsoleTiming::from_rows(rows).map_err(|error| TimingError::Rows {
            id: id.to_owned(),
            error,
        })
    };
    let timing = checked(&rows)?;
    let timing_31khz = if rows_31khz.is_empty() {
        None
    } else {
        Some(checked(&rows_31khz)?)
    };
    Ok(TimingFile {
        id: id.to_owned(),
        name: file.name,
        systems: file.systems,
        boards: file.boards,
        line_mhz: file.line_mhz,
        timing,
        sources,
        timing_31khz,
        sources_31khz,
    })
}

fn check_once(
    files: &[TimingFile],
    what: &'static str,
    values: impl Fn(&TimingFile) -> &Vec<String>,
) -> Result<(), TimingError> {
    let mut seen: HashMap<&str, &str> = HashMap::new();
    for file in files {
        for value in values(file) {
            if let Some(first) = seen.insert(value, &file.id) {
                return Err(TimingError::Twice {
                    what,
                    value: value.clone(),
                    first: first.to_owned(),
                    second: file.id.clone(),
                });
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: &str = "format = 1\nname = \"A\"\nsystems = [\"a\"]\n\n[[active]]\nregion = \"any\"\ndot_clock_hz = 6000000\nsource = \"s\"\n";

    /// The names of `const BIOS_t BIOS[]` in `naomi_roms.cpp` of the pinned
    /// Flycast, as the catalog lists them.
    const DREAMCAST_BOARDS: [&str; 10] = [
        "airlbios", "awbios", "f355bios", "f355dlx", "hod2bios", "naomi", "naomi2", "naomidev",
        "naomigd", "segasp",
    ];

    const TWO_OUTPUTS: &str = "format = 2\nname = \"A\"\nsystems = [\"a\"]\n\n[[active]]\nregion = \"any\"\nwidths = [640]\ndot_clock_hz = 13500000\nsource = \"tv\"\n\n[[active]]\nregion = \"any\"\noutput = \"31khz\"\nwidths = [640]\ndot_clock_hz = 27000000\nsource = \"vga\"\n";

    /// One width has a clock for each output. A row with no `output` is a
    /// 15 kHz row, and a format 1 file has no 31 kHz rows.
    #[test]
    fn format_2_gives_a_clock_for_each_output() {
        let t = Timings::parse(&[("x", TWO_OUTPUTS)]).unwrap();
        let f = t.for_system("a").unwrap();
        assert_eq!(f.dot_clock_hz(640, 59_940), Some(13_500_000));
        assert_eq!(
            f.dot_clock_hz_on(TimingOutput::Khz15, 640, 50_000),
            Some(13_500_000)
        );
        assert_eq!(
            f.dot_clock_hz_on(TimingOutput::Khz31, 640, 59_940),
            Some(27_000_000)
        );
        assert_eq!(f.dot_clock_hz_on(TimingOutput::Khz31, 320, 59_940), None);
        assert_eq!(f.timing.rows().len(), 1);
        assert_eq!(f.sources, ["tv"]);
        assert_eq!(f.sources_31khz, ["vga"]);
        let explicit =
            TWO_OUTPUTS.replace("source = \"tv\"", "output = \"15khz\"\nsource = \"tv\"");
        assert_eq!(Timings::parse(&[("x", &explicit)]).unwrap(), t);

        let one = Timings::parse(&[("x", ONE)]).unwrap();
        let f = one.for_system("a").unwrap();
        assert_eq!(f.timing_31khz, None);
        assert_eq!(f.dot_clock_hz_on(TimingOutput::Khz31, 320, 59_940), None);
        assert_eq!(f.timing_on(TimingOutput::Khz15), Some(&f.timing));
    }

    #[test]
    fn the_shipped_files_pass() {
        let t = Timings::builtin().expect("the shipped files");
        assert_eq!(t.files().len(), BUILTIN.len());
        let md = t.for_system("megadrive").expect("megadrive");
        assert_eq!(md.dot_clock_hz(320, 59_922), Some(6_711_647));
        assert_eq!(md.dot_clock_hz(256, 50_000), Some(5_320_342));
        assert_eq!(md.timing.rows().len(), md.sources.len());
        assert!(t.for_system("arcade").is_none());
        assert!(t.for_system("neogeo").is_none());
    }

    /// Every PlayStation clock is the video clock over the divider of its
    /// width, rounded to the hertz.
    #[test]
    fn every_playstation_clock_is_the_video_clock_over_its_divider() {
        let t = Timings::builtin().unwrap();
        let ps = t.for_system("psx").unwrap();
        for (width, divider) in [(256, 10), (320, 8), (368, 7), (512, 5), (640, 4)] {
            let ntsc = ps.dot_clock_hz(width, 59_826).unwrap();
            let pal = ps.dot_clock_hz(width, 50_000).unwrap();
            assert!(ntsc.abs_diff(53_693_175 / divider) <= 1, "{width}");
            assert!(pal.abs_diff(53_203_425 / divider) <= 1, "{width}");
        }
    }

    /// The square pixel clock of a 240-line picture on the 525-line
    /// system, 135/22 MHz, over the dot clock is the pixel aspect that the
    /// sources name: 8:7 for 5.37 MHz, 32:35 for 6.71 MHz.
    #[test]
    fn the_clocks_give_the_known_pixel_aspects() {
        let t = Timings::builtin().unwrap();
        let square_hz = 135e6 / 22.0;
        let par = |hz: u32| square_hz / f64::from(hz);
        let nes = t
            .for_system("nes")
            .unwrap()
            .dot_clock_hz(256, 60_098)
            .unwrap();
        assert!((par(nes) - 8.0 / 7.0).abs() < 1e-5);
        let md = t
            .for_system("megadrive")
            .unwrap()
            .dot_clock_hz(320, 59_922)
            .unwrap();
        assert!((par(md) - 32.0 / 35.0).abs() < 1e-5);
        // A 480-line picture has square pixels at twice the clock: the
        // Dreamcast gives the 10:11 pixel of BT.601 at 640 and at 320.
        let dc = t.for_system("dreamcast").unwrap();
        let dc_640 = dc.dot_clock_hz(640, 59_940).unwrap();
        assert!((2.0 * par(dc_640) - 10.0 / 11.0).abs() < 1e-5);
        let dc_320 = dc.dot_clock_hz(320, 59_826).unwrap();
        assert!((par(dc_320) - 10.0 / 11.0).abs() < 1e-5);
    }

    /// The Dreamcast draws a frame of 640, or of 320 with two clocks per
    /// pixel, in 640 clocks: of 13.5 MHz on the TV outputs and of 27 MHz
    /// on VGA. The Naomi and the Atomiswave read the same file, and every
    /// other file has no 31 kHz output.
    #[test]
    fn the_dreamcast_has_a_clock_for_each_output() {
        let t = Timings::builtin().unwrap();
        let dc = t.for_system("dreamcast").unwrap();
        for game_mhz in [59_940, 59_826, 50_000] {
            for (width, tv, vga) in [(640, 13_500_000, 27_000_000), (320, 6_750_000, 13_500_000)] {
                assert_eq!(dc.dot_clock_hz(width, game_mhz), Some(tv));
                assert_eq!(
                    dc.dot_clock_hz_on(TimingOutput::Khz31, width, game_mhz),
                    Some(vga)
                );
            }
        }
        assert_eq!(dc.dot_clock_hz(512, 59_940), None);
        // The boards of the Flycast index: the BIOS set of a Naomi or
        // Atomiswave game, or `naomi` for a set with no BIOS.
        for board in DREAMCAST_BOARDS {
            for folder in ["naomi", "atomiswave"] {
                assert_eq!(
                    t.for_game(folder, Some(board), true).map(|f| f.id.as_str()),
                    Some("dreamcast"),
                    "{folder} {board}"
                );
            }
        }
        for file in t.files().iter().filter(|f| f.id != "dreamcast") {
            assert_eq!(file.timing_31khz, None, "{}", file.id);
        }
    }

    /// A Neo Geo set gets the same timing from the `neogeo` and the
    /// `arcade` folder, and a set with no known board gets none, in a
    /// Naomi or Atomiswave folder too.
    #[test]
    fn a_board_decides_in_every_folder_of_boards() {
        let t = Timings::builtin().unwrap();
        let board = Some("neogeo/d_neogeo.cpp");
        let from_neogeo = t.for_game("neogeo", board, true).map(|f| &f.id);
        let from_arcade = t.for_game("arcade", board, true).map(|f| &f.id);
        assert_eq!(from_neogeo, Some(&"neogeo".to_owned()));
        assert_eq!(from_neogeo, from_arcade);
        assert!(t.for_game("neogeo", None, true).is_none());
        assert!(t.for_game("arcade", Some("irem/d_m72.cpp"), true).is_none());
        for folder in ["naomi", "atomiswave"] {
            assert!(t.for_game(folder, None, true).is_none(), "{folder}");
            assert!(t.for_game(folder, Some("zbios"), true).is_none());
        }
        for cps in ["capcom/d_cps1.cpp", "capcom/d_cps2.cpp"] {
            let f = t.for_game("arcade", Some(cps), true).unwrap();
            assert_eq!(f.dot_clock_hz(384, 59_637), Some(8_000_000));
        }
        // A console folder reads its system, never a board.
        assert_eq!(
            t.for_game("snes", board, false).map(|f| f.id.as_str()),
            Some("snes")
        );
    }

    #[test]
    fn a_row_expands_to_one_row_per_width() {
        let t = Timings::builtin().unwrap();
        let ng = t.for_board("neogeo/d_neogeo.cpp").unwrap();
        assert_eq!(ng.timing.rows().len(), 2);
        assert_eq!(ng.dot_clock_hz(304, 59_185), Some(6_000_000));
        assert_eq!(ng.dot_clock_hz(320, 50_000), Some(6_000_000));
        assert_eq!(ng.dot_clock_hz(288, 59_185), None);
        assert_eq!(ng.line_mhz, Some(15_625_000));
    }

    #[test]
    fn the_shared_files_are_the_shipped_files() {
        let shared = Timings::shared().expect("the shipped files");
        assert_eq!(shared, &Timings::builtin().unwrap());
        assert!(std::ptr::eq(shared, Timings::shared().unwrap()));
    }

    #[test]
    fn a_bad_file_is_refused_with_its_name() {
        let both = ONE.replace("source", "active_ns = 1\nsource");
        let err = Timings::parse(&[("x", &both)]).unwrap_err();
        assert!(matches!(err, TimingError::OneTime { ref id, row: 0 } if id == "x"));
        let neither = ONE.replace("dot_clock_hz = 6000000\n", "");
        assert!(matches!(
            Timings::parse(&[("x", &neither)]),
            Err(TimingError::OneTime { .. })
        ));
        let unknown = ONE.replace("source", "colour = 1\nsource");
        assert!(matches!(
            Timings::parse(&[("x", &unknown)]),
            Err(TimingError::Parse { .. })
        ));
        let format = ONE.replace("format = 1", "format = 3");
        assert!(matches!(
            Timings::parse(&[("x", &format)]),
            Err(TimingError::Format { found: 3, .. })
        ));
        let output = ONE.replace("source", "output = \"15khz\"\nsource");
        assert!(matches!(
            Timings::parse(&[("x", &output)]),
            Err(TimingError::OutputFormat { ref id, row: 0 }) if id == "x"
        ));
        let unknown_output = TWO_OUTPUTS.replace("\"31khz\"", "\"25khz\"");
        assert!(matches!(
            Timings::parse(&[("x", &unknown_output)]),
            Err(TimingError::Parse { .. })
        ));
        let only_31khz = ONE
            .replace("format = 1", "format = 2")
            .replace("source", "output = \"31khz\"\nsource");
        assert!(matches!(
            Timings::parse(&[("x", &only_31khz)]),
            Err(TimingError::Rows {
                error: TimingRowsError::Empty,
                ..
            })
        ));
        let bad_31khz = TWO_OUTPUTS.replace("27000000", "0");
        assert!(
            matches!(
                Timings::parse(&[("x", &bad_31khz)]),
                Err(TimingError::Rows {
                    ref id,
                    error: TimingRowsError::Zero { index: 0 },
                }) if id == "x"
            ),
            "a bad 31 kHz row refuses the file"
        );
        let nothing = ONE.replace("systems = [\"a\"]", "");
        assert!(matches!(
            Timings::parse(&[("x", &nothing)]),
            Err(TimingError::Unused { .. })
        ));
        let zero = ONE.replace("6000000", "0");
        assert!(matches!(
            Timings::parse(&[("x", &zero)]),
            Err(TimingError::Rows { .. })
        ));
    }

    #[test]
    fn a_system_or_a_board_in_two_files_is_refused() {
        let err = Timings::parse(&[("x", ONE), ("y", ONE)]).unwrap_err();
        assert!(
            matches!(err, TimingError::Twice { what: "system", ref first, ref second, .. } if first == "x" && second == "y"),
            "{err}"
        );
        let twice_in_one = ONE.replace("[\"a\"]", "[\"a\", \"a\"]");
        assert!(Timings::parse(&[("x", &twice_in_one)]).is_err());
        let board = ONE.replace("systems = [\"a\"]", "boards = [\"b\"]");
        let other = ONE.replace("[\"a\"]", "[\"c\"]\nboards = [\"b\"]");
        assert!(matches!(
            Timings::parse(&[("x", &board), ("y", &other)]),
            Err(TimingError::Twice { what: "board", .. })
        ));
        assert!(Timings::parse(&[("x", ONE), ("y", &board)]).is_ok());
    }
}
