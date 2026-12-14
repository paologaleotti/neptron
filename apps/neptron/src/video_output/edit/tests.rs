use super::*;

fn pick(value: &str) -> VideoEdit {
    VideoEdit::pick(&VideoChoice::parse(value).expect("a value"))
}

const USER_FILE: &str = "\
# My settings. Edited on my PC.

[display]
tv = \"pal\"        # the TV of the bedroom
# orientation = \"90\"

[video]
# output = \"auto\"
output  = \"HDMI-A-1\"   # the big screen
monitor = \"15khz\"

[video.custom]
format = \"rgb666\"   # kept for later
";

#[test]
fn a_pick_changes_only_its_keys_and_keeps_every_other_line() {
    let out = edit(USER_FILE, &pick("Composite-1")).expect("edits");
    assert_eq!(
        out,
        "\
# My settings. Edited on my PC.

[display]
tv = \"pal\"        # the TV of the bedroom
# orientation = \"90\"

[video]
# output = \"auto\"
output  = \"Composite-1\"   # the big screen

[video.custom]
format = \"rgb666\"   # kept for later
"
    );
}

#[test]
fn a_pick_of_a_connector_or_auto_removes_the_monitor() {
    for value in ["auto", "VGA-1", "card1/DP-1"] {
        let out = edit(
            "[video]\noutput = \"x\"\nmonitor = \"31khz\"\n",
            &pick(value),
        )
        .expect("edits");
        assert_eq!(out, format!("[video]\noutput = \"{value}\"\n"));
    }
}

/// A key that is new in a section comes right after its header, and a
/// new `monitor` comes right after `output`: the section keeps the order
/// output, monitor.
#[test]
fn a_new_key_comes_right_after_its_header() {
    let board = |output: &str| VideoEdit {
        output: Some(output.to_owned()),
        monitor: MonitorEdit::Set("15khz".to_owned()),
        remove_old_output: false,
        interlace: None,
    };
    assert_eq!(
        edit("[video]\noutput = \"auto\"\n", &board("vga666")).expect("edits"),
        "[video]\noutput = \"vga666\"\nmonitor = \"15khz\"\n"
    );
    assert_eq!(
        edit("[video]\n# mine\nwidth = 3\n", &board("vga666")).expect("edits"),
        "[video]\noutput = \"vga666\"\nmonitor = \"15khz\"\n# mine\nwidth = 3\n"
    );
    assert_eq!(
        edit(
            "[video]\n# mine\nwidth = 3\n\n[video.custom]\nformat = \"rgb666\"\n",
            &pick("auto")
        )
        .expect("edits"),
        "[video]\noutput = \"auto\"\n# mine\nwidth = 3\n\n[video.custom]\nformat = \"rgb666\"\n"
    );
}

#[test]
fn a_file_with_no_section_gets_it_at_the_end() {
    let out = edit("# hello\n[display]\ntv = \"pal\"\n", &pick("HDMI-A-1")).expect("edits");
    assert_eq!(
        out,
        "# hello\n[display]\ntv = \"pal\"\n\n[video]\noutput = \"HDMI-A-1\"\n"
    );
    assert_eq!(
        edit("", &pick("auto")).expect("edits"),
        "[video]\noutput = \"auto\"\n"
    );
}

/// A comment at the end of the file stays before the new section: the
/// section goes at the end, and the order of the user's lines stays.
#[test]
fn a_comment_at_the_end_stays_before_the_new_section() {
    assert_eq!(
        edit("# mine\n", &pick("auto")).expect("edits"),
        "# mine\n[video]\noutput = \"auto\"\n"
    );
    assert_eq!(
        edit("[display]\ntv = \"pal\"\n# the end\n", &pick("auto")).expect("edits"),
        "[display]\ntv = \"pal\"\n# the end\n[video]\noutput = \"auto\"\n"
    );
}

