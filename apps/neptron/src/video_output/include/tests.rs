use super::*;
use crate::video_output::board::{BOARDS, Board, MonitorAnswer};

fn connector(name: &str) -> VideoChoice {
    VideoChoice::Connector {
        card: None,
        name: name.to_owned(),
    }
}

/// The content of the boot file of 0.1 for composite on a Pi 4.
const COMPOSITE_0_1: &str = "enable_tvout=1\ndtparam=composite\n";

#[test]
fn only_directive_lines_count() {
    let text = "# a comment\n\n  enable_tvout=1  \r\n   # another\ndtparam=composite\n";
    assert_eq!(
        directive_lines(text),
        ["enable_tvout=1", "dtparam=composite"]
    );
    assert!(directive_lines("").is_empty());
    assert!(directive_lines("# only\n# comments\n").is_empty());
}

#[test]
fn a_machine_with_no_boot_include_has_no_forms() {
    for model in [Model::Pc, Model::OtherArm] {
        assert_eq!(forms(model, &VideoChoice::Auto, false), None);
        assert_eq!(forms(model, &connector("HDMI-A-1"), false), None);
    }
}

#[test]
fn the_pi4_composite_form_is_the_file_of_0_1() {
    let forms = forms(Model::Pi4, &connector("Composite-1"), false).expect("a Pi");
    assert_eq!(
        forms.text,
        "# Written by NEPTRON from [video] in neptron.toml at each change.\n\
         # Do not edit: NEPTRON writes it again at the next start.\n\
         # output = \"Composite-1\"\n\
         enable_tvout=1\n\
         dtparam=composite\n"
    );
    assert!(forms.accepts(COMPOSITE_0_1));
    assert!(forms.accepts(&forms.text));
    assert!(!forms.accepts(""));
}

#[test]
fn pi4_auto_accepts_the_empty_and_the_composite_form() {
    let forms = forms(Model::Pi4, &VideoChoice::Auto, false).expect("a Pi");
    assert!(directive_lines(&forms.text).is_empty());
    assert!(forms.accepts(""));
    assert!(forms.accepts(COMPOSITE_0_1));
    assert!(!forms.accepts("dtoverlay=vc4-kms-dpi-generic\n"));
}

#[test]
fn a_named_hdmi_port_of_a_pi4_needs_the_empty_form() {
    for name in ["HDMI-A-1", "HDMI-A-2"] {
        let forms = forms(Model::Pi4, &connector(name), false).expect("a Pi");
        assert!(forms.accepts(""));
        assert!(!forms.accepts(COMPOSITE_0_1));
    }
}

#[test]
fn every_connector_of_a_pi3_and_a_pi5_has_the_empty_form() {
    for model in [Model::Pi3, Model::Pi5] {
        for choice in [
            VideoChoice::Auto,
            connector("HDMI-A-1"),
            connector("Composite-1"),
        ] {
            let forms = forms(model, &choice, false).expect("a Pi");
            assert!(
                directive_lines(&forms.text).is_empty(),
                "{model:?} {choice}"
            );
            assert_eq!(forms.accepted, vec![Vec::<String>::new()]);
            assert!(!forms.accepts(COMPOSITE_0_1), "{model:?} {choice}");
        }
    }
}

#[test]
fn the_header_names_the_choice() {
    let forms = forms(Model::Pi5, &VideoChoice::Auto, false).expect("a Pi");
    assert!(
        forms.text.ends_with("# output = \"auto\"\n"),
        "{}",
        forms.text
    );
}

