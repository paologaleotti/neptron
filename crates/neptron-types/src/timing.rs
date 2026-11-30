use serde::{Deserialize, Serialize};

/// The most rows that one [`ConsoleTiming`] holds: a row is one width at
/// one region, and the PlayStation has five widths in two regions.
pub const CONSOLE_ROWS_MAX: usize = 16;

/// The highest game rate that takes a [`TimingRegion::Pal`] row, in
/// millihertz: the middle of 50.080 Hz and 60.054 Hz, the same bound as
/// the 60 Hz games on a PAL TV. A 55 Hz board is no PAL console.
pub const PAL_GAME_MAX_MHZ: u32 = 55_067;

/// Which consoles of a system a row describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimingRegion {
    /// The 60 Hz console.
    Ntsc,
    /// The 50 Hz console.
    Pal,
    /// Every console of the system: one clock.
    Any,
}

/// The time that the real hardware takes to draw the picture of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ActiveTime {
    /// One frame pixel per dot of this clock, in hertz: the picture of a
    /// frame `w` pixels wide lasts `w / clock`.
    DotClockHz(u32),
    /// One time for every frame width, in nanoseconds: the hardware scales
    /// its frame into it.
    Ns(u32),
}

/// One row of a [`ConsoleTiming`]: a width (or every width) at a region.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TimingRow {
    /// The region of the consoles that draw it.
    pub region: TimingRegion,
    /// The frame width in pixels, or `None` for every width.
    pub width: Option<u16>,
    /// The active time.
    pub time: ActiveTime,
}

/// The active time of the picture of each width of a console or a board:
/// the value that decides the width of the picture on a 15 kHz CRT. The
/// data is `data/timing`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ConsoleTiming {
    rows: [TimingRow; CONSOLE_ROWS_MAX],
    len: u8,
}

/// A list of rows that is not a [`ConsoleTiming`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimingRowsError {
    /// No row.
    Empty,
    /// More rows than [`CONSOLE_ROWS_MAX`].
    TooMany {
        /// Rows in the list.
        count: usize,
    },
    /// A clock, a time or a width is 0.
    Zero {
        /// The place of the row in the list, from 0.
        index: usize,
    },
}

impl ConsoleTiming {
    /// The rows, in the order of the data.
    ///
    /// # Errors
    ///
    /// [`TimingRowsError`] for no row, too many rows, or a value of 0.
    pub fn from_rows(rows: &[TimingRow]) -> Result<Self, TimingRowsError> {
        if rows.is_empty() {
            return Err(TimingRowsError::Empty);
        }
        if rows.len() > CONSOLE_ROWS_MAX {
            return Err(TimingRowsError::TooMany { count: rows.len() });
        }
        if let Some(index) = rows.iter().position(|r| {
            r.width == Some(0) || matches!(r.time, ActiveTime::DotClockHz(0) | ActiveTime::Ns(0))
        }) {
            return Err(TimingRowsError::Zero { index });
        }
        let mut all = [rows[0]; CONSOLE_ROWS_MAX];
        all[..rows.len()].copy_from_slice(rows);
        // At most CONSOLE_ROWS_MAX, checked above.
        let len = u8::try_from(rows.len()).unwrap_or(u8::MAX);
        Ok(Self { rows: all, len })
    }

    /// The rows.
    pub fn rows(&self) -> &[TimingRow] {
        &self.rows[..usize::from(self.len)]
    }

    /// The active time of a frame `width` pixels wide of a game at
    /// `game_mhz`: the first row of that width (or of every width) whose
    /// region is that of the game, or `any`.
    pub fn time_for(&self, width: u16, game_mhz: u32) -> Option<ActiveTime> {
        let region = TimingRegion::of_game(game_mhz);
        self.rows()
            .iter()
            .find(|r| {
                r.width.is_none_or(|w| w == width)
                    && (r.region == region || r.region == TimingRegion::Any)
            })
            .map(|r| r.time)
    }
}

impl TimingRegion {
    /// The region of a game at `game_mhz`.
    pub fn of_game(game_mhz: u32) -> Self {
        if game_mhz <= PAL_GAME_MAX_MHZ {
            Self::Pal
        } else {
            Self::Ntsc
        }
    }
}

