use super::*;
use crate::video_output::{Card, Model, MonitorAnswer};

fn pc_two_cards() -> MachineFacts {
    MachineFacts::new(
        Model::Pc,
        vec![
            Card::new("card0", &["HDMI-A-1", "DP-1"]),
            Card::new("card1", &["HDMI-A-1", "VGA-1"]),
        ],
    )
}

fn labels(entries: &[MenuEntry]) -> Vec<&str> {
    entries.iter().map(|e| e.label.as_str()).collect()
}

fn choice(value: &str) -> VideoChoice {
    VideoChoice::parse(value).expect("a choice")
}

#[test]
fn a_pc_lists_every_connector_of_its_cards_with_the_prefix_only_on_two_cards() {
    let facts = pc_two_cards();
    let entries = menu_entries(&facts, &VideoChoice::Auto, &[]);
    assert_eq!(
        labels(&entries),
        ["auto", "card0/HDMI-A-1", "DP-1", "card1/HDMI-A-1", "VGA-1"]
    );
    assert_eq!(in_use(&entries), 0);
    for entry in &entries[1..] {
        assert_eq!(entry.restart, Some(RestartKind::App), "{}", entry.label);
        assert_eq!(entry.refused, None);
    }
}

#[test]
fn a_bare_name_in_the_file_is_the_entry_of_its_first_card() {
    let facts = pc_two_cards();
    let entries = menu_entries(&facts, &choice("HDMI-A-1"), &[]);
    assert_eq!(in_use(&entries), 1, "card0/HDMI-A-1 opens the same output");
    assert_eq!(entries[1].restart, None);
    assert_eq!(entries[3].restart, Some(RestartKind::App));
    assert_eq!(entries.len(), 5, "no extra entry");
}

#[test]
fn a_connector_of_a_pc_with_no_display_has_the_help() {
    let facts = pc_two_cards();
    let displays = [("card1".to_owned(), "VGA-1".to_owned())];
    let entries = menu_entries(&facts, &VideoChoice::Auto, &displays);
    let help: Vec<_> = entries.iter().map(|e| e.help).collect();
    assert_eq!(
        help,
        [
            None,
            Some(NO_DISPLAY_HELP),
            Some(NO_DISPLAY_HELP),
            Some(NO_DISPLAY_HELP),
            None
        ]
    );
    assert_eq!(NO_DISPLAY_HELP, "no display found");
}

#[test]
fn each_pi_lists_the_names_of_its_model_in_both_states() {
    for (model, names) in [
        (Model::Pi3, vec!["auto", "HDMI-A-1", "Composite-1"]),
        (
            Model::Pi4,
            vec!["auto", "HDMI-A-1", "HDMI-A-2", "Composite-1"],
        ),
        (
            Model::Pi5,
            vec!["auto", "HDMI-A-1", "HDMI-A-2", "Composite-1"],
        ),
    ] {
        let names = [names, BOARD_LABELS.to_vec()].concat();
        for cards in [
            vec![Card::new("card1", &["HDMI-A-1"])],
            vec![Card::new("card1", &["Composite-1"])],
        ] {
            let facts = MachineFacts::new(model, cards);
            let entries = menu_entries(&facts, &VideoChoice::Auto, &[]);
            assert_eq!(labels(&entries), names, "{model:?}");
            assert!(entries.iter().all(|e| e.help.is_none()), "{model:?}");
        }
    }
}

/// The restart that each change needs: the include before and after
/// (3.8). A Pi 4 restarts the machine between HDMI and composite; every
/// other change restarts NEPTRON.
#[test]
fn a_pi_4_restarts_the_machine_only_between_hdmi_and_composite() {
    let hdmi = MachineFacts::new(
        Model::Pi4,
        vec![Card::new("card1", &["HDMI-A-1", "HDMI-A-2"])],
    );
    let entries = menu_entries(&hdmi, &choice("HDMI-A-1"), &[]);
    let kinds: Vec<_> = entries.iter().map(|e| e.restart).collect();
    assert_eq!(
        kinds[..4],
        [
            Some(RestartKind::App),
            None,
            Some(RestartKind::App),
            Some(RestartKind::Machine)
        ]
    );
    let mut composite = MachineFacts::new(Model::Pi4, vec![Card::new("card1", &["Composite-1"])]);
    composite.include = "enable_tvout=1\ndtparam=composite\n".to_owned();
    let entries = menu_entries(&composite, &choice("Composite-1"), &[]);
    let kinds: Vec<_> = entries.iter().map(|e| e.restart).collect();
    assert_eq!(
        kinds[..4],
        [
            Some(RestartKind::App),
            Some(RestartKind::Machine),
            Some(RestartKind::Machine),
            None
        ]
    );
}

