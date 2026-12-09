//! The DRM devices that the launcher holds for every run of the frontend:
//! every display card, or the one device that the command line names
//! (ADR 0028).

use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::{Path, PathBuf};

use neptron_kms::{STANDARD_FD_MAX, format_launcher_cards, is_card_name, is_drm_node};
use rustix::io::{FdFlags, fcntl_setfd};

/// The variable that gives the frontend the cards and their descriptor
/// numbers. It is the name that `neptron_kms::DRM_FD_ENV` reads.
pub const DRM_FD_ENV: &str = "NEPTRON_DRM_FD";

/// The DRM class in sysfs: a card `cardN` and an entry `cardN-<connector>`
/// for each of its connectors.
pub const DRM_CLASS: &str = "/sys/class/drm";

/// The folder of the DRM device nodes.
pub const DRI_DIR: &str = "/dev/dri";

/// The open DRM device. The launcher keeps it open for its whole life, so
/// the kernel keeps the framebuffers and the mode on the wire while no
/// frontend runs: across a crash, a relaunch or a restart.
#[derive(Debug)]
pub struct Device {
    file: File,
}

/// Why the device cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum DeviceError {
    /// The device cannot be opened or read.
    #[error("cannot open {}: {source}", path.display())]
    Open {
        /// The device.
        path: PathBuf,
        /// The error of the system.
        #[source]
        source: io::Error,
    },
    /// The path is not a DRM character device.
    #[error("{} is not a DRM device (a character device of major 226)", path.display())]
    NotDrm {
        /// The path.
        path: PathBuf,
    },
    /// The descriptor is a standard stream: the launcher started with one
    /// of them closed. The frontend refuses such a number.
    #[error("{} opened on descriptor {fd}, a standard stream; start the launcher with 0, 1 and 2 open", path.display())]
    StandardFd {
        /// The device.
        path: PathBuf,
        /// The descriptor.
        fd: i32,
    },
    /// No card in sysfs has a connector: no display driver has bound yet,
    /// or the machine has none.
    #[error("no DRM card in {} has a connector", class.display())]
    NoDisplayCard {
        /// The DRM class folder.
        class: PathBuf,
    },
    /// The descriptor cannot be made inheritable.
    #[error("cannot pass {} to the frontend: {source}", path.display())]
    Inherit {
        /// The device.
        path: PathBuf,
        /// The error of the system.
        #[source]
        source: io::Error,
    },
}

impl Device {
    /// Opens the DRM device at `path` for reading and writing, checks it,
    /// and makes its descriptor inheritable, so each frontend process gets
    /// it under the same number. The frontend and the launcher then share
    /// one open file description: DRM master, framebuffers and the mode.
    ///
    /// # Errors
    ///
    /// [`DeviceError`].
    pub fn open(path: &Path) -> Result<Self, DeviceError> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|source| DeviceError::Open {
                path: path.to_owned(),
                source,
            })?;
        let meta = file.metadata().map_err(|source| DeviceError::Open {
            path: path.to_owned(),
            source,
        })?;
        if !is_drm_node(meta.file_type().is_char_device(), meta.rdev()) {
            return Err(DeviceError::NotDrm {
                path: path.to_owned(),
            });
        }
        let fd = file.as_raw_fd();
        if fd <= STANDARD_FD_MAX {
            return Err(DeviceError::StandardFd {
                path: path.to_owned(),
                fd,
            });
        }
        inheritable(&file).map_err(|source| DeviceError::Inherit {
            path: path.to_owned(),
            source,
        })?;
        Ok(Self { file })
    }

    /// The descriptor number that the frontend finds in [`DRM_FD_ENV`].
    pub fn fd(&self) -> i32 {
        self.file.as_raw_fd()
    }
}

/// A device that the launcher holds, as [`Held`] uses it.
pub trait HeldDevice {
    /// The descriptor number that the frontend finds in [`DRM_FD_ENV`].
    fn fd(&self) -> i32;
}

