//! The launch rule: the place of a game's saves and the file it loads,
//! from what the disks hold. Pure: the launch reads the facts and carries
//! out the choice.

/// Where the saves of a game go in this session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The share folder.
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

/// The temp file of the share save as a read found it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TempFact {
    /// No temp file, or one that does not read.
    Missing,
    /// It holds the bytes of the write record: a whole write.
    MatchesRecord,
    /// It holds other bytes: a cut write.
    Other,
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
    /// Its temp file.
    pub temp: TempFact,
    /// The last good copy reads.
    pub last_good: bool,
    /// The share file equals the last good copy.
    pub share_equals_last_good: bool,
}

/// The file that the launch loads into the save RAM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Load {
    /// The internal file.
    Internal,
    /// The share file.
    Share,
    /// The temp file of the share file.
    Temp,
    /// The last good copy.
    LastGood,
    /// No file: the game starts with no save.
    Nothing,
    /// The launch fails: a save that does not read and no copy of it.
    Fail,
}

/// What the launch does on the share before the game starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Rename the whole temp file over the share file.
    RenameTempIn,
    /// Keep the temp file beside the share file under a kept name.
    KeepTemp,
    /// Put the last good copy on the share under a kept name.
    KeepLastGood,
    /// Rename the share file that does not read to a kept name. When the
    /// rename fails, the place is [`Place::Inside`].
    SetShareAside,
}

/// The choice of the launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    /// The place of the session.
    pub place: Place,
    /// The file to load.
    pub load: Load,
    /// What to do first, on the share.
    pub action: Option<Action>,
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

/// The launch rule.
pub fn choose(facts: &SaveFacts) -> Choice {
    let place = place(facts.share_works, facts.internal, facts.internal_states);
    if place == Place::Inside {
        return Choice {
            place,
            load: inside_load(facts),
            action: None,
        };
    }
    let (load, action) = match (facts.share, facts.temp) {
        (FileFact::Reads, TempFact::MatchesRecord)
            if facts.share_equals_last_good || !facts.last_good =>
        {
            (Load::Temp, Some(Action::RenameTempIn))
        }
        (FileFact::Reads, TempFact::MatchesRecord) => (Load::Share, Some(Action::KeepTemp)),
        (FileFact::Reads, _) => (Load::Share, None),
        (FileFact::Missing, TempFact::MatchesRecord) => (Load::Temp, Some(Action::RenameTempIn)),
        (FileFact::Missing, _) if facts.last_good => (Load::Nothing, Some(Action::KeepLastGood)),
        (FileFact::Missing, _) => (Load::Nothing, None),
        (FileFact::Unreadable, _) if facts.last_good => {
            (Load::LastGood, Some(Action::SetShareAside))
        }
        (FileFact::Unreadable, _) => (Load::Fail, None),
    };
    Choice {
        place,
        load,
        action,
    }
}

