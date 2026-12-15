use super::*;
use crate::video_output::board::{BOARDS, Board, MonitorAnswer};
use crate::video_output::facts::{Card, Model};
use crate::video_output::include::directive_lines;
use crate::video_output::refusal::{HAT_UNREADABLE, RGB_DUAL_2_FITTED, RGB_DUAL_FITTED};

fn connector(card: Option<&str>, name: &str) -> VideoChoice {
    VideoChoice::Connector {
        card: card.map(str::to_owned),
        name: name.to_owned(),
    }
}

/// The facts of each model, with the cards that a boot of it shows.
fn facts(model: Model) -> MachineFacts {
    let cards = match model {
        Model::Pc => vec![Card::new("card0", &["VGA-1", "HDMI-A-1"])],
        Model::Pi3 => vec![Card::new("card0", &["HDMI-A-1", "Composite-1"])],
        Model::Pi4 => vec![Card::new("card1", &["HDMI-A-1", "HDMI-A-2"])],
        Model::Pi5 => vec![
            Card::new("card1", &["HDMI-A-1", "HDMI-A-2"]),
            Card::new("card2", &["Composite-1"]),
        ],
        Model::OtherArm => vec![Card::new("card0", &["Virtual-1"])],
    };
    MachineFacts::new(model, cards)
}

fn two_cards() -> MachineFacts {
    MachineFacts::new(
        Model::Pc,
        vec![
            Card::new("card0", &["HDMI-A-1"]),
            Card::new("card1", &["HDMI-A-1", "DP-1"]),
        ],
    )
}

#[test]
fn auto_is_valid_on_every_model_and_opens_the_rule() {
    for model in Model::ALL {
        for cards in [facts(model).cards, Vec::new()] {
            let facts = MachineFacts::new(model, cards);
            let applied = validate(&VideoChoice::Auto, &facts).expect("auto is valid");
            assert_eq!(applied.open, Open::Rule, "{model:?}");
            assert!(applied.notices.is_empty(), "{model:?}");
            assert_eq!(applied.include.is_some(), model.is_pi(), "{model:?}");
        }
    }
}

#[test]
fn auto_drives_no_pin_on_any_model() {
    for model in Model::ALL {
        for hat in every_hat() {
            let facts = MachineFacts {
                hat: hat.clone(),
                ..facts(model)
            };
            let applied = validate(&VideoChoice::Auto, &facts).expect("auto is valid");
            let Some(forms) = applied.include else {
                continue;
            };
            let lines = std::iter::once(directive_lines(&forms.text)).chain(forms.accepted);
            for line in lines.flatten() {
                assert!(
                    DIRECTIVES_OF_THIS_VERSION.contains(&line.as_str()),
                    "{model:?} {hat:?}: {line}"
                );
            }
        }
    }
}

/// One value of each kind of [`Hat`].
fn every_hat() -> [Hat; 5] {
    [
        Hat::None,
        Hat::Other("abc".to_owned()),
        Hat::RgbDual,
        Hat::RgbDual2,
        Hat::Unreadable("/proc/device-tree/hat/product: Input/output error".to_owned()),
    ]
}

/// Every directive line that the include of a choice that is not a board
/// may hold: the composite lines of a Pi 4 as the spec gives them. No line
/// drives a GPIO pin.
const DIRECTIVES_OF_THIS_VERSION: [&str; 2] = ["enable_tvout=1", "dtparam=composite"];

#[test]
fn only_a_board_choice_drives_a_pin() {
    for model in Model::ALL {
        let facts = facts(model);
        for value in allowed(&facts) {
            let choice = VideoChoice::parse(&value).expect("an allowed value parses");
            if matches!(choice, VideoChoice::Board { .. }) {
                continue;
            }
            let applied = validate(&choice, &facts).expect("an allowed value is valid");
            let Some(forms) = applied.include else {
                continue;
            };
            let lines = std::iter::once(directive_lines(&forms.text)).chain(forms.accepted);
            for line in lines.flatten() {
                assert!(
                    DIRECTIVES_OF_THIS_VERSION.contains(&line.as_str()),
                    "{model:?} {value}: {line}"
                );
            }
        }
    }
}