impl HeldDevice for Device {
    fn fd(&self) -> i32 {
        Device::fd(self)
    }
}

/// The devices that the launcher holds, each with its card name; one
/// device with no name for a device that the command line names.
#[derive(Debug)]
pub struct Held<D = Device> {
    devices: Vec<(Option<String>, D)>,
    /// The DRM class and node folders, for a later scan; `None` for the
    /// named device.
    scan: Option<(PathBuf, PathBuf)>,
}

impl Held {
    /// The one device at `path`, which the command line names.
    ///
    /// # Errors
    ///
    /// [`DeviceError`].
    pub fn named(path: &Path) -> Result<Self, DeviceError> {
        Ok(Self {
            devices: vec![(None, Device::open(path)?)],
            scan: None,
        })
    }

    /// Every card that `class` shows with a connector, opened from `dri`,
    /// in card order, and a log line for each card that does not open. A
    /// card that does not open is left out: the frontend drives the other
    /// cards, and the next scan ([`Held::scan_again`]) tries it again.
    ///
    /// With no card that has a connector, the list is empty, with a log
    /// line: the frontend then gets an empty [`DRM_FD_ENV`] and listens for
    /// the recovery hold, and each run scans the cards again. So a board
    /// that keeps the display driver from binding still leaves a way back.
    ///
    /// # Errors
    ///
    /// The error of the first card when cards have a connector and none
    /// opens.
    pub fn every_display_card(
        class: &Path,
        dri: &Path,
    ) -> Result<(Self, Vec<String>), DeviceError> {
        Held::opened_or_none(class, dri, &display_cards(class), Device::open)
    }

    /// [`Held::scan_again_with`] on the device nodes.
    pub fn scan_again(&mut self) -> Vec<String> {
        self.scan_again_with(Device::open)
    }
}

impl<D: HeldDevice> Held<D> {
    /// The cards `names` of `class`, each opened with `open` from its node
    /// in `dri`.
    ///
    /// # Errors
    ///
    /// As [`Held::every_display_card`].
    pub fn opened(
        class: &Path,
        dri: &Path,
        names: &[String],
        mut open: impl FnMut(&Path) -> Result<D, DeviceError>,
    ) -> Result<(Self, Vec<String>), DeviceError> {
        if names.is_empty() {
            return Err(DeviceError::NoDisplayCard {
                class: class.to_owned(),
            });
        }
        let mut held = Self {
            devices: Vec::new(),
            scan: Some((class.to_owned(), dri.to_owned())),
        };
        let mut first_error = None;
        let mut lines = Vec::new();
        for name in names {
            match open(&dri.join(name)) {
                Ok(device) => held.devices.push((Some(name.clone()), device)),
                Err(e) => {
                    lines.push(format!("{e}; the frontend runs without {name}"));
                    first_error.get_or_insert(e);
                }
            }
        }
        match first_error {
            Some(e) if held.devices.is_empty() => Err(e),
            _ => Ok((held, lines)),
        }
    }

    /// As [`Held::opened`], but no card at all gives an empty list with a
    /// log line, which [`Held::scan_again_with`] fills later.
    ///
    /// # Errors
    ///
    /// As [`Held::opened`], with cards.
    pub fn opened_or_none(
        class: &Path,
        dri: &Path,
        names: &[String],
        open: impl FnMut(&Path) -> Result<D, DeviceError>,
    ) -> Result<(Self, Vec<String>), DeviceError> {
        match Held::opened(class, dri, names, open) {
            Err(DeviceError::NoDisplayCard { class }) => Ok((
                Self {
                    devices: Vec::new(),
                    scan: Some((class.clone(), dri.to_owned())),
                },
                vec![format!(
                    "{}; the frontend starts with no card and listens for the recovery hold",
                    DeviceError::NoDisplayCard { class }
                )],
            )),
            other => other,
        }
    }

