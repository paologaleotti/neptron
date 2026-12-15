use super::*;
use crate::video_output::board::{Board, MonitorAnswer};
use crate::video_output::facts::{Card, Model};
use crate::video_output::hat::Hat;
use crate::video_output::include::directive_lines;
use crate::video_output::refusal::{HAT_UNREADABLE, RGB_DUAL_2_FITTED, RGB_DUAL_FITTED};
use crate::video_output::validate::{Open, RGB_DUAL_2_NOTICE, RGB_DUAL_FOUND_NOTICE};

fn pc() -> MachineFacts {
    MachineFacts::new(Model::Pc, vec![Card::new("card0", &["VGA-1", "HDMI-A-1"])])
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

fn pi3() -> MachineFacts {
    MachineFacts::new(
        Model::Pi3,
        vec![Card::new("card0", &["HDMI-A-1", "Composite-1"])],
    )
}

fn file(text: &str) -> FileRead {
    FileRead::Read(text.as_bytes().to_vec())
}

/// The start choice of `text` on `facts`.
fn choice_of(text: &str, facts: &MachineFacts) -> StartChoice {
    choose(&file(text), facts)
}

/// Asserts that `text` gives `auto` with the one Warning `notice`.
fn assert_auto(text: &str, facts: &MachineFacts, notice: &str) {
    let start = choice_of(text, facts);
    assert_eq!(start.applied.choice, VideoChoice::Auto, "{text}");
    assert_eq!(start.applied.open, Open::Rule, "{text}");
    assert_eq!(
        start.notices,
        [Notice {
            kind: NoticeKind::Warning,
            text: notice.to_owned()
        }],
        "{text}"
    );
}

#[test]
fn a_file_that_does_not_parse_gives_auto_with_its_line() {
    let start = choice_of("# one\n[video]\noutput \"auto\"\n", &pc());
    assert_eq!(start.applied.choice, VideoChoice::Auto);
    assert_eq!(start.notices.len(), 1);
    let text = &start.notices[0].text;
    assert!(
        text.starts_with("neptron.toml does not parse (line 3: "),
        "{text}"
    );
    assert!(text.ends_with("). The video output is auto."), "{text}");
    assert_eq!(start.notices[0].kind, NoticeKind::Warning);
}

#[test]
fn the_parse_notice_has_the_form_of_the_spec() {
    let error = SectionError::Unparseable {
        line: Some(7),
        message: "expected \"=\"".to_owned(),
    };
    assert_eq!(
        error.to_string(),
        "neptron.toml does not parse (line 7: expected \"=\"). The video output is auto."
    );
}

#[test]
fn an_unknown_key_in_the_section_gives_auto() {
    assert_auto(
        "[video]\noutput = \"auto\"\n\nmonitr = \"15khz\"\n",
        &pc(),
        "neptron.toml, line 4: [video] monitr is not a key. Allowed: output, monitor, custom, interlace. The video output is auto.",
    );
}

#[test]
fn a_key_is_not_a_closed_list_and_keeps_its_case() {
    assert_auto(
        "[video]\nOutput = \"auto\"\n",
        &pc(),
        "neptron.toml, line 2: [video] Output is not a key. Allowed: output, monitor, custom, interlace. The video output is auto.",
    );
}

#[test]
fn a_value_that_is_not_text_gives_auto() {
    assert_auto(
        "\n[video]\noutput = 1\n",
        &pc(),
        "neptron.toml, line 3: [video] output must be text in quotes, such as \"auto\". The video output is auto.",
    );
    assert_auto(
        "[video]\noutput = \"auto\"\nmonitor = 15\n",
        &pc(),
        "neptron.toml, line 3: [video] monitor must be text in quotes, such as \"15khz\". The video output is auto.",
    );
}

#[test]
fn an_unknown_value_on_a_pi_gives_auto_with_the_outputs_of_the_model() {
    assert_auto(
        "[video]\n\noutput = \"vga66\"\n",
        &pi3(),
        "neptron.toml, line 3: output = \"vga66\" is not an output of this machine. Allowed: auto, HDMI-A-1, Composite-1, vga666, pi2scart, rgb-pi, rgb-dual. The video output is auto.",
    );
}

#[test]
fn a_connector_that_is_not_on_this_pc_gives_auto() {
    assert_auto(
        "[video]\n\noutput = \"DP-2\"\n",
        &pc(),
        "neptron.toml, line 3: output = \"DP-2\" is not a connector of this machine. Allowed: auto, VGA-1, HDMI-A-1. The video output is auto.",
    );
}

#[test]
fn a_card_prefix_that_names_no_card_gives_auto() {
    assert_auto(
        "[video]\n\noutput = \"card2/HDMI-A-1\"\n",
        &two_cards(),
        "neptron.toml, line 3: output = \"card2/HDMI-A-1\" is not a connector of this machine. Allowed: auto, card0/HDMI-A-1, card1/HDMI-A-1, DP-1. The video output is auto.",
    );
}

#[test]
fn a_card_prefix_that_is_not_a_card_node_name_gives_auto() {
    assert_auto(
        "[video]\n\noutput = \"gpu1/HDMI-A-1\"\n",
        &two_cards(),
        "neptron.toml, line 3: output = \"gpu1/HDMI-A-1\": the part before \"/\" must be a card, such as card0. The video output is auto.",
    );
}

#[test]
fn the_dpi_connector_gives_auto() {
    assert_auto(
        "[video]\n\noutput = \"DPI-1\"\n",
        &pi3(),
        "neptron.toml, line 3: output = \"DPI-1\" is the connector of an RGB board. Name the board: vga666, pi2scart, rgb-pi or rgb-dual. The video output is auto.",
    );
}

#[test]
fn a_monitor_with_a_connector_or_auto_gives_auto() {
    assert_auto(
        "[video]\noutput = \"HDMI-A-1\"\nmonitor = \"31khz\"\n",
        &pc(),
        "neptron.toml, line 3: monitor = \"31khz\" is not allowed with output = \"HDMI-A-1\". monitor is only for an RGB board. The video output is auto.",
    );
    assert_auto(
        "[video]\nmonitor = \"15khz\"\n",
        &pc(),
        "neptron.toml, line 2: monitor = \"15khz\" is not allowed with output = \"auto\". monitor is only for an RGB board. The video output is auto.",
    );
}

#[test]
fn a_line_end_in_a_value_or_a_key_stays_in_one_notice_line() {
    assert_auto(
        "[video]\noutput = \"DP-2\\nX\"\n",
        &pc(),
        "neptron.toml, line 2: output = \"DP-2\\nX\" is not a connector of this machine. Allowed: auto, VGA-1, HDMI-A-1. The video output is auto.",
    );
    assert_auto(
        "[video]\nmonitor = \"15khz\\n\"\n",
        &pc(),
        "neptron.toml, line 2: monitor = \"15khz\\n\" is not allowed with output = \"auto\". monitor is only for an RGB board. The video output is auto.",
    );
    let start = choice_of("[video]\n\"bad\\nkey\" = \"x\"\n", &pc());
    assert_eq!(start.notices.len(), 1);
    assert!(!start.notices[0].text.contains('\n'), "{:?}", start.notices);
    assert!(
        start.notices[0].text.contains("bad\\nkey"),
        "{:?}",
        start.notices
    );
}

#[test]
fn an_error_of_the_output_comes_before_an_error_of_the_monitor() {
    assert_auto(
        "[video]\noutput = \"DP-2\"\nmonitor = \"31khz\"\n",
        &pc(),
        "neptron.toml, line 2: output = \"DP-2\" is not a connector of this machine. Allowed: auto, VGA-1, HDMI-A-1. The video output is auto.",
    );
}

#[test]
fn video_as_a_value_is_not_a_section() {
    assert_auto(
        "video = \"HDMI-A-1\"\n",
        &pc(),
        "neptron.toml, line 1: video must be a section, written [video]. The video output is auto.",
    );
}

#[test]
fn a_valid_connector_is_the_choice() {
    let start = choice_of("[video]\noutput = \"VGA-1\"\n", &pc());
    assert_eq!(
        start.applied.open,
        Open::Named {
            card: Some("card0".to_owned()),
            connector: "VGA-1".to_owned()
        }
    );
    assert!(start.notices.is_empty());
}

#[test]
fn the_notices_of_a_valid_choice_come_with_it() {
    let start = choice_of("[video]\noutput = \"HDMI-A-1\"\n", &two_cards());
    assert_eq!(start.notices.len(), 1);
    assert!(
        start.notices[0]
            .text
            .starts_with("HDMI-A-1 is on card0 and card1.")
    );
}

#[test]
fn auto_ignores_letter_case_and_a_connector_does_not() {
    let start = choice_of("[video]\noutput = \"AUTO\"\n", &pc());
    assert_eq!(start.applied.choice, VideoChoice::Auto);
    assert!(start.notices.is_empty());
    assert_auto(
        "[video]\noutput = \"vga-1\"\n",
        &pc(),
        "neptron.toml, line 2: output = \"vga-1\" is not a connector of this machine. Allowed: auto, VGA-1, HDMI-A-1. The video output is auto.",
    );
}

#[test]
fn no_section_and_no_output_mean_auto_with_no_notice() {
    for text in [
        "",
        "# only comments\n",
        "[display]\ntv = \"pal\"\n",
        "[video]\n",
        "[video]\n[video.custom]\nformat = \"rgb666\"\n",
    ] {
        let start = choice_of(text, &pc());
        assert_eq!(start.applied.choice, VideoChoice::Auto, "{text}");
        assert!(start.notices.is_empty(), "{text}: {:?}", start.notices);
    }
}

#[test]
fn the_custom_table_stays_with_another_output() {
    let start = choice_of(
        "[video]\noutput = \"HDMI-A-1\"\n\n[video.custom]\ncolour = \"x\"\n",
        &pc(),
    );
    assert!(matches!(start.applied.open, Open::Named { .. }));
    assert!(start.notices.is_empty());
}

#[test]
fn a_byte_order_mark_is_skipped() {
    let start = choice_of("\u{feff}[video]\noutput = \"HDMI-A-1\"\n", &pc());
    assert!(matches!(start.applied.open, Open::Named { .. }));
    assert_auto(
        "\u{feff}[video]\noutput = \"DP-2\"\n",
        &pc(),
        "neptron.toml, line 2: output = \"DP-2\" is not a connector of this machine. Allowed: auto, VGA-1, HDMI-A-1. The video output is auto.",
    );
}

#[test]
fn an_inline_or_dotted_section_is_read() {
    for text in [
        "video = { output = \"VGA-1\" }\n",
        "video.output = \"VGA-1\"\n",
    ] {
        let start = choice_of(text, &pc());
        assert!(matches!(start.applied.open, Open::Named { .. }), "{text}");
    }
}

#[test]
fn the_old_place_of_the_key_is_an_info_when_the_section_has_the_output() {
    let start = choice_of(
        "[display]\noutput = \"VGA-1\"\n\n[video]\noutput = \"HDMI-A-1\"\n",
        &pc(),
    );
    assert!(
        matches!(&start.applied.open, Open::Named { connector, .. } if connector == "HDMI-A-1")
    );
    assert_eq!(
        start.notices,
        [Notice {
            kind: NoticeKind::Info,
            text: "neptron.toml, line 2: [display] output is the old place of this key. [video] output is used.".to_owned()
        }]
    );
    let old_only = choice_of("[display]\noutput = \"VGA-1\"\n", &pc());
    assert!(
        old_only.notices.is_empty(),
        "no [video] output: the migration reads it"
    );
}

#[test]
fn a_file_that_cannot_be_read_gives_auto_with_no_notice() {
    for file in [
        FileRead::Missing,
        FileRead::Unreadable {
            message: "denied".to_owned(),
        },
        FileRead::TooLarge { bytes: 1 << 20 },
        FileRead::Read(vec![0xff, 0xfe, b'[']),
    ] {
        let start = choose(&file, &pc());
        assert_eq!(start.applied.choice, VideoChoice::Auto, "{file:?}");
        assert!(start.notices.is_empty(), "{file:?}");
    }
}

#[test]
fn every_error_on_a_pi_gives_an_include_with_no_overlay() {
    for text in [
        "[video\n",
        "[video]\noutput = \"vga666\"\n",
        "[video]\noutput = \"vga666\"\nmonitor = \"20khz\"\n",
        "[video]\noutput = \"rgb-dual\"\nmonitor = \"15-31khz\"\n",
        "[video]\noutput = \"custom\"\nmonitor = \"15khz\"\n",
        "[video]\noutput = \"DPI-1\"\n",
        "[video]\nbad = 1\n",
    ] {
        for model in Model::PI {
            let facts = MachineFacts::new(model, Vec::new());
            let start = choice_of(text, &facts);
            assert_eq!(start.applied.choice, VideoChoice::Auto);
            let forms = start.applied.include.expect("a Pi has an include");
            let lines = std::iter::once(directive_lines(&forms.text)).chain(forms.accepted);
            for line in lines.flatten() {
                assert!(
                    ["enable_tvout=1", "dtparam=composite"].contains(&line.as_str()),
                    "{model:?} {text}: {line}"
                );
            }
        }
    }
}

#[test]
fn the_section_keeps_the_lines_of_its_values() {
    let section =
        parse_section("# a\n[video]\n\nmonitor = \"15khz\"\noutput = \"auto\"\n").expect("parses");
    assert_eq!(
        section.output,
        Some(Located {
            value: "auto".to_owned(),
            line: 5
        })
    );
    assert_eq!(
        section.monitor,
        Some(Located {
            value: "15khz".to_owned(),
            line: 4
        })
    );
    assert_eq!(section.old_output, None);
}

#[test]
fn a_board_with_its_monitor_line_is_the_choice() {
    let start = choice_of(
        "[video]\noutput = \"VGA666\"\nmonitor = \"31KHZ\"\n",
        &pi3(),
    );
    assert_eq!(
        start.applied.choice,
        VideoChoice::Board {
            board: Board::Vga666,
            monitor: Some(MonitorAnswer::Khz31),
        }
    );
    assert_eq!(start.applied.open, Open::Dpi);
    assert_eq!(start.notices, start.applied.notices);
    let start = choice_of("[video]\noutput = \"pi2scart\"\n", &pi3());
    assert_eq!(start.applied.monitor, Some(MonitorAnswer::Khz15));
}

#[test]
fn a_board_error_gives_auto_with_the_texts_of_the_spec() {
    assert_auto(
        "[video]\n\noutput = \"vga666\"\n",
        &pi3(),
        "neptron.toml, line 3: output = \"vga666\" needs a monitor line. Allowed: 15khz, 15-31khz, 31khz. The video output is auto.",
    );
    assert_auto(
        "[video]\n\noutput = \"rgb-dual\"\n",
        &pi3(),
        "neptron.toml, line 3: output = \"rgb-dual\" needs a monitor line. Allowed: 15khz, 31khz. The video output is auto.",
    );
    assert_auto(
        "[video]\noutput = \"pi2scart\"\nmonitor = \"31khz\"\n",
        &pi3(),
        "neptron.toml, line 3: monitor = \"31khz\" is not allowed with output = \"pi2scart\". Allowed: 15khz, or no monitor line. The video output is auto.",
    );
    assert_auto(
        "[video]\noutput = \"rgb-dual\"\nmonitor = \"15-31khz\"\n",
        &pi3(),
        "neptron.toml, line 3: monitor = \"15-31khz\" is not allowed with output = \"rgb-dual\". Allowed: 15khz, 31khz. The video output is auto.",
    );
    assert_auto(
        "[video]\nmonitor = \"20khz\"\noutput = \"vga666\"\n",
        &pi3(),
        "neptron.toml, line 2: monitor = \"20khz\" is not allowed with output = \"vga666\". Allowed: 15khz, 15-31khz, 31khz. The video output is auto.",
    );
    assert_auto(
        "[video]\n\noutput = \"vga666\"\nmonitor = \"15khz\"\n",
        &pc(),
        "neptron.toml, line 3: output = \"vga666\" needs a Raspberry Pi 3, 4 or 5. Allowed here: auto, VGA-1, HDMI-A-1. The video output is auto.",
    );
}

#[test]
fn a_board_off_a_pi_names_the_pi_before_any_error_of_its_answer() {
    for monitor in ["20khz", "15-31khz"] {
        assert_auto(
            &format!("[video]\noutput = \"rgb-dual\"\nmonitor = \"{monitor}\"\n"),
            &pc(),
            "neptron.toml, line 2: output = \"rgb-dual\" needs a Raspberry Pi 3, 4 or 5. Allowed here: auto, VGA-1, HDMI-A-1. The video output is auto.",
        );
    }
}

#[test]
fn the_custom_layout_gives_auto_with_its_reason() {
    assert_auto(
        "[video]\n\noutput = \"custom\"\n[video.custom]\nformat = \"rgb666\"\n",
        &pi3(),
        "neptron.toml, line 3: output = \"custom\" is not in this release. Allowed: auto, HDMI-A-1, Composite-1, vga666, pi2scart, rgb-pi, rgb-dual. The video output is auto.",
    );
}

#[test]
fn interlace_false_takes_interlace_away_from_a_board_only() {
    let vga = "[video]\noutput = \"vga666\"\nmonitor = \"15khz\"\n";
    let on = choice_of(vga, &pi3());
    assert!(on.applied.interlace);
    let off = choice_of(&format!("{vga}interlace = false\n"), &pi3());
    assert!(!off.applied.interlace);
    assert_eq!(off.applied.choice, on.applied.choice);
    assert_eq!(off.notices, on.notices);
    let kept = choice_of(&format!("{vga}interlace = true\n"), &pi3());
    assert!(kept.applied.interlace);
    for text in [
        "[video]\noutput = \"HDMI-A-1\"\ninterlace = false\n",
        "[video]\ninterlace = false\n",
    ] {
        let start = choice_of(text, &pi3());
        assert!(start.applied.interlace, "{text}");
        assert!(start.notices.is_empty(), "{text}: {:?}", start.notices);
    }
}

#[test]
fn an_interlace_value_that_is_not_a_boolean_keeps_the_output_and_interlace_on() {
    let start = choice_of(
        "[video]\noutput = \"vga666\"\nmonitor = \"15khz\"\ninterlace = \"off\"\n",
        &pi3(),
    );
    assert_eq!(start.applied.open, Open::Dpi);
    assert!(start.applied.interlace);
    let warnings: Vec<&str> = start
        .notices
        .iter()
        .filter(|n| n.kind == NoticeKind::Warning)
        .map(|n| n.text.as_str())
        .collect();
    assert_eq!(
        warnings,
        [
            "neptron.toml, line 4: [video] interlace must be true or false, with no quotes. Interlace stays on."
        ]
    );
}

#[test]
fn a_board_on_a_pi_5_has_no_interlace_whatever_the_line_says() {
    let pi5 = MachineFacts::new(Model::Pi5, vec![Card::new("card1", &["HDMI-A-1"])]);
    let start = choice_of("[video]\noutput = \"rgb-pi\"\ninterlace = true\n", &pi5);
    assert!(!start.applied.interlace);
}

fn pi4_with(hat: Hat) -> MachineFacts {
    MachineFacts {
        hat,
        ..MachineFacts::new(Model::Pi4, vec![Card::new("card0", &["HDMI-A-1", "DPI-1"])])
    }
}

/// Every `auto` that an error of the file gives keeps the notices of the
/// HAT: a file that is missing, cannot be read, is too large, is not
/// UTF-8 or does not parse.
#[test]
fn auto_from_a_file_error_keeps_the_notices_of_the_hat() {
    for (hat, notice) in [
        (Hat::RgbDual2, RGB_DUAL_2_NOTICE),
        (Hat::RgbDual, RGB_DUAL_FOUND_NOTICE),
    ] {
        let facts = pi4_with(hat.clone());
        let hat_notice = Notice {
            kind: NoticeKind::Info,
            text: notice.to_owned(),
        };
        for file in [
            FileRead::Missing,
            FileRead::Unreadable {
                message: "denied".to_owned(),
            },
            FileRead::TooLarge { bytes: 1 << 20 },
            FileRead::Read(vec![0xff, 0xfe, b'[']),
        ] {
            let start = choose(&file, &facts);
            assert_eq!(start.applied.choice, VideoChoice::Auto, "{hat:?} {file:?}");
            assert_eq!(
                start.notices,
                std::slice::from_ref(&hat_notice),
                "{hat:?} {file:?}"
            );
        }
        let parse = choose(&file("[video\n"), &facts);
        assert_eq!(parse.notices.len(), 2, "{hat:?}: {:?}", parse.notices);
        assert_eq!(parse.notices[0].kind, NoticeKind::Warning);
        assert_eq!(parse.notices[1], hat_notice, "{hat:?}");
    }
}

/// `output = "vga666"` on line 2 for each row of the HAT table.
#[test]
fn a_board_line_takes_the_rule_of_each_hat() {
    let text = "[video]\noutput = \"vga666\"\nmonitor = \"15khz\"\n";
    let board = VideoChoice::Board {
        board: Board::Vga666,
        monitor: Some(MonitorAnswer::Khz15),
    };
    let info = |text: &str| Notice {
        kind: NoticeKind::Info,
        text: text.to_owned(),
    };
    for (hat, refusal, hat_notice) in [
        (Hat::None, None, None),
        (Hat::Other("abc".to_owned()), None, None),
        (
            Hat::RgbDual,
            Some(RGB_DUAL_FITTED),
            Some(info(RGB_DUAL_FOUND_NOTICE)),
        ),
        (
            Hat::RgbDual2,
            Some(RGB_DUAL_2_FITTED),
            Some(info(RGB_DUAL_2_NOTICE)),
        ),
        (
            Hat::Unreadable("/proc/device-tree/hat/product: Input/output error".to_owned()),
            Some(HAT_UNREADABLE),
            None,
        ),
    ] {
        let facts = pi4_with(hat.clone());
        let start = choice_of(text, &facts);
        let Some(reason) = refusal else {
            assert_eq!(start.applied.open, Open::Dpi, "{hat:?}");
            assert!(
                start.notices.iter().all(|n| n.kind == NoticeKind::Info),
                "{hat:?}: {:?}",
                start.notices
            );
            continue;
        };
        let refused = validate(&board, &facts).expect_err("refused");
        assert_eq!(refused.to_string(), reason, "{hat:?}");
        let mut want = vec![Notice {
            kind: NoticeKind::Warning,
            text: format!("neptron.toml, line 2: {reason} The video output is auto."),
        }];
        want.extend(hat_notice);
        assert_eq!(start.applied.choice, VideoChoice::Auto, "{hat:?}");
        assert_eq!(start.applied.open, Open::Rule, "{hat:?}");
        assert_eq!(start.notices, want, "{hat:?}");
    }
}