#[test]
fn a_pi_3_and_a_pi_5_restart_only_neptron_for_a_connector() {
    for model in [Model::Pi3, Model::Pi5] {
        let facts = MachineFacts::new(model, vec![Card::new("card1", &["HDMI-A-1"])]);
        let entries = menu_entries(&facts, &VideoChoice::Auto, &[]);
        let connectors = 1 + model.pi_connectors().len();
        assert!(
            entries[1..connectors]
                .iter()
                .all(|e| e.restart == Some(RestartKind::App)),
            "{model:?}"
        );
        assert!(
            entries[connectors..]
                .iter()
                .all(|e| e.restart == Some(RestartKind::Machine)),
            "{model:?}"
        );
    }
}

#[test]
fn a_value_that_no_entry_opens_stays_on_show() {
    let facts = MachineFacts::new(Model::Pc, vec![Card::new("card0", &["VGA-1"])]);
    let gone = choice("card3/HDMI-A-1");
    let entries = menu_entries(&facts, &gone, &[]);
    assert_eq!(labels(&entries), ["auto", "VGA-1", "card3/HDMI-A-1"]);
    assert_eq!(in_use(&entries), 2);
}

#[test]
fn the_confirm_texts_are_the_texts_of_the_spec() {
    assert_eq!(CHANGE_QUESTION, "Change the video output?");
    assert_eq!(
        APP_RESTART_MESSAGE,
        "NEPTRON restarts to change the video output."
    );
    assert_eq!(
        MACHINE_RESTART_MESSAGE,
        "The Pi restarts to change the video output."
    );
}

#[test]
fn the_board_confirm_says_how_to_get_back() {
    assert_eq!(
        BOARD_RESTART_MESSAGE,
        "The Pi restarts to change the video output. No picture? Hold Select and Start while the Pi starts."
    );
}

#[test]
fn the_rgb_dual_confirm_names_the_position_of_its_31_khz_switch() {
    let facts = MachineFacts::new(Model::Pi4, vec![Card::new("card1", &["HDMI-A-1"])]);
    let entries = menu_entries(&facts, &VideoChoice::Auto, &[]);
    let messages: Vec<&str> = entries
        .iter()
        .filter(|e| {
            matches!(
                e.choice,
                VideoChoice::Board {
                    board: Board::RgbDual,
                    ..
                }
            )
        })
        .map(|e| confirm_message(e, RestartKind::Machine))
        .collect();
    assert_eq!(messages, [RGB_DUAL_15_MESSAGE, RGB_DUAL_31_MESSAGE]);
    assert_eq!(
        RGB_DUAL_15_MESSAGE,
        "The Pi restarts to change the video output. Set the 31 kHz switch of the board to off. No picture? Hold Select and Start while the Pi starts."
    );
    assert_eq!(
        RGB_DUAL_31_MESSAGE,
        "The Pi restarts to change the video output. Set the 31 kHz switch of the board to on. No picture? Hold Select and Start while the Pi starts."
    );
}

/// The board entries of a Raspberry Pi, after its connectors: one for
/// each answer of a board that asks, each marked untested.
const BOARD_LABELS: [&str; 7] = [
    "VGA666 15 kHz (untested)",
    "VGA666 15-31 kHz (untested)",
    "VGA666 31 kHz (untested)",
    "Pi2SCART (untested)",
    "RGB-Pi (untested)",
    "RGB-Dual 15 kHz (untested)",
    "RGB-Dual 31 kHz (untested)",
];

