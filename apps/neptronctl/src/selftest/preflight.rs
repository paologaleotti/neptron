//! The checks before the first modeset: the person confirmed this profile,
//! there is a mode to show, and the frontend does not hold the display.

use std::path::Path;

use neptron_types::{MonitorKind, MonitorProfile, TvStandard};

/// The process names of the frontend and the launcher. While one of them
/// runs, it holds the DRM device, and the self-test must not take it.
pub const FRONTEND_PROCESSES: [&str; 2] = ["neptron", "neptron-launch"];

/// What the system shows about the frontend.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Frontend {
    /// The control socket accepts a connection.
    pub socket_answers: bool,
    /// The names of the running processes.
    pub processes: Vec<String>,
    /// `NEPTRON_DRM_FD` is set: the tool runs under the launcher.
    pub under_launcher: bool,
}

/// Why the run on a display must not start, or `None` when it can.
pub fn refusal(
    confirmed: &str,
    profile_id: &str,
    modes: usize,
    frontend: &Frontend,
) -> Option<String> {
    if confirmed != profile_id {
        return Some(format!(
            "the confirmation names {confirmed:?}, but the profile is {profile_id:?}; run the \
             dry run, check the ranges against the monitor, and name the profile it prints"
        ));
    }
    if frontend.under_launcher {
        return Some(
            "NEPTRON_DRM_FD is set: the self-test runs with the frontend and the launcher \
             stopped, and opens the device itself; the launcher would start it again after a \
             failure"
                .to_owned(),
        );
    }
    if frontend.socket_answers {
        return Some(
            "the frontend answers on the control socket; stop the frontend and the launcher \
             first"
                .to_owned(),
        );
    }
    if let Some(name) = frontend
        .processes
        .iter()
        .find(|p| FRONTEND_PROCESSES.contains(&p.as_str()))
    {
        return Some(format!(
            "the process {name} runs and holds the display; stop the frontend and the launcher \
             first"
        ));
    }
    if modes == 0 {
        return Some("the profile and the GPU give no test mode".to_owned());
    }
    None
}

/// The prefix of the name of every `DPI` connector of DRM.
pub const DPI_CONNECTOR_PREFIX: &str = "DPI-";

/// Why the self-test refuses to drive a connector of `names` (the named,
/// the detected or the opened connector), or `None`. A `DPI` connector
/// drives a GPIO board: its modes are safe only after the start checks of
/// the frontend (the live device tree, the clock grid of the boot, the
/// class of the monitor answer), which the self-test does not run.
pub fn dpi_refusal(names: &[Option<&str>]) -> Option<String> {
    let name = names
        .iter()
        .flatten()
        .find(|name| name.starts_with(DPI_CONNECTOR_PREFIX))?;
    Some(format!(
        "{name} is a DPI connector: the self-test does not drive a GPIO board, whose modes \
         need the start checks and the clock grid of the frontend; choose the board in Video \
         output"
    ))
}

/// Why the connector of the display backend cannot be used, or `None`.
/// The GPU values and the EDID profile come from the connector that the
/// detection chose; the backend must drive the same one.
#[cfg_attr(not(all(feature = "kms", target_os = "linux")), allow(dead_code))]
pub fn connector_refusal(detected: Option<&str>, backend: &str) -> Option<String> {
    match detected {
        Some(name) if name != backend => Some(format!(
            "the GPU values are for {name}, but the display backend chose {backend}; name the \
             connector with --connector"
        )),
        _ => None,
    }
}