#[test]
fn the_include_holds_no_text_of_the_user() {
    let mut pi4 = facts(Model::Pi4);
    pi4.cards.push(Card::new("card0", &[]));
    let applied = validate(&connector(Some("card0"), "Composite-1"), &pi4).expect("valid");
    let text = applied.include.expect("a Pi has an include").text;
    assert!(text.contains("# output = \"Composite-1\"\n"), "{text}");
    assert!(!text.contains("card0"), "{text}");
}

#[test]
fn a_line_end_in_a_refused_value_stays_in_one_line() {
    let refusal = validate(&connector(None, "HDMI\nA-1"), &facts(Model::Pc)).expect_err("refused");
    let text = refusal.to_string();
    assert!(!text.contains('\n'), "{text}");
    assert!(text.starts_with("output = \"HDMI\\nA-1\" is not"), "{text}");
}

#[test]
fn the_allowed_values_follow_the_menu_order() {
    assert_eq!(allowed(&facts(Model::Pc)), ["auto", "VGA-1", "HDMI-A-1"]);
    assert_eq!(
        allowed(&facts(Model::Pi3)),
        [
            "auto",
            "HDMI-A-1",
            "Composite-1",
            "vga666",
            "pi2scart",
            "rgb-pi",
            "rgb-dual"
        ]
    );
    for model in [Model::Pi4, Model::Pi5] {
        assert_eq!(
            allowed(&facts(model)),
            [
                "auto",
                "HDMI-A-1",
                "HDMI-A-2",
                "Composite-1",
                "vga666",
                "pi2scart",
                "rgb-pi",
                "rgb-dual"
            ]
        );
    }
    assert_eq!(allowed(&facts(Model::OtherArm)), ["auto", "Virtual-1"]);
    assert_eq!(
        allowed(&two_cards()),
        ["auto", "card0/HDMI-A-1", "card1/HDMI-A-1", "DP-1"]
    );
}

#[test]
fn every_name_of_a_pi_is_valid_also_in_the_other_state() {
    for model in Model::PI {
        let facts = facts(model);
        for name in model.pi_connectors() {
            let applied = validate(&connector(None, name), &facts).expect(name);
            let Open::Named { connector, .. } = applied.open else {
                panic!("{model:?} {name}: {:?}", applied.open);
            };
            assert_eq!(connector, *name);
        }
    }
    let pi4 = facts(Model::Pi4);
    let applied = validate(&connector(None, "Composite-1"), &pi4).expect("composite");
    assert_eq!(
        applied.open,
        Open::Named {
            card: None,
            connector: "Composite-1".to_owned()
        },
        "no card shows composite in the HDMI state"
    );
}

#[test]
fn a_name_that_a_pi_does_not_have_is_not_an_output() {
    let refusal = validate(&connector(None, "vga66"), &facts(Model::Pi3)).expect_err("no output");
    assert_eq!(refusal.reason, Reason::NotAnOutput);
    assert_eq!(
        refusal.to_string(),
        "output = \"vga66\" is not an output of this machine. Allowed: auto, HDMI-A-1, Composite-1, vga666, pi2scart, rgb-pi, rgb-dual."
    );
    let refusal =
        validate(&connector(None, "HDMI-A-2"), &facts(Model::Pi3)).expect_err("a Pi 3 has one");
    assert_eq!(refusal.reason, Reason::NotAnOutput);
}

#[test]
fn a_connector_that_is_not_on_this_pc_is_refused_with_the_names_that_exist() {
    let refusal = validate(&connector(None, "DP-2"), &facts(Model::Pc)).expect_err("no DP-2");
    assert_eq!(
        refusal.to_string(),
        "output = \"DP-2\" is not a connector of this machine. Allowed: auto, VGA-1, HDMI-A-1."
    );
}