impl ActiveTime {
    /// The pixel clock, in hertz, that gives `pixels` mode pixels the time
    /// of a frame `width` pixels wide, as the fraction `(numerator,
    /// denominator)`. `width` is above 0.
    pub fn pclock_for(self, pixels: u16, width: u16) -> (u64, u64) {
        match self {
            Self::DotClockHz(hz) => (u64::from(hz) * u64::from(pixels), u64::from(width.max(1))),
            Self::Ns(ns) => (u64::from(pixels) * 1_000_000_000, u64::from(ns)),
        }
    }

    /// The active time of a frame `width` pixels wide, in picoseconds.
    pub fn picture_ps(self, width: u16) -> u64 {
        match self {
            Self::DotClockHz(hz) => u64::from(width) * 1_000_000_000_000 / u64::from(hz.max(1)),
            Self::Ns(ns) => u64::from(ns) * 1_000,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(region: TimingRegion, width: Option<u16>, time: ActiveTime) -> TimingRow {
        TimingRow {
            region,
            width,
            time,
        }
    }

    #[test]
    fn a_game_takes_the_row_of_its_width_and_region() {
        let t = ConsoleTiming::from_rows(&[
            row(
                TimingRegion::Ntsc,
                Some(320),
                ActiveTime::DotClockHz(6_711_647),
            ),
            row(
                TimingRegion::Pal,
                Some(320),
                ActiveTime::DotClockHz(6_650_428),
            ),
            row(
                TimingRegion::Ntsc,
                Some(256),
                ActiveTime::DotClockHz(5_369_318),
            ),
        ])
        .unwrap();
        assert_eq!(
            t.time_for(320, 59_922),
            Some(ActiveTime::DotClockHz(6_711_647))
        );
        assert_eq!(
            t.time_for(320, 50_000),
            Some(ActiveTime::DotClockHz(6_650_428))
        );
        assert_eq!(t.time_for(256, 50_000), None);
        assert_eq!(t.time_for(348, 59_922), None);
        assert_eq!(t.rows().len(), 3);
    }

    #[test]
    fn a_row_of_every_width_and_region_serves_each_game() {
        let t = ConsoleTiming::from_rows(&[row(
            TimingRegion::Any,
            None,
            ActiveTime::DotClockHz(6_000_000),
        )])
        .unwrap();
        assert_eq!(t.time_for(304, 59_185), t.time_for(320, 50_000));
        assert_eq!(
            t.time_for(304, 59_185).map(|a| a.picture_ps(304)),
            Some(50_666_666)
        );
    }

    #[test]
    fn the_region_bound_is_that_of_a_pal_game() {
        assert_eq!(TimingRegion::of_game(55_067), TimingRegion::Pal);
        assert_eq!(TimingRegion::of_game(55_068), TimingRegion::Ntsc);
    }

    #[test]
    fn the_clock_of_a_mode_scales_with_its_pixels() {
        // 1280 mode pixels for 320 frame pixels at 6.711647 MHz.
        let (n, d) = ActiveTime::DotClockHz(6_711_647).pclock_for(1_280, 320);
        assert_eq!(n / d, 26_846_588);
        let (n, d) = ActiveTime::Ns(52_590).pclock_for(640, 320);
        assert_eq!(n / d, 12_169_613);
    }

    #[test]
    fn a_bad_list_is_refused() {
        let ok = row(TimingRegion::Any, None, ActiveTime::Ns(1));
        assert_eq!(ConsoleTiming::from_rows(&[]), Err(TimingRowsError::Empty));
        assert_eq!(
            ConsoleTiming::from_rows(&[ok; CONSOLE_ROWS_MAX + 1]),
            Err(TimingRowsError::TooMany {
                count: CONSOLE_ROWS_MAX + 1
            })
        );
        let zero = row(TimingRegion::Any, Some(0), ActiveTime::Ns(1));
        assert_eq!(
            ConsoleTiming::from_rows(&[ok, zero]),
            Err(TimingRowsError::Zero { index: 1 })
        );
        let clock = row(TimingRegion::Any, None, ActiveTime::DotClockHz(0));
        assert_eq!(
            ConsoleTiming::from_rows(&[clock]),
            Err(TimingRowsError::Zero { index: 0 })
        );
    }
}
