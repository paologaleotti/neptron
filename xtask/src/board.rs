//! The rules of the task board, `docs/taskboard.toml`, as its header and
//! run rule 22 state them. `cargo xtask rules` and tier 0 run the check.

use std::collections::{BTreeMap, BTreeSet};

use toml::{Table, Value};

/// Path of the task board, relative to the repository root.
pub const BOARD_PATH: &str = "docs/taskboard.toml";

/// The release of a task that has no release yet.
pub const LATER: &str = "later";

/// The states a release can have.
pub const RELEASE_STATES: &[&str] = &["released", "current", "planned"];

/// The states a task can have.
pub const STATUSES: &[&str] = &["pending", "in_progress", "merged", "dropped"];

/// The states of a task that is not done.
pub const OPEN_STATUSES: &[&str] = &["pending", "in_progress"];

/// The keys of the board itself.
pub const BOARD_KEYS: &[&str] = &["release", "task"];

/// The keys of a `[[release]]` entry.
pub const RELEASE_KEYS: &[&str] = &["version", "state", "tag"];

/// The keys of a `[[task]]` entry.
pub const TASK_KEYS: &[&str] = &[
    "id", "wave", "release", "name", "owns", "needs", "gate", "status", "priority",
];

/// Checks the text of the task board and returns the violations, one line
/// each. A board that does not parse gives one violation.
pub fn check(text: &str) -> Vec<String> {
    let board: Table = match toml::from_str(text) {
        Ok(board) => board,
        Err(e) => return vec![format!("{BOARD_PATH} does not parse: {e}")],
    };
    let mut v = Vec::new();
    unknown_keys(&board, BOARD_KEYS, "the board", &mut v);
    let releases = releases(&board, &mut v);
    let tasks = tasks(&board, &mut v);
    check_releases(&releases, &mut v);
    check_tasks(&tasks, &releases, &mut v);
    check_priorities(&tasks, &releases, &mut v);
    v
}

/// One `[[release]]` entry.
struct Release<'a> {
    version: &'a str,
    state: &'a str,
}

/// One `[[task]]` entry, with the fields that the rules read.
struct Task<'a> {
    id: &'a str,
    release: &'a str,
    status: &'a str,
    priority: Option<&'a Value>,
    needs: Vec<&'a str>,
}

impl Task<'_> {
    fn is_open(&self) -> bool {
        OPEN_STATUSES.contains(&self.status)
    }
}

fn entries<'a>(board: &'a Table, key: &str, v: &mut Vec<String>) -> Vec<&'a Table> {
    match board.get(key) {
        None => Vec::new(),
        Some(Value::Array(items)) => items
            .iter()
            .enumerate()
            .filter_map(|(i, item)| {
                let table = item.as_table();
                if table.is_none() {
                    v.push(format!("{key} entry {} is not a table", i + 1));
                }
                table
            })
            .collect(),
        Some(_) => {
            v.push(format!("{key} is not an array of tables"));
            Vec::new()
        }
    }
}

/// A misspelt key would hide its field from every rule, so each key must
/// be a known one.
fn unknown_keys(table: &Table, known: &[&str], what: &str, v: &mut Vec<String>) {
    for key in table.keys() {
        if !known.contains(&key.as_str()) {
            v.push(format!("{what} has the unknown key {key:?}"));
        }
    }
}

fn text<'a>(table: &'a Table, key: &str, what: &str, v: &mut Vec<String>) -> Option<&'a str> {
    let value = table.get(key).and_then(Value::as_str);
    if value.is_none() {
        v.push(format!("{what} has no text field {key:?}"));
    }
    value
}

fn releases<'a>(board: &'a Table, v: &mut Vec<String>) -> Vec<Release<'a>> {
    entries(board, "release", v)
        .into_iter()
        .enumerate()
        .filter_map(|(i, r)| {
            let what = format!("release entry {}", i + 1);
            let version = text(r, "version", &what, v)?;
            let what = format!("release {version}");
            unknown_keys(r, RELEASE_KEYS, &what, v);
            let state = text(r, "state", &what, v)?;
            if state == "released" {
                text(r, "tag", &what, v);
            }
            Some(Release { version, state })
        })
        .collect()
}

