use std::path::PathBuf;

use neptron_audio::AudioError;
use neptron_backend::{ContextRequest, CoreRenderError};
use neptron_libretro::{HwRefusal, LoadError, OpenError, RunError, SaveFileError, SaveRamError};
use neptron_video::VideoError;

/// Why a game could not launch. Nothing was written; the save file, if
/// any, is as it was.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum LaunchError {
    /// The save folder could not be made.
    #[error("cannot make the save folder {path}: {source}")]
    SaveDir {
        /// The folder.
        path: PathBuf,
        /// The error of the file system.
        #[source]
        source: std::io::Error,
    },
    /// The system or the save folder of the core is not safe to give: the
    /// core would write next to the games.
    #[error("cannot give the core its folder: {0}")]
    CoreFolder(#[source] crate::CoreFolderFault),
    /// The clean-unload marker of the core folders could not be taken
    /// before the core opens.
    #[error("cannot take the clean-unload marker {path}: {source}")]
    CleanMarker {
        /// The marker.
        path: PathBuf,
        /// The error of the file system.
        source: std::io::Error,
    },
    /// The core could not be opened.
    #[error("cannot open the core: {0}")]
    Open(#[from] OpenError),
    /// The core could not load the content. A refusal of the core itself
    /// is [`LaunchError::Refused`].
    #[error("the core cannot load the content: {0}")]
    Load(#[from] LoadError),
    /// `retro_load_game` returned false.
    #[error("the core refused the game file")]
    Refused {
        /// The error-level log lines of the core during the load, at most
        /// [`START_ERRORS_MAX`](crate::START_ERRORS_MAX).
        core_errors: Vec<String>,
        /// The log records of the load that the full queue of the host
        /// dropped. The host keeps the first error lines of the call
        /// apart, so `core_errors` can still hold them.
        dropped_logs: usize,
        /// The hardware context that the core asked for and the host
        /// refused during the load, when it did: the machine does not
        /// have it, and that is why the core refused.
        hw_refusal: Option<HwRefusal>,
    },
    /// The core asked for a hardware context that the display offers, and
    /// the display could not make it. The core is unloaded.
    #[error("the display could not make the {request:?} context of the core: {error}")]
    Graphics {
        /// What the core asked for.
        request: ContextRequest,
        /// Why the display could not make it.
        #[source]
        error: CoreRenderError,
    },
    /// The core asked to stop (`SHUTDOWN`) during the load, or in a frame
    /// before its source settled: the game never showed.
    #[error("the core asked to stop before the game started")]
    CoreStopped {
        /// The error-level log lines of the core during the load and those
        /// frames, at most [`START_ERRORS_MAX`](crate::START_ERRORS_MAX).
        core_errors: Vec<String>,
        /// The log records of the load and those frames that the full
        /// queue of the host dropped.
        dropped_logs: usize,
    },
    /// The save folder of the game cannot be used: a folder name that
    /// could leave the save folder, a link on the way, or a failed make.
    #[error("cannot use the save folder of the game: {0}")]
    SaveFolder(#[source] SaveFileError),
    /// The flat save of the game could not be copied to its own save file.
    /// Nothing else was written.
    #[error("cannot copy the earlier save of the game: {0}")]
    AdoptSave(#[source] SaveFileError),
    /// The save file exists but cannot be read. The session does not start,
    /// so it cannot write over a save file it did not load.
    #[error("cannot read the save file: {0}")]
    ReadSave(#[source] SaveFileError),
    /// The save of the game does not read, and no copy of it does
    /// (`docs/spec/saves-on-share.md`, section 5). Nothing was written.
    #[error("cannot use the save of the game: {0}")]
    Saves(#[source] crate::saves::PrepareError),
    /// The save RAM of the core could not be read or written.
    #[error("cannot use the save RAM of the core: {0}")]
    SaveRam(#[source] SaveRamError),
    /// The save RAM writer thread could not start.
    #[error("cannot start the save RAM writer: {0}")]
    Writer(#[source] std::io::Error),
    /// A core frame failed while the source settled.
    #[error("the core failed in a frame at launch: {0}")]
    Run(#[source] RunError),
    /// The GL context of the core failed while the source settled.
    #[error("the game stopped at launch: {0}")]
    Session(#[source] SessionError),
    /// The audio pipeline refuses the core's timing or the device.
    #[error("cannot start the audio: {0}")]
    Audio(#[source] AudioError),
}

/// Why the session cannot go on. The caller ends it with
/// [`Session::quit`](crate::Session::quit), which still flushes the save
/// RAM.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SessionError {
    /// The session has ended: the core asked to stop, or an earlier error.
    #[error("the session has ended")]
    Ended,
    /// A call into the core failed.
    #[error("the core failed: {0}")]
    Core(#[from] RunError),
    /// No flip completed for this many frames in a row. The engine and its
    /// trace have the details.
    #[error("no flip completed for {frames} frames; the last error: {last}")]
    DisplayStalled {
        /// Frames in a row with no completed flip.
        frames: u32,
        /// The last error of the engine.
        last: VideoError,
    },
    /// The GPU lost the context of the GL core more often than the session
    /// makes it again.
    #[error("the graphics driver lost the context of the core {losses} times")]
    ContextLost {
        /// The losses in the session.
        losses: u32,
    },
    /// The display failed to begin or end a frame of the GL core, to give
    /// its image a new size, or to make its context again.
    #[error("the graphics driver failed: {0}")]
    Graphics(#[source] CoreRenderError),
}