#[test]
fn the_dpi_connector_is_never_a_value() {
    let mut pc = facts(Model::Pc);
    pc.cards[0].connectors.push("DPI-1".to_owned());
    let mut arm = facts(Model::OtherArm);
    arm.cards[0].connectors.push("DPI-1".to_owned());
    for facts in [
        facts(Model::Pi3),
        facts(Model::Pi4),
        facts(Model::Pi5),
        pc,
        arm,
    ] {
        for value in ["DPI-1", "dpi-1", " DPI-1", "card0/DPI-1", "card0/dpi-1"] {
            let choice = VideoChoice::parse(value).expect("parses as a connector");
            let refusal = validate(&choice, &facts).expect_err(value);
            assert_eq!(refusal.reason, Reason::DpiConnector, "{value}");
        }
        assert!(!allowed(&facts).iter().any(|v| v.contains("DPI")));
    }
    assert_eq!(
        validate(&connector(None, "DPI-1"), &facts(Model::Pi4))
            .expect_err("DPI")
            .to_string(),
        "output = \"DPI-1\" is the connector of an RGB board. Name the board: vga666, pi2scart, rgb-pi or rgb-dual."
    );
}

#[test]
fn a_bare_name_on_one_card_opens_that_card_with_no_notice() {
    let applied = validate(&connector(None, "DP-1"), &two_cards()).expect("DP-1");
    assert_eq!(
        applied.open,
        Open::Named {
            card: Some("card1".to_owned()),
            connector: "DP-1".to_owned()
        }
    );
    assert!(applied.notices.is_empty());
}

#[test]
fn a_bare_name_on_two_cards_takes_the_first_with_a_notice() {
    let applied = validate(&connector(None, "HDMI-A-1"), &two_cards()).expect("HDMI-A-1");
    assert_eq!(
        applied.open,
        Open::Named {
            card: Some("card0".to_owned()),
            connector: "HDMI-A-1".to_owned()
        }
    );
    assert_eq!(
        applied.notices,
        [Notice {
            kind: NoticeKind::Info,
            text: "HDMI-A-1 is on card0 and card1. NEPTRON uses card0. Write output = \"card1/HDMI-A-1\" to use the other one.".to_owned()
        }]
    );
}

#[test]
fn a_bare_name_on_three_cards_lists_them_all() {
    let facts = MachineFacts::new(
        Model::Pc,
        vec![
            Card::new("card2", &["HDMI-A-1"]),
            Card::new("card0", &["HDMI-A-1"]),
            Card::new("card1", &["HDMI-A-1"]),
        ],
    );
    let applied = validate(&connector(None, "HDMI-A-1"), &facts).expect("HDMI-A-1");
    assert_eq!(
        applied.notices[0].text,
        "HDMI-A-1 is on card2, card0 and card1. NEPTRON uses card2. Write output = \"card0/HDMI-A-1\" to use another one."
    );
}

#[test]
fn a_prefix_that_names_the_second_card_opens_it_with_no_notice() {
    let applied = validate(&connector(Some("card1"), "HDMI-A-1"), &two_cards()).expect("card1");
    assert_eq!(
        applied.open,
        Open::Named {
            card: Some("card1".to_owned()),
            connector: "HDMI-A-1".to_owned()
        }
    );
    assert!(applied.notices.is_empty());
}

#[test]
fn a_prefix_that_names_no_card_or_a_card_without_the_name_is_not_a_connector() {
    for (card, name) in [("card2", "HDMI-A-1"), ("card0", "DP-1")] {
        let refusal =
            validate(&connector(Some(card), name), &two_cards()).expect_err("not a connector");
        assert_eq!(refusal.reason, Reason::NotAConnector, "{card}/{name}");
    }
    assert_eq!(
        validate(&connector(Some("card2"), "HDMI-A-1"), &two_cards())
            .expect_err("no card2")
            .to_string(),
        "output = \"card2/HDMI-A-1\" is not a connector of this machine. Allowed: auto, card0/HDMI-A-1, card1/HDMI-A-1, DP-1."
    );
}

