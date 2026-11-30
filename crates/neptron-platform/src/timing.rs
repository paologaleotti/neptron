use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

use neptron_types::{ActiveTime, ConsoleTiming, TimingRegion, TimingRow, TimingRowsError};

/// The format of the files of `data/timing`.
pub const TIMING_FORMAT: u32 = 1;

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
    /// The rows that the video policy reads.
    pub timing: ConsoleTiming,
    /// The source of each row, in the order of [`ConsoleTiming::rows`].
    pub sources: Vec<String>,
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
    #[error("data/timing/{id}.toml: format {found}, this build reads {TIMING_FORMAT}")]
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
    /// `game_mhz`, in hertz, when its row gives a clock.
    pub fn dot_clock_hz(&self, width: u16, game_mhz: u32) -> Option<u32> {
        match self.timing.time_for(width, game_mhz)? {
            ActiveTime::DotClockHz(hz) => Some(hz),
            ActiveTime::Ns(_) => None,
        }
    }
}

const BUILTIN: &[(&str, &str)] = &[
    ("cps", include_str!("../../../data/timing/cps.toml")),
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
    if file.format != TIMING_FORMAT {
        return Err(TimingError::Format {
            id: id.to_owned(),
            found: file.format,
        });
    }
    if file.systems.is_empty() && file.boards.is_empty() {
        return Err(TimingError::Unused { id: id.to_owned() });
    }
    let mut rows = Vec::new();
    let mut sources = Vec::new();
    for (index, row) in file.active.iter().enumerate() {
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
    let timing = ConsoleTiming::from_rows(&rows).map_err(|error| TimingError::Rows {
        id: id.to_owned(),
        error,
    })?;
    Ok(TimingFile {
        id: id.to_owned(),
        name: file.name,
        systems: file.systems,
        boards: file.boards,
        line_mhz: file.line_mhz,
        timing,
        sources,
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
    }

    /// A Neo Geo set gets the same timing from the `neogeo` and the
    /// `arcade` folder, and a set with no known board gets none.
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
        let format = ONE.replace("format = 1", "format = 2");
        assert!(matches!(
            Timings::parse(&[("x", &format)]),
            Err(TimingError::Format { found: 2, .. })
        ));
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
