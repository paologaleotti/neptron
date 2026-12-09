//! The display cards that the launcher holds, as `NEPTRON_DRM_FD` lists
//! them, and the order in which the frontend uses them (ADR 0028).
//!
//! The form is `card1:7,card2:8`: the card name, a colon and the
//! descriptor, for each card in card order. A bare number such as `3` is
//! a list of one card with no name. An empty value is a list of no cards:
//! the launcher found no card with a connector, and the frontend listens
//! for the recovery hold with no picture (ADR 0032).

/// One card that the launcher holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherCard {
    /// The card name under `/sys/class/drm`, such as `card1`. `None` for
    /// the bare-number form.
    pub name: Option<String>,
    /// The descriptor number in the frontend process.
    pub fd: i32,
}

/// The value of `NEPTRON_DRM_FD` is not a list of cards.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CardListError {
    /// The variable is not set: the frontend runs with no launcher.
    #[error("the variable is not set; the launcher sets it")]
    Missing,
    /// One entry is not `cardN:fd` or, alone, a number.
    #[error("{entry:?} is not a card and a descriptor number, such as card1:7")]
    Entry {
        /// The entry.
        entry: String,
    },
    /// Two entries have the same card name or the same descriptor.
    #[error("{entry:?} names a card or a descriptor of an earlier entry")]
    Twice {
        /// The entry.
        entry: String,
    },
}

/// Reads the value of `NEPTRON_DRM_FD`. An empty value (or one of white
/// space only) is a list of no cards.
///
/// # Errors
///
/// [`CardListError`].
pub fn parse_launcher_cards(value: &str) -> Result<Vec<LauncherCard>, CardListError> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(Vec::new());
    }
    if let Ok(fd) = value.parse::<i32>() {
        return Ok(vec![LauncherCard { name: None, fd }]);
    }
    let mut cards: Vec<LauncherCard> = Vec::new();
    for entry in value.split(',') {
        let bad = || CardListError::Entry {
            entry: entry.to_owned(),
        };
        let (name, fd) = entry.split_once(':').ok_or_else(bad)?;
        if !is_card_name(name) {
            return Err(bad());
        }
        let fd = fd.parse::<i32>().map_err(|_| bad())?;
        if cards
            .iter()
            .any(|c| c.fd == fd || c.name.as_deref() == Some(name))
        {
            return Err(CardListError::Twice {
                entry: entry.to_owned(),
            });
        }
        cards.push(LauncherCard {
            name: Some(name.to_owned()),
            fd,
        });
    }
    Ok(cards)
}

/// The value of `NEPTRON_DRM_FD` for `cards`, each a card name and its
/// descriptor, in card order.
pub fn format_launcher_cards<'a>(cards: impl IntoIterator<Item = (&'a str, i32)>) -> String {
    cards
        .into_iter()
        .map(|(name, fd)| format!("{name}:{fd}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// True for a DRM primary node name: `card` and a number.
pub fn is_card_name(name: &str) -> bool {
    name.strip_prefix("card")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Which card the frontend drives, and which it turns off first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardPlan<'a> {
    /// The card of the chosen connector.
    pub chosen: &'a LauncherCard,
    /// Every other card, in card order.
    pub others: Vec<&'a LauncherCard>,
}

/// Why no card of the launcher can be driven.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CardPlanError {
    /// The list holds no card.
    #[error("the launcher passes no display card")]
    Empty,
    /// The output rule chose a connector of a card that the launcher does
    /// not hold, such as a card that came after the launcher listed the
    /// cards. The launcher lists the cards again before the next run.
    #[error("the launcher does not hold {card}, the card of the chosen connector")]
    NotHeld {
        /// The card name.
        card: String,
    },
}

/// The plan for `cards` when the output rule chose a connector of the card
/// `chosen`. With no name, the first card is chosen: the connector rule of
/// the backend then decides on that card alone. One card of no name (the
/// bare-number form) is the card of every name.
///
/// # Errors
///
/// [`CardPlanError`]: no card, or a name that the list does not hold.
/// Another card in its place could drive a connector of the same name on
/// the wrong GPU.
pub fn card_plan<'a>(
    cards: &'a [LauncherCard],
    chosen: Option<&str>,
) -> Result<CardPlan<'a>, CardPlanError> {
    if cards.is_empty() {
        return Err(CardPlanError::Empty);
    }
    let index = match chosen {
        None => 0,
        Some(_) if cards.len() == 1 && cards[0].name.is_none() => 0,
        Some(name) => cards
            .iter()
            .position(|c| c.name.as_deref() == Some(name))
            .ok_or_else(|| CardPlanError::NotHeld {
                card: name.to_owned(),
            })?,
    };
    let chosen = &cards[index];
    let others = cards
        .iter()
        .enumerate()
        .filter(|&(i, _)| i != index)
        .map(|(_, c)| c)
        .collect();
    Ok(CardPlan { chosen, others })
}