#[test]
fn a_prefix_on_a_pi_must_name_a_card_of_the_machine() {
    let pi4 = facts(Model::Pi4);
    let applied = validate(&connector(Some("card1"), "HDMI-A-1"), &pi4).expect("card1");
    assert_eq!(
        applied.open,
        Open::Named {
            card: Some("card1".to_owned()),
            connector: "HDMI-A-1".to_owned()
        }
    );
    let applied = validate(&connector(Some("card1"), "Composite-1"), &pi4)
        .expect("the other state is on no card");
    assert_eq!(
        applied.open,
        Open::Named {
            card: None,
            connector: "Composite-1".to_owned()
        },
        "the run looks the name up when it opens"
    );
    let refusal =
        validate(&connector(Some("card0"), "HDMI-A-1"), &pi4).expect_err("no card0 on this Pi");
    assert_eq!(refusal.reason, Reason::NotAConnector);
    let pi5 = facts(Model::Pi5);
    let refusal = validate(&connector(Some("card1"), "Composite-1"), &pi5)
        .expect_err("composite is on card2");
    assert_eq!(refusal.reason, Reason::NotAConnector);
}

#[test]
fn a_machine_with_no_card_takes_only_auto_and_the_names_of_a_pi() {
    let pc = MachineFacts::new(Model::Pc, Vec::new());
    assert_eq!(allowed(&pc), ["auto"]);
    let refusal = validate(&connector(None, "HDMI-A-1"), &pc).expect_err("no card");
    assert_eq!(refusal.reason, Reason::NotAConnector);
    let pi = MachineFacts::new(Model::Pi4, Vec::new());
    let applied = validate(&connector(None, "HDMI-A-1"), &pi).expect("a name of the model");
    assert!(matches!(applied.open, Open::Named { card: None, .. }));
    let refusal = validate(&connector(Some("card1"), "HDMI-A-1"), &pi).expect_err("no card");
    assert_eq!(refusal.reason, Reason::NotAConnector);
}

#[test]
fn the_restart_follows_the_include_of_the_machine() {
    let mut pi4 = facts(Model::Pi4);
    let auto = validate(&VideoChoice::Auto, &pi4).expect("auto");
    let hdmi = validate(&connector(None, "HDMI-A-2"), &pi4).expect("hdmi");
    let composite = validate(&connector(None, "Composite-1"), &pi4).expect("composite");
    assert_eq!(restart_kind(&auto, &pi4), RestartKind::App);
    assert_eq!(restart_kind(&hdmi, &pi4), RestartKind::App);
    assert_eq!(restart_kind(&composite, &pi4), RestartKind::Machine);
    pi4.include = "enable_tvout=1\ndtparam=composite\n".to_owned();
    assert_eq!(restart_kind(&auto, &pi4), RestartKind::App);
    assert_eq!(restart_kind(&hdmi, &pi4), RestartKind::Machine);
    assert_eq!(restart_kind(&composite, &pi4), RestartKind::App);
    for model in [Model::Pi3, Model::Pi5] {
        let mut facts = facts(model);
        for name in ["HDMI-A-1", "Composite-1"] {
            let applied = validate(&connector(None, name), &facts).expect(name);
            assert_eq!(
                restart_kind(&applied, &facts),
                RestartKind::App,
                "{model:?} {name}"
            );
        }
        // A board include left from another model goes back to empty.
        facts.include = "dtparam=composite=off\ndtoverlay=vc4-kms-dpi-generic\n".to_owned();
        let auto = validate(&VideoChoice::Auto, &facts).expect("auto");
        assert_eq!(
            restart_kind(&auto, &facts),
            RestartKind::Machine,
            "{model:?}"
        );
    }
}

#[test]
fn a_machine_with_no_include_always_restarts_neptron_alone() {
    for model in [Model::Pc, Model::OtherArm] {
        let mut facts = facts(model);
        facts.include = "dtoverlay=anything\n".to_owned();
        let auto = validate(&VideoChoice::Auto, &facts).expect("auto");
        assert_eq!(restart_kind(&auto, &facts), RestartKind::App);
    }
}

