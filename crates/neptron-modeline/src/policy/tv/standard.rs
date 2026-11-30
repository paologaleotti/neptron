//! The TV standard of a game: a 60 Hz game on a PAL TV can get the
//! 525-line system with PAL colour.

use neptron_types::TvStandard;

/// The highest game rate that stays on the 625-line system of a PAL TV, in
/// millihertz: the middle of the field rates of the 288p mode (50.080 Hz)
/// and the 240p mode (60.054 Hz). The game runs at the field rate, so a
/// faster game changes its speed less on the 525-line system.
pub const TV_60HZ_GAME_MIN_MHZ: u32 = 55_067;

/// What a 60 Hz game gets on a PAL TV: the value of the setting
/// `display.tv_60hz_games`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SixtyHzGames {
    /// The 525-line system at 60 Hz with PAL colour (`pal_60`).
    Sixty,
    /// The 625-line system at 50 Hz, as every game on `pal`.
    Fifty,
}

/// The standard that a game of `game_mhz` gets on a TV of `standard`. On
/// `pal` with [`SixtyHzGames::Sixty`], a game faster than
/// [`TV_60HZ_GAME_MIN_MHZ`] gets `pal_60`. Every other case keeps
/// `standard`.
pub fn standard_for_game(standard: TvStandard, games: SixtyHzGames, game_mhz: u32) -> TvStandard {
    if standard == TvStandard::Pal
        && games == SixtyHzGames::Sixty
        && game_mhz > TV_60HZ_GAME_MIN_MHZ
    {
        TvStandard::Pal60
    } else {
        standard
    }
}

#[cfg(test)]
mod tests {
    use neptron_types::{TV_525_240P, TV_625_288P};

    use super::*;

    #[test]
    fn the_limit_is_the_middle_of_the_two_progressive_field_rates() {
        let sum = TV_525_240P.field_rate_mhz() + TV_625_288P.field_rate_mhz();
        assert_eq!(u64::from(TV_60HZ_GAME_MIN_MHZ), sum / 2);
        assert_eq!(sum % 2, 0, "the middle is a whole millihertz");
    }

    #[test]
    fn a_60_hz_game_on_pal_gets_pal_60() {
        for game_mhz in [60_099, 59_923, 59_826, 59_940, 59_186, 55_068, 120_000] {
            assert_eq!(
                standard_for_game(TvStandard::Pal, SixtyHzGames::Sixty, game_mhz),
                TvStandard::Pal60,
                "{game_mhz}"
            );
        }
    }

    #[test]
    fn a_50_hz_game_or_a_slow_board_on_pal_keeps_pal() {
        for game_mhz in [50_007, 49_701, 55_018, 55_067, 0] {
            assert_eq!(
                standard_for_game(TvStandard::Pal, SixtyHzGames::Sixty, game_mhz),
                TvStandard::Pal,
                "{game_mhz}"
            );
        }
    }

    #[test]
    fn with_fifty_every_game_on_pal_keeps_pal() {
        for game_mhz in [60_099, 50_007] {
            assert_eq!(
                standard_for_game(TvStandard::Pal, SixtyHzGames::Fifty, game_mhz),
                TvStandard::Pal
            );
        }
    }

    #[test]
    fn every_other_standard_is_kept_for_every_game() {
        for standard in TvStandard::ALL {
            if standard == TvStandard::Pal {
                continue;
            }
            for games in [SixtyHzGames::Sixty, SixtyHzGames::Fifty] {
                for game_mhz in [60_099, 50_007] {
                    assert_eq!(
                        standard_for_game(standard, games, game_mhz),
                        standard,
                        "{standard:?} {games:?} {game_mhz}"
                    );
                }
            }
        }
    }
}