/// The two steps that the frontend takes on the cards of a plan. The KMS
/// backend implements them on the devices; a test records them.
pub trait CardSteps {
    /// What opening the chosen card gives.
    type Opened;
    /// Why the chosen card did not open.
    type Error;
    /// Turns every active CRTC of `card` off and detaches its connectors
    /// and planes. The commit sets no mode.
    ///
    /// # Errors
    ///
    /// Why the card stays as it was, as text for the log.
    fn turn_off(&mut self, card: &LauncherCard) -> Result<(), String>;
    /// Opens the chosen card. Its first commit comes after this call.
    ///
    /// # Errors
    ///
    /// [`Self::Error`].
    fn open(&mut self, card: &LauncherCard) -> Result<Self::Opened, Self::Error>;
}

/// What [`open_in_order`] gives.
#[derive(Debug)]
pub struct Opened<T, E> {
    /// The chosen card, opened.
    pub result: Result<T, E>,
    /// The cards that stayed on: the card name (or descriptor) and the
    /// reason.
    pub left_on: Vec<String>,
}

/// Turns every other card of `plan` off, then opens the chosen card. One
/// connector on one card is driven at a time, and a card that an earlier
/// run or the firmware left active must not show a picture beside it. A
/// card that refuses the off commit stays as it was and is reported: the
/// chosen output still opens, because a run with no picture helps no one.
pub fn open_in_order<S: CardSteps>(
    plan: &CardPlan<'_>,
    steps: &mut S,
) -> Opened<S::Opened, S::Error> {
    let mut left_on = Vec::new();
    for card in &plan.others {
        if let Err(reason) = steps.turn_off(card) {
            let name = card
                .name
                .clone()
                .unwrap_or_else(|| format!("descriptor {}", card.fd));
            left_on.push(format!("{name}: {reason}"));
        }
    }
    Opened {
        result: steps.open(plan.chosen),
        left_on,
    }
}

/// The state of one DRM object of a card that is not driven, as the
/// backend reads it, for [`off_commit`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectState {
    /// A connector: its id, the id of its `CRTC_ID` property and the CRTC
    /// it is attached to (0 for none).
    Connector {
        /// The connector id.
        id: u32,
        /// The `CRTC_ID` property.
        crtc_prop: u32,
        /// The CRTC it is attached to.
        crtc: u64,
    },
    /// A plane: its id, its `FB_ID` and `CRTC_ID` properties and the CRTC
    /// it is attached to.
    Plane {
        /// The plane id.
        id: u32,
        /// The `FB_ID` property.
        fb_prop: u32,
        /// The `CRTC_ID` property.
        crtc_prop: u32,
        /// The CRTC it is attached to.
        crtc: u64,
    },
    /// A CRTC: its id, its `ACTIVE` and `MODE_ID` properties and their
    /// values.
    Crtc {
        /// The CRTC id.
        id: u32,
        /// The `ACTIVE` property.
        active_prop: u32,
        /// The `MODE_ID` property.
        mode_prop: u32,
        /// The value of `ACTIVE`.
        active: u64,
        /// The value of `MODE_ID`.
        mode: u64,
    },
}