#[test]
fn a_comment_in_the_include_needs_no_restart() {
    let mut pi4 = facts(Model::Pi4);
    let composite = validate(&connector(None, "Composite-1"), &pi4).expect("composite");
    pi4.include = "# by hand\nenable_tvout=1\n\n# more\ndtparam=composite\n".to_owned();
    assert_eq!(restart_kind(&composite, &pi4), RestartKind::App);
}

fn board(board: Board, monitor: Option<MonitorAnswer>) -> VideoChoice {
    VideoChoice::Board { board, monitor }
}

#[test]
fn each_board_with_each_answer_it_takes_is_valid_on_each_pi() {
    for preset in &BOARDS {
        for answer in preset.answers {
            for model in Model::PI {
                let what = format!("{:?} {answer:?} {model:?}", preset.board);
                let applied = validate(&board(preset.board, Some(*answer)), &facts(model))
                    .unwrap_or_else(|r| panic!("{what}: {r}"));
                assert_eq!(applied.open, Open::Dpi, "{what}");
                assert_eq!(applied.monitor, Some(*answer), "{what}");
                assert_eq!(
                    applied.default_preset(),
                    Some(answer.default_preset()),
                    "{what}"
                );
                assert_eq!(
                    applied.interlace,
                    matches!(model, Model::Pi3 | Model::Pi4),
                    "{what}"
                );
                let lines = directive_lines(&applied.include.expect("a Pi").text);
                assert_eq!(
                    lines.first().map(String::as_str),
                    Some("dtparam=composite=off")
                );
                let texts: Vec<&str> = applied.notices.iter().map(|n| n.text.as_str()).collect();
                let mut want = Vec::new();
                // These facts have no HAT, so the RGB Dual is not found.
                if preset.board == Board::RgbDual {
                    want.push(RGB_DUAL_NOT_FOUND_NOTICE.to_owned());
                }
                want.push(untested_notice(preset.board));
                if model == Model::Pi5 && preset.board.preset().twelve_bit_models.contains(&model) {
                    want.push(TWELVE_BIT_NOTICE.to_owned());
                }
                assert_eq!(texts, want, "{what}");
                assert!(
                    applied
                        .notices
                        .iter()
                        .all(|n| n.kind == NoticeKind::Info || n.text == RGB_DUAL_NOT_FOUND_NOTICE),
                    "{what}"
                );
            }
        }
    }
}

#[test]
fn the_notices_of_a_board_have_the_texts_of_the_spec() {
    assert_eq!(
        untested_notice(Board::Vga666),
        "VGA666 is untested on this Pi. No picture? Hold Select and Start while the Pi starts."
    );
    let pi5 = validate(&board(Board::Pi2Scart, None), &facts(Model::Pi5)).expect("valid");
    assert!(
        pi5.notices
            .iter()
            .any(|n| n.text == "On a Pi 5, this RGB board shows fewer colours (12-bit).")
    );
    let rgb_pi = validate(&board(Board::RgbPi, None), &facts(Model::Pi5)).expect("valid");
    assert!(!rgb_pi.notices.iter().any(|n| n.text == TWELVE_BIT_NOTICE));
}

#[test]
fn the_development_image_turns_the_serial_console_off_with_a_notice() {
    let mut dev = facts(Model::Pi4);
    dev.dev_variant = true;
    let applied = validate(&board(Board::Vga666, Some(MonitorAnswer::Khz31)), &dev).expect("valid");
    assert!(
        applied
            .notices
            .iter()
            .any(|n| n.text == "The serial console is off while an RGB board is in use. Use SSH.")
    );
    let lines = directive_lines(&applied.include.expect("a Pi").text);
    assert!(lines.contains(&"enable_uart=0".to_owned()));
    let auto = validate(&VideoChoice::Auto, &dev).expect("valid");
    assert!(auto.notices.is_empty());
    assert!(directive_lines(&auto.include.expect("a Pi").text).is_empty());
}