    /// Lists the display cards again and opens, with `open`, each card
    /// that came after the last scan, such as the RP1 card of a Pi 5 that
    /// binds after the launcher starts. The card order stays. A log line
    /// for each new card and for each card that does not open. The named
    /// device has no scan.
    pub fn scan_again_with(
        &mut self,
        mut open: impl FnMut(&Path) -> Result<D, DeviceError>,
    ) -> Vec<String> {
        let Some((class, dri)) = self.scan.clone() else {
            return Vec::new();
        };
        let mut lines = Vec::new();
        for name in &display_cards(&class) {
            if self
                .devices
                .iter()
                .any(|(held, _)| held.as_deref() == Some(name.as_str()))
            {
                continue;
            }
            match open(&dri.join(name)) {
                Ok(device) => {
                    lines.push(format!(
                        "the display card {name} is there now; it is passed"
                    ));
                    self.devices.push((Some(name.clone()), device));
                }
                Err(e) => lines.push(format!("{e}; the frontend runs without {name}")),
            }
        }
        self.devices
            .sort_by_key(|(name, _)| name.as_deref().and_then(card_number));
        lines
    }

    /// The value of [`DRM_FD_ENV`]: the bare number of a named device, or
    /// the list `card1:7,card2:8`.
    pub fn env_value(&self) -> String {
        match self.devices.as_slice() {
            [(None, device)] => device.fd().to_string(),
            devices => format_launcher_cards(
                devices
                    .iter()
                    .map(|(name, d)| (name.as_deref().unwrap_or_default(), d.fd())),
            ),
        }
    }
}

/// The number of the card name `cardN`.
fn card_number(name: &str) -> Option<u32> {
    name.strip_prefix("card")?.parse().ok()
}

/// The cards under `class` that have at least one connector entry, in card
/// order. A folder that cannot be read gives no card: the kernel has no
/// DRM class then, and the caller reports it. The GPU of a Raspberry Pi 4
/// or 5 (`v3d`) has no connector and is left out.
pub fn display_cards(class: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(class) else {
        return Vec::new();
    };
    let names: Vec<String> = entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .collect();
    let mut cards: Vec<(u32, String)> = names
        .iter()
        .filter(|name| is_card_name(name))
        .filter(|card| {
            names.iter().any(|n| {
                n.strip_prefix(card.as_str())
                    .is_some_and(|r| r.starts_with('-'))
            })
        })
        .filter_map(|card| Some((card["card".len()..].parse().ok()?, card.clone())))
        .collect();
    cards.sort();
    cards.into_iter().map(|(_, name)| name).collect()
}

/// Clears close-on-exec, which the standard library sets on every file it
/// opens, so a child process keeps the descriptor.
pub(crate) fn inheritable(file: &File) -> io::Result<()> {
    fcntl_setfd(file, FdFlags::empty()).map_err(io::Error::from)
}

#[cfg(test)]
mod tests {
    use rustix::io::fcntl_getfd;

    use super::*;

