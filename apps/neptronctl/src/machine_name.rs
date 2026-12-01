//! `neptronctl machine-name`: the boot step that decides the name of the
//! machine on the network. It reads the hardware inputs, the stored name
//! and the setting, writes the stored name when it is missing or damaged,
//! writes the run file and the machine id for the services, and prints the
//! name. `S39neptron-name` runs it before the network starts.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use neptron_platform::{
    NameInputs, NameRecord, NameSetting, StoredName, automatic_name, had_old_name, name_in_use,
    name_setting, parse_stored_name, setting_from_global,
};

/// The stored automatic name, under the state folder.
pub const STORED_FILE: &str = "machine-name.toml";

/// The run file and the machine id, under `run/neptron`.
pub const RECORD_FILE: &str = "name.toml";

/// The machine id for `/etc/machine-id`, under `run/neptron`.
pub const MACHINE_ID_FILE: &str = "machine-id";

/// The largest input file that the step reads, in bytes. Each input is a
/// short line; a larger file is not one of them.
const INPUT_MAX_BYTES: u64 = 64 * 1024;

/// What failed. The name is printed even then: the step never leaves the
/// machine with no name.
#[derive(Debug, thiserror::Error)]
pub enum MachineNameError {
    /// A file of the run folder cannot be written.
    #[error("cannot write {path}: {source}")]
    Write {
        /// The file.
        path: PathBuf,
        /// The error.
        source: io::Error,
    },
    /// The name cannot be printed.
    #[error("cannot print the name: {0}")]
    Print(io::Error),
}

/// Runs the step under the root folder `root` (`/` on the image) and prints
/// the name on `out`. Problems that leave a usable name (a stored file that
/// cannot be written, a bad setting) go to `log` as lines.
///
/// # Errors
///
/// A run file that cannot be written, after the name is printed, or a
/// failed print.
pub fn run(root: &Path, out: &mut dyn Write, log: &mut dyn Write) -> Result<(), MachineNameError> {
    let state = root.join("state");
    let run_dir = root.join("run/neptron");
    let stored_path = state.join(STORED_FILE);
    let stored = read_text(&stored_path).map(|t| parse_stored_name(&t));
    let (stored, new_name) = match stored {
        Some(Ok(stored)) => (stored, false),
        other => {
            if let Some(Err(e)) = other {
                note(
                    log,
                    &format!("{}: {e}; the name is made again", stored_path.display()),
                );
            }
            let automatic = automatic_name(&read_inputs(root));
            let stored = StoredName {
                automatic: automatic.name,
                source: automatic.source,
                machine_id: automatic.machine_id,
            };
            let entries = state_entries(&state);
            let refs: Vec<&str> = entries.iter().map(String::as_str).collect();
            let old = had_old_name(&refs, false);
            if let Err(e) = write_atomic(&stored_path, &stored.to_text(), true) {
                note(log, &format!("cannot write {}: {e}", stored_path.display()));
            }
            (stored, old)
        }
    };
    let value = read_text(&state.join("config/global.toml")).and_then(|t| setting_from_global(&t));
    let setting = name_setting(value.as_deref());
    let refused = match &setting {
        NameSetting::Refused { value, error } => {
            note(
                log,
                &format!("network.name: {error}; the automatic name stays"),
            );
            Some(value.clone())
        }
        NameSetting::Automatic | NameSetting::Custom(_) => None,
    };
    let name = name_in_use(&setting, &stored.automatic);
    let record = NameRecord {
        name: name.clone(),
        automatic: stored.automatic.clone(),
        source: stored.source,
        new_name,
        refused,
    };
    writeln!(out, "{name}").map_err(MachineNameError::Print)?;
    let write = |file: &str, text: &str| {
        let path = run_dir.join(file);
        fs::create_dir_all(&run_dir)
            .and_then(|()| write_atomic(&path, text, false))
            .map_err(|source| MachineNameError::Write { path, source })
    };
    write(MACHINE_ID_FILE, &format!("{}\n", stored.machine_id))?;
    write(RECORD_FILE, &record.to_text())
}

/// The inputs of the automatic name under `root`.
pub fn read_inputs(root: &Path) -> NameInputs {
    NameInputs {
        pi_serial: read_text(&root.join("proc/device-tree/serial-number")),
        wired_ports: wired_addresses(&root.join("sys/class/net")),
        board_uuid: read_text(&root.join("sys/class/dmi/id/product_uuid")),
        random: random_bytes(&root.join("dev/urandom")),
    }
}