#[test]
fn a_section_with_only_the_custom_table_gets_the_output() {
    let out = edit("[video.custom]\nformat = \"rgb666\"\n", &pick("auto")).expect("edits");
    let section = super::super::section::parse_section(&out).expect("parses");
    assert_eq!(section.output.map(|o| o.value).as_deref(), Some("auto"));
    assert!(
        out.contains("[video.custom]\nformat = \"rgb666\"\n"),
        "{out}"
    );
}

#[test]
fn an_inline_section_is_edited_in_place() {
    let out = edit(
        "video = { output = \"VGA-1\", monitor = \"15khz\" }\n",
        &pick("auto"),
    )
    .expect("edits");
    // toml_edit keeps the decor of the removed last value: compare with
    // no spaces.
    assert_eq!(out.replace(' ', ""), "video={output=\"auto\"}\n");
}

#[test]
fn the_old_place_of_the_output_is_removed_on_request() {
    let text = "[display]\noutput = \"Composite-1\" # old\ntv = \"pal\"\n";
    let out = edit(
        text,
        &VideoEdit {
            output: Some("Composite-1".to_owned()),
            monitor: MonitorEdit::Remove,
            remove_old_output: true,
            interlace: None,
        },
    )
    .expect("edits");
    assert_eq!(
        out,
        "[display]\ntv = \"pal\"\n\n[video]\noutput = \"Composite-1\"\n"
    );
    let kept = edit(text, &pick("auto")).expect("edits");
    assert!(
        kept.starts_with("[display]\noutput = \"Composite-1\" # old\n"),
        "{kept}"
    );
}

#[test]
fn a_byte_order_mark_and_windows_line_ends_stay() {
    let out = edit(
        "\u{feff}# hi\r\n[video]\r\noutput = \"auto\"\r\n",
        &pick("HDMI-A-1"),
    )
    .expect("edits");
    assert_eq!(out, "\u{feff}# hi\r\n[video]\r\noutput = \"HDMI-A-1\"\r\n");
}

#[test]
fn keep_leaves_the_monitor_line_as_it_is() {
    let text = "[video]\nmonitor = \"15khz\" # mine\n";
    let out = edit(
        text,
        &VideoEdit {
            output: Some("HDMI-A-1".to_owned()),
            monitor: MonitorEdit::Keep,
            remove_old_output: false,
            interlace: None,
        },
    )
    .expect("edits");
    assert_eq!(
        out,
        "[video]\noutput = \"HDMI-A-1\"\nmonitor = \"15khz\" # mine\n"
    );
}

#[test]
fn mixed_line_ends_become_windows_line_ends() {
    let out = edit("# hi\n[video]\r\noutput = \"auto\"\n", &pick("VGA-1")).expect("edits");
    assert_eq!(out, "# hi\r\n[video]\r\noutput = \"VGA-1\"\r\n");
}

#[test]
fn the_same_values_give_the_text_back_byte_for_byte() {
    for text in [
        "[video]\noutput = 'auto'  # mine\n",
        "[video]\r\noutput = \"auto\"\n",
        "[display]\ntv = \"pal\"\n[video]\noutput = \"auto\"\n",
    ] {
        let edit_auto = VideoEdit {
            output: Some("auto".to_owned()),
            monitor: MonitorEdit::Remove,
            remove_old_output: true,
            interlace: None,
        };
        assert_eq!(edit(text, &edit_auto).expect("edits"), text);
    }
}

#[test]
fn a_file_that_does_not_parse_is_refused() {
    let error = edit("# one\n[video\noutput = \"auto\"\n", &pick("auto")).expect_err("refused");
    assert!(
        matches!(error, EditError::Unparseable { line: Some(2), .. }),
        "{error:?}"
    );
    assert_eq!(error.to_string(), "Fix neptron.toml first (line 2).");
}

#[test]
fn video_as_a_value_is_refused() {
    let error = edit("video = \"HDMI-A-1\"\n", &pick("auto")).expect_err("refused");
    assert_eq!(error, EditError::NotASection);
}