#[test]
fn a_scart_board_with_no_monitor_line_takes_15_khz() {
    for b in [Board::Pi2Scart, Board::RgbPi] {
        let applied = validate(&board(b, None), &facts(Model::Pi3)).expect("valid");
        assert_eq!(applied.monitor, Some(MonitorAnswer::Khz15), "{b:?}");
        assert_eq!(
            applied.choice,
            board(b, Some(MonitorAnswer::Khz15)),
            "{b:?}"
        );
    }
}

#[test]
fn a_board_that_asks_for_its_monitor_is_refused_with_no_answer() {
    let refusal = validate(&board(Board::Vga666, None), &facts(Model::Pi4)).expect_err("refused");
    assert_eq!(
        refusal.to_string(),
        "output = \"vga666\" needs a monitor line. Allowed: 15khz, 15-31khz, 31khz."
    );
    let refusal = validate(&board(Board::RgbDual, None), &facts(Model::Pi4)).expect_err("refused");
    assert_eq!(
        refusal.to_string(),
        "output = \"rgb-dual\" needs a monitor line. Allowed: 15khz, 31khz."
    );
}

#[test]
fn an_answer_that_the_board_does_not_take_is_refused() {
    let pi = facts(Model::Pi3);
    let refusal = validate(&board(Board::RgbDual, Some(MonitorAnswer::Khz15And31)), &pi)
        .expect_err("refused");
    assert_eq!(refusal.key, "monitor");
    assert_eq!(
        refusal.to_string(),
        "monitor = \"15-31khz\" is not allowed with output = \"rgb-dual\". Allowed: 15khz, 31khz."
    );
    for b in [Board::Pi2Scart, Board::RgbPi] {
        for answer in [MonitorAnswer::Khz15And31, MonitorAnswer::Khz31] {
            let refusal = validate(&board(b, Some(answer)), &pi).expect_err("refused");
            assert_eq!(
                refusal.to_string(),
                format!(
                    "monitor = \"{}\" is not allowed with output = \"{}\". Allowed: 15khz, or no monitor line.",
                    answer.value(),
                    b.preset().value
                )
            );
        }
    }
}

#[test]
fn a_board_needs_a_raspberry_pi_3_4_or_5() {
    for b in Board::ALL {
        let refusal = validate(&board(b, Some(MonitorAnswer::Khz15)), &facts(Model::Pc))
            .expect_err("refused");
        assert_eq!(
            refusal.to_string(),
            format!(
                "output = \"{}\" needs a Raspberry Pi 3, 4 or 5. Allowed here: auto, VGA-1, HDMI-A-1.",
                b.preset().value
            )
        );
        let refusal = validate(
            &board(b, Some(MonitorAnswer::Khz15)),
            &facts(Model::OtherArm),
        )
        .expect_err("refused");
        assert_eq!(refusal.reason, Reason::NeedsPi, "{b:?}");
        assert_eq!(refusal.allowed, ["auto", "Virtual-1"], "{b:?}");
    }
}

#[test]
fn the_custom_layout_is_not_in_this_release() {
    let refusal = validate(&VideoChoice::Custom, &facts(Model::Pi3)).expect_err("refused");
    assert_eq!(
        refusal.to_string(),
        "output = \"custom\" is not in this release. Allowed: auto, HDMI-A-1, Composite-1, vga666, pi2scart, rgb-pi, rgb-dual."
    );
    for model in Model::ALL {
        let refusal = validate(&VideoChoice::Custom, &facts(model)).expect_err("refused");
        assert_eq!(refusal.reason, Reason::NotInRelease, "{model:?}");
    }
}

