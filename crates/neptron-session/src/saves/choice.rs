//! The launch rule: the place of a game's saves and the file it loads,
//! from what the disks hold. Pure: the launch reads the facts and carries
//! out the choice.

/// Where the saves of a game go in this session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Place {
    /// The share folder.
    #[default]
    Share,
    /// The internal folder.
    Inside,
}

/// A save file as a read found it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileFact {
    /// It read.
    Reads,
    /// It is not there.
    Missing,
    /// The read failed: an I/O error, a link, not a regular file, or too
    /// long.
    Unreadable,
}

/// The facts of one game's save RAM at launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveFacts {
    /// The share works (the probe of the start).
    pub share_works: bool,
    /// The internal save file.
    pub internal: FileFact,
    /// The internal states folder holds a file that is not a temp file.
    pub internal_states: bool,
    /// The share save file.
    pub share: FileFact,
    /// The write-intent note is set: the last write to the share did not
    /// end.
    pub note: bool,
    /// The temp file of the share file holds the bytes of the note: a
    /// whole write.
    pub temp_whole: bool,
    /// The last good copy reads.
    pub last_good: bool,
}

/// The file that the launch loads into the save RAM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Load {
    /// The internal file.
    Internal,
    /// The share file.
    Share,
    /// The last good copy: a restore, with its notice.
    LastGood,
    /// No file: the game starts with no save.
    #[default]
    Nothing,
    /// The launch fails: a save that does not read and no copy of it.
    Fail,
}

/// The choice of the launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Choice {
    /// The place of the session.
    pub place: Place,
    /// The file to load.
    pub load: Load,
    /// Rename the share file to a kept name: it is suspect. When the
    /// rename fails, the place is [`Place::Inside`].
    pub set_share_aside: bool,
    /// Copy the whole temp file to a kept name.
    pub keep_temp: bool,
    /// Put the last good copy on the share under a kept name.
    pub keep_last_good: bool,
}

impl Choice {
    /// True when the launch restores the last good copy: the app gives
    /// the notice, and the first flush writes it even when the save RAM
    /// did not change.
    pub fn restores(&self) -> bool {
        self.load == Load::LastGood
    }
}

/// The place of a game's saves: inside when the share does not work, or
/// when an internal file of the game is still there; else the share.
pub fn place(share_works: bool, internal: FileFact, internal_states: bool) -> Place {
    if !share_works || internal != FileFact::Missing || internal_states {
        Place::Inside
    } else {
        Place::Share
    }
}

/// The launch rule (`docs/spec/saves-on-share.md`, section 5).
pub fn choose(facts: &SaveFacts) -> Choice {
    let place = place(facts.share_works, facts.internal, facts.internal_states);
    if place == Place::Inside {
        return Choice {
            place,
            load: inside_load(facts),
            ..Choice::default()
        };
    }
    let restore = if facts.last_good {
        Load::LastGood
    } else {
        Load::Nothing
    };
    let mut choice = Choice {
        place,
        ..Choice::default()
    };
    match facts.share {
        FileFact::Unreadable if !facts.last_good => choice.load = Load::Fail,
        FileFact::Unreadable => {
            choice.load = Load::LastGood;
            choice.set_share_aside = true;
            choice.keep_temp = facts.note && facts.temp_whole;
        }
        share if facts.note => {
            choice.load = restore;
            choice.set_share_aside = share == FileFact::Reads;
            choice.keep_temp = facts.temp_whole;
        }
        FileFact::Reads => choice.load = Load::Share,
        FileFact::Missing => {
            choice.load = Load::Nothing;
            choice.keep_last_good = facts.last_good;
        }
    }
    choice
}

