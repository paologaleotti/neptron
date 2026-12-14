use std::fmt;

use serde::{Deserialize, Serialize};

/// The most clocks a [`PclockGrid`] holds. The Pi 3 has 10 clocks from its
/// crystal and at most 6 from `plld_per`, the Pi 4 11 from its crystal.
pub const PCLOCK_GRID_LEN_MAX: usize = 24;

/// The largest whole divider of a grid source: the DPI clock divider of a
/// Pi 3 and 4 has 4 integer bits.
pub const PCLOCK_GRID_DIVIDER_MAX: u8 = 15;

/// The frames that the pixel valve of a Raspberry Pi 3 and 4 may send
/// interlaced, in lines: the total of lines and the most active lines in
/// it. These are the 525-line (480i) and 625-line (576i) frames of the
/// broadcast standards that a 15 kHz set takes. The validator refuses
/// every other interlaced frame on an output with a [`PclockGrid`], and
/// the policy gives an interlaced mode one of them.
pub const PIXEL_VALVE_INTERLACED_FRAMES_LINES: [(u16, u16); 2] = [(525, 480), (625, 576)];

/// What the GPU and its output can drive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GpuCaps {
    /// Lowest pixel clock the output can make, in hertz.
    pub pclock_min_hz: u32,
    /// Highest pixel clock the output can make, in hertz.
    pub pclock_max_hz: u32,
    /// The output can send an interlaced mode.
    pub interlace: bool,
    /// The driver signals a page flip per field of an interlaced mode, not
    /// per frame.
    pub flip_per_field: bool,
    /// Widest active area the output can send, in pixels. The validator
    /// refuses a wider mode; 0 refuses every mode.
    pub max_width: u16,
    /// Tallest active area the output can send, in lines. The validator
    /// refuses a taller mode; 0 refuses every mode.
    pub max_height: u16,
    /// The only pixel clocks the output makes exactly, when it makes others
    /// with jitter or far from the asked rate. `None`: every clock from
    /// the lowest to the highest is exact. With a grid the output is the
    /// pixel valve of a Raspberry Pi 3 or 4, and an interlaced mode must
    /// also take the form that the valve sends as a 2:1 interlace.
    #[serde(default)]
    pub pclock_grid: Option<PclockGrid>,
}

/// A closed list of exact pixel clocks, in kHz, sorted, with no repeat.
///
/// The clocks sit in a fixed array so that [`GpuCaps`] stays `Copy`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "Vec<u32>", into = "Vec<u32>")]
pub struct PclockGrid {
    clocks_khz: [u32; PCLOCK_GRID_LEN_MAX],
    len: u8,
}

/// Why a list of clocks is not a [`PclockGrid`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PclockGridError {
    /// The list is empty.
    Empty,
    /// A clock is 0 kHz.
    ZeroClock,
    /// The list has more different clocks than [`PCLOCK_GRID_LEN_MAX`].
    TooLong {
        /// The number of different clocks.
        len: usize,
    },
}

impl PclockGrid {
    /// The grid of `clocks_khz`, sorted, each clock once.
    ///
    /// # Errors
    ///
    /// [`PclockGridError`] when the list is empty, has a clock of 0 kHz, or
    /// has more than [`PCLOCK_GRID_LEN_MAX`] different clocks.
    pub fn from_khz(clocks_khz: &[u32]) -> Result<Self, PclockGridError> {
        if clocks_khz.contains(&0) {
            return Err(PclockGridError::ZeroClock);
        }
        let mut sorted = clocks_khz.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        if sorted.is_empty() {
            return Err(PclockGridError::Empty);
        }
        let len = sorted.len();
        let (Ok(len_u8), true) = (u8::try_from(len), len <= PCLOCK_GRID_LEN_MAX) else {
            return Err(PclockGridError::TooLong { len });
        };
        let mut array = [0; PCLOCK_GRID_LEN_MAX];
        array[..len].copy_from_slice(&sorted);
        Ok(Self {
            clocks_khz: array,
            len: len_u8,
        })
    }

    /// The grid of a source clock divided by a whole number from 1 to
    /// `divider_max`: each `source_hz / N` that is a whole number of kHz,
    /// from `min_hz` to `max_hz`. This is list A of a Pi 3 or 4, whose
    /// crystal is the first parent of the DPI clock mux with a rate.
    ///
    /// # Errors
    ///
    /// [`PclockGridError`] as [`PclockGrid::from_khz`]: no clock in the
    /// limits, or too many.
    pub fn of_whole_dividers(
        source_hz: u32,
        divider_max: u8,
        min_hz: u32,
        max_hz: u32,
    ) -> Result<Self, PclockGridError> {
        let clocks: Vec<u32> = (1..=u32::from(divider_max))
            .filter(|n| source_hz.is_multiple_of(*n))
            .map(|n| source_hz / n)
            .filter(|hz| hz % 1_000 == 0 && (min_hz..=max_hz).contains(hz))
            .map(|hz| hz / 1_000)
            .collect();
        Self::from_khz(&clocks)
    }

    /// The clocks, in kHz, from the lowest.
    pub fn clocks_khz(&self) -> &[u32] {
        &self.clocks_khz[..usize::from(self.len)]
    }