#[test]
fn a_change_to_or_from_a_board_restarts_the_machine() {
    let vga = board(Board::Vga666, Some(MonitorAnswer::Khz15));
    for model in Model::PI {
        let mut facts = facts(model);
        let applied = validate(&vga, &facts).expect("valid");
        assert_eq!(restart_kind(&applied, &facts), RestartKind::Machine);
        facts.include = applied.include.clone().expect("a Pi").text;
        assert_eq!(restart_kind(&applied, &facts), RestartKind::App);
        let other =
            validate(&board(Board::Vga666, Some(MonitorAnswer::Khz31)), &facts).expect("valid");
        assert_eq!(restart_kind(&other, &facts), RestartKind::Machine);
        let auto = validate(&VideoChoice::Auto, &facts).expect("valid");
        assert_eq!(restart_kind(&auto, &facts), RestartKind::Machine);
    }
}

#[test]
fn a_choice_that_is_not_a_board_has_no_monitor_and_no_interlace_limit() {
    for model in Model::ALL {
        let applied = validate(&VideoChoice::Auto, &facts(model)).expect("valid");
        assert_eq!(applied.monitor, None);
        assert_eq!(applied.default_preset(), None);
        assert!(applied.interlace);
    }
}

/// Every board with each monitor answer it takes.
fn every_board_choice() -> Vec<VideoChoice> {
    BOARDS
        .iter()
        .flat_map(|preset| {
            preset
                .answers
                .iter()
                .map(|answer| board(preset.board, Some(*answer)))
        })
        .collect()
}

fn with_hat(model: Model, hat: Hat) -> MachineFacts {
    MachineFacts {
        hat,
        ..facts(model)
    }
}

#[test]
fn the_hat_decides_which_boards_are_allowed_on_every_pi() {
    for model in Model::PI {
        for hat in every_hat() {
            let facts = with_hat(model, hat.clone());
            for choice in every_board_choice() {
                let VideoChoice::Board { board: b, .. } = choice else {
                    unreachable!("a board");
                };
                let result = validate(&choice, &facts);
                let expected = match (&hat, b) {
                    (Hat::RgbDual2, _) => Some(RGB_DUAL_2_FITTED),
                    (Hat::RgbDual, Board::RgbDual) => None,
                    (Hat::RgbDual, _) => Some(RGB_DUAL_FITTED),
                    (Hat::Unreadable(_), Board::RgbDual) => None,
                    (Hat::Unreadable(_), _) => Some(HAT_UNREADABLE),
                    (Hat::None | Hat::Other(_), _) => None,
                };
                match expected {
                    Some(text) => {
                        let refusal = result.expect_err("refused");
                        assert_eq!(refusal.to_string(), text, "{model:?} {hat:?} {b:?}");
                        assert_eq!(refusal.key, OUTPUT_KEY);
                        assert!(refusal.allowed.is_empty());
                    }
                    None => {
                        let applied = result.expect("allowed");
                        assert_eq!(applied.open, Open::Dpi, "{model:?} {hat:?} {b:?}");
                    }
                }
            }
        }
    }
    assert_eq!(
        RGB_DUAL_FITTED,
        "This Pi has a Recalbox RGB Dual. Choose RGB-Dual."
    );
    assert_eq!(
        RGB_DUAL_2_FITTED,
        "This Pi has a Recalbox RGB Dual 2. NEPTRON does not support it yet."
    );
    assert_eq!(
        HAT_UNREADABLE,
        "NEPTRON cannot read which board is fitted. Only RGB-Dual is allowed."
    );
}

#[test]
fn the_rgb_dual_with_a_hat_that_cannot_be_read_gives_no_not_found_warning() {
    let pi = with_hat(
        Model::Pi4,
        Hat::Unreadable("/proc/device-tree/hat/uuid: Input/output error".to_owned()),
    );
    let dual = validate(&board(Board::RgbDual, Some(MonitorAnswer::Khz15)), &pi).expect("dual");
    assert!(
        !notice_texts(&dual)
            .iter()
            .any(|(_, t)| *t == RGB_DUAL_NOT_FOUND_NOTICE),
        "{:?}",
        notice_texts(&dual)
    );
}

