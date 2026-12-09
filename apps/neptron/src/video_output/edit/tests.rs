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

#[test]
fn a_monitor_is_written_after_the_output() {
    let out = edit(
        "[video]\noutput = \"auto\"\n",
        &VideoEdit {
            output: "vga666".to_owned(),
            monitor: MonitorEdit::Set("15khz".to_owned()),
            remove_old_output: false,
        },
    )
    .expect("edits");
    assert_eq!(out, "[video]\noutput = \"vga666\"\nmonitor = \"15khz\"\n");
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
            output: "Composite-1".to_owned(),
            monitor: MonitorEdit::Remove,
            remove_old_output: true,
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
            output: "HDMI-A-1".to_owned(),
            monitor: MonitorEdit::Keep,
            remove_old_output: false,
        },
    )
    .expect("edits");
    assert_eq!(
        out,
        "[video]\nmonitor = \"15khz\" # mine\noutput = \"HDMI-A-1\"\n"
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
            output: "auto".to_owned(),
            monitor: MonitorEdit::Remove,
            remove_old_output: true,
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