/// Inside, the first file that reads: the internal file, the share file,
/// a whole temp file, the last good copy. An internal file that does not
/// read fails the launch: it is the newest save, and nothing older takes
/// its place.
fn inside_load(facts: &SaveFacts) -> Load {
    match facts.internal {
        FileFact::Reads => Load::Internal,
        FileFact::Unreadable => Load::Fail,
        FileFact::Missing if facts.share == FileFact::Reads => Load::Share,
        FileFact::Missing if facts.temp == TempFact::MatchesRecord => Load::Temp,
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
            temp: TempFact::Missing,
            last_good: true,
            share_equals_last_good: true,
        }
    }

    fn choice(place: Place, load: Load, action: Option<Action>) -> Choice {
        Choice {
            place,
            load,
            action,
        }
    }

    #[test]
    fn a_share_copy_that_reads_wins() {
        assert_eq!(choose(&on_share()), choice(Place::Share, Load::Share, None));
        let changed = SaveFacts {
            share_equals_last_good: false,
            ..on_share()
        };
        assert_eq!(choose(&changed), choice(Place::Share, Load::Share, None));
        let first = SaveFacts {
            last_good: false,
            share_equals_last_good: false,
            ..on_share()
        };
        assert_eq!(choose(&first), choice(Place::Share, Load::Share, None));
    }

    #[test]
    fn a_whole_temp_file_of_the_last_write_is_renamed_in() {
        let before_rename = SaveFacts {
            temp: TempFact::MatchesRecord,
            ..on_share()
        };
        let renamed_in = choice(Place::Share, Load::Temp, Some(Action::RenameTempIn));
        assert_eq!(choose(&before_rename), renamed_in);
        let inside_rename = SaveFacts {
            share: FileFact::Missing,
            temp: TempFact::MatchesRecord,
            ..on_share()
        };
        assert_eq!(choose(&inside_rename), renamed_in);
        let first_write = SaveFacts {
            temp: TempFact::MatchesRecord,
            last_good: false,
            share_equals_last_good: false,
            ..on_share()
        };
        assert_eq!(choose(&first_write), renamed_in);
    }

    #[test]
    fn a_cut_temp_file_is_never_read() {
        let cut = SaveFacts {
            temp: TempFact::Other,
            ..on_share()
        };
        assert_eq!(choose(&cut), choice(Place::Share, Load::Share, None));
        let cut_and_missing = SaveFacts {
            share: FileFact::Missing,
            temp: TempFact::Other,
            last_good: false,
            ..on_share()
        };
        assert_eq!(
            choose(&cut_and_missing),
            choice(Place::Share, Load::Nothing, None)
        );
    }

    #[test]
    fn a_temp_file_after_a_change_from_a_computer_is_kept() {
        let changed = SaveFacts {
            temp: TempFact::MatchesRecord,
            share_equals_last_good: false,
            ..on_share()
        };
        assert_eq!(
            choose(&changed),
            choice(Place::Share, Load::Share, Some(Action::KeepTemp))
        );
    }

    #[test]
    fn a_missing_share_copy_keeps_the_last_good_copy() {
        let gone = SaveFacts {
            share: FileFact::Missing,
            share_equals_last_good: false,
            ..on_share()
        };
        assert_eq!(
            choose(&gone),
            choice(Place::Share, Load::Nothing, Some(Action::KeepLastGood))
        );
    }

    #[test]
    fn a_share_copy_that_does_not_read_loads_the_last_good_copy() {
        let damaged = SaveFacts {
            share: FileFact::Unreadable,
            share_equals_last_good: false,
            ..on_share()
        };
        assert_eq!(
            choose(&damaged),
            choice(Place::Share, Load::LastGood, Some(Action::SetShareAside))
        );
        let no_copy = SaveFacts {
            last_good: false,
            ..damaged
        };
        assert_eq!(choose(&no_copy), choice(Place::Share, Load::Fail, None));
    }

    #[test]
    fn a_share_that_does_not_work_reads_the_internal_copy_first() {
        let off = SaveFacts {
            share_works: false,
            ..on_share()
        };
        assert_eq!(choose(&off), choice(Place::Inside, Load::Share, None));
        let with_internal = SaveFacts {
            internal: FileFact::Reads,
            ..off
        };
        assert_eq!(
            choose(&with_internal),
            choice(Place::Inside, Load::Internal, None)
        );
        let not_mounted = SaveFacts {
            share: FileFact::Missing,
            ..off
        };
        assert_eq!(
            choose(&not_mounted),
            choice(Place::Inside, Load::LastGood, None)
        );
        let whole_temp = SaveFacts {
            share: FileFact::Unreadable,
            temp: TempFact::MatchesRecord,
            ..off
        };
        assert_eq!(choose(&whole_temp), choice(Place::Inside, Load::Temp, None));
        let nothing = SaveFacts {
            share: FileFact::Missing,
            last_good: false,
            ..off
        };
        assert_eq!(choose(&nothing), choice(Place::Inside, Load::Nothing, None));
        let bad_internal = SaveFacts {
            internal: FileFact::Unreadable,
            ..off
        };
        assert_eq!(
            choose(&bad_internal),
            choice(Place::Inside, Load::Fail, None)
        );
    }

    #[test]
    fn a_game_with_an_internal_file_stays_inside() {
        let internal = SaveFacts {
            internal: FileFact::Reads,
            ..on_share()
        };
        assert_eq!(
            choose(&internal),
            choice(Place::Inside, Load::Internal, None)
        );
        let states = SaveFacts {
            internal_states: true,
            ..on_share()
        };
        assert_eq!(choose(&states), choice(Place::Inside, Load::Share, None));
        assert_eq!(place(true, FileFact::Missing, false), Place::Share);
    }
}