/// The addresses of the Ethernet ports `eth*` and `en*` (`type` 1), in the
/// order of the port names.
fn wired_addresses(net: &Path) -> Vec<String> {
    let mut ports: Vec<String> = fs::read_dir(net)
        .map(|dir| {
            dir.filter_map(Result::ok)
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|n| n.starts_with("eth") || n.starts_with("en"))
                .collect()
        })
        .unwrap_or_default();
    ports.sort();
    ports
        .iter()
        .filter(|p| {
            read_text(&net.join(p).join("type"))
                .as_deref()
                .map(str::trim)
                == Some("1")
        })
        .filter_map(|p| read_text(&net.join(p).join("address")))
        .collect()
}

/// 16 bytes of `urandom`. When it cannot be read, the time and the process
/// id: a weak value, and still the last resort of a machine with no other
/// input.
fn random_bytes(urandom: &Path) -> [u8; 16] {
    let mut bytes = [0u8; 16];
    let read = File::open(urandom).and_then(|mut f| f.read_exact(&mut bytes));
    if read.is_err() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        bytes = (nanos ^ u128::from(std::process::id()).rotate_left(64)).to_le_bytes();
    }
    bytes
}

/// The names in the state folder, empty when it cannot be read.
fn state_entries(state: &Path) -> Vec<String> {
    fs::read_dir(state)
        .map(|dir| {
            dir.filter_map(Result::ok)
                .filter_map(|e| e.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default()
}

/// The text of a small file, `None` when it is missing, cannot be read,
/// is too large or is not UTF-8.
fn read_text(path: &Path) -> Option<String> {
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(INPUT_MAX_BYTES + 1)
        .read_to_string(&mut text)
        .ok()?;
    (u64::try_from(text.len()).unwrap_or(u64::MAX) <= INPUT_MAX_BYTES).then_some(text)
}

/// Writes `text` to a temp file next to `path` and renames it over `path`.
/// With `durable`, the temp file and the folder are synced: the stored name
/// is user data on a disk. The run folder is RAM and needs no sync.
fn write_atomic(path: &Path, text: &str, durable: bool) -> io::Result<()> {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = path.with_file_name(format!(".{name}.{}.new", std::process::id()));
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp)?;
        file.write_all(text.as_bytes())?;
        if durable {
            file.sync_all()?;
        }
        fs::rename(&tmp, path)?;
        if durable && let Some(dir) = path.parent() {
            File::open(dir)?.sync_all()?;
        }
        Ok(())
    })();
    if result.is_err() {
        // The temp file may not exist; what matters is the error above.
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn note(log: &mut dyn Write, line: &str) {
    // The log is standard error, the last channel left; the name is
    // printed whatever happens to it.
    let _ = writeln!(log, "neptronctl machine-name: {line}");
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Root(PathBuf);

    impl Root {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("neptronctl-name-{name}-{}", std::process::id()));
            // A folder of an earlier run may be there or not.
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(dir.join("state")).unwrap();
            fs::create_dir_all(dir.join("dev")).unwrap();
            fs::write(
                dir.join("dev/urandom"),
                [0x7f, 0x3a, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9],
            )
            .unwrap();
            Self(dir)
        }

        fn put(&self, rel: &str, text: &str) {
            let path = self.0.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        fn port(&self, name: &str, kind: &str, address: &str) {
            self.put(&format!("sys/class/net/{name}/type"), &format!("{kind}\n"));
            self.put(
                &format!("sys/class/net/{name}/address"),
                &format!("{address}\n"),
            );
        }

        fn read(&self, rel: &str) -> String {
            fs::read_to_string(self.0.join(rel)).unwrap()
        }

        fn run(&self) -> (String, String) {
            let (mut out, mut log) = (Vec::new(), Vec::new());
            run(&self.0, &mut out, &mut log).unwrap();
            (
                String::from_utf8(out).unwrap(),
                String::from_utf8(log).unwrap(),
            )
        }

        fn record(&self) -> NameRecord {
            neptron_platform::parse_name_record(&self.read("run/neptron/name.toml")).unwrap()
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            // A folder left in the temp folder harms nothing.
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_pi_takes_its_serial_and_keeps_the_name() {
        let root = Root::new("pi");
        root.put("proc/device-tree/serial-number", "00000000a1b2c3d4\0");
        root.port("eth0", "1", "b8:27:eb:12:34:56");
        assert_eq!(root.run().0, "neptron-fd6b\n");
        let record = root.record();
        assert_eq!(record.source.key(), "pi-serial");
        assert!(!record.new_name);
        assert_eq!(
            root.read("run/neptron/machine-id"),
            "65effd0bd9d72030aceff911127f24cb\n"
        );
        assert!(
            root.read("state/machine-name.toml")
                .contains("neptron-fd6b")
        );
        root.put("proc/device-tree/serial-number", "11111111a1b2c3d4\0");
        assert_eq!(
            root.run().0,
            "neptron-fd6b\n",
            "a stored name never changes by itself"
        );
    }

    #[test]
    fn a_pc_takes_its_first_ethernet_port_then_its_board() {
        let root = Root::new("pc");
        root.port("wlan0", "1", "02:00:00:00:00:01");
        root.port("enp2s0", "1", "b8:27:eb:12:34:56");
        root.port("eth9", "772", "00:11:22:33:44:55");
        root.put(
            "sys/class/dmi/id/product_uuid",
            "4c4c4544-0042-3510-8051-b4c04f4e3732\n",
        );
        assert_eq!(root.run().0, "neptron-5ae3\n");
        let board = Root::new("board");
        board.put(
            "sys/class/dmi/id/product_uuid",
            "4c4c4544-0042-3510-8051-b4c04f4e3732\n",
        );
        assert_eq!(board.run().0, "neptron-d4cf\n");
    }

    #[test]
    fn a_machine_with_nothing_usable_takes_random_bits() {
        let root = Root::new("random");
        root.put(
            "sys/class/dmi/id/product_uuid",
            "03000200-0400-0500-0006-000700080009\n",
        );
        assert_eq!(root.run().0, "neptron-7f3a\n");
        assert_eq!(root.record().source.key(), "random");
    }

    #[test]
    fn a_damaged_stored_file_is_written_again() {
        let root = Root::new("damaged");
        root.put(
            "state/machine-name.toml",
            "version = 1\nautomatic = \"BAD\"\n",
        );
        root.put("proc/device-tree/serial-number", "00000000a1b2c3d4\0");
        let (out, log) = root.run();
        assert_eq!(out, "neptron-fd6b\n");
        assert!(log.contains("is made again"), "{log}");
        assert!(
            root.read("state/machine-name.toml")
                .contains("neptron-fd6b")
        );
        assert!(!root.record().new_name, "no config or cache folder");
    }

    #[test]
    fn a_custom_name_wins_and_a_bad_one_is_refused() {
        let root = Root::new("custom");
        root.put("proc/device-tree/serial-number", "00000000a1b2c3d4\0");
        root.put(
            "state/config/global.toml",
            "[network]\nname = \"neptron-den\"\n",
        );
        assert_eq!(root.run().0, "neptron-den\n");
        assert_eq!(root.record().automatic.as_str(), "neptron-fd6b");
        root.put(
            "state/config/global.toml",
            "[network]\nname = \"Living Room\"\n",
        );
        let (out, log) = root.run();
        assert_eq!(out, "neptron-fd6b\n");
        assert!(log.contains("network.name"), "{log}");
        assert_eq!(root.record().refused.as_deref(), Some("Living Room"));
    }

    #[test]
    fn a_used_state_with_no_stored_name_gets_the_new_name_flag_once() {
        let root = Root::new("migrate");
        root.put("state/config/global.toml", "");
        root.put("proc/device-tree/serial-number", "00000000a1b2c3d4\0");
        root.run();
        assert!(root.record().new_name);
        root.run();
        assert!(!root.record().new_name, "the next boot has the stored name");
    }

    #[test]
    fn two_machines_with_two_serials_get_two_names() {
        let a = Root::new("two-a");
        let b = Root::new("two-b");
        a.put("proc/device-tree/serial-number", "00000000a1b2c3d4\0");
        b.put("proc/device-tree/serial-number", "00000000a1b2c3d5\0");
        let (name_a, name_b) = (a.run().0, b.run().0);
        assert_ne!(name_a, name_b);
        assert_ne!(
            a.read("run/neptron/machine-id"),
            b.read("run/neptron/machine-id")
        );
    }

    #[test]
    fn a_run_folder_that_cannot_be_written_still_prints_the_name() {
        let root = Root::new("norun");
        root.put("run", "a file, not a folder");
        let (mut out, mut log) = (Vec::new(), Vec::new());
        let result = run(&root.0, &mut out, &mut log);
        assert!(
            matches!(result, Err(MachineNameError::Write { .. })),
            "{result:?}"
        );
        assert_eq!(String::from_utf8(out).unwrap(), "neptron-7f3a\n");
    }
}
