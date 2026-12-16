use neptron_settings::{DISPLAY_OUTPUT, DISPLAY_TV, Schema, Value};

use super::*;

const PI_FILE: &str = include_str!("../../../../os/board/rpi/neptron.toml");
const PC_FILE: &str = include_str!("../../../../os/board/pc/neptron.toml");
const SPEC: &str = include_str!("../../../../docs/spec/video-output.md");
const BOARDS_SPEC: &str = include_str!("../../../../docs/spec/rgb-boards.md");

/// The TOML block of `spec` after the line `heading`.
fn spec_block(spec: &'static str, heading: &str) -> &'static str {
    let at = spec.find(heading).expect("the spec has the heading");
    let rest = &spec[at..];
    let start = rest.find("```toml\n").expect("a TOML block") + "```toml\n".len();
    let end = rest[start..].find("```\n").expect("the end of the block");
    &rest[start..start + end]
}

fn read(text: &str) -> FileRead {
    FileRead::Read(text.as_bytes().to_vec())
}

fn decide_text(text: &str, stored: Option<&str>) -> Decision {
    decide(&Schema::builtin(), &read(text), stored)
}

fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

#[test]
fn a_new_file_copies_its_values_and_gives_its_hash() {
    let file = "[display]\ntv = \"pal\"\noutput = \"Composite-1\"\n";
    let decision = decide_text(file, None);
    assert_eq!(
        decision.changes,
        vec![
            (DISPLAY_OUTPUT, text("Composite-1")),
            (DISPLAY_TV, text("pal"))
        ]
    );
    assert_eq!(
        decision.hash.as_deref(),
        Some(sha256::hex(file.as_bytes()).as_str())
    );
    assert!(decision.problems.is_empty(), "{:?}", decision.problems);
    assert_eq!(
        decision.log,
        ["neptron.toml has changed: copied display.output, display.tv into config/global.toml"]
    );
}

#[test]
fn a_file_with_the_stored_hash_changes_nothing() {
    let file = "[display]\ntv = \"pal\"\n";
    let hash = sha256::hex(file.as_bytes());
    let decision = decide_text(file, Some(&hash));
    assert!(decision.changes.is_empty());
    assert_eq!(decision.hash, None);
    assert!(decision.problems.is_empty());
}

#[test]
fn a_changed_file_is_imported_again() {
    let old = sha256::hex(b"[display]\ntv = \"pal\"\n");
    let decision = decide_text("[display]\ntv = \"ntsc\"\n", Some(&old));
    assert_eq!(decision.changes, vec![(DISPLAY_TV, text("ntsc"))]);
    assert!(decision.hash.is_some());
}

#[test]
fn a_file_saved_on_windows_with_a_bom_and_crlf_is_imported() {
    let file = "\u{feff}[display]\r\ntv = \"pal\"\r\npi_dac = \"none\"\r\n";
    let decision = decide_text(file, None);
    assert_eq!(decision.changes, vec![(DISPLAY_TV, text("pal"))]);
    assert!(decision.problems.is_empty(), "{:?}", decision.problems);
    assert!(decision.hash.is_some());
}

#[test]
fn an_unknown_key_is_ignored_and_listed_with_its_line() {
    let decision = decide_text("[display]\ntv = \"pal\"\nwifi_ssid = \"home\"\n", None);
    assert_eq!(decision.changes, vec![(DISPLAY_TV, text("pal"))]);
    assert_eq!(
        decision.problems,
        ["neptron.toml, line 3: display.wifi_ssid is not a setting. It is ignored."]
    );
    assert!(decision.hash.is_some(), "the rest of the file is imported");
}

#[test]
fn a_refused_value_is_ignored_and_listed() {
    let decision = decide_text("[display]\ntv = \"pal\"\nmonitor = 15\n", None);
    assert_eq!(decision.changes, vec![(DISPLAY_TV, text("pal"))]);
    assert_eq!(decision.problems.len(), 1, "{:?}", decision.problems);
    let problem = &decision.problems[0];
    assert!(
        problem.starts_with("neptron.toml, line 3: display.monitor: ")
            && problem.ends_with(". The value is ignored."),
        "{problem}"
    );
}

#[test]
fn a_value_out_of_the_choices_is_refused() {
    let decision = decide_text("[display]\ntv = \"pal_x\"\n", None);
    assert!(decision.changes.is_empty());
    assert_eq!(decision.problems.len(), 1, "{:?}", decision.problems);
    assert!(decision.problems[0].contains("display.tv"));
}

#[test]
fn pi_dac_none_needs_no_notice() {
    let decision = decide_text("[display]\npi_dac = \"none\"\n", None);
    assert!(decision.changes.is_empty());
    assert!(decision.problems.is_empty(), "{:?}", decision.problems);
}

/// The import leaves every `pi_dac` to the migration of the output,
/// which gives the notice of the new place.
#[test]
fn another_pi_dac_is_ignored_with_no_problem_of_the_import() {
    for file in [
        "[display]\npi_dac = \"vga666\"\n",
        "display.pi_dac = \"vga666\"\n",
        "[display]\npi_dac = 1\n",
    ] {
        let decision = decide_text(file, None);
        assert!(decision.changes.is_empty(), "{file}");
        assert!(
            decision.problems.is_empty(),
            "{file}: {:?}",
            decision.problems
        );
    }
}

#[test]
fn a_file_that_does_not_parse_changes_nothing_and_keeps_the_hash() {
    let decision = decide_text("[display\ntv = \"pal\"\n", None);
    assert!(decision.changes.is_empty());
    assert_eq!(decision.hash, None, "the next start reports it again");
    assert_eq!(decision.problems.len(), 1);
    assert!(
        decision.problems[0].starts_with("neptron.toml does not parse (")
            && decision.problems[0].ends_with("). No setting changes."),
        "{:?}",
        decision.problems
    );
}

#[test]
fn a_file_that_is_not_utf8_changes_nothing() {
    let decision = decide(&Schema::builtin(), &FileRead::Read(vec![0xff, 0xfe]), None);
    assert!(decision.changes.is_empty());
    assert_eq!(decision.hash, None);
    assert_eq!(
        decision.problems,
        ["neptron.toml is not UTF-8 text. No setting changes."]
    );
}

#[test]
fn a_file_that_cannot_be_read_or_is_too_large_changes_nothing() {
    let schema = Schema::builtin();
    let unreadable = decide(
        &schema,
        &FileRead::Unreadable {
            message: "I/O error".to_owned(),
        },
        None,
    );
    assert_eq!(
        unreadable.problems,
        ["neptron.toml cannot be read (I/O error). No setting changes."]
    );
    let large = decide(&schema, &FileRead::TooLarge { bytes: 70_000 }, None);
    assert_eq!(
        large.problems,
        ["neptron.toml has 70000 bytes, more than 65536. No setting changes."]
    );
    for decision in [unreadable, large] {
        assert!(decision.changes.is_empty());
        assert_eq!(decision.hash, None);
    }
}

#[test]
fn a_missing_file_is_a_log_line_only() {
    let decision = decide(&Schema::builtin(), &FileRead::Missing, Some("abc"));
    assert!(decision.changes.is_empty());
    assert_eq!(decision.hash, None);
    assert!(decision.problems.is_empty());
    assert_eq!(
        decision.log,
        ["no neptron.toml on the boot partition; the settings stand"]
    );
}

#[test]
fn a_file_with_comments_only_stores_its_hash() {
    let decision = decide_text("# nothing set\n", None);
    assert!(decision.changes.is_empty());
    assert!(decision.hash.is_some());
    assert_eq!(
        decision.log,
        ["neptron.toml has changed: no setting to copy"]
    );
}

/// The commented key lines of the `[display]` section of a shipped
/// file: the setting (the line with its `# ` and its comment removed), the
/// key, and its choices. A key line with a comment after the value takes
/// the choices that the comment names. A key line with no comment takes
/// the value rows below it (see [`value_row`]); its prose lines name no
/// choice.
fn commented_keys(file: &str) -> Vec<(String, String, Vec<String>)> {
    let mut out: Vec<(String, String, Vec<String>)> = Vec::new();
    let mut in_display = false;
    let mut rows_of_last = false;
    for line in file.lines() {
        if line.starts_with('[') {
            in_display = line == "[display]";
            rows_of_last = false;
            continue;
        }
        if !in_display {
            continue;
        }
        if let Some((key, value)) = line
            .strip_prefix("# ")
            .and_then(|rest| rest.split_once('='))
            .filter(|(key, _)| !key.trim().is_empty() && !key.trim().contains(' '))
        {
            let (value, comment) = value.split_once('#').unwrap_or((value, ""));
            rows_of_last = comment.is_empty();
            out.push((
                format!("{} = {}", key.trim(), value.trim()),
                key.trim().to_owned(),
                if rows_of_last {
                    Vec::new()
                } else {
                    choices(comment)
                },
            ));
        } else if rows_of_last && let (Some(value), Some(last)) = (value_row(line), out.last_mut())
        {
            last.2.push(value.to_owned());
        }
    }
    out
}

/// The value of a value row: `#   value  help`, the value in the first
/// column after `#   ` and at least two spaces before its help. A prose
/// line has one space after its first word, so it is no row.
fn value_row(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("#   ")?;
    let (value, help) = rest.split_once(' ')?;
    (!value.is_empty() && help.starts_with(' ')).then_some(value)
}

/// The values a comment names: the first word of each `|` part, or the
/// names after "such as".
fn choices(comment: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in comment.split('|') {
        match part.split_once("such as") {
            Some((_, names)) => out.extend(
                names
                    .split(',')
                    .flat_map(|n| n.split(" or "))
                    .map(|n| n.trim().to_owned()),
            ),
            None => {
                let word = part.split_whitespace().next().unwrap_or_default();
                out.push(word.trim_end_matches('.').to_owned());
            }
        }
    }
    out
}

#[test]
fn commented_keys_read_inline_choices_and_value_rows_but_no_prose() {
    let file = "[video]\n# output = \"auto\"\n#   auto        x\n\n[display]\n\
        # tv = \"auto\"   # auto | pal\n\
        # monitor = \"auto\"\n\
        #   The Screen type: a line of prose = no key.\n\
        #   generic_15  a 15 kHz monitor\n\
        #   With \"auto\" and no EDID: no signal\n\
        #   auto        the EDID decides\n\
        # orientation = \"0\"   # 0 | 90\n";
    let strings = |items: &[&str]| items.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert_eq!(
        commented_keys(file),
        vec![
            (
                "tv = \"auto\"".to_owned(),
                "tv".to_owned(),
                strings(&["auto", "pal"])
            ),
            (
                "monitor = \"auto\"".to_owned(),
                "monitor".to_owned(),
                strings(&["generic_15", "auto"])
            ),
            (
                "orientation = \"0\"".to_owned(),
                "orientation".to_owned(),
                strings(&["0", "90"])
            ),
        ]
    );
}

#[test]
fn the_shipped_files_set_nothing_until_a_line_is_uncommented() {
    for (name, file, keys) in [
        (
            "rpi",
            PI_FILE,
            &["tv", "tv_width", "monitor", "orientation"][..],
        ),
        ("pc", PC_FILE, &["monitor", "orientation"][..]),
    ] {
        let decision = decide_text(file, None);
        assert!(
            decision.changes.is_empty(),
            "{name}: {:?}",
            decision.changes
        );
        assert!(
            decision.problems.is_empty(),
            "{name}: {:?}",
            decision.problems
        );
        let found = commented_keys(file);
        let names: Vec<&str> = found.iter().map(|(_, key, _)| key.as_str()).collect();
        assert_eq!(names, keys, "{name}");
        let monitor = found.iter().find(|(_, key, _)| key == "monitor");
        assert_eq!(
            monitor.map(|(_, _, choices)| choices.as_slice()),
            Some(SCREEN_TYPE_ROWS.map(str::to_owned).as_slice()),
            "{name}"
        );
    }
}

/// The value rows of `[display] monitor` in each shipped file, in order:
/// every row is read, and no prose line is read as a row.
const SCREEN_TYPE_ROWS: [&str; 12] = [
    "generic_15",
    "arcade_15",
    "arcade_25",
    "arcade_31",
    "arcade_15_31",
    "arcade_15_25_31",
    "pc_31_120",
    "pc_70_120",
    "ntsc",
    "pal",
    "flat",
    "auto",
];

#[test]
fn each_commented_key_and_its_choices_are_accepted_by_the_schema() {
    let schema = Schema::builtin();
    let monitors = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/monitors");
    for file in [PI_FILE, PC_FILE] {
        for (setting, key, choices) in commented_keys(file) {
            let uncommented = decide(&schema, &read(&format!("[display]\n{setting}\n")), None);
            assert!(
                uncommented.problems.is_empty(),
                "{setting}: {:?}",
                uncommented.problems
            );
            let dotted = format!("display.{key}");
            if dotted != PI_DAC_KEY {
                assert_eq!(uncommented.changes.len(), 1, "{setting}");
                assert_eq!(uncommented.changes[0].0, dotted);
            }
            assert!(!choices.is_empty(), "{setting}");
            for choice in choices {
                let one = format!("[display]\n{key} = \"{choice}\"\n");
                let decision = decide(&schema, &read(&one), None);
                assert!(
                    decision.problems.is_empty(),
                    "{key} = {choice}: {:?}",
                    decision.problems
                );
                if key == "monitor"
                    && choice != crate::display::AUTO
                    && choice != crate::display::FLAT
                {
                    assert!(
                        monitors.join(format!("{choice}.toml")).is_file(),
                        "no profile {choice}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_inbox_ignores_the_video_section() {
    let file = "[display]\ntv = \"pal\"\n\n[video]\noutput = \"HDMI-A-1\"\nmonitor = \"15khz\"\n\n[video.custom]\nformat = \"rgb666\"\n";
    let decision = decide_text(file, None);
    assert_eq!(decision.changes, vec![(DISPLAY_TV, text("pal"))]);
    assert!(decision.problems.is_empty(), "{:?}", decision.problems);
}

/// The image puts `os/board/*/neptron.toml` on the boot partition and in
/// `/usr/share/neptron` as the template of a pick. Both are the text of
/// the spec, byte for byte: one source for the image, the app and the
/// user.
#[test]
fn the_shipped_files_are_the_text_of_the_spec() {
    assert_eq!(
        PI_FILE,
        spec_block(BOARDS_SPEC, "The text of the Pi with the boards")
    );
    assert_eq!(PC_FILE, spec_block(SPEC, "The text of the PC:"));
}

#[test]
fn the_shipped_files_give_auto_with_no_notice() {
    use crate::video_output::{Card, MachineFacts, Model, VideoChoice, choose};
    for (file, facts) in [
        (
            PI_FILE,
            MachineFacts::new(
                Model::Pi4,
                vec![Card::new("card1", &["HDMI-A-1", "HDMI-A-2", "Composite-1"])],
            ),
        ),
        (
            PC_FILE,
            MachineFacts::new(Model::Pc, vec![Card::new("card0", &["VGA-1"])]),
        ),
    ] {
        let start = choose(&read(file), &facts);
        assert_eq!(start.applied.choice, VideoChoice::Auto);
        assert!(start.notices.is_empty(), "{:?}", start.notices);
    }
}

/// A pick on a file made from the template sets `output` right after the
/// header of `[video]` and keeps every line of the template.
#[test]
fn a_pick_on_a_shipped_file_keeps_every_line_of_it() {
    use crate::video_output::{VideoChoice, VideoEdit, edit};
    for (file, name) in [(PI_FILE, "Composite-1"), (PC_FILE, "VGA-1")] {
        let choice = VideoChoice::Connector {
            card: None,
            name: name.to_owned(),
        };
        let edited = edit(file, &VideoEdit::pick(&choice)).expect("the template edits");
        assert_eq!(
            edited,
            file.replacen("[video]\n", &format!("[video]\noutput = \"{name}\"\n"), 1)
        );
    }
}

/// The examples of `[video]` in a shipped file: each `# key = "value"`
/// line with no comment after the value, and each value in the first
/// column of the help rows below it.
fn video_examples(file: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut key = None;
    let mut in_video = false;
    for line in file.lines() {
        if line.starts_with('[') {
            in_video = line == "[video]";
            continue;
        }
        if !in_video {
            continue;
        }
        if let Some((k, v)) = line
            .strip_prefix("# ")
            .and_then(|rest| rest.split_once('='))
            .filter(|(k, _)| !k.trim().contains(' '))
        {
            let k = k.trim().to_owned();
            let v = v.split_once(" #").map_or(v, |(v, _)| v);
            out.push((k.clone(), v.trim().trim_matches('"').to_owned()));
            key = Some(k);
        } else if let (Some(k), Some(rest)) = (&key, line.strip_prefix("#   "))
            && let Some((value, help)) = rest.split_once(' ')
            && !value.is_empty()
            && help.starts_with(' ')
        {
            out.push((k.clone(), value.to_owned()));
        }
    }
    out
}

/// Each example of `[video]` is a value that this version takes on the
/// machine of the file: the template offers nothing that the start
/// refuses. A board that asks for its monitor takes its first answer, and
/// a monitor answer goes with the VGA666, which takes every answer.
#[test]
fn each_example_of_the_shipped_files_is_taken() {
    use crate::video_output::{Board, Card, MachineFacts, Model, choose};
    use neptron_ui::snapshot::NoticeKind;
    for (name, file, facts) in [
        (
            "rpi",
            PI_FILE,
            MachineFacts::new(
                Model::Pi4,
                vec![Card::new("card1", &["HDMI-A-1", "HDMI-A-2", "Composite-1"])],
            ),
        ),
        (
            "pc",
            PC_FILE,
            MachineFacts::new(Model::Pc, vec![Card::new("card0", &["VGA-1"])]),
        ),
    ] {
        let examples = video_examples(file);
        assert!(examples.len() > 2, "{name}: {examples:?}");
        for (key, value) in examples {
            let mut text = format!("[video]\n{key} = \"{value}\"\n");
            if key == crate::video_output::INTERLACE_KEY {
                text = format!("[video]\noutput = \"rgb-pi\"\n{key} = {value}\n");
            } else if key == "monitor" {
                text.push_str("output = \"vga666\"\n");
            } else if let Some(board) = Board::parse(&value)
                && board.preset().needs_monitor
            {
                let answer = board.preset().answers[0].value();
                text.push_str(&format!("monitor = \"{answer}\"\n"));
            }
            // The example of the RGB Dual is for a machine with one fitted:
            // with none found it warns.
            let facts = match Board::parse(&value) {
                Some(Board::RgbDual) => MachineFacts {
                    hat: crate::video_output::Hat::RgbDual,
                    ..facts.clone()
                },
                _ => facts.clone(),
            };
            let start = choose(&read(&text), &facts);
            assert!(
                start.notices.iter().all(|n| n.kind == NoticeKind::Info),
                "{name}: {key} = {value}: {:?}",
                start.notices
            );
        }
    }
}