/// The stored include of `board` with `answer` on `model`, in the release
/// or the development image.
fn fixture(board: Board, answer: MonitorAnswer, model: Model, dev: bool) -> (String, String) {
    let model_name = match model {
        Model::Pi3 => "pi3",
        Model::Pi4 => "pi4",
        Model::Pi5 => "pi5",
        Model::Pc | Model::OtherArm => panic!("no include on {model:?}"),
    };
    let variant = if dev { "dev" } else { "release" };
    let name = format!(
        "{}-{}-{model_name}-{variant}.txt",
        board.preset().value,
        answer.value()
    );
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/include")
        .join(&name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
    (name, text)
}

fn board(board: Board, answer: MonitorAnswer) -> VideoChoice {
    VideoChoice::Board {
        board,
        monitor: Some(answer),
    }
}

#[test]
fn each_board_form_is_its_stored_text_on_each_model_and_image() {
    let mut count = 0;
    for preset in &BOARDS {
        for answer in preset.answers {
            for model in Model::PI {
                for dev in [false, true] {
                    let (name, want) = fixture(preset.board, *answer, model, dev);
                    let forms = forms(model, &board(preset.board, *answer), dev).expect("a Pi");
                    assert_eq!(forms.text, want, "{name}");
                    assert_eq!(forms.accepted, [directive_lines(&want)], "{name}");
                    count += 1;
                }
            }
        }
    }
    let stored = std::fs::read_dir(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/include"),
    )
    .expect("the fixture folder")
    .count();
    assert_eq!(count, stored, "every stored include has its form");
}

#[test]
fn a_board_form_turns_composite_off_before_the_board_and_sets_the_pins_last() {
    for preset in &BOARDS {
        for answer in preset.answers {
            for model in Model::PI {
                let forms = forms(model, &board(preset.board, *answer), false).expect("a Pi");
                let lines = directive_lines(&forms.text);
                let at = |line: &str| lines.iter().position(|l| l == line);
                let overlay = at("dtoverlay=vc4-kms-dpi-generic").expect("the overlay");
                assert_eq!(at("dtparam=composite=off"), Some(0));
                let pins = lines
                    .iter()
                    .position(|l| l.starts_with("dtoverlay=neptron-dpi-pins,"))
                    .expect("the pin overlay");
                assert!(overlay < pins);
                assert!(
                    lines[overlay + 1..pins]
                        .iter()
                        .all(|l| l.starts_with("dtparam="))
                );
                assert!(!lines.iter().any(|l| l.contains("interlaced")));
                assert!(!lines.iter().any(|l| l.contains("gpio0")));
            }
        }
    }
}

#[test]
fn the_sound_line_follows_the_board_the_answer_and_the_model() {
    let has_sound = |b: Board, a: MonitorAnswer, m: Model| {
        let forms = forms(m, &board(b, a), false).expect("a Pi");
        directive_lines(&forms.text).contains(&"dtoverlay=audremap,pins_18_19".to_owned())
    };
    for model in [Model::Pi3, Model::Pi4] {
        assert!(has_sound(Board::RgbPi, MonitorAnswer::Khz15, model));
        assert!(has_sound(Board::RgbDual, MonitorAnswer::Khz15, model));
        assert!(!has_sound(Board::RgbDual, MonitorAnswer::Khz31, model));
        assert!(!has_sound(Board::Vga666, MonitorAnswer::Khz15, model));
        assert!(!has_sound(Board::Pi2Scart, MonitorAnswer::Khz15, model));
    }
    for b in Board::ALL {
        assert!(!has_sound(b, MonitorAnswer::Khz15, Model::Pi5), "{b:?}");
    }
}

#[test]
fn a_board_with_no_answer_and_the_custom_layout_drive_no_pin() {
    let no_answer = VideoChoice::Board {
        board: Board::Vga666,
        monitor: None,
    };
    for model in Model::PI {
        for choice in [&no_answer, &VideoChoice::Custom] {
            let forms = forms(model, choice, true).expect("a Pi");
            assert!(directive_lines(&forms.text).is_empty(), "{choice:?}");
        }
    }
}

/// Each board form drives the pins of its format, and GPIO 18 and 19 when
/// the sound moves there. The forms with no board drive none.
#[test]
fn the_pins_of_an_include_are_the_pins_of_its_board() {
    for board in Board::ALL {
        for answer in [MonitorAnswer::Khz15, MonitorAnswer::Khz31] {
            let choice = VideoChoice::Board {
                board,
                monitor: Some(answer),
            };
            let text = forms(Model::Pi4, &choice, true).expect("a Pi").text;
            let mut wanted = board.preset().bus.pins();
            if board.sound(Model::Pi4, answer) == BoardSound::Gpio18And19 {
                wanted.extend([18, 19]);
            }
            wanted.sort_unstable();
            wanted.dedup();
            assert_eq!(include_pins(&text), wanted, "{board:?} {answer:?}");
        }
    }
    for text in ["", COMPOSITE_0_1, "# a comment\n"] {
        assert_eq!(include_pins(text), Vec::<u32>::new(), "{text:?}");
    }
    let auto = forms(Model::Pi4, &VideoChoice::Auto, false).expect("a Pi");
    assert!(include_pins(&auto.text).is_empty());
}

/// A DPI overlay with a pin group that NEPTRON does not write, or with no
/// pin overlay, drives pins that the include does not name: every GPIO
/// of the header counts as driven.
#[test]
fn a_dpi_include_with_no_known_pin_group_drives_every_pin() {
    let every: Vec<u32> = (0..=27).collect();
    for text in [
        "dtoverlay=vc4-kms-dpi-generic\n",
        "dtoverlay=vc4-kms-dpi-generic\ndtoverlay=neptron-dpi-pins,other\n",
        "dtoverlay=vc4-kms-dpi-at056tn53v1\n",
        "dtoverlay=neptron-dpi-pins\n",
    ] {
        assert_eq!(include_pins(text), every, "{text:?}");
    }
}