/// Why `profile` cannot run on a connector whose `TV mode` property offers
/// `offered` (`None`: no such property), or `None` when it can.
///
/// A connector with the property takes only the modes of a TV profile, so
/// on a composite output the self-test shows only the table modes of one
/// standard: the profile `tv_<standard>`, with a standard the connector
/// offers. A TV profile needs that property, because the standard is set
/// with the mode.
#[cfg_attr(not(all(feature = "kms", target_os = "linux")), allow(dead_code))]
pub fn tv_refusal(
    profile: &MonitorProfile,
    connector: &str,
    offered: Option<&[TvStandard]>,
) -> Option<String> {
    match (&profile.kind, offered) {
        (MonitorKind::Tv { standard }, Some(offered)) if !offered.contains(standard) => {
            Some(format!(
                "{connector} does not offer the TV standard {}; name a standard it offers",
                standard.key()
            ))
        }
        (MonitorKind::Tv { .. }, Some(_)) => None,
        (MonitorKind::Tv { .. }, None) => Some(format!(
            "{connector} has no TV mode property, so it cannot take a TV profile; a TV profile \
             is for a composite output"
        )),
        (_, Some(_)) => Some(format!(
            "{connector} is a TV output and takes only the modes of a TV standard; run with \
             --profile tv_ntsc or the profile of another standard, such as tv_pal"
        )),
        (_, None) => None,
    }
}

/// Why the device of `--device` cannot be used, or `None`. The GPU values
/// come from the card that sysfs detection chose; the device must be the
/// node of the same card. `device_card` is the file name of the device
/// node with links followed, such as `card0`.
pub fn card_refusal(device_card: Option<&str>, detected: Option<&str>) -> Option<String> {
    match (device_card, detected) {
        (Some(device), Some(card)) if device != card => Some(format!(
            "the GPU values are for {card}, but the device is {device}; name the device of \
             {card} with --device, or the connector of {device} with --connector"
        )),
        _ => None,
    }
}

/// The card name of a device node: the file name of the path with links
/// followed, such as `card0` for `/dev/dri/by-path/...-card`. A path that
/// cannot be resolved gives its own file name.
pub fn card_of(device: &Path) -> Option<String> {
    let resolved = std::fs::canonicalize(device).unwrap_or_else(|_| device.to_owned());
    resolved
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
}

/// Looks at the control socket, the processes under `proc_root` and the
/// environment.
pub fn look(socket: &Path, proc_root: &Path) -> Frontend {
    Frontend {
        socket_answers: std::os::unix::net::UnixStream::connect(socket).is_ok(),
        processes: process_names(proc_root),
        under_launcher: std::env::var_os(DRM_FD_ENV).is_some(),
    }
}

/// The variable the launcher sets for the frontend.
const DRM_FD_ENV: &str = "NEPTRON_DRM_FD";

