//! Save states: the quirks a core declares, and the limit of a state.

use neptron_libretro_sys::{
    RETRO_SERIALIZATION_QUIRK_CORE_VARIABLE_SIZE, RETRO_SERIALIZATION_QUIRK_ENDIAN_DEPENDENT,
    RETRO_SERIALIZATION_QUIRK_FRONT_VARIABLE_SIZE, RETRO_SERIALIZATION_QUIRK_INCOMPLETE,
    RETRO_SERIALIZATION_QUIRK_MUST_INITIALIZE, RETRO_SERIALIZATION_QUIRK_PLATFORM_DEPENDENT,
    RETRO_SERIALIZATION_QUIRK_SINGLE_SESSION,
};

use crate::StateError;

/// The largest state that the host takes from a core, in bytes. Beetle
/// PSX, the largest shipped core, gives 16 MiB.
pub const MAX_CORE_STATE_BYTES: usize = 64 * 1024 * 1024;

/// The size of a state that the core reports, checked: 0 is a core with no
/// states, and a size above [`MAX_CORE_STATE_BYTES`] gives the game no
/// states (a Naomi board needs more than 56 MiB). The size at launch
/// decides, so the rule needs no list of games.
///
/// # Errors
///
/// [`StateError::NoStates`] and [`StateError::TooLarge`].
pub(crate) fn checked_state_size(size: usize) -> Result<usize, StateError> {
    match size {
        0 => Err(StateError::NoStates),
        size if size > MAX_CORE_STATE_BYTES => Err(StateError::TooLarge {
            size,
            limit: MAX_CORE_STATE_BYTES,
        }),
        size => Ok(size),
    }
}

/// The flags of the last `SET_SERIALIZATION_QUIRKS` of the core, as the
/// host answered them: the host never sets `FRONT_VARIABLE_SIZE`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SerializationQuirks(pub u64);

impl SerializationQuirks {
    /// The answer of the host to the flags of a core: the same flags with
    /// `FRONT_VARIABLE_SIZE` cleared, since the host gives the core a
    /// buffer of the size of `retro_serialize_size` at each call.
    pub(crate) fn answer(core: u64) -> Self {
        Self(core & !u64::from(RETRO_SERIALIZATION_QUIRK_FRONT_VARIABLE_SIZE))
    }

    fn has(self, flag: u32) -> bool {
        self.0 & u64::from(flag) != 0
    }

    /// A state of the core cannot stand alone: `INCOMPLETE`, or
    /// `SINGLE_SESSION` (it cannot load after a restart). NEPTRON then
    /// offers no state for the game.
    pub fn unusable(self) -> bool {
        self.has(RETRO_SERIALIZATION_QUIRK_INCOMPLETE)
            || self.has(RETRO_SERIALIZATION_QUIRK_SINGLE_SESSION)
    }

    /// A state of the core holds data of the machine: `PLATFORM_DEPENDENT`
    /// or `ENDIAN_DEPENDENT`. A state of another platform cannot load.
    pub fn platform_bound(self) -> bool {
        self.has(RETRO_SERIALIZATION_QUIRK_PLATFORM_DEPENDENT)
            || self.has(RETRO_SERIALIZATION_QUIRK_ENDIAN_DEPENDENT)
    }

    /// The core can make a state only after its first frame.
    pub fn must_initialize(self) -> bool {
        self.has(RETRO_SERIALIZATION_QUIRK_MUST_INITIALIZE)
    }

    /// The size of a state of the core can change while the game runs.
    pub fn variable_size(self) -> bool {
        self.has(RETRO_SERIALIZATION_QUIRK_CORE_VARIABLE_SIZE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: usize = 1024 * 1024;

    /// The sizes of `docs/spec/dreamcast.md`, section 7: a Dreamcast and
    /// an Atomiswave keep their states, a Naomi 2 offers none.
    #[test]
    fn a_state_over_64_mib_gives_the_game_no_states() {
        assert!(matches!(checked_state_size(0), Err(StateError::NoStates)));
        for size in [1, 27 * MIB, 57 * MIB, MAX_CORE_STATE_BYTES] {
            assert_eq!(checked_state_size(size).ok(), Some(size), "{size}");
        }
        for size in [MAX_CORE_STATE_BYTES + 1, 88 * MIB] {
            assert!(
                matches!(
                    checked_state_size(size),
                    Err(StateError::TooLarge { size: s, limit: MAX_CORE_STATE_BYTES }) if s == size
                ),
                "{size}"
            );
        }
    }

    #[test]
    fn the_answer_clears_only_the_front_variable_size() {
        let core = u64::from(
            RETRO_SERIALIZATION_QUIRK_CORE_VARIABLE_SIZE
                | RETRO_SERIALIZATION_QUIRK_FRONT_VARIABLE_SIZE
                | RETRO_SERIALIZATION_QUIRK_ENDIAN_DEPENDENT,
        );
        let answer = SerializationQuirks::answer(core);
        assert_eq!(
            answer.0,
            u64::from(
                RETRO_SERIALIZATION_QUIRK_CORE_VARIABLE_SIZE
                    | RETRO_SERIALIZATION_QUIRK_ENDIAN_DEPENDENT
            )
        );
        assert!(answer.variable_size() && answer.platform_bound());
        assert!(!answer.unusable() && !answer.must_initialize());
    }

    #[test]
    fn incomplete_and_single_session_states_are_unusable() {
        for flag in [
            RETRO_SERIALIZATION_QUIRK_INCOMPLETE,
            RETRO_SERIALIZATION_QUIRK_SINGLE_SESSION,
        ] {
            assert!(SerializationQuirks(u64::from(flag)).unusable());
        }
        assert!(
            SerializationQuirks(u64::from(RETRO_SERIALIZATION_QUIRK_PLATFORM_DEPENDENT))
                .platform_bound()
        );
        assert!(!SerializationQuirks::default().unusable());
    }
}
