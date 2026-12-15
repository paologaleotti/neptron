use std::path::PathBuf;

use super::*;

const THIS_BOOT: &str = "0f6c8d2e-4b1a-4c3e-9a7d-2e5f1b8c6a90";
const OTHER_BOOT: &str = "7a1e9c44-0d2b-4f68-b3c1-95e07d2a4f1b";

/// A fresh folder for one test, removed when the guard drops.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "neptron-clock-records-{}-{name}",
            std::process::id()
        ));
        // A leftover of an earlier run with the same process id; absence is fine.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the folder");
        Self(dir)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // The folder is in the temp folder: a leftover costs nothing.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_record_of_this_boot_is_a_fault() {
    assert_eq!(
        state_verdict(
            &StateRecord::Boot(THIS_BOOT.to_owned()),
            &Ok(THIS_BOOT.to_owned())
        ),
        StateVerdict::Fault
    );
    assert_eq!(
        state_verdict(
            &StateRecord::Boot(THIS_BOOT.to_uppercase()),
            &Ok(THIS_BOOT.to_owned())
        ),
        StateVerdict::Fault,
        "a boot id compares with no regard to case"
    );
}

#[test]
fn a_record_of_another_boot_is_stale() {
    let verdict = state_verdict(
        &StateRecord::Boot(OTHER_BOOT.to_owned()),
        &Ok(THIS_BOOT.to_owned()),
    );
    assert_eq!(verdict, StateVerdict::Clear);
    assert!(!verdict.is_fault());
}

#[test]
fn a_record_with_no_boot_id_to_compare_is_a_fault() {
    let unread = Err("boot_id: no such file".to_owned());
    assert_eq!(
        state_verdict(&StateRecord::Boot(OTHER_BOOT.to_owned()), &unread),
        StateVerdict::Fault
    );
    assert_eq!(
        state_verdict(&StateRecord::Damaged("no boot id".to_owned()), &unread),
        StateVerdict::Fault,
        "a damaged record with no boot id to write stays a fault"
    );
    assert_eq!(
        state_verdict(&StateRecord::Absent, &unread),
        StateVerdict::Clear,
        "no record is no fault"
    );
}

#[test]
fn a_damaged_record_is_a_fault_that_the_start_replaces() {
    let verdict = state_verdict(
        &StateRecord::Damaged("no boot id".to_owned()),
        &Ok(THIS_BOOT.to_owned()),
    );
    assert!(verdict.is_fault());
    assert_eq!(
        verdict,
        StateVerdict::Replace {
            boot_id: THIS_BOOT.to_owned()
        }
    );
}

#[test]
fn no_record_is_no_fault() {
    assert_eq!(
        state_verdict(&StateRecord::Absent, &Ok(THIS_BOOT.to_owned())),
        StateVerdict::Clear
    );
}

#[test]
fn only_a_uuid_on_the_first_line_is_a_boot_id() {
    assert_eq!(
        parse_boot_id(format!("{THIS_BOOT}\n").as_bytes()),
        Some(THIS_BOOT.to_owned())
    );
    assert_eq!(
        parse_boot_id(&state_record_bytes(THIS_BOOT, "the clock")),
        Some(THIS_BOOT.to_owned())
    );
    for damaged in [
        &b""[..],
        b"\n",
        b"not a boot id\n",
        b"0f6c8d2e-4b1a-4c3e-9a7d-2e5f1b8c6a9\n",
        b"0f6c8d2e-4b1a-4c3e-9a7d-2e5f1b8c6a900\n",
        b"0f6c8d2e+4b1a-4c3e-9a7d-2e5f1b8c6a90\n",
        b"0f6c8d2e-4b1a-4c3e-9a7d-2e5f1b8c6a9g\n",
        b"\xff\xfe",
    ] {
        assert_eq!(parse_boot_id(damaged), None, "{damaged:?}");
    }
}

#[test]
fn the_state_record_is_written_only_when_the_run_record_fails() {
    let mut state_called = false;
    assert_eq!(
        write_walls(
            || Ok(()),
            || {
                state_called = true;
                Ok(())
            }
        ),
        Ok(())
    );
    assert!(!state_called, "wall 2 waits for wall 1 to fail");
    assert_eq!(
        write_walls(|| Err("run: full".to_owned()), || Ok(())),
        Ok(())
    );
    assert_eq!(
        write_walls(
            || Err("run: full".to_owned()),
            || Err("state: read-only".to_owned())
        ),
        Err("run: full; state: read-only".to_owned())
    );
}

#[test]
fn the_state_record_reads_back_by_its_boot_id() {
    let folder = Folder::new("state");
    let path = folder.0.join("video").join("board-clock-fault");
    assert_eq!(read_state_record(&path), StateRecord::Absent);
    write_state_record(&path, THIS_BOOT, "the clock").expect("the write");
    assert_eq!(
        read_state_record(&path),
        StateRecord::Boot(THIS_BOOT.to_owned())
    );
    std::fs::write(&path, b"garbage\n").expect("a damaged record");
    assert!(matches!(read_state_record(&path), StateRecord::Damaged(_)));
    let limit = usize::try_from(STATE_RECORD_LIMIT_BYTES).expect("a small limit");
    let mut large = state_record_bytes(THIS_BOOT, "the clock");
    large.resize(limit + 1, b'x');
    std::fs::write(&path, &large).expect("a large record");
    let StateRecord::Damaged(reason) = read_state_record(&path) else {
        panic!("a record over the limit is damaged");
    };
    assert!(reason.contains("more than"), "{reason}");
}

#[test]
fn a_folder_in_place_of_the_record_is_damaged() {
    let folder = Folder::new("folder");
    let path = folder.0.join("board-clock-fault");
    std::fs::create_dir_all(&path).expect("a folder in place of the record");
    assert!(matches!(read_state_record(&path), StateRecord::Damaged(_)));
    assert!(
        write_state_record(&path, THIS_BOOT, "the clock").is_err(),
        "the replace fails, so the record stays a fault"
    );
}

#[test]
fn the_boot_id_reads_from_its_file() {
    let folder = Folder::new("boot-id");
    let path = folder.0.join("boot_id");
    let missing = read_boot_id(&path).expect_err("no file");
    assert!(missing.contains("boot_id"), "{missing}");
    std::fs::write(&path, format!("{THIS_BOOT}\n")).expect("the file");
    assert_eq!(read_boot_id(&path), Ok(THIS_BOOT.to_owned()));
    std::fs::write(&path, "nonsense\n").expect("the file");
    assert!(read_boot_id(&path).is_err());
}

#[test]
fn the_walls_write_the_state_record_when_the_run_folder_fails() {
    let folder = Folder::new("walls");
    let state = folder.0.join("state").join("board-clock-fault");
    let blocked = folder.0.join("run");
    std::fs::create_dir_all(blocked.join("board-clock-fault")).expect("a folder in the way");
    let run = blocked.join("board-clock-fault");
    record_fault_walls(&run, &state, &Ok(THIS_BOOT.to_owned()), "the clock").expect("wall 2 holds");
    assert_eq!(
        read_state_record(&state),
        StateRecord::Boot(THIS_BOOT.to_owned())
    );
    let fresh = folder.0.join("fresh").join("board-clock-fault");
    let error = record_fault_walls(&run, &fresh, &Err("no proc".to_owned()), "the clock")
        .expect_err("no wall holds");
    assert!(error.contains("no boot id"), "{error}");
    assert_eq!(read_state_record(&fresh), StateRecord::Absent);
}
