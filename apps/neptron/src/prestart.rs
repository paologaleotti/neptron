//! What a process does before a backend opens the display: the migration
//! of the output of 0.1 (with the import of `neptron.toml`), the choice of
//! the video output of this start, and the settings that the backend
//! reads. The import comes first, so the first start after a change of
//! the file already opens the output that the file names.

use neptron_settings::{DISPLAY_MONITOR, Schema, Storage, Target};
use neptron_ui::snapshot::NoticeKind;

use crate::boot_file::{self, Imported};
use crate::boot_write::{BootPlatform, Remount};
use crate::display::AUTO;
use crate::paths::Paths;
use crate::video_output::{MachineFacts, StartChoice, migrate};
use crate::video_start::{choice_of, fit_notice};

/// The import, the video choice and the settings of the backend, read
/// once per process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prestart {
    /// What the import and the migration found, for the notices and the
    /// log of the run.
    pub imported: Imported,
    /// The video output of this start, checked against `facts`.
    pub video: StartChoice,
    /// What the start knows of the machine.
    pub facts: MachineFacts,
    /// `display.monitor`, `auto` when unset.
    pub monitor: String,
}

/// Runs the migration of the output of 0.1 on the machine of `facts`,
/// which also imports `neptron.toml`, then chooses the video output of
/// this start and reads the global settings that the backend needs. A
/// settings file that cannot be read gives `auto`; the boot of the shell
/// reports it.
pub fn prepare(paths: &Paths, facts: MachineFacts, mount: &mut impl Remount) -> Prestart {
    let marker = BootPlatform::of_model(facts.model).marker();
    let migrated = migrate(paths, marker, &facts, mount);
    let file = boot_file::read(&paths.boot_file());
    let video = choice_of(&migrated.this_start, &file, &facts);
    let mut imported = Imported {
        log: migrated.log,
        ..Imported::default()
    };
    for notice in migrated.notices.iter().chain(&video.notices) {
        let text = fit_notice(&notice.text);
        if text != notice.text {
            imported.log.push(notice.text.clone());
        }
        match notice.kind {
            NoticeKind::Info => imported.info.push(text),
            _ => imported.problems.push(text),
        }
    }
    let schema = Schema::builtin();
    let storage = Storage::new(paths.config());
    let monitor = storage
        .load(&schema, Target::Global)
        .ok()
        .and_then(|l| l.parsed.layer.get(DISPLAY_MONITOR).map(ToString::to_string))
        .unwrap_or_else(|| AUTO.to_owned());
    Prestart {
        imported,
        video,
        facts,
        monitor,
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::boot_write::PI_MARKER;
    use crate::video_output::{Card, Model, Open};

    /// A boot partition that is mounted read-write.
    struct Writable;

    impl Remount for Writable {
        fn read_only(&self, _: &Path) -> std::io::Result<bool> {
            Ok(false)
        }

        fn remount(&mut self, _: &Path, _: bool) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn paths(root: &Path) -> Paths {
        Paths {
            share: root.join("share"),
            state: root.join("state"),
            data: root.join("data"),
            cores: root.join("cores"),
            run: root.join("run"),
            sysfs: root.join("sys"),
            boot: root.join("boot"),
        }
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("neptron-prestart-{name}-{}", std::process::id()));
        // A leftover of an earlier run with the same process id; absence is fine.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("boot")).expect("the folder");
        dir
    }

    #[test]
    fn the_first_start_plans_the_output_that_the_file_names() {
        let dir = folder("output");
        let paths = paths(&dir);
        std::fs::write(
            paths.boot_file(),
            "[display]\noutput = \"Composite-1\"\nmonitor = \"generic_15\"\n",
        )
        .expect("neptron.toml");
        std::fs::write(paths.boot.join(PI_MARKER), "").expect("config.txt");
        let facts = MachineFacts::new(Model::Pi3, vec![Card::new("card0", &["Composite-1"])]);
        let prestart = prepare(&paths, facts, &mut Writable);
        assert_eq!(
            prestart.video.applied.open,
            Open::Named {
                card: Some("card0".to_owned()),
                connector: "Composite-1".to_owned()
            }
        );
        assert_eq!(prestart.monitor, "generic_15");
        assert!(
            prestart.imported.problems.is_empty(),
            "{:?}",
            prestart.imported
        );
        let file = std::fs::read_to_string(paths.boot_file()).expect("neptron.toml");
        assert!(file.contains("[video]\noutput = \"Composite-1\""), "{file}");
        // The folder is the test's own; a failed removal leaves a temp folder.
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A refusal that lists the connectors of a PC with many cards is cut
    /// to one line, and the log of the run has it whole.
    #[test]
    fn a_long_refusal_is_one_line_and_the_log_has_it_whole() {
        let dir = folder("long");
        let paths = paths(&dir);
        std::fs::write(paths.boot_file(), "[video]\noutput = \"DP-9\"\n").expect("neptron.toml");
        std::fs::write(paths.boot.join(crate::boot_write::PC_MARKER), "").expect("bzImage");
        let cards: Vec<Card> = (0..4)
            .map(|n| {
                Card::new(
                    &format!("card{n}"),
                    &["HDMI-A-1", "DP-1", "DP-2", "DP-3", "VGA-1"],
                )
            })
            .collect();
        let prestart = prepare(&paths, MachineFacts::new(Model::Pc, cards), &mut Writable);
        let problem = &prestart.imported.problems[0];
        assert!(
            problem.chars().count() <= crate::video_start::NOTICE_MAX_CHARS,
            "{problem}"
        );
        assert!(problem.ends_with("See the log."), "{problem}");
        assert!(
            prestart
                .imported
                .log
                .iter()
                .any(|l| l.starts_with("neptron.toml, line 2:")
                    && l.ends_with("card3/VGA-1. The video output is auto.")),
            "{:?}",
            prestart.imported.log
        );
        // The folder is the test's own; a failed removal leaves a temp folder.
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A machine moved from 0.1 with `display.output` in `global.toml` and
    /// no `neptron.toml` (R5): the recovery unsets the old place, creates
    /// no file, and the next start is `auto`.
    #[test]
    fn the_recovery_unsets_the_old_place_so_the_next_start_is_auto() {
        use neptron_settings::{Change, DISPLAY_OUTPUT, Value};

        use crate::video_restart::{IncludeStep, RuleOutput};
        use crate::video_start::{BootFiles, IncludeOutcome, carry_out};

        let dir = folder("recover-old-place");
        let paths = paths(&dir);
        std::fs::write(paths.boot.join(crate::boot_write::PC_MARKER), "").expect("bzImage");
        let schema = Schema::builtin();
        let storage = Storage::new(paths.config());
        storage
            .apply(
                &schema,
                Target::Global,
                &[Change::Set {
                    key: DISPLAY_OUTPUT,
                    value: Value::Text("VGA-1".to_owned()),
                }],
            )
            .expect("global.toml");
        let facts = || MachineFacts::new(Model::Pc, vec![Card::new("card0", &["VGA-1", "DP-1"])]);
        let first = prepare(&paths, facts(), &mut Writable);
        assert_eq!(
            first.video.applied.open,
            Open::Named {
                card: Some("card0".to_owned()),
                connector: "VGA-1".to_owned()
            },
            "R5 keeps the old place for this start"
        );
        let mut mount = Writable;
        let mut files = BootFiles::new(
            &paths.boot,
            crate::boot_write::PC_MARKER,
            paths.video_restarts(),
            paths.config(),
            &mut mount,
        );
        let mut log = Vec::new();
        let outcome = carry_out(
            IncludeStep::Recover,
            first.video.applied,
            &first.facts,
            RuleOutput::Automatic,
            &mut files,
            &mut log,
        );
        assert!(
            matches!(outcome, IncludeOutcome::Recovered { .. }),
            "{outcome:?} {log:?}"
        );
        let global = storage.load(&schema, Target::Global).expect("global.toml");
        assert_eq!(global.parsed.layer.get(DISPLAY_OUTPUT), None);
        assert!(!paths.boot_file().exists(), "the recovery creates no file");
        let next = prepare(&paths, facts(), &mut Writable);
        assert_eq!(next.video.applied.open, Open::Rule);
        // The folder is the test's own; a failed removal leaves a temp folder.
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn with_no_file_and_no_settings_both_keys_are_auto() {
        let dir = folder("none");
        let facts = MachineFacts::new(Model::Pc, Vec::new());
        let prestart = prepare(&paths(&dir), facts, &mut Writable);
        assert_eq!(prestart.video.applied.open, Open::Rule);
        assert_eq!(prestart.monitor, AUTO);
        // The folder is the test's own; a failed removal leaves a temp folder.
        let _ = std::fs::remove_dir_all(&dir);
    }
}