    /// `pclock_hz` is a whole number of kHz that is in the grid.
    pub fn contains_hz(&self, pclock_hz: u32) -> bool {
        pclock_hz.is_multiple_of(1_000)
            && self
                .clocks_khz()
                .binary_search(&(pclock_hz / 1_000))
                .is_ok()
    }

    /// The highest clock of the grid at or below `pclock_hz`, and the
    /// lowest at or above it, in kHz.
    pub fn around_hz(&self, pclock_hz: u32) -> (Option<u32>, Option<u32>) {
        let clocks = self.clocks_khz();
        let below = clocks
            .iter()
            .rev()
            .find(|&&khz| u64::from(khz) * 1_000 <= u64::from(pclock_hz))
            .copied();
        let above = clocks
            .iter()
            .find(|&&khz| u64::from(khz) * 1_000 >= u64::from(pclock_hz))
            .copied();
        (below, above)
    }
}

impl fmt::Debug for PclockGrid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("PclockGrid")
            .field(&self.clocks_khz())
            .finish()
    }
}

impl TryFrom<Vec<u32>> for PclockGrid {
    type Error = PclockGridError;

    fn try_from(clocks_khz: Vec<u32>) -> Result<Self, PclockGridError> {
        Self::from_khz(&clocks_khz)
    }
}

impl From<PclockGrid> for Vec<u32> {
    fn from(grid: PclockGrid) -> Self {
        grid.clocks_khz().to_vec()
    }
}

impl fmt::Display for PclockGridError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("a pixel clock grid has no clock"),
            Self::ZeroClock => f.write_str("a pixel clock grid has a clock of 0 kHz"),
            Self::TooLong { len } => write!(
                f,
                "a pixel clock grid has {len} clocks, more than {PCLOCK_GRID_LEN_MAX}"
            ),
        }
    }
}

impl std::error::Error for PclockGridError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_khz_sorts_and_drops_repeats() {
        let grid = PclockGrid::from_khz(&[19_200, 6_400, 19_200, 9_600]).unwrap();
        assert_eq!(grid.clocks_khz(), &[6_400, 9_600, 19_200]);
    }

    #[test]
    fn from_khz_refuses_an_empty_list_a_zero_and_a_long_list() {
        assert_eq!(PclockGrid::from_khz(&[]), Err(PclockGridError::Empty));
        assert_eq!(
            PclockGrid::from_khz(&[6_400, 0]),
            Err(PclockGridError::ZeroClock)
        );
        let long: Vec<u32> = (1..=25).collect();
        assert_eq!(
            PclockGrid::from_khz(&long),
            Err(PclockGridError::TooLong { len: 25 })
        );
        let full: Vec<u32> = (1..=24).collect();
        assert_eq!(PclockGrid::from_khz(&full).unwrap().clocks_khz().len(), 24);
    }

    #[test]
    fn whole_dividers_give_list_a_of_the_pi_3_and_the_pi_4() {
        let pi3 = PclockGrid::of_whole_dividers(19_200_000, 15, 1_280_000, 50_000_000).unwrap();
        assert_eq!(
            pi3.clocks_khz(),
            &[
                1_280, 1_600, 1_920, 2_400, 3_200, 3_840, 4_800, 6_400, 9_600, 19_200
            ]
        );
        let pi4 = PclockGrid::of_whole_dividers(54_000_000, 15, 3_600_000, 54_000_000).unwrap();
        assert_eq!(
            pi4.clocks_khz(),
            &[
                3_600, 4_500, 5_400, 6_000, 6_750, 9_000, 10_800, 13_500, 18_000, 27_000, 54_000
            ]
        );
        assert_eq!(
            PclockGrid::of_whole_dividers(19_200_000, 15, 20_000_000, 50_000_000),
            Err(PclockGridError::Empty)
        );
    }

    #[test]
    fn contains_hz_takes_only_a_whole_khz_of_the_grid() {
        let grid = PclockGrid::from_khz(&[6_400, 19_200]).unwrap();
        assert!(grid.contains_hz(6_400_000));
        assert!(!grid.contains_hz(6_400_001));
        assert!(!grid.contains_hz(6_560_000));
    }

    #[test]
    fn around_hz_gives_the_clocks_on_each_side() {
        let grid = PclockGrid::from_khz(&[6_400, 9_600, 19_200]).unwrap();
        assert_eq!(grid.around_hz(6_560_000), (Some(6_400), Some(9_600)));
        assert_eq!(grid.around_hz(9_600_000), (Some(9_600), Some(9_600)));
        assert_eq!(grid.around_hz(1_000), (None, Some(6_400)));
        assert_eq!(grid.around_hz(25_175_000), (Some(19_200), None));
    }

    #[test]
    fn serde_reads_a_list_and_checks_it() {
        let grid: PclockGrid = serde_json::from_str("[19200, 6400]").unwrap();
        assert_eq!(grid.clocks_khz(), &[6_400, 19_200]);
        assert_eq!(serde_json::to_string(&grid).unwrap(), "[6400,19200]");
        assert!(serde_json::from_str::<PclockGrid>("[]").is_err());
        assert!(serde_json::from_str::<PclockGrid>("[0]").is_err());
    }
}
