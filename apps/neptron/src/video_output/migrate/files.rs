//! The file side of the migration: it reads what the plan needs and
//! carries out its effects. It decides nothing.

use std::path::Path;

use neptron_settings::{Change, DISPLAY_OUTPUT, Schema, Storage, Target, Value};

use super::{Migrated, MigrationError, MigrationInput, MigrationIo, execute, plan};
use crate::atomic;
use crate::boot_file::{self, InboxState};
use crate::boot_write::Remount;
use crate::paths::Paths;
use crate::video_output::edit::VideoEdit;
use crate::video_output::facts::MachineFacts;
use crate::video_output::write::write;

/// The effects of the migration on the files of a machine.
pub struct FilesIo<'a, M: Remount> {
    /// The settings schema.
    pub schema: &'a Schema,
    /// The settings folder.
    pub storage: &'a Storage,
    /// The file of the inbox fingerprint.
    pub fingerprint_file: &'a Path,
    /// The boot partition.
    pub boot: &'a Path,
    /// The marker file of the boot partition.
    pub marker: &'static str,
    /// The shipped `neptron.toml`.
    pub template: &'a Path,
    /// The mount of the boot partition.
    pub mount: &'a mut M,
}

impl<M: Remount> MigrationIo for FilesIo<'_, M> {
    fn copy_inbox(&mut self, changes: &[(&'static str, Value)]) -> Result<(), MigrationError> {
        let changes: Vec<Change<'_>> = changes
            .iter()
            .map(|(key, value)| Change::Set {
                key,
                value: value.clone(),
            })
            .collect();
        self.storage
            .apply(self.schema, Target::Global, &changes)
            .map_err(MigrationError::Settings)
    }

    fn store_fingerprint(&mut self, fingerprint: &str) -> Result<(), MigrationError> {
        atomic::write(self.fingerprint_file, format!("{fingerprint}\n").as_bytes()).map_err(
            |source| MigrationError::Fingerprint {
                path: self.fingerprint_file.to_owned(),
                source,
            },
        )
    }

    fn write_file(&mut self, edit: &VideoEdit) -> Result<String, MigrationError> {
        Ok(write(self.boot, self.marker, self.template, edit, self.mount)?.text)
    }

    fn unset_global_output(&mut self) -> Result<(), MigrationError> {
        self.storage
            .apply(
                self.schema,
                Target::Global,
                &[Change::Unset {
                    key: DISPLAY_OUTPUT,
                }],
            )
            .map_err(MigrationError::Settings)
    }
}

/// Runs the migration of the output of 0.1 on the files of `paths`: the
/// boot partition with its `marker`, the state folder and the settings,
/// on the machine of `facts`.
pub fn migrate(
    paths: &Paths,
    marker: &'static str,
    facts: &MachineFacts,
    mount: &mut impl Remount,
) -> Migrated {
    let schema = Schema::builtin();
    let storage = Storage::new(paths.config());
    let file = boot_file::read(&paths.boot_file());
    let fingerprint = stored(&paths.inbox_fingerprint());
    let old_hash = stored(&paths.boot_file_hash());
    let mut log = Vec::new();
    let global_output = match storage.load(&schema, Target::Global) {
        Ok(loaded) => {
            // An issue with no key is about the whole file: its values
            // are lost for this start, display.output too.
            for issue in loaded.parsed.issues.iter().filter(|i| i.key.is_none()) {
                log.push(format!(
                    "global.toml cannot be loaded ({}); the migration counts display.output as unset",
                    issue.kind
                ));
            }
            loaded
                .parsed
                .layer
                .get(DISPLAY_OUTPUT)
                .map(ToString::to_string)
        }
        Err(e) => {
            log.push(format!(
                "global.toml cannot be loaded ({e}); the migration counts display.output as unset"
            ));
            None
        }
    };
    let input = MigrationInput {
        file: &file,
        inbox: InboxState {
            fingerprint: fingerprint.as_deref(),
            old_hash: old_hash.as_deref(),
        },
        global_output: global_output.as_deref(),
        facts,
    };
    let plan = plan(&schema, &input);
    let boot = paths.boot.clone();
    let fingerprint_file = paths.inbox_fingerprint();
    let template = paths.boot_template();
    let mut io = FilesIo {
        schema: &schema,
        storage: &storage,
        fingerprint_file: &fingerprint_file,
        boot: &boot,
        marker,
        template: &template,
        mount,
    };
    let mut migrated = execute(plan, &mut io);
    log.append(&mut migrated.log);
    migrated.log = log;
    migrated
}

/// A stored hash, trimmed, or `None` when it is missing or cannot be
/// read: an unreadable mark counts as no mark, so the inbox imports again
/// and never skips a change.
fn stored(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|text| text.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io;
    use std::path::PathBuf;

    use super::*;
    use crate::sha256;
    use crate::video_output::migrate::ThisStart;
    use crate::video_output::migrate::tests::pc;

    #[derive(Default)]
    struct WritableMount;

    impl Remount for WritableMount {
        fn read_only(&self, _: &Path) -> io::Result<bool> {
            Ok(false)
        }

        fn remount(&mut self, _: &Path, _: bool) -> io::Result<()> {
            Ok(())
        }
    }

    fn paths(name: &str) -> Paths {
        let root = std::env::temp_dir().join(format!(
            "neptron-video-migrate-{name}-{}",
            std::process::id()
        ));
        // A leftover of an earlier run with the same process id; absence is fine.
        let _ = fs::remove_dir_all(&root);
        let paths = Paths {
            share: root.join("share"),
            state: root.join("state"),
            data: root.join("data"),
            cores: root.join("cores"),
            run: root.join("run"),
            sysfs: root.join("sys"),
            boot: root.join("boot"),
        };
        fs::create_dir_all(&paths.boot).expect("boot");
        fs::create_dir_all(paths.config()).expect("config");
        fs::write(paths.boot.join("config.txt"), "").expect("marker");
        paths
    }

    /// Removes the folders of a test at its end.
    fn remove(paths: &Paths) {
        // A folder that stays is only a leftover in the temporary folder;
        // the next run of the same test removes it first.
        let _ = fs::remove_dir_all(root(paths));
    }

    fn root(paths: &Paths) -> PathBuf {
        paths.boot.parent().expect("a root").to_owned()
    }

    #[test]
    fn a_0_1_machine_moves_its_output_into_the_file() {
        let paths = paths("files");
        let file = "# mine\n[display]\noutput = \"Composite-1\"\ntv = \"pal\"\n";
        fs::write(paths.boot_file(), file).expect("the file");
        fs::write(
            paths.boot_file_hash(),
            format!("{}\n", sha256::hex(b"an older file")),
        )
        .expect("the old hash");
        fs::write(
            paths.config().join("global.toml"),
            "[display]\noutput = \"HDMI-A-1\"\n",
        )
        .expect("global");
        let migrated = migrate(&paths, "config.txt", &pc(), &mut WritableMount);
        assert_eq!(
            migrated.this_start,
            ThisStart::Value("Composite-1".to_owned())
        );
        let text = fs::read_to_string(paths.boot_file()).expect("the file");
        assert_eq!(
            text,
            "# mine\n[display]\ntv = \"pal\"\n\n[video]\noutput = \"Composite-1\"\n"
        );
        assert_eq!(
            fs::read_to_string(paths.boot.join("neptron.toml.bak")).expect("the copy"),
            file
        );
        let global = fs::read_to_string(paths.config().join("global.toml")).expect("global");
        assert!(!global.contains("output"), "{global}");
        assert!(global.contains("tv = \"pal\""), "{global}");
        assert_eq!(
            stored(&paths.inbox_fingerprint()),
            boot_file::fingerprint_of(&Schema::builtin(), &text)
        );
        // The next start changes nothing more.
        let again = migrate(&paths, "config.txt", &pc(), &mut WritableMount);
        assert_eq!(again.this_start, ThisStart::File);
        assert_eq!(
            fs::read_to_string(paths.boot_file()).expect("the file"),
            text
        );
        remove(&paths);
    }

    #[test]
    fn with_no_file_nothing_is_written_and_global_is_the_choice() {
        let paths = paths("no-file");
        fs::write(
            paths.config().join("global.toml"),
            "[display]\noutput = \"VGA-1\"\n",
        )
        .expect("global");
        let migrated = migrate(&paths, "config.txt", &pc(), &mut WritableMount);
        assert_eq!(migrated.this_start, ThisStart::Value("VGA-1".to_owned()));
        assert!(!paths.boot_file().exists());
        assert!(!paths.inbox_fingerprint().exists());
        remove(&paths);
    }

    /// An empty file left by a cut is a missing file: the migration
    /// writes nothing, and the `.bak` keeps the text of the user.
    #[test]
    fn an_empty_file_is_not_written_and_the_bak_stays() {
        let paths = paths("empty");
        let user = "# the text of the user\n[display]\noutput = \"VGA-1\"\n";
        fs::write(paths.boot_file(), "").expect("the file");
        fs::write(paths.boot.join("neptron.toml.bak"), user).expect("the bak");
        fs::write(
            paths.config().join("global.toml"),
            "[display]\noutput = \"VGA-1\"\n",
        )
        .expect("global");
        let migrated = migrate(&paths, "config.txt", &pc(), &mut WritableMount);
        assert_eq!(migrated.this_start, ThisStart::Value("VGA-1".to_owned()));
        assert_eq!(fs::read(paths.boot_file()).expect("the file"), b"");
        assert_eq!(
            fs::read_to_string(paths.boot.join("neptron.toml.bak")).expect("the bak"),
            user
        );
        remove(&paths);
    }

    #[test]
    fn a_global_file_that_cannot_load_is_logged() {
        let paths = paths("global-dir");
        fs::create_dir_all(paths.config().join("global.toml")).expect("a folder in its place");
        let migrated = migrate(&paths, "config.txt", &pc(), &mut WritableMount);
        assert!(
            migrated.log[0].starts_with("global.toml cannot be loaded ("),
            "{:?}",
            migrated.log
        );
        remove(&paths);
    }
}
