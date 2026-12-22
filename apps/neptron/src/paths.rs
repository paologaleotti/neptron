//! Where the frontend finds its files, from the folders of the command
//! line.

use std::path::{Path, PathBuf};

/// The folders of the frontend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// The share partition: `roms/`, `bios/`, `saves/`.
    pub share: PathBuf,
    /// The state partition: `config/`, `saves/`, `last-good/`, `video/`,
    /// `cache/`.
    pub state: PathBuf,
    /// The read-only data of the image: `monitors/`, `skins/`, `arcade/`.
    pub data: PathBuf,
    /// The libretro cores, by the library file name of `data/cores`.
    pub cores: PathBuf,
    /// The RAM folder for the relaunch file.
    pub run: PathBuf,
    /// The sysfs root for the GPU and EDID detection.
    pub sysfs: PathBuf,
    /// The boot partition, read-only: `neptron.toml`.
    pub boot: PathBuf,
}

impl Paths {
    /// The folders of the image.
    pub fn image() -> Self {
        Self {
            share: PathBuf::from("/share"),
            state: PathBuf::from("/state"),
            data: PathBuf::from("/usr/share/neptron"),
            cores: PathBuf::from("/usr/lib/libretro"),
            run: PathBuf::from("/run/neptron"),
            sysfs: PathBuf::from("/sys"),
            boot: PathBuf::from("/boot"),
        }
    }

    /// `boot/neptron.toml`, the first-boot file.
    pub fn boot_file(&self) -> PathBuf {
        self.boot.join(crate::boot_file::FILE_NAME)
    }

    /// `state/neptron.toml.sha256`, the SHA-256 of the `neptron.toml` that
    /// the last import copied.
    pub fn boot_file_hash(&self) -> PathBuf {
        self.state.join("neptron.toml.sha256")
    }

    /// `state/neptron-inbox.sha256`, the fingerprint of the values of
    /// `neptron.toml` that the last import copied.
    pub fn inbox_fingerprint(&self) -> PathBuf {
        self.state.join(crate::boot_file::FINGERPRINT_FILE)
    }

    /// `state/video-restarts`, the machine restarts that the start made
    /// in a row for the boot include ([`crate::video_restart`]).
    pub fn video_restarts(&self) -> PathBuf {
        self.state.join(crate::video_restart::RESTARTS_FILE)
    }

    /// `state/video/board-clock-fault`, the record of a board clock fault
    /// that the run could not write to the run folder. It holds the boot id
    /// ([`crate::clock_watch::state_verdict`]).
    pub fn board_clock_fault(&self) -> PathBuf {
        self.state
            .join("video")
            .join(crate::clock_watch::CLOCK_FAULT_FILE)
    }

    /// `data/neptron.toml`, the shipped file that a pick copies when the
    /// boot partition has no `neptron.toml`.
    pub fn boot_template(&self) -> PathBuf {
        self.data.join(crate::boot_file::FILE_NAME)
    }

    /// `share/roms`.
    pub fn roms(&self) -> PathBuf {
        self.share.join("roms")
    }

    /// `share/bios`, the system folder of the cores.
    pub fn bios(&self) -> PathBuf {
        self.share.join("bios")
    }

    /// `state/config`, the settings folder.
    pub fn config(&self) -> PathBuf {
        self.state.join("config")
    }

    /// `state/config/input/pads.toml`, the controller layouts that the
    /// player made.
    pub fn pad_maps(&self) -> PathBuf {
        self.config().join("input").join("pads.toml")
    }

    /// `data/input/controllers.toml`, the controllers whose kind is known.
    pub fn controllers(&self) -> PathBuf {
        self.data.join("input").join("controllers.toml")
    }

    /// `data/input/layouts.toml`, the layouts of the games of each system.
    pub fn layouts(&self) -> PathBuf {
        self.data.join("input").join("layouts.toml")
    }

    /// `state/config/notices.toml`, the one-time notices shown already.
    pub fn notices(&self) -> PathBuf {
        self.config().join("notices.toml")
    }

    /// `share/saves`, the saves folder on the share partition.
    pub fn share_saves(&self) -> PathBuf {
        self.share.join("saves")
    }

    /// `share/saves/<system>`, where the saves of a system are when the
    /// share works.
    pub fn saves(&self, system: &str) -> PathBuf {
        self.share_saves().join(system)
    }

    /// `state/saves`, the internal folder of the saves: their place before
    /// they moved to the share, and while the share does not work.
    pub fn internal_saves(&self) -> PathBuf {
        self.state.join("saves")
    }