fn tasks<'a>(board: &'a Table, v: &mut Vec<String>) -> Vec<Task<'a>> {
    entries(board, "task", v)
        .into_iter()
        .enumerate()
        .filter_map(|(i, t)| {
            let id = text(t, "id", &format!("task entry {}", i + 1), v)?;
            let what = format!("task {id}");
            unknown_keys(t, TASK_KEYS, &what, v);
            let release = text(t, "release", &what, v);
            let status = text(t, "status", &what, v);
            let needs = match t.get("needs") {
                None => Vec::new(),
                Some(Value::Array(needs)) => needs
                    .iter()
                    .filter_map(|n| {
                        let need = n.as_str();
                        if need.is_none() {
                            v.push(format!(
                                "{what}: a needs entry is a {}, not text",
                                n.type_str()
                            ));
                        }
                        need
                    })
                    .collect(),
                Some(other) => {
                    v.push(format!(
                        "{what}: needs is a {}, not an array",
                        other.type_str()
                    ));
                    Vec::new()
                }
            };
            Some(Task {
                id,
                release: release?,
                status: status?,
                priority: t.get("priority"),
                needs,
            })
        })
        .collect()
}

fn check_releases(releases: &[Release<'_>], v: &mut Vec<String>) {
    let mut versions = BTreeSet::new();
    for r in releases {
        if !versions.insert(r.version) {
            v.push(format!("release {} is listed twice", r.version));
        }
        if !RELEASE_STATES.contains(&r.state) {
            v.push(format!(
                "release {} has the state {:?}, not one of {RELEASE_STATES:?}",
                r.version, r.state
            ));
        }
    }
    let current: Vec<&str> = releases
        .iter()
        .filter(|r| r.state == "current")
        .map(|r| r.version)
        .collect();
    if current.len() != 1 {
        v.push(format!(
            "exactly one release must be current, not {}: {current:?}",
            current.len()
        ));
    }
}

fn check_tasks(tasks: &[Task<'_>], releases: &[Release<'_>], v: &mut Vec<String>) {
    let states: BTreeMap<&str, &str> = releases.iter().map(|r| (r.version, r.state)).collect();
    let mut ids = BTreeSet::new();
    for t in tasks {
        if !ids.insert(t.id) {
            v.push(format!("task id {} is used twice", t.id));
        }
    }
    for t in tasks {
        if !STATUSES.contains(&t.status) {
            v.push(format!(
                "task {} has the status {:?}, not one of {STATUSES:?}",
                t.id, t.status
            ));
        }
        match states.get(t.release) {
            None if t.release != LATER => v.push(format!(
                "task {} has the release {:?}, which is not listed and is not {LATER:?}",
                t.id, t.release
            )),
            Some(&"released") if t.is_open() => v.push(format!(
                "task {} is {} in the released version {}",
                t.id, t.status, t.release
            )),
            _ => {}
        }
        for need in &t.needs {
            if !ids.contains(need) {
                v.push(format!("task {} needs {need}, which is not a task", t.id));
            }
        }
    }
}

fn check_priorities(tasks: &[Task<'_>], releases: &[Release<'_>], v: &mut Vec<String>) {
    let current: Vec<&str> = releases
        .iter()
        .filter(|r| r.state == "current")
        .map(|r| r.version)
        .collect();
    let mut seen: BTreeMap<i64, &str> = BTreeMap::new();
    for t in tasks {
        let Some(value) = t.priority else {
            // The next task to start is the open one with the lowest
            // number, so an open task of the current release with no
            // number is never picked.
            if t.is_open() && current.contains(&t.release) {
                v.push(format!(
                    "task {} is {} in the current release {} but has no priority",
                    t.id, t.status, t.release
                ));
            }
            continue;
        };
        if !t.is_open() {
            v.push(format!("task {} has a priority but is {}", t.id, t.status));
        }
        if !current.contains(&t.release) {
            v.push(format!(
                "task {} has a priority but its release {} is not the current one",
                t.id, t.release
            ));
        }
        let Some(priority) = value.as_integer() else {
            v.push(format!(
                "task {} has a priority that is a {}, not an integer",
                t.id,
                value.type_str()
            ));
            continue;
        };
        if let Some(other) = seen.insert(priority, t.id) {
            v.push(format!(
                "tasks {other} and {} both have the priority {priority}",
                t.id
            ));
        }
    }
    for (expected, (&priority, id)) in (1..).zip(&seen) {
        if priority != expected {
            v.push(format!(
                "the priorities are not 1 to {} with no gap: task {id} has {priority} where {expected} is next",
                seen.len()
            ));
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    const GOOD: &str = r#"
[[release]]
version = "0.1"
state = "released"
tag = "v0.1"

[[release]]
version = "0.2"
state = "current"

[[release]]
version = "0.3"
state = "planned"

[[task]]
id = "T01"
release = "0.1"
needs = []
status = "merged"

[[task]]
id = "T101"
release = "0.2"
needs = ["T01"]
status = "in_progress"
priority = 1

[[task]]
id = "T102"
release = "0.2"
needs = ["T101"]
status = "pending"
priority = 2

[[task]]
id = "T103"
release = "0.3"
needs = []
status = "pending"

[[task]]
id = "T104"
release = "later"
needs = []
status = "dropped"
"#;

    /// The good board with `from` replaced by `to` once.
    fn changed(from: &str, to: &str) -> String {
        assert_eq!(GOOD.matches(from).count(), 1, "{from}");
        GOOD.replacen(from, to, 1)
    }

    /// Asserts one violation that contains `part`.
    fn fails_with(board: &str, part: &str) {
        let v = check(board);
        assert_eq!(v.len(), 1, "{v:?}");
        assert!(v[0].contains(part), "{v:?}");
    }

    #[test]
    fn a_board_that_keeps_every_rule_passes() {
        assert_eq!(check(GOOD), Vec::<String>::new());
    }

    #[test]
    fn the_board_of_the_repository_passes() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join(BOARD_PATH);
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(check(&text), Vec::<String>::new());
    }

    #[test]
    fn a_board_that_does_not_parse_fails() {
        fails_with("[[task]\nid = 1", "does not parse");
    }

    #[test]
    fn no_current_release_fails() {
        let v = check(&changed("state = \"current\"", "state = \"planned\""));
        assert!(
            v.contains(&"exactly one release must be current, not 0: []".to_owned()),
            "{v:?}"
        );
    }

    #[test]
    fn two_current_releases_fail() {
        let v = check(&changed("state = \"planned\"", "state = \"current\""));
        assert!(
            v.iter()
                .any(|l| l.contains("exactly one release must be current, not 2")),
            "{v:?}"
        );
    }

    #[test]
    fn an_unknown_release_state_fails() {
        fails_with(
            &changed("state = \"planned\"", "state = \"next\""),
            "release 0.3 has the state \"next\"",
        );
    }

    #[test]
    fn a_task_in_an_unlisted_release_fails() {
        fails_with(
            &changed("release = \"0.3\"", "release = \"0.4\""),
            "task T103 has the release \"0.4\"",
        );
    }

    #[test]
    fn a_task_without_a_release_fails() {
        fails_with(
            &changed("release = \"0.3\"\n", ""),
            "task T103 has no text field \"release\"",
        );
    }

    #[test]
    fn an_open_task_in_a_released_version_fails() {
        fails_with(
            &changed(
                "release = \"0.1\"\nneeds = []\nstatus = \"merged\"",
                "release = \"0.1\"\nneeds = []\nstatus = \"pending\"",
            ),
            "task T01 is pending in the released version 0.1",
        );
    }

    #[test]
    fn a_priority_on_a_done_task_fails() {
        fails_with(
            &changed(
                "status = \"pending\"\npriority = 2",
                "status = \"merged\"\npriority = 2",
            ),
            "task T102 has a priority but is merged",
        );
    }

    #[test]
    fn a_priority_outside_the_current_release_fails() {
        let board = changed(
            "release = \"0.3\"\nneeds = []\nstatus = \"pending\"",
            "release = \"0.3\"\nneeds = []\nstatus = \"pending\"\npriority = 3",
        );
        fails_with(&board, "task T103 has a priority but its release 0.3");
    }

    #[test]
    fn a_gap_in_the_priorities_fails() {
        fails_with(
            &changed("priority = 2", "priority = 3"),
            "task T102 has 3 where 2 is next",
        );
    }

    #[test]
    fn priorities_that_do_not_start_at_one_fail() {
        let board = changed("priority = 1", "priority = 3");
        let v = check(&board);
        assert!(
            v.iter()
                .any(|l| l.contains("task T102 has 2 where 1 is next")),
            "{v:?}"
        );
    }

    #[test]
    fn a_priority_used_twice_fails() {
        let v = check(&changed("priority = 2", "priority = 1"));
        assert!(
            v.iter()
                .any(|l| l.contains("tasks T101 and T102 both have the priority 1")),
            "{v:?}"
        );
    }

    #[test]
    fn a_priority_that_is_not_an_integer_fails() {
        let v = check(&changed("priority = 2", "priority = \"2\""));
        assert!(
            v.iter()
                .any(|l| l.contains("task T102 has a priority that is a string")),
            "{v:?}"
        );
    }

    #[test]
    fn an_open_task_of_the_current_release_without_a_priority_fails() {
        fails_with(
            &changed("priority = 2\n", ""),
            "task T102 is pending in the current release 0.2 but has no priority",
        );
    }

    #[test]
    fn a_priority_on_a_later_task_fails() {
        let board = changed(
            "release = \"later\"\nneeds = []\nstatus = \"dropped\"",
            "release = \"later\"\nneeds = []\nstatus = \"pending\"\npriority = 3",
        );
        fails_with(&board, "task T104 has a priority but its release later");
    }

    #[test]
    fn a_priority_on_a_dropped_task_fails() {
        fails_with(
            &changed(
                "status = \"pending\"\npriority = 2",
                "status = \"dropped\"\npriority = 2",
            ),
            "task T102 has a priority but is dropped",
        );
    }

    #[test]
    fn a_released_version_without_a_tag_fails() {
        fails_with(
            &changed("tag = \"v0.1\"\n", ""),
            "release 0.1 has no text field \"tag\"",
        );
    }

    #[test]
    fn an_unknown_task_key_fails() {
        fails_with(
            &changed("priority = 2", "priorty = 2\npriority = 2"),
            "task T102 has the unknown key \"priorty\"",
        );
    }

    #[test]
    fn a_misspelt_priority_is_not_a_priority() {
        let v = check(&changed("priority = 2", "priorty = 2"));
        assert!(
            v.contains(&"task T102 has the unknown key \"priorty\"".to_owned()),
            "{v:?}"
        );
        assert!(
            v.iter()
                .any(|l| l.contains("task T102 is pending") && l.contains("no priority")),
            "{v:?}"
        );
    }

    #[test]
    fn an_unknown_release_key_fails() {
        fails_with(
            &changed(
                "state = \"planned\"",
                "state = \"planned\"\ndate = \"2027\"",
            ),
            "release 0.3 has the unknown key \"date\"",
        );
    }

    #[test]
    fn an_unknown_board_key_fails() {
        fails_with(
            &format!("{GOOD}\n[[tasks]]\nid = \"T105\"\n"),
            "the board has the unknown key \"tasks\"",
        );
    }

    #[test]
    fn an_unknown_status_fails() {
        for status in ["in_review", "blocked", "done"] {
            fails_with(
                &changed("status = \"dropped\"", &format!("status = \"{status}\"")),
                &format!("task T104 has the status \"{status}\""),
            );
        }
    }

    #[test]
    fn an_id_used_twice_fails() {
        fails_with(
            &changed("id = \"T104\"", "id = \"T103\""),
            "task id T103 is used twice",
        );
    }

    #[test]
    fn a_need_that_names_no_task_fails() {
        fails_with(
            &changed("needs = [\"T101\"]", "needs = [\"T101\", \"T99\"]"),
            "task T102 needs T99, which is not a task",
        );
    }
}