/// The atomic commit that turns a card off: each attached connector and
/// plane detached, each CRTC with a mode or active set to no mode and
/// inactive. Every value is 0, so the commit can never set a mode. Each
/// entry is an object with its properties and values. Empty when the card
/// is off already: then nothing is sent.
pub fn off_commit(objects: &[ObjectState]) -> Vec<(u32, Vec<(u32, u64)>)> {
    objects
        .iter()
        .filter_map(|o| match *o {
            ObjectState::Connector {
                id,
                crtc_prop,
                crtc,
            } => (crtc != 0).then(|| (id, vec![(crtc_prop, 0)])),
            ObjectState::Plane {
                id,
                fb_prop,
                crtc_prop,
                crtc,
            } => (crtc != 0).then(|| (id, vec![(fb_prop, 0), (crtc_prop, 0)])),
            ObjectState::Crtc {
                id,
                active_prop,
                mode_prop,
                active,
                mode,
            } => (active != 0 || mode != 0).then(|| (id, vec![(mode_prop, 0), (active_prop, 0)])),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &str, fd: i32) -> LauncherCard {
        LauncherCard {
            name: Some(name.to_owned()),
            fd,
        }
    }

    #[test]
    fn a_bare_number_is_one_card_with_no_name() {
        assert_eq!(
            parse_launcher_cards(" 3\n"),
            Ok(vec![LauncherCard { name: None, fd: 3 }])
        );
    }

    #[test]
    fn a_list_keeps_the_card_order() {
        assert_eq!(
            parse_launcher_cards("card1:7,card2:8"),
            Ok(vec![card("card1", 7), card("card2", 8)])
        );
        assert_eq!(
            format_launcher_cards([("card1", 7), ("card2", 8)]),
            "card1:7,card2:8"
        );
    }

    #[test]
    fn an_empty_value_is_a_list_of_no_cards() {
        assert_eq!(parse_launcher_cards(""), Ok(Vec::new()));
        assert_eq!(parse_launcher_cards("  "), Ok(Vec::new()));
        assert_eq!(format_launcher_cards([]), "", "the launcher writes it");
        assert_eq!(card_plan(&[], None), Err(CardPlanError::Empty));
    }

    #[test]
    fn a_wrong_list_is_refused() {
        assert_eq!(
            parse_launcher_cards(","),
            Err(CardListError::Entry {
                entry: String::new()
            })
        );
        for value in ["card1", "card1:x", "v3d:5", "card:5", "card1:7,", "7,8"] {
            assert!(
                matches!(
                    parse_launcher_cards(value),
                    Err(CardListError::Entry { .. })
                ),
                "{value}"
            );
        }
        for value in ["card1:7,card1:8", "card1:7,card2:7"] {
            assert!(
                matches!(
                    parse_launcher_cards(value),
                    Err(CardListError::Twice { .. })
                ),
                "{value}"
            );
        }
    }

    /// Records each step; a commit on a card counts from its open.
    #[derive(Default)]
    struct FakeCards {
        steps: Vec<String>,
        refuse_off: Option<&'static str>,
    }

    impl CardSteps for FakeCards {
        type Opened = ();
        type Error = ();

        fn turn_off(&mut self, card: &LauncherCard) -> Result<(), String> {
            let name = card.name.clone().unwrap_or_default();
            if self.refuse_off == Some(name.as_str()) {
                return Err("the test-only commit failed".to_owned());
            }
            self.steps.push(format!("off {name}"));
            Ok(())
        }

        fn open(&mut self, card: &LauncherCard) -> Result<(), ()> {
            let name = card.name.clone().unwrap_or_default();
            self.steps.push(format!("open {name}"));
            self.steps.push(format!("commit {name}"));
            Ok(())
        }
    }

    #[test]
    fn other_cards_are_off_before_the_commit_on_the_chosen_card() {
        let cards = [card("card0", 5), card("card1", 6), card("card2", 7)];
        let plan = card_plan(&cards, Some("card1")).expect("a plan");
        assert_eq!(plan.chosen, &cards[1]);
        let mut fake = FakeCards::default();
        let opened = open_in_order(&plan, &mut fake);
        assert!(opened.result.is_ok());
        assert!(opened.left_on.is_empty());
        let commit = fake
            .steps
            .iter()
            .position(|s| s == "commit card1")
            .expect("a commit on the chosen card");
        for other in ["off card0", "off card2"] {
            let at = fake.steps.iter().position(|s| s == other).expect(other);
            assert!(at < commit, "{:?}", fake.steps);
        }
        assert!(!fake.steps.iter().any(|s| s == "off card1"));
    }

    #[test]
    fn a_machine_with_one_card_turns_nothing_off() {
        for cards in [
            vec![card("card0", 5)],
            vec![LauncherCard { name: None, fd: 3 }],
        ] {
            let plan = card_plan(&cards, Some("card0")).expect("a plan");
            assert!(plan.others.is_empty());
            let mut fake = FakeCards::default();
            assert!(open_in_order(&plan, &mut fake).result.is_ok());
            assert!(
                fake.steps.iter().all(|s| !s.starts_with("off")),
                "{:?}",
                fake.steps
            );
        }
    }

    #[test]
    fn no_card_name_takes_the_first_card() {
        let cards = [card("card1", 6), card("card2", 7)];
        assert_eq!(card_plan(&cards, None).map(|p| p.chosen), Ok(&cards[0]));
        assert_eq!(card_plan(&[], None), Err(CardPlanError::Empty));
    }

    /// On a Pi 5 the RP1 card can come after the launcher listed the
    /// cards: the run must not drive the HDMI card in its place.
    #[test]
    fn a_card_name_that_the_launcher_does_not_hold_is_an_error() {
        let cards = [card("card1", 6)];
        assert_eq!(
            card_plan(&cards, Some("card2")),
            Err(CardPlanError::NotHeld {
                card: "card2".to_owned()
            })
        );
    }

    #[test]
    fn one_card_of_no_name_is_the_card_of_every_name() {
        let cards = [LauncherCard { name: None, fd: 3 }];
        assert_eq!(
            card_plan(&cards, Some("card2")).map(|p| p.chosen),
            Ok(&cards[0])
        );
    }

    #[test]
    fn a_card_that_refuses_the_off_commit_is_reported_and_the_output_opens() {
        let cards = [card("card1", 6), card("card2", 7)];
        let plan = card_plan(&cards, Some("card1")).expect("a plan");
        let mut fake = FakeCards {
            refuse_off: Some("card2"),
            ..FakeCards::default()
        };
        let opened = open_in_order(&plan, &mut fake);
        assert!(opened.result.is_ok());
        assert_eq!(
            opened.left_on,
            vec!["card2: the test-only commit failed".to_owned()]
        );
    }

    #[test]
    fn the_off_commit_detaches_and_stops_only_what_is_on() {
        let objects = [
            ObjectState::Connector {
                id: 40,
                crtc_prop: 41,
                crtc: 60,
            },
            ObjectState::Connector {
                id: 42,
                crtc_prop: 43,
                crtc: 0,
            },
            ObjectState::Plane {
                id: 50,
                fb_prop: 51,
                crtc_prop: 52,
                crtc: 60,
            },
            ObjectState::Plane {
                id: 53,
                fb_prop: 54,
                crtc_prop: 55,
                crtc: 0,
            },
            ObjectState::Crtc {
                id: 60,
                active_prop: 61,
                mode_prop: 62,
                active: 1,
                mode: 99,
            },
            ObjectState::Crtc {
                id: 63,
                active_prop: 64,
                mode_prop: 65,
                active: 0,
                mode: 0,
            },
        ];
        assert_eq!(
            off_commit(&objects),
            vec![
                (40, vec![(41, 0)]),
                (50, vec![(51, 0), (52, 0)]),
                (60, vec![(62, 0), (61, 0)]),
            ]
        );
        let off = [ObjectState::Crtc {
            id: 60,
            active_prop: 61,
            mode_prop: 62,
            active: 0,
            mode: 0,
        }];
        assert!(
            off_commit(&off).is_empty(),
            "a card that is off gets no commit"
        );
    }
}