#[test]
fn a_board_on_a_machine_that_is_not_a_pi_is_refused_as_before_whatever_the_hat() {
    for model in [Model::Pc, Model::OtherArm] {
        for hat in [Hat::RgbDual, Hat::RgbDual2] {
            let refusal = validate(
                &board(Board::RgbDual, Some(MonitorAnswer::Khz15)),
                &with_hat(model, hat),
            )
            .expect_err("refused");
            assert_eq!(refusal.reason, Reason::NeedsPi);
        }
    }
}

fn notice_texts(applied: &Applied) -> Vec<(NoticeKind, &str)> {
    applied
        .notices
        .iter()
        .map(|n| (n.kind, n.text.as_str()))
        .collect()
}

#[test]
fn an_rgb_dual_found_with_another_output_says_so() {
    let pi = with_hat(Model::Pi4, Hat::RgbDual);
    let found = (NoticeKind::Info, RGB_DUAL_FOUND_NOTICE);
    let auto = validate(&VideoChoice::Auto, &pi).expect("auto");
    assert_eq!(notice_texts(&auto), [found]);
    let hdmi = validate(&connector(None, "HDMI-A-1"), &pi).expect("HDMI");
    assert_eq!(notice_texts(&hdmi), [found]);
    let dual = validate(&board(Board::RgbDual, Some(MonitorAnswer::Khz15)), &pi).expect("dual");
    assert!(
        !notice_texts(&dual).contains(&found),
        "{:?}",
        notice_texts(&dual)
    );
    assert!(
        !notice_texts(&dual)
            .iter()
            .any(|(_, t)| *t == RGB_DUAL_NOT_FOUND_NOTICE),
        "found"
    );
    assert_eq!(
        RGB_DUAL_FOUND_NOTICE,
        "This Pi has a Recalbox RGB Dual. To use it, choose RGB-Dual in Video output."
    );
}

/// Only a Pi lists the boards, so only a Pi gets the found notice: a Zero
/// 2 W or another ARM board with an RGB Dual has no entry to choose.
#[test]
fn an_rgb_dual_found_off_a_pi_gives_no_notice() {
    for model in [Model::OtherArm, Model::Pc] {
        let facts = with_hat(model, Hat::RgbDual);
        let auto = validate(&VideoChoice::Auto, &facts).expect("auto");
        assert!(
            !notice_texts(&auto).contains(&(NoticeKind::Info, RGB_DUAL_FOUND_NOTICE)),
            "{model:?}: {:?}",
            notice_texts(&auto)
        );
    }
}

#[test]
fn the_rgb_dual_with_no_rgb_dual_found_warns_first() {
    for hat in [Hat::None, Hat::Other("abc".to_owned())] {
        let pi = with_hat(Model::Pi3, hat);
        let dual = validate(&board(Board::RgbDual, Some(MonitorAnswer::Khz31)), &pi).expect("dual");
        assert_eq!(
            notice_texts(&dual).first(),
            Some(&(NoticeKind::Warning, RGB_DUAL_NOT_FOUND_NOTICE))
        );
    }
    assert_eq!(
        RGB_DUAL_NOT_FOUND_NOTICE,
        "NEPTRON did not find an RGB Dual. It uses RGB-Dual as you chose."
    );
}

#[test]
fn auto_with_an_rgb_dual_2_says_that_nothing_drives_it() {
    for model in Model::PI {
        let auto = applied_auto(&with_hat(model, Hat::RgbDual2));
        assert_eq!(notice_texts(&auto), [(NoticeKind::Info, RGB_DUAL_2_NOTICE)]);
        assert!(
            auto.include
                .as_ref()
                .is_some_and(|f| directive_lines(&f.text).is_empty()),
            "auto drives no pin"
        );
    }
    assert!(
        applied_auto(&with_hat(Model::Pi4, Hat::None))
            .notices
            .is_empty()
    );
    assert_eq!(
        RGB_DUAL_2_NOTICE,
        "This Pi has a Recalbox RGB Dual 2. NEPTRON does not support it yet."
    );
}