    fn temp_file(name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("neptron-launch-{}-{name}", std::process::id()));
        std::fs::write(&path, b"x").expect("write a temp file");
        path
    }

    #[test]
    fn a_regular_file_is_not_a_drm_device() {
        let path = temp_file("regular");
        let result = Device::open(&path);
        assert!(
            matches!(result, Err(DeviceError::NotDrm { .. })),
            "{result:?}"
        );
        // The file is the test's own; a failed removal leaves a temp file.
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_character_device_of_another_major_is_not_a_drm_device() {
        let result = Device::open(Path::new("/dev/null"));
        assert!(
            matches!(result, Err(DeviceError::NotDrm { .. })),
            "{result:?}"
        );
    }

    #[test]
    fn a_missing_device_cannot_be_opened() {
        let result = Device::open(Path::new("/dev/neptron-no-such-device"));
        assert!(
            matches!(result, Err(DeviceError::Open { .. })),
            "{result:?}"
        );
    }

    fn fake_class(name: &str, entries: &[&str]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "neptron-launch-class-{}-{name}",
            std::process::id()
        ));
        // A leftover of an earlier run; absence is fine.
        let _ = std::fs::remove_dir_all(&dir);
        for entry in entries {
            std::fs::create_dir_all(dir.join(entry)).expect("make an entry");
        }
        dir
    }

    #[test]
    fn the_display_cards_are_the_cards_with_a_connector_in_card_order() {
        let pi5 = fake_class(
            "pi5",
            &[
                "card0",
                "card1",
                "card1-HDMI-A-1",
                "card1-HDMI-A-2",
                "card10",
                "card10-Composite-1",
                "card2",
                "card2-Composite-1",
                "renderD128",
                "version",
            ],
        );
        assert_eq!(display_cards(&pi5), ["card1", "card2", "card10"]);
        // The folder is the test's own; a failed removal leaves a temp folder.
        let _ = std::fs::remove_dir_all(&pi5);
    }

    #[test]
    fn a_machine_with_one_card_holds_that_card() {
        let pc = fake_class("pc", &["card0", "card0-VGA-1", "card0-DP-1", "renderD128"]);
        assert_eq!(display_cards(&pc), ["card0"]);
        // The folder is the test's own; a failed removal leaves a temp folder.
        let _ = std::fs::remove_dir_all(&pc);
    }

    /// With no card that has a connector the launcher does not stop: the
    /// frontend gets an empty list, and a card that binds later is passed
    /// at the scan of a later run.
    #[test]
    fn no_card_with_a_connector_is_an_empty_list_that_a_later_scan_fills() {
        let gpu_only = fake_class("gpu-only", &["card0", "renderD128"]);
        assert!(display_cards(&gpu_only).is_empty());
        let dri = Path::new("/dev/dri");
        let (mut held, lines) =
            Held::opened_or_none(&gpu_only, dri, &display_cards(&gpu_only), |_| Ok(Fake(7)))
                .expect("no card is no error");
        assert_eq!(held.env_value(), "", "set and empty: a list of no cards");
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("no card"), "{lines:?}");
        assert!(held.scan_again_with(|_| Ok(Fake(8))).is_empty());
        assert!(held.scan_again_with(|_| Ok(Fake(8))).is_empty());
        std::fs::create_dir_all(gpu_only.join("card0-HDMI-A-1")).expect("a connector");
        let lines = held.scan_again_with(|path| {
            assert_eq!(path, dri.join("card0"));
            Ok(Fake(9))
        });
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(held.env_value(), "card0:9", "the third scan passes it");
        assert!(display_cards(Path::new("/nonexistent/neptron/drm")).is_empty());
        // The folder is the test's own; a failed removal leaves a temp folder.
        let _ = std::fs::remove_dir_all(&gpu_only);
    }

    #[test]
    fn no_card_through_the_device_nodes_is_an_empty_list_too() {
        let gpu_only = fake_class("gpu-only-nodes", &["card0", "renderD128"]);
        let (held, _) = Held::every_display_card(&gpu_only, Path::new("/nonexistent/neptron/dri"))
            .expect("no card is no error");
        assert_eq!(held.env_value(), "");
        // The folder is the test's own; a failed removal leaves a temp folder.
        let _ = std::fs::remove_dir_all(&gpu_only);
    }

    /// A device of a test: its descriptor number.
    #[derive(Debug)]
    struct Fake(i32);

    impl HeldDevice for Fake {
        fn fd(&self) -> i32 {
            self.0
        }
    }

    fn names(cards: &[&str]) -> Vec<String> {
        cards.iter().map(|&c| c.to_owned()).collect()
    }

    /// Opens every node but `card2`, with the number of the card plus 5.
    fn open_all_but_card2(path: &Path) -> Result<Fake, DeviceError> {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if name == "card2" {
            return Err(DeviceError::NotDrm {
                path: path.to_owned(),
            });
        }
        Ok(Fake(card_number(name).map_or(0, |n| n as i32 + 5)))
    }

    #[test]
    fn a_display_card_that_does_not_open_is_left_out() {
        let (class, dri) = (Path::new("/sys/class/drm"), Path::new("/dev/dri"));
        let (held, lines) =
            Held::opened(class, dri, &names(&["card1", "card2"]), open_all_but_card2)
                .expect("card1");
        assert_eq!(held.env_value(), "card1:6");
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("card2"), "{lines:?}");
    }

    #[test]
    fn the_launcher_stops_only_when_no_display_card_opens() {
        let (class, dri) = (Path::new("/sys/class/drm"), Path::new("/dev/dri"));
        let result = Held::opened(class, dri, &names(&["card2"]), open_all_but_card2);
        assert!(
            matches!(result, Err(DeviceError::NotDrm { .. })),
            "{result:?}"
        );
        let class = fake_class("no-node", &["card1", "card1-HDMI-A-1"]);
        let result = Held::every_display_card(&class, Path::new("/nonexistent/neptron/dri"));
        assert!(
            matches!(result, Err(DeviceError::Open { .. })),
            "{result:?}"
        );
        // The folder is the test's own; a failed removal leaves a temp folder.
        let _ = std::fs::remove_dir_all(&class);
    }

    /// The RP1 card of a Pi 5 binds after the launcher starts: the next
    /// scan passes it, in card order.
    #[test]
    fn a_card_that_comes_later_is_passed_at_the_next_scan() {
        let dri = Path::new("/dev/dri");
        let class = fake_class("later", &["card2", "card2-HDMI-A-1"]);
        let (mut held, _) =
            Held::opened(&class, dri, &display_cards(&class), |_| Ok(Fake(7))).expect("card2");
        assert_eq!(held.env_value(), "card2:7");
        assert!(
            held.scan_again_with(|_| Ok(Fake(8))).is_empty(),
            "nothing new"
        );
        std::fs::create_dir_all(class.join("card1-Composite-1")).expect("card1");
        std::fs::create_dir_all(class.join("card1")).expect("card1");
        let lines = held.scan_again_with(|path| {
            assert_eq!(path, dri.join("card1"));
            Ok(Fake(9))
        });
        assert_eq!(held.env_value(), "card1:9,card2:7");
        assert_eq!(lines.len(), 1, "{lines:?}");
        std::fs::create_dir_all(class.join("card3-DPI-1")).expect("card3");
        std::fs::create_dir_all(class.join("card3")).expect("card3");
        let lines = held.scan_again_with(|path| {
            Err(DeviceError::NotDrm {
                path: path.to_owned(),
            })
        });
        assert_eq!(held.env_value(), "card1:9,card2:7", "card3 does not open");
        assert!(lines[0].contains("card3"), "{lines:?}");
        // The folder is the test's own; a failed removal leaves a temp folder.
        let _ = std::fs::remove_dir_all(&class);
    }

    #[test]
    fn the_named_device_has_no_scan() {
        let mut held = Held {
            devices: vec![(None, Fake(3))],
            scan: None,
        };
        assert!(held.scan_again_with(|_| Ok(Fake(4))).is_empty());
        assert_eq!(held.env_value(), "3");
    }

    #[test]
    fn the_descriptor_becomes_inheritable() {
        let path = temp_file("inherit");
        let file = File::open(&path).expect("open");
        assert!(
            fcntl_getfd(&file)
                .expect("flags")
                .contains(FdFlags::CLOEXEC),
            "the standard library opens with close-on-exec"
        );
        inheritable(&file).expect("clear the flag");
        assert!(
            !fcntl_getfd(&file)
                .expect("flags")
                .contains(FdFlags::CLOEXEC)
        );
        // The file is the test's own; a failed removal leaves a temp file.
        let _ = std::fs::remove_file(&path);
    }
}