#[test]
fn a_table_under_a_key_of_the_section_is_never_replaced() {
    let error = edit("[video.output]\nname = \"x\"\n", &pick("auto")).expect_err("refused");
    assert_eq!(error, EditError::NotAValue { key: "output" });
}

#[test]
fn a_value_that_was_not_text_is_replaced() {
    let out = edit("[video]\noutput = 3 # bad\n", &pick("auto")).expect("edits");
    assert_eq!(out, "[video]\noutput = \"auto\" # bad\n");
}

/// The edit of the recovery: `auto`, with no `monitor` and no
/// `[display] output`.
fn recovery() -> VideoEdit {
    VideoEdit {
        output: Some("auto".to_owned()),
        monitor: MonitorEdit::Remove,
        remove_old_output: true,
        interlace: None,
    }
}

/// The edit of the migration of an old place.
fn migration(value: &str) -> VideoEdit {
    VideoEdit {
        output: Some(value.to_owned()),
        monitor: MonitorEdit::Keep,
        remove_old_output: true,
        interlace: None,
    }
}

/// toml_edit keeps the comment and blank lines above a key in the prefix
/// of that key. A removed key leaves them: they go to the next key of the
/// table, else to the next table header, else to the end of the text.
#[test]
fn the_comment_above_a_removed_monitor_stays() {
    let next_key = "[video]\n# about the monitor\nmonitor = \"15khz\"\n# about the output\noutput = \"vga666\"\n";
    let next_header = "[video]\noutput = \"vga666\"\n# about the monitor\nmonitor = \"15khz\"\n\n[video.custom]\nformat = \"rgb666\"\n";
    let at_the_end = "[video]\noutput = \"vga666\"\n\n# about the monitor\nmonitor = \"15khz\"\n";
    for (name, edit_of) in [("pick", pick("auto")), ("recovery", recovery())] {
        assert_eq!(
            edit(next_key, &edit_of).expect("edits"),
            "[video]\n# about the monitor\n# about the output\noutput = \"auto\"\n",
            "{name}"
        );
        assert_eq!(
            edit(next_header, &edit_of).expect("edits"),
            "[video]\noutput = \"auto\"\n# about the monitor\n\n[video.custom]\nformat = \"rgb666\"\n",
            "{name}"
        );
        assert_eq!(
            edit(at_the_end, &edit_of).expect("edits"),
            "[video]\noutput = \"auto\"\n\n# about the monitor\n",
            "{name}"
        );
    }
}

#[test]
fn the_comment_above_a_removed_old_output_stays() {
    let next_key = "# mine\n[display]\n# my old output\noutput = \"Composite-1\"\ntv = \"pal\"\n";
    assert_eq!(
        edit(next_key, &migration("Composite-1")).expect("edits"),
        "# mine\n[display]\n# my old output\ntv = \"pal\"\n\n[video]\noutput = \"Composite-1\"\n"
    );
    let next_header = "[display]\ntv = \"pal\"\n# my old output\noutput = \"HDMI-A-1\"\n\n[video]\noutput = \"HDMI-A-1\"\n";
    assert_eq!(
        edit(next_header, &recovery()).expect("edits"),
        "[display]\ntv = \"pal\"\n# my old output\n\n[video]\noutput = \"auto\"\n"
    );
    let at_the_end =
        "[video]\noutput = \"HDMI-A-1\"\n[display]\n# my old output\noutput = \"HDMI-A-1\"\n";
    assert_eq!(
        edit(at_the_end, &recovery()).expect("edits"),
        "[video]\noutput = \"auto\"\n[display]\n# my old output\n"
    );
}