/// The `comm` of every process under `proc_root`. A process that ends
/// while the list is read is left out; a host with no `/proc` gives none.
fn process_names(proc_root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(proc_root) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .bytes()
                .all(|b| b.is_ascii_digit())
        })
        .filter_map(|e| std::fs::read_to_string(e.path().join("comm")).ok())
        .map(|name| name.trim_end().to_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn a_dpi_connector_is_refused_with_the_reason() {
        let reason = dpi_refusal(&[None, Some("HDMI-A-1"), Some("DPI-1")]).expect("a DPI");
        assert!(reason.starts_with("DPI-1 is a DPI connector"), "{reason}");
        assert!(reason.contains("start checks"), "{reason}");
        assert_eq!(
            dpi_refusal(&[Some("HDMI-A-1"), Some("Composite-1"), None]),
            None
        );
        assert_eq!(dpi_refusal(&[]), None);
    }

    #[test]
    fn a_tv_output_takes_only_a_tv_profile_of_a_standard_it_offers() {
        let crt = MonitorProfile {
            id: "generic_15".to_owned(),
            kind: MonitorKind::Crt { ranges: Vec::new() },
        };
        let all = TvStandard::ALL.to_vec();
        let ntsc = TvStandard::Ntsc.profile();
        assert_eq!(tv_refusal(&ntsc, "Composite-1", Some(&all)), None);
        assert_eq!(tv_refusal(&crt, "VGA-1", None), None);
        let refused = tv_refusal(&crt, "Composite-1", Some(&all)).expect("a CRT on a TV");
        assert!(refused.contains("tv_ntsc"), "{refused}");
        let pal = tv_refusal(
            &TvStandard::Pal.profile(),
            "Composite-1",
            Some(&[TvStandard::Ntsc]),
        )
        .expect("a standard it does not offer");
        assert!(pal.contains("pal"), "{pal}");
        assert!(
            tv_refusal(&ntsc, "VGA-1", None).is_some(),
            "no TV mode property"
        );
    }

    fn quiet() -> Frontend {
        Frontend::default()
    }

    #[test]
    fn a_confirmed_profile_with_modes_and_no_frontend_can_start() {
        assert_eq!(refusal("pc_31_120", "pc_31_120", 4, &quiet()), None);
    }

    #[test]
    fn the_confirmation_must_name_the_profile() {
        let why = refusal("ntsc", "pc_31_120", 4, &quiet()).unwrap();
        assert!(why.contains("\"pc_31_120\""), "{why}");
    }

    #[test]
    fn a_running_frontend_is_refused() {
        for frontend in [
            Frontend {
                socket_answers: true,
                ..quiet()
            },
            Frontend {
                processes: vec!["sh".into(), "neptron-launch".into()],
                ..quiet()
            },
            Frontend {
                processes: vec!["neptron".into()],
                ..quiet()
            },
            Frontend {
                under_launcher: true,
                ..quiet()
            },
        ] {
            assert!(refusal("x", "x", 1, &frontend).is_some(), "{frontend:?}");
        }
        let others = Frontend {
            processes: vec!["neptronctl".into(), "neptron-update".into()],
            ..quiet()
        };
        assert_eq!(refusal("x", "x", 1, &others), None);
    }

    #[test]
    fn no_mode_is_refused() {
        assert!(refusal("x", "x", 0, &quiet()).is_some());
    }

    #[test]
    fn the_backend_must_drive_the_detected_connector() {
        assert_eq!(connector_refusal(Some("DP-1"), "DP-1"), None);
        assert_eq!(connector_refusal(None, "Virtual-1"), None);
        let why = connector_refusal(Some("VGA-1"), "DP-1").unwrap();
        assert!(why.contains("--connector"), "{why}");
    }

    #[test]
    fn the_device_must_be_the_card_of_the_gpu_values() {
        assert_eq!(card_refusal(Some("card0"), Some("card0")), None);
        assert_eq!(card_refusal(Some("card1"), None), None);
        assert_eq!(card_refusal(None, Some("card0")), None);
        let why = card_refusal(Some("card1"), Some("card0")).unwrap();
        assert!(why.contains("card0") && why.contains("--device"), "{why}");
    }

    #[test]
    fn the_card_of_a_device_follows_links() {
        let dir = std::env::temp_dir().join(format!("neptronctl-card-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("card1"), b"").unwrap();
        std::os::unix::fs::symlink(dir.join("card1"), dir.join("by-path-card")).unwrap();
        assert_eq!(card_of(&dir.join("by-path-card")).as_deref(), Some("card1"));
        assert_eq!(
            card_of(Path::new("/nonexistent/card7")).as_deref(),
            Some("card7")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn process_names_come_from_comm() {
        let root = std::env::temp_dir().join(format!("neptronctl-proc-{}", std::process::id()));
        for (pid, comm) in [("1", "init\n"), ("42", "neptron-launch\n")] {
            std::fs::create_dir_all(root.join(pid)).unwrap();
            std::fs::write(root.join(pid).join("comm"), comm).unwrap();
        }
        std::fs::create_dir_all(root.join("self")).unwrap();
        std::fs::create_dir_all(root.join("7")).unwrap();
        let mut names = process_names(&root);
        names.sort();
        assert_eq!(names, ["init", "neptron-launch"]);
        assert!(process_names(&PathBuf::from("/nonexistent/proc")).is_empty());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_socket_with_no_listener_does_not_answer() {
        let f = look(
            Path::new("/nonexistent/control.sock"),
            Path::new("/nonexistent"),
        );
        assert!(!f.socket_answers);
        assert!(f.processes.is_empty());
    }
}