#[test]
fn each_board_entry_names_its_answer_and_writes_it() {
    let facts = MachineFacts::new(Model::Pi4, vec![Card::new("card1", &["HDMI-A-1"])]);
    let entries = menu_entries(&facts, &VideoChoice::Auto, &[]);
    let boards: Vec<&MenuEntry> = entries
        .iter()
        .filter(|e| matches!(e.choice, VideoChoice::Board { .. }))
        .collect();
    let shorts: Vec<Option<&str>> = boards.iter().map(|e| e.short.as_deref()).collect();
    assert_eq!(
        shorts,
        [
            Some("VGA666 15k"),
            Some("VGA666 15-31k"),
            Some("VGA666 31k"),
            Some("Pi2SCART"),
            Some("RGB-Pi"),
            Some("RGB-Dual 15k"),
            Some("RGB-Dual 31k"),
        ]
    );
    for entry in &boards {
        assert!(
            entry
                .short
                .as_ref()
                .is_some_and(|s| s.chars().count() <= 14),
            "{entry:?}"
        );
        assert_eq!(entry.help_line, Some(UNTESTED_HELP), "{entry:?}");
        assert_eq!(entry.refused, None, "{entry:?}");
        let VideoChoice::Board { board, monitor } = entry.choice else {
            unreachable!("filtered");
        };
        if board != Board::RgbDual {
            assert_eq!(
                confirm_message(entry, RestartKind::Machine),
                BOARD_RESTART_MESSAGE
            );
        }
        assert_eq!(
            monitor.is_some(),
            board.preset().needs_monitor,
            "a pick names the answer of a board that asks: {entry:?}"
        );
    }
    assert_eq!(
        UNTESTED_HELP,
        "Untested on this Pi. No picture? Hold Select and Start while the Pi starts."
    );
}

#[test]
fn the_board_in_use_is_the_entry_of_its_answer() {
    let facts = MachineFacts::new(Model::Pi3, vec![Card::new("card0", &["HDMI-A-1"])]);
    for (output, answer, label) in [
        ("vga666", "31khz", "VGA666 31 kHz (untested)"),
        ("rgb-dual", "15khz", "RGB-Dual 15 kHz (untested)"),
        ("pi2scart", "", "Pi2SCART (untested)"),
    ] {
        let VideoChoice::Board { board, .. } = choice(output) else {
            panic!("{output} is a board");
        };
        let current = VideoChoice::Board {
            board,
            monitor: MonitorAnswer::parse(answer),
        };
        let entries = menu_entries(&facts, &current, &[]);
        assert_eq!(entries[in_use(&entries)].label, label, "{output}");
        let unchanged = entries.iter().filter(|e| e.restart.is_none()).count();
        assert_eq!(unchanged, 1, "{output}: one entry in use");
    }
}

#[test]
fn a_pc_and_another_arm_board_list_no_board() {
    for model in [Model::Pc, Model::OtherArm] {
        let facts = MachineFacts::new(model, vec![Card::new("card0", &["HDMI-A-1"])]);
        let entries = menu_entries(&facts, &VideoChoice::Auto, &[]);
        assert_eq!(labels(&entries), ["auto", "HDMI-A-1"], "{model:?}");
    }
}

fn pi_with_hat(model: Model, hat: crate::video_output::Hat) -> MachineFacts {
    MachineFacts {
        hat,
        ..MachineFacts::new(model, vec![Card::new("card1", &["HDMI-A-1"])])
    }
}

fn board_entries(entries: &[MenuEntry]) -> Vec<&MenuEntry> {
    entries
        .iter()
        .filter(|e| matches!(e.choice, VideoChoice::Board { .. }))
        .collect()
}