/// Inside: the internal file; with the note set, the last good copy; the
/// share file when it reads; the last good copy. An internal file that
/// does not read fails the launch: it is the newest save, and nothing
/// older takes its place.
fn inside_load(facts: &SaveFacts) -> Load {
    match facts.internal {
        FileFact::Reads => Load::Internal,
        FileFact::Unreadable => Load::Fail,
        FileFact::Missing if facts.note && facts.last_good => Load::LastGood,
        FileFact::Missing if facts.note => Load::Nothing,
        FileFact::Missing if facts.share == FileFact::Reads => Load::Share,
        FileFact::Missing if facts.last_good => Load::LastGood,
        FileFact::Missing => Load::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on_share() -> SaveFacts {
        SaveFacts {
            share_works: true,
            internal: FileFact::Missing,
            internal_states: false,
            share: FileFact::Reads,
            note: false,
            temp_whole: false,
            last_good: true,
        }
    }

    fn load(facts: SaveFacts) -> Load {
        choose(&facts).load
    }

    #[test]
    fn a_set_note_restores_the_last_good_copy() {
        let cut = SaveFacts {
            note: true,
            ..on_share()
        };
        let choice = choose(&cut);
        assert_eq!(choice.load, Load::LastGood);
        assert!(choice.restores() && choice.set_share_aside && !choice.keep_temp);
        let whole_temp = SaveFacts {
            temp_whole: true,
            ..cut
        };
        assert!(choose(&whole_temp).keep_temp);
        let renamed_away = SaveFacts {
            share: FileFact::Missing,
            ..whole_temp
        };
        let choice = choose(&renamed_away);
        assert_eq!(choice.load, Load::LastGood);
        assert!(!choice.set_share_aside && choice.keep_temp && !choice.keep_last_good);
        let first_write_cut = SaveFacts {
            last_good: false,
            ..cut
        };
        let choice = choose(&first_write_cut);
        assert_eq!(choice.load, Load::Nothing);
        assert!(choice.set_share_aside, "the suspect file is kept beside");
    }

    #[test]
    fn a_clear_note_uses_the_share_file() {
        assert_eq!(
            choose(&on_share()),
            Choice {
                place: Place::Share,
                load: Load::Share,
                ..Choice::default()
            }
        );
        let first = SaveFacts {
            last_good: false,
            ..on_share()
        };
        assert_eq!(load(first), Load::Share);
        let cut_temp = SaveFacts {
            temp_whole: true,
            ..on_share()
        };
        assert!(
            !choose(&cut_temp).keep_temp,
            "with no note no temp file is a save"
        );
    }

    #[test]
    fn a_removed_share_file_starts_with_no_save() {
        let removed = SaveFacts {
            share: FileFact::Missing,
            ..on_share()
        };
        let choice = choose(&removed);
        assert_eq!(choice.load, Load::Nothing);
        assert!(choice.keep_last_good && !choice.restores());
        let nothing = SaveFacts {
            last_good: false,
            ..removed
        };
        assert_eq!(choose(&nothing), Choice::default());
    }

    #[test]
    fn a_share_file_that_does_not_read_restores_the_last_good_copy() {
        for note in [false, true] {
            let damaged = SaveFacts {
                share: FileFact::Unreadable,
                note,
                ..on_share()
            };
            let choice = choose(&damaged);
            assert_eq!(choice.load, Load::LastGood);
            assert!(choice.set_share_aside && choice.restores());
            let no_copy = SaveFacts {
                last_good: false,
                ..damaged
            };
            assert_eq!(load(no_copy), Load::Fail);
        }
    }

    #[test]
    fn a_share_that_does_not_work_reads_the_internal_copy_first() {
        let off = SaveFacts {
            share_works: false,
            ..on_share()
        };
        assert_eq!(choose(&off).place, Place::Inside);
        assert_eq!(load(off), Load::Share);
        assert_eq!(
            load(SaveFacts {
                internal: FileFact::Reads,
                ..off
            }),
            Load::Internal
        );
        assert_eq!(
            load(SaveFacts {
                share: FileFact::Missing,
                ..off
            }),
            Load::LastGood,
            "a share that did not mount"
        );
        assert_eq!(load(SaveFacts { note: true, ..off }), Load::LastGood);
        assert_eq!(
            load(SaveFacts {
                note: true,
                last_good: false,
                ..off
            }),
            Load::Nothing
        );
        assert_eq!(
            load(SaveFacts {
                share: FileFact::Missing,
                last_good: false,
                ..off
            }),
            Load::Nothing
        );
        assert_eq!(
            load(SaveFacts {
                internal: FileFact::Unreadable,
                ..off
            }),
            Load::Fail
        );
        let inside = choose(&SaveFacts { note: true, ..off });
        assert!(
            !inside.set_share_aside && !inside.keep_temp,
            "nothing changes on the share"
        );
    }

    #[test]
    fn a_game_with_an_internal_file_stays_inside() {
        let internal = SaveFacts {
            internal: FileFact::Reads,
            ..on_share()
        };
        assert_eq!(choose(&internal).place, Place::Inside);
        assert_eq!(load(internal), Load::Internal);
        let states = SaveFacts {
            internal_states: true,
            ..on_share()
        };
        assert_eq!(choose(&states).place, Place::Inside);
        assert_eq!(place(true, FileFact::Missing, false), Place::Share);
    }
}
