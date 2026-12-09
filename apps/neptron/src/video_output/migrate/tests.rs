use std::collections::BTreeMap;

use neptron_settings::{DISPLAY_OUTPUT, DISPLAY_TV};

use super::*;
use crate::boot_file::fingerprint_of;
use crate::sha256;
use crate::video_output::edit::edit;
use crate::video_output::facts::{Card, Model};

/// The state that the migration reads and writes, in memory. After
/// `cut` effects every effect fails, as after a power cut.
#[derive(Debug, Clone, Default)]
struct Machine {
    /// `neptron.toml`, or `None` when there is none.
    file: Option<String>,
    /// The stored inbox fingerprint.
    fingerprint: Option<String>,
    /// The hash of 0.1.
    old_hash: Option<String>,
    /// `global.toml`.
    global: BTreeMap<&'static str, String>,
    /// The effects left before the cut, or `None` for no cut.
    cut: Option<usize>,
}

impl Machine {
    fn step(&mut self) -> std::io::Result<()> {
        match &mut self.cut {
            Some(0) => Err(std::io::Error::other("cut")),
            Some(n) => {
                *n -= 1;
                Ok(())
            }
            None => Ok(()),
        }
    }

    /// One start: the plan from the state, then its effects.
    fn start(&mut self) -> Migrated {
        let schema = Schema::builtin();
        let file = match &self.file {
            Some(text) => FileRead::Read(text.clone().into_bytes()),
            None => FileRead::Missing,
        };
        let global_output = self.global.get(DISPLAY_OUTPUT).cloned();
        let fingerprint = self.fingerprint.clone();
        let old_hash = self.old_hash.clone();
        let plan = plan(
            &schema,
            &MigrationInput {
                file: &file,
                inbox: InboxState {
                    fingerprint: fingerprint.as_deref(),
                    old_hash: old_hash.as_deref(),
                },
                global_output: global_output.as_deref(),
                facts: &pc(),
            },
        );
        execute(plan, self)
    }
}