/// The Pi text of the shipped file (spec 2.7) with `output` and `monitor`
/// set: the help lines of both keys stay after a pick.
#[test]
fn the_help_lines_of_the_pi_text_stay_after_a_pick() {
    let help_of_output = "\
#   auto        HDMI when a display answers, else composite (Pi)
#   HDMI-A-1    HDMI0. HDMI-A-2 is HDMI1 (Pi 4 and Pi 5)
#   Composite-1 the composite output
#   vga666      a VGA666 board. It needs a monitor line
";
    let help_of_monitor = "\
#   15khz       a 15 kHz TV or arcade monitor
#   31khz       a 31 kHz PC monitor

";
    let display = "[display]\n# tv       = \"auto\"\n";
    let text = format!(
        "# NEPTRON settings.\n\n[video]\noutput = \"vga666\"\n{help_of_output}monitor = \"15khz\"\n{help_of_monitor}{display}"
    );
    assert_eq!(
        edit(&text, &pick("HDMI-A-1")).expect("edits"),
        format!(
            "# NEPTRON settings.\n\n[video]\noutput = \"HDMI-A-1\"\n{help_of_output}{help_of_monitor}{display}"
        )
    );
}

#[test]
fn a_pick_of_a_board_writes_the_answer_that_it_asks_for() {
    use crate::video_output::{Board, MonitorAnswer};
    let vga = VideoEdit::pick(&VideoChoice::Board {
        board: Board::Vga666,
        monitor: Some(MonitorAnswer::Khz31),
    });
    assert_eq!(vga.output.as_deref(), Some("vga666"));
    assert_eq!(vga.monitor, MonitorEdit::Set("31khz".to_owned()));
    let out = edit("[video]\noutput = \"auto\"\n", &vga).expect("edits");
    assert_eq!(out, "[video]\noutput = \"vga666\"\nmonitor = \"31khz\"\n");
    let commented = "[video]\n# a note\nkeep = 1\noutput = \"auto\" # mine\nother = 2\n";
    assert_eq!(
        edit(commented, &vga).expect("edits"),
        "[video]\n# a note\nkeep = 1\noutput = \"vga666\" # mine\nmonitor = \"31khz\"\nother = 2\n"
    );
    let out = edit("", &vga).expect("edits");
    assert_eq!(out, "[video]\noutput = \"vga666\"\nmonitor = \"31khz\"\n");
    let scart = VideoEdit::pick(&VideoChoice::Board {
        board: Board::Pi2Scart,
        monitor: Some(MonitorAnswer::Khz15),
    });
    assert_eq!(scart.output.as_deref(), Some("pi2scart"));
    assert_eq!(scart.monitor, MonitorEdit::Remove);
    let out = edit(&out, &scart).expect("edits");
    assert_eq!(out, "[video]\noutput = \"pi2scart\"\n");
}

#[test]
fn the_interlace_edit_sets_only_its_line_below_output_and_monitor() {
    let file =
        "# mine\n[video]\noutput = \"VGA666\"  # the board\nmonitor = \"15khz\"\nwidth = 3\n";
    let off = edit(file, &VideoEdit::interlace(false)).expect("edits");
    assert_eq!(
        off,
        "# mine\n[video]\noutput = \"VGA666\"  # the board\nmonitor = \"15khz\"\ninterlace = false\nwidth = 3\n"
    );
    let on = edit(&off, &VideoEdit::interlace(true)).expect("edits");
    assert_eq!(
        on,
        "# mine\n[video]\noutput = \"VGA666\"  # the board\nmonitor = \"15khz\"\ninterlace = true\nwidth = 3\n"
    );
    assert_eq!(edit(&on, &VideoEdit::interlace(true)).expect("edits"), on);
    let text = "[video]\noutput = \"rgb-pi\"\ninterlace = \"off\" # typo\n";
    assert_eq!(
        edit(text, &VideoEdit::interlace(false)).expect("edits"),
        "[video]\noutput = \"rgb-pi\"\ninterlace = false # typo\n"
    );
}

#[test]
fn a_pick_keeps_the_interlace_line() {
    let file = "[video]\noutput = \"vga666\"\nmonitor = \"15khz\"\ninterlace = false\n";
    assert_eq!(
        edit(file, &pick("auto")).expect("edits"),
        "[video]\noutput = \"auto\"\ninterlace = false\n"
    );
}