    /// `state/last-good`, the last good copies of the save RAM files on
    /// the share.
    pub fn last_good(&self) -> PathBuf {
        self.state.join("last-good")
    }

    /// `run/saves-inside-told`: present when a start of this power cycle
    /// said that saves are kept inside. The run folder is a RAM folder, so
    /// a new power cycle says it again.
    pub fn saves_inside_told(&self) -> PathBuf {
        self.run.join("saves-inside-told")
    }

    /// `state/system/<system>`, the system folder of the core of a system
    /// with BIOS files: NEPTRON's copies of the good BIOS files, under the
    /// names that the core opens (`docs/spec/disc-games.md`, section 6.5).
    pub fn core_system(&self, system: &str) -> PathBuf {
        self.core_systems().join(system)
    }

    /// `state/system`, the folder of the system folders of the cores.
    pub fn core_systems(&self) -> PathBuf {
        self.state.join("system")
    }

    /// `state/clean-unload/<system>`, the marker that the last session of
    /// the core folders of a system ended with a clean unload. The `.bak`
    /// rule of a core that writes in place trusts a file only after one.
    pub fn clean_unload(&self, system: &str) -> PathBuf {
        self.state.join("clean-unload").join(system)
    }

    /// `state/video/guard.toml`, the guard record.
    pub fn guard_record(&self) -> PathBuf {
        self.state.join("video").join("guard.toml")
    }

    /// `state/cache/library.cache`, the library index cache.
    pub fn library_cache(&self) -> PathBuf {
        self.state.join("cache").join("library.cache")
    }

    /// `state/share-format-request`, the request for the format of the
    /// share partition at the next boot, which the storage script reads.
    pub fn share_format_request(&self) -> PathBuf {
        self.state.join(crate::storage::REQUEST_FILE)
    }

    /// `data/monitors`, the monitor presets.
    pub fn monitors(&self) -> PathBuf {
        self.data.join("monitors")
    }

    /// `data/arcade`, the folder of the arcade index of each core
    /// (`<core>.idx`), made in the image build: from the DAT of FinalBurn
    /// Neo, and from the table of Flycast.
    pub fn arcade_folder(&self) -> PathBuf {
        self.data.join("arcade")
    }

    /// `data/skins/default/skin.toml`.
    pub fn skin(&self) -> PathBuf {
        self.data.join("skins").join("default").join("skin.toml")
    }

    /// `run/library-scanned`: present when a scan of every folder reached
    /// the library cache in this power cycle. The run folder is a RAM
    /// folder, so a new power cycle starts with no marker.
    pub fn library_scanned(&self) -> PathBuf {
        self.run.join("library-scanned")
    }

    /// `run/output`, the connector of this boot: the output that the first
    /// run of the boot chose under `auto`, which every relaunch keeps. The
    /// run folder is a RAM folder, so a new power cycle has none.
    pub fn boot_output(&self) -> PathBuf {
        self.run.join("output")
    }

    /// `run/safe-notice-shown`: present when a start of this power cycle
    /// showed the safe-mode notice. The run folder is a RAM folder, so a
    /// new power cycle shows it again.
    pub fn safe_notice_shown(&self) -> PathBuf {
        self.run.join("safe-notice-shown")
    }

    /// `run/display-notices.toml`: the causes of the notices of the
    /// display that a run of this power cycle showed. The run folder is a
    /// RAM folder, so a new power cycle shows them again.
    pub fn display_notices(&self) -> PathBuf {
        self.run.join("display-notices.toml")
    }

    /// `run/pad-notes.toml`: the pads whose notices this power cycle
    /// showed, and the pads the silent pad rule has checked. The run folder
    /// is a RAM folder, so a new power cycle has none.
    pub fn pad_notes(&self) -> PathBuf {
        self.run.join("pad-notes.toml")
    }

    /// `run/gl-offer.toml`, the context types that the display offers to
    /// a GL core, kept for the boot ([`crate::gl_offer`]).
    pub fn gl_offer(&self) -> PathBuf {
        self.run.join("gl-offer.toml")
    }

    /// `run/next.toml`, the relaunch file.
    pub fn relaunch(&self) -> PathBuf {
        self.run.join("next.toml")
    }

    /// The library of a core.
    pub fn core(&self, library: &str) -> PathBuf {
        self.cores.join(library)
    }

    /// A game of the index, by its path under the ROM folder.
    pub fn game(&self, path: &str) -> PathBuf {
        self.roms().join(Path::new(path))
    }
}