impl MigrationIo for Machine {
    fn copy_inbox(&mut self, changes: &[(&'static str, Value)]) -> Result<(), MigrationError> {
        self.step().map_err(settings_cut)?;
        for (key, value) in changes {
            self.global.insert(key, value.to_string());
        }
        Ok(())
    }

    fn store_fingerprint(&mut self, fingerprint: &str) -> Result<(), MigrationError> {
        self.step().map_err(|source| MigrationError::Fingerprint {
            path: PathBuf::from("neptron-inbox.sha256"),
            source,
        })?;
        self.fingerprint = Some(fingerprint.to_owned());
        Ok(())
    }

    fn write_file(&mut self, video: &VideoEdit) -> Result<String, MigrationError> {
        let path = PathBuf::from(FILE_NAME);
        self.step().map_err(|source| WriteError::Write {
            path: path.clone(),
            source,
        })?;
        let text = self.file.clone().ok_or_else(|| WriteError::Read {
            path,
            source: std::io::ErrorKind::NotFound.into(),
        })?;
        let text = edit(&text, video).map_err(WriteError::from)?;
        self.file = Some(text.clone());
        Ok(text)
    }

    fn unset_global_output(&mut self) -> Result<(), MigrationError> {
        self.step().map_err(settings_cut)?;
        self.global.remove(DISPLAY_OUTPUT);
        Ok(())
    }
}

/// The error of a cut while `global.toml` changes.
fn settings_cut(source: std::io::Error) -> MigrationError {
    MigrationError::Settings(StorageError::Read {
        path: PathBuf::from("global.toml"),
        source,
    })
}

/// Each error names the file and keeps the cause.
#[test]
fn an_error_of_the_migration_names_its_file() {
    let cut = || std::io::Error::other("cut");
    assert_eq!(
        settings_cut(cut()).to_string(),
        "cannot change global.toml: cannot read global.toml: cut"
    );
    let fingerprint = MigrationError::Fingerprint {
        path: PathBuf::from("/state/neptron-inbox.sha256"),
        source: cut(),
    };
    assert_eq!(
        fingerprint.to_string(),
        "cannot store /state/neptron-inbox.sha256: cut"
    );
    let file = MigrationError::from(WriteError::Write {
        path: PathBuf::from("/boot/neptron.toml"),
        source: cut(),
    });
    assert_eq!(file.to_string(), "cannot write /boot/neptron.toml: cut");
}

/// A PC with every connector name of these tests on one card.
pub(super) fn pc() -> MachineFacts {
    MachineFacts::new(
        Model::Pc,
        vec![Card::new(
            "card0",
            &["HDMI-A-1", "HDMI-A-2", "VGA-1", "Composite-1"],
        )],
    )
}

/// A 0.1 machine whose file was imported, then changed by the menu.
fn imported(file: &str, global: &[(&'static str, &str)]) -> Machine {
    Machine {
        file: Some(file.to_owned()),
        old_hash: Some(sha256::hex(file.as_bytes())),
        global: global.iter().map(|(k, v)| (*k, (*v).to_owned())).collect(),
        ..Machine::default()
    }
}

/// A 0.1 machine whose file changed after its import.
fn changed(file: &str, global: &[(&'static str, &str)]) -> Machine {
    Machine {
        old_hash: Some(sha256::hex(b"an older file")),
        ..imported(file, global)
    }
}

fn value(start: &Migrated) -> Option<&str> {
    match &start.this_start {
        ThisStart::Value(v) => Some(v),
        ThisStart::File => None,
    }
}

/// The output of `[video]` in the file of `machine`.
fn video_output(machine: &Machine) -> Option<String> {
    let text = machine.file.as_deref()?;
    super::super::section::parse_section(text)
        .ok()?
        .output
        .map(|o| o.value)
}

const OLD_FILE: &str = "# my file\n[display]\noutput = \"Composite-1\"\ntv = \"pal\"\n";

#[test]
fn the_video_output_wins_and_the_old_places_are_not_read() {
    let mut machine = changed(
        "[display]\noutput = \"Composite-1\"\n[video]\noutput = \"HDMI-A-1\"\n",
        &[(DISPLAY_OUTPUT, "HDMI-A-2")],
    );
    let start = machine.start();
    assert_eq!(start.this_start, ThisStart::File);
    assert_eq!(video_output(&machine).as_deref(), Some("HDMI-A-1"));
    assert!(
        machine
            .file
            .as_deref()
            .is_some_and(|f| f.contains("[display]\noutput")),
        "the old key stays; the read shows a notice"
    );
    assert_eq!(
        machine.global.get(DISPLAY_OUTPUT),
        None,
        "a left value is unset"
    );
}

#[test]
fn a_file_newer_than_global_gives_its_old_output() {
    let mut machine = changed(
        OLD_FILE,
        &[(DISPLAY_OUTPUT, "HDMI-A-1"), (DISPLAY_TV, "ntsc")],
    );
    let start = machine.start();
    assert_eq!(value(&start), Some("Composite-1"));
    assert_eq!(video_output(&machine).as_deref(), Some("Composite-1"));
    let file = machine.file.clone().expect("a file");
    assert!(!file.contains("[display]\noutput"), "{file}");
    assert!(
        file.starts_with("# my file\n[display]\ntv = \"pal\"\n"),
        "{file}"
    );
    assert_eq!(machine.global.get(DISPLAY_OUTPUT), None);
    assert_eq!(
        machine.global.get(DISPLAY_TV).map(String::as_str),
        Some("pal")
    );
    assert_eq!(
        machine.fingerprint.as_deref(),
        fingerprint_of(&Schema::builtin(), &file).as_deref(),
        "the removal of [display] output keeps the fingerprint"
    );
}

#[test]
fn a_global_newer_than_the_file_gives_its_output() {
    let mut machine = imported(
        OLD_FILE,
        &[(DISPLAY_OUTPUT, "HDMI-A-2"), (DISPLAY_TV, "ntsc")],
    );
    let start = machine.start();
    assert_eq!(value(&start), Some("HDMI-A-2"));
    assert_eq!(video_output(&machine).as_deref(), Some("HDMI-A-2"));
    assert_eq!(machine.global.get(DISPLAY_OUTPUT), None);
    assert_eq!(
        machine.global.get(DISPLAY_TV).map(String::as_str),
        Some("ntsc"),
        "an imported file copies nothing"
    );
}

#[test]
fn an_auto_in_global_newer_than_the_file_writes_auto() {
    let mut machine = imported(OLD_FILE, &[(DISPLAY_OUTPUT, "auto")]);
    let start = machine.start();
    assert_eq!(value(&start), Some("auto"));
    assert_eq!(video_output(&machine).as_deref(), Some("auto"));
    assert_eq!(machine.global.get(DISPLAY_OUTPUT), None);
}

#[test]
fn an_unset_global_takes_the_old_output_of_the_file() {
    let mut machine = imported(OLD_FILE, &[]);
    let start = machine.start();
    assert_eq!(value(&start), Some("Composite-1"));
    assert_eq!(video_output(&machine).as_deref(), Some("Composite-1"));
}

#[test]
fn an_old_output_that_the_user_adds_after_the_migration_wins() {
    let mut machine = changed(OLD_FILE, &[(DISPLAY_OUTPUT, "HDMI-A-1")]);
    machine.start();
    machine.file = Some("[display]\noutput = \"VGA-1\"\ntv = \"pal\"\n".to_owned());
    let start = machine.start();
    assert_eq!(value(&start), Some("VGA-1"));
    assert_eq!(video_output(&machine).as_deref(), Some("VGA-1"));
}

#[test]
fn an_auto_in_global_with_nothing_to_move_is_unset_with_no_write() {
    let file = "[display]\ntv = \"pal\"\n";
    let mut machine = imported(file, &[(DISPLAY_OUTPUT, "auto")]);
    let start = machine.start();
    assert_eq!(start.this_start, ThisStart::File);
    assert_eq!(machine.file.as_deref(), Some(file));
    assert_eq!(machine.global.get(DISPLAY_OUTPUT), None);
}

#[test]
fn no_write_while_the_values_of_the_file_are_not_imported() {
    let mut machine = changed(
        OLD_FILE,
        &[(DISPLAY_OUTPUT, "HDMI-A-1"), (DISPLAY_TV, "ntsc")],
    );
    // The copy of the inbox fails.
    machine.cut = Some(0);
    let start = machine.start();
    assert_eq!(value(&start), Some("Composite-1"));
    assert_eq!(machine.file.as_deref(), Some(OLD_FILE));
    assert_eq!(
        machine.global.get(DISPLAY_TV).map(String::as_str),
        Some("ntsc")
    );
}

#[test]
fn the_global_output_alone_moves_to_the_file() {
    let mut machine = imported("[display]\ntv = \"pal\"\n", &[(DISPLAY_OUTPUT, "VGA-1")]);
    let start = machine.start();
    assert_eq!(value(&start), Some("VGA-1"));
    assert_eq!(video_output(&machine).as_deref(), Some("VGA-1"));
    assert_eq!(machine.global.get(DISPLAY_OUTPUT), None);
}

#[test]
fn nothing_to_move_writes_nothing() {
    let file = "[display]\ntv = \"pal\"\n";
    let mut machine = imported(file, &[]);
    let start = machine.start();
    assert_eq!(start.this_start, ThisStart::File);
    assert_eq!(machine.file.as_deref(), Some(file));
}

#[test]
fn a_missing_file_is_not_made_and_global_stays_the_choice() {
    let mut machine = Machine {
        global: [(DISPLAY_OUTPUT, "VGA-1".to_owned())].into_iter().collect(),
        ..Machine::default()
    };
    let start = machine.start();
    assert_eq!(value(&start), Some("VGA-1"));
    assert_eq!(machine.file, None);
    assert_eq!(
        machine.global.get(DISPLAY_OUTPUT).map(String::as_str),
        Some("VGA-1")
    );
    assert_eq!(machine.fingerprint, None);
}

#[test]
fn a_file_that_does_not_parse_writes_nothing_and_uses_auto() {
    let bad = "[display]\noutput = \"Composite-1\"\n[video\n";
    let mut machine = changed(bad, &[(DISPLAY_OUTPUT, "HDMI-A-1")]);
    let start = machine.start();
    assert_eq!(
        start.this_start,
        ThisStart::File,
        "the file read gives auto"
    );
    assert_eq!(machine.file.as_deref(), Some(bad));
    assert_eq!(machine.fingerprint, None);
    assert_eq!(
        machine.global.get(DISPLAY_OUTPUT).map(String::as_str),
        Some("HDMI-A-1")
    );
    // The first start that finds a file that parses runs every step.
    machine.file = Some(OLD_FILE.to_owned());
    let start = machine.start();
    assert_eq!(value(&start), Some("Composite-1"));
    assert_eq!(video_output(&machine).as_deref(), Some("Composite-1"));
    assert_eq!(machine.global.get(DISPLAY_OUTPUT), None);
}

#[test]
fn an_error_in_the_section_moves_nothing() {
    let file = "[display]\noutput = \"Composite-1\"\n[video]\nmonitr = \"x\"\n";
    let mut machine = changed(file, &[(DISPLAY_OUTPUT, "HDMI-A-1")]);
    let start = machine.start();
    assert_eq!(start.this_start, ThisStart::File);
    assert_eq!(machine.file.as_deref(), Some(file));
}

/// `[display] output` and a `[video]` section that the start refuses: a
/// monitor line with no output.
const MONITOR_ALONE: &str =
    "[display]\noutput = \"Composite-1\"\n[video]\nmonitor = \"15khz\" # mine\n";

#[test]
fn a_refused_section_moves_nothing_and_keeps_the_monitor_line() {
    for mut machine in [
        changed(MONITOR_ALONE, &[(DISPLAY_OUTPUT, "HDMI-A-1")]),
        imported(MONITOR_ALONE, &[(DISPLAY_OUTPUT, "HDMI-A-1")]),
    ] {
        let start = machine.start();
        assert_eq!(start.this_start, ThisStart::File);
        assert_eq!(
            machine.file.as_deref(),
            Some(MONITOR_ALONE),
            "byte for byte"
        );
        assert!(
            machine.global.contains_key(DISPLAY_OUTPUT),
            "the old place stays until the file is fixed"
        );
    }
}

#[test]
fn a_failed_write_keeps_the_old_places_and_uses_the_value() {
    let mut machine = changed(OLD_FILE, &[(DISPLAY_OUTPUT, "HDMI-A-1")]);
    // The inbox copy and its fingerprint, then the cut at the write.
    machine.cut = Some(2);
    let start = machine.start();
    assert_eq!(value(&start), Some("Composite-1"));
    assert_eq!(machine.file.as_deref(), Some(OLD_FILE));
    assert_eq!(
        machine.global.get(DISPLAY_OUTPUT).map(String::as_str),
        Some("Composite-1"),
        "the inbox copied the newer file value"
    );
}

#[test]
fn a_pi_dac_other_than_none_gives_a_notice_and_is_not_moved() {
    let file = "[display]\n\n\n\npi_dac = \"vga666\"\n";
    let mut machine = imported(file, &[]);
    let start = machine.start();
    assert_eq!(
        start.notices,
        [Notice {
            kind: NoticeKind::Info,
            text: "neptron.toml, line 5: [display] pi_dac is replaced by [video] output. It is ignored.".to_owned()
        }]
    );
    assert_eq!(machine.file.as_deref(), Some(file));
    let mut none = imported("[display]\npi_dac = \"none\"\n", &[]);
    assert!(none.start().notices.is_empty());
}

/// Each start from `machine`, cut after each number of effects, and then
/// a full start, gives the same choice and the same final state as a
/// start with no cut. A third start changes nothing. When `moves`, the
/// final state has no `display.output` in `global.toml`; else the file
/// stays byte for byte.
fn assert_every_cut_reads_correctly(name: &str, machine: &Machine, moves: bool) {
    let mut whole = machine.clone();
    let first = whole.start();
    let wanted = value(&first)
        .map(str::to_owned)
        .or_else(|| video_output(&whole))
        .unwrap_or_else(|| "auto".to_owned());
    if moves {
        assert_eq!(
            whole.global.get(DISPLAY_OUTPUT),
            None,
            "{name}: the old place in global.toml is cleared"
        );
    } else {
        assert_eq!(whole.file, machine.file, "{name}: the file is not touched");
    }
    for cut in 0..8 {
        let mut cut_machine = machine.clone();
        cut_machine.cut = Some(cut);
        cut_machine.start();
        cut_machine.cut = None;
        let next = cut_machine.start();
        let next_value = value(&next)
            .map(str::to_owned)
            .or_else(|| video_output(&cut_machine))
            .unwrap_or_else(|| "auto".to_owned());
        assert_eq!(next_value, wanted, "{name}: the start after the cut {cut}");
        assert_eq!(cut_machine.file, whole.file, "{name}: cut {cut}");
        assert_eq!(cut_machine.global, whole.global, "{name}: cut {cut}");
        assert_eq!(
            cut_machine.fingerprint, whole.fingerprint,
            "{name}: cut {cut}"
        );
        let settled = cut_machine.clone();
        cut_machine.start();
        assert_eq!(cut_machine.file, settled.file, "{name}: cut {cut}");
        assert_eq!(cut_machine.global, settled.global, "{name}: cut {cut}");
        assert_eq!(
            cut_machine.fingerprint, settled.fingerprint,
            "{name}: cut {cut}"
        );
    }
}

/// A machine that started once with an error in `[video]`, and whose
/// user then fixed the file.
fn fixed_after_an_error() -> Machine {
    let mut machine = changed(
        "[display]\noutput = \"Composite-1\"\n[video]\nmonitr = \"x\"\n",
        &[(DISPLAY_OUTPUT, "HDMI-A-1"), (DISPLAY_TV, "ntsc")],
    );
    machine.start();
    machine.file = Some("[display]\noutput = \"Composite-1\"\n[video]\n".to_owned());
    machine
}

#[test]
fn every_cut_of_every_start_state_reads_correctly() {
    let states = [
        (
            "a file newer than global",
            changed(
                OLD_FILE,
                &[(DISPLAY_OUTPUT, "HDMI-A-1"), (DISPLAY_TV, "ntsc")],
            ),
        ),
        (
            "a global newer than the file",
            imported(
                OLD_FILE,
                &[(DISPLAY_OUTPUT, "HDMI-A-2"), (DISPLAY_TV, "ntsc")],
            ),
        ),
        (
            "the global output alone",
            imported("[display]\ntv = \"pal\"\n", &[(DISPLAY_OUTPUT, "VGA-1")]),
        ),
        (
            "an imported file and an unset global",
            imported(OLD_FILE, &[(DISPLAY_TV, "ntsc")]),
        ),
        (
            "both places in a fresh file with no marks",
            Machine {
                file: Some(
                    "[display]\noutput = \"Composite-1\"\n[video]\noutput = \"HDMI-A-1\"\n"
                        .to_owned(),
                ),
                ..Machine::default()
            },
        ),
        (
            "an error in [video], then the fixed file",
            fixed_after_an_error(),
        ),
        (
            "an explicit auto in global",
            imported(OLD_FILE, &[(DISPLAY_OUTPUT, "auto"), (DISPLAY_TV, "ntsc")]),
        ),
        (
            "an explicit auto in global and nothing to move",
            imported("[display]\ntv = \"pal\"\n", &[(DISPLAY_OUTPUT, "auto")]),
        ),
    ];
    for (name, machine) in &states {
        assert_every_cut_reads_correctly(name, machine, true);
    }
    let refused = [
        (
            "[display] output and a monitor with no output, a changed file",
            changed(MONITOR_ALONE, &[(DISPLAY_OUTPUT, "HDMI-A-1")]),
        ),
        (
            "[display] output and a monitor with no output, a global output",
            imported(MONITOR_ALONE, &[(DISPLAY_OUTPUT, "HDMI-A-1")]),
        ),
        (
            "an empty file left by a cut, and a global output",
            imported("", &[(DISPLAY_OUTPUT, "VGA-1")]),
        ),
        (
            "a file of white space left by a cut, and a global output",
            imported(" \n\n", &[(DISPLAY_OUTPUT, "VGA-1")]),
        ),
        (
            "a monitor with no output and a global output",
            imported(
                "[video]\nmonitor = \"15khz\"\n",
                &[(DISPLAY_OUTPUT, "HDMI-A-1")],
            ),
        ),
    ];
    for (name, machine) in &refused {
        assert_every_cut_reads_correctly(name, machine, false);
    }
}

#[test]
fn a_menu_change_after_the_migration_is_not_copied_over() {
    let mut machine = changed(OLD_FILE, &[(DISPLAY_OUTPUT, "HDMI-A-1")]);
    machine.start();
    machine.global.insert(DISPLAY_TV, "ntsc".to_owned());
    machine.start();
    assert_eq!(
        machine.global.get(DISPLAY_TV).map(String::as_str),
        Some("ntsc"),
        "the removal of [display] output starts no new import"
    );
}

#[test]
fn a_write_of_the_section_starts_no_import() {
    let mut machine = changed(OLD_FILE, &[]);
    machine.start();
    machine.global.insert(DISPLAY_TV, "ntsc".to_owned());
    let text = machine.file.clone().expect("a file");
    machine.file =
        Some(edit(&text, &VideoEdit::pick(&super::super::VideoChoice::Auto)).expect("edit"));
    machine.start();
    assert_eq!(
        machine.global.get(DISPLAY_TV).map(String::as_str),
        Some("ntsc")
    );
}
