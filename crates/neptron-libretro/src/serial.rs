//! Save states: the quirks a core declares, and the limit of a state.

use neptron_libretro_sys::{
    RETRO_SERIALIZATION_QUIRK_CORE_VARIABLE_SIZE, RETRO_SERIALIZATION_QUIRK_ENDIAN_DEPENDENT,
    RETRO_SERIALIZATION_QUIRK_FRONT_VARIABLE_SIZE, RETRO_SERIALIZATION_QUIRK_INCOMPLETE,
    RETRO_SERIALIZATION_QUIRK_MUST_INITIALIZE, RETRO_SERIALIZATION_QUIRK_PLATFORM_DEPENDENT,
    RETRO_SERIALIZATION_QUIRK_SINGLE_SESSION,
};

/// The largest state that the host takes from a core, in bytes. Beetle
/// PSX, the largest shipped core, gives 16 MiB.
pub const MAX_CORE_STATE_BYTES: usize = 64 * 1024 * 1024;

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