#[test]
fn an_rgb_dual_found_marks_its_entries_and_disables_the_other_boards() {
    use crate::video_output::{Hat, RGB_DUAL_FITTED};
    for model in [Model::Pi3, Model::Pi4, Model::Pi5] {
        let facts = pi_with_hat(model, Hat::RgbDual);
        let entries = menu_entries(&facts, &VideoChoice::Auto, &[]);
        let boards = board_entries(&entries);
        assert_eq!(
            boards.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(),
            [
                "VGA666 15 kHz (untested)",
                "VGA666 15-31 kHz (untested)",
                "VGA666 31 kHz (untested)",
                "Pi2SCART (untested)",
                "RGB-Pi (untested)",
                "RGB-Dual 15 kHz (found, untested)",
                "RGB-Dual 31 kHz (found, untested)",
            ],
            "{model:?}"
        );
        for entry in &boards {
            let VideoChoice::Board { board, .. } = entry.choice else {
                unreachable!("filtered");
            };
            if board == Board::RgbDual {
                assert_eq!(entry.refused, None, "{entry:?}");
                assert_eq!(entry.help_line, Some(UNTESTED_HELP), "{entry:?}");
                assert_eq!(entry.restart, Some(RestartKind::Machine), "{entry:?}");
            } else {
                assert_eq!(entry.refused.as_deref(), Some(RGB_DUAL_FITTED), "{entry:?}");
                assert_eq!(entry.help_line, None, "{entry:?}");
                assert_eq!(entry.restart, None, "{entry:?}");
            }
        }
    }
}

#[test]
fn an_rgb_dual_2_disables_every_board() {
    use crate::video_output::{Hat, RGB_DUAL_2_FITTED};
    for model in [Model::Pi3, Model::Pi4, Model::Pi5] {
        let facts = pi_with_hat(model, Hat::RgbDual2);
        let entries = menu_entries(&facts, &VideoChoice::Auto, &[]);
        let boards = board_entries(&entries);
        assert_eq!(
            boards.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(),
            BOARD_LABELS,
            "no found mark"
        );
        for entry in boards {
            assert_eq!(
                entry.refused.as_deref(),
                Some(RGB_DUAL_2_FITTED),
                "{entry:?}"
            );
            assert_eq!(entry.restart, None, "{entry:?}");
        }
        assert_eq!(in_use(&entries), 0, "auto stays in use");
    }
}

/// A HAT that cannot be read can be an RGB Dual: the RGB Dual entries stay
/// with no found mark, and every other board is disabled with the text of
/// the refusal.
#[test]
fn an_unreadable_hat_keeps_only_the_rgb_dual() {
    use crate::video_output::{HAT_UNREADABLE, Hat};
    for model in [Model::Pi3, Model::Pi4, Model::Pi5] {
        let facts = pi_with_hat(model, Hat::Unreadable("hat/uuid: EIO".to_owned()));
        let entries = menu_entries(&facts, &VideoChoice::Auto, &[]);
        let boards = board_entries(&entries);
        assert_eq!(
            boards.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(),
            BOARD_LABELS,
            "no found mark"
        );
        for entry in &boards {
            let VideoChoice::Board { board, .. } = entry.choice else {
                unreachable!("filtered");
            };
            if board == Board::RgbDual {
                assert_eq!(entry.refused, None, "{entry:?}");
                assert_eq!(entry.restart, Some(RestartKind::Machine), "{entry:?}");
            } else {
                assert_eq!(entry.refused.as_deref(), Some(HAT_UNREADABLE), "{entry:?}");
                assert_eq!(entry.restart, None, "{entry:?}");
            }
        }
        assert_eq!(in_use(&entries), 0, "auto stays in use");
    }
}

#[test]
fn another_hat_or_none_keeps_every_board_with_no_found_mark() {
    use crate::video_output::Hat;
    for hat in [Hat::None, Hat::Other("abc".to_owned())] {
        let facts = pi_with_hat(Model::Pi4, hat);
        let entries = menu_entries(&facts, &VideoChoice::Auto, &[]);
        let boards = board_entries(&entries);
        assert_eq!(
            boards.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(),
            BOARD_LABELS
        );
        assert!(boards.iter().all(|e| e.refused.is_none()));
    }
}

/// No board is tested on any model yet, so "(found)" alone has no entry
/// to show it; its text is pinned here.
#[test]
fn the_found_marks_have_the_texts_of_the_spec() {
    assert_eq!(FOUND_MARK, " (found)");
    assert_eq!(FOUND_UNTESTED_MARK, " (found, untested)");
}
