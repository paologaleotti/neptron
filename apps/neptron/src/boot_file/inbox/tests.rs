use neptron_settings::{DISPLAY_OUTPUT, DISPLAY_TV};

use super::*;

fn read(text: &str) -> FileRead {
    FileRead::Read(text.as_bytes().to_vec())
}

fn decide(text: &str, state: InboxState<'_>) -> Inbox {
    decide_inbox(&Schema::builtin(), &read(text), state)
}

const FILE: &str = "# mine\n[display]\ntv = \"pal\"\noutput = \"Composite-1\"\n";

#[test]
fn a_new_file_copies_its_values_and_gives_their_fingerprint() {
    let inbox = decide(FILE, InboxState::default());
    assert!(inbox.fresh);
    assert_eq!(
        inbox.changes,
        vec![
            (DISPLAY_OUTPUT, Value::Text("Composite-1".to_owned())),
            (DISPLAY_TV, Value::Text("pal".to_owned()))
        ]
    );
    assert_eq!(inbox.fingerprint, fingerprint_of(&Schema::builtin(), FILE));
    assert!(inbox.problems.is_empty(), "{:?}", inbox.problems);
}

#[test]
fn a_file_that_0_1_imported_stores_the_fingerprint_and_copies_nothing() {
    let hash = sha256::hex(FILE.as_bytes());
    let inbox = decide(
        FILE,
        InboxState {
            fingerprint: None,
            old_hash: Some(&hash),
        },
    );
    assert!(!inbox.fresh);
    assert!(inbox.changes.is_empty());
    assert_eq!(inbox.fingerprint, fingerprint_of(&Schema::builtin(), FILE));
}

#[test]
fn a_file_that_0_1_did_not_import_is_imported() {
    let inbox = decide(
        FILE,
        InboxState {
            fingerprint: None,
            old_hash: Some(&sha256::hex(b"another file")),
        },
    );
    assert!(inbox.fresh);
    assert_eq!(inbox.changes.len(), 2);
}

#[test]
fn the_old_hash_counts_only_with_no_fingerprint() {
    let hash = sha256::hex(FILE.as_bytes());
    let other = fingerprint_of(&Schema::builtin(), "[display]\ntv = \"ntsc\"\n").expect("parses");
    let inbox = decide(
        FILE,
        InboxState {
            fingerprint: Some(&other),
            old_hash: Some(&hash),
        },
    );
    assert!(inbox.fresh, "the fingerprint differs");
}

#[test]
fn the_same_values_change_nothing_whatever_else_changes() {
    let fingerprint = fingerprint_of(&Schema::builtin(), FILE).expect("parses");
    let state = InboxState {
        fingerprint: Some(&fingerprint),
        old_hash: None,
    };
    for text in [
        FILE,
        "[display]\noutput = \"Composite-1\"\n# a new comment\ntv = \"pal\"\n",
        "[display]\ntv = \"pal\"\noutput = \"Composite-1\"\n\n[video]\noutput = \"HDMI-A-1\"\nmonitor = \"15khz\"\n",
        "[display]\ntv = \"pal\"\noutput = \"Composite-1\"\npi_dac = \"vga666\"\n",
    ] {
        let inbox = decide(text, state);
        assert!(!inbox.fresh, "{text}");
        assert!(inbox.changes.is_empty(), "{text}");
        assert_eq!(inbox.fingerprint, None, "{text}");
    }
}

#[test]
fn a_changed_value_is_imported_again() {
    let fingerprint = fingerprint_of(&Schema::builtin(), FILE).expect("parses");
    let inbox = decide(
        "[display]\ntv = \"ntsc\"\noutput = \"Composite-1\"\n",
        InboxState {
            fingerprint: Some(&fingerprint),
            old_hash: None,
        },
    );
    assert!(inbox.fresh);
}

#[test]
fn the_removal_of_a_value_changes_the_fingerprint_but_not_of_the_output() {
    let schema = Schema::builtin();
    assert_ne!(
        fingerprint_of(&schema, FILE),
        fingerprint_of(&schema, "[display]\noutput = \"Composite-1\"\n")
    );
    assert_eq!(
        fingerprint_of(&schema, FILE),
        fingerprint_of(&schema, "[display]\ntv = \"pal\"\n"),
        "the migration removes [display] output"
    );
}

#[test]
fn a_file_that_cannot_be_used_changes_nothing() {
    for file in [
        read("[display\n"),
        FileRead::Read(vec![0xff]),
        FileRead::TooLarge { bytes: 1 << 20 },
        FileRead::Unreadable {
            message: "denied".to_owned(),
        },
    ] {
        let inbox = decide_inbox(&Schema::builtin(), &file, InboxState::default());
        assert!(!inbox.fresh, "{file:?}");
        assert_eq!(inbox.fingerprint, None, "{file:?}");
        assert_eq!(inbox.problems.len(), 1, "{file:?}");
        assert!(
            inbox.problems[0].ends_with("No setting changes."),
            "{file:?}"
        );
    }
    let missing = decide_inbox(
        &Schema::builtin(),
        &FileRead::Missing,
        InboxState::default(),
    );
    assert!(!missing.fresh);
    assert!(missing.problems.is_empty());
    assert_eq!(fingerprint_of(&Schema::builtin(), "[display\n"), None);
}

#[test]
fn the_video_section_and_pi_dac_are_not_listed() {
    let inbox = decide(
        "[display]\npi_dac = \"vga666\"\n[video]\noutput = \"x\"\n",
        InboxState::default(),
    );
    assert!(inbox.problems.is_empty(), "{:?}", inbox.problems);
    let inbox = decide("[display]\nnope = 1\n", InboxState::default());
    assert_eq!(
        inbox.problems,
        ["neptron.toml, line 2: display.nope is not a setting. It is ignored."]
    );
}
