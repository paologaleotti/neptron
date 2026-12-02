//! Save states in a running game (`docs/spec/save-states.md`, section 6):
//! the core calls on the frame thread, the file work on the state worker,
//! the save RAM rule, the disc of a state, the undo state and the resume
//! state.

use std::path::PathBuf;

use neptron_backend::{AudioSink, Clock, Display, InputSource};
use neptron_libretro::save_folder;

use super::Session;
use crate::save::BackupRequest;
use crate::states::{
    Done, Job, LiveStates, LoadFault, PendingLoad, ReadFailure, RealFs, ResumeOutcome, STATE_SLOTS,
    StateBusy, StateEvent, StateFile, StateHeader, StateIdentity, StateRequestError, StateSlots,
    StateStore, StateWorker, StatesOff, WorkerSetup, read_state, scale_picture,
};
use crate::{Flush, GameLaunch};

impl<D: Display, S: AudioSink, I: InputSource, C: Clock> Session<D, S, I, C> {
    /// The slots of the game for the quick menu, the job in flight and
    /// whether an undo state is held. `None` for a game with no states.
    pub fn states(&self) -> Option<&StateSlots> {
        self.states.as_ref().map(|s| &s.view)
    }

    /// Why the game offers no state now; `None` when it does.
    pub fn states_off(&self) -> Option<StatesOff> {
        if self.states.is_none() {
            return Some(StatesOff::NotForThisGame);
        }
        (self.disc_close_frames > 0).then_some(StatesOff::TrayOpen)
    }

    /// Saves the moment into slot `slot` (1 to 10). The core makes the
    /// state now, on this thread; the worker compresses and writes it. The
    /// result comes as a [`StateEvent`]. The app calls it from the quick
    /// menu, with the game paused.
    ///
    /// # Errors
    ///
    /// [`StateRequestError`]: nothing was saved.
    pub fn save_state(&mut self, slot: u8) -> Result<(), StateRequestError> {
        let file = slot_file(slot)?;
        self.ready_for_state(true)?;
        let state = self.make_state()?;
        let header = self.header_now();
        let Some(live) = self.states.as_mut() else {
            return Err(StateRequestError::Off(StatesOff::NotForThisGame));
        };
        match live.worker.send(Job::Save {
            file,
            header: Box::new(header),
            state,
        }) {
            Ok(()) => {
                live.next_sequence += 1;
                live.view.busy = Some(StateBusy::Saving(file));
                Ok(())
            }
            Err(job) => {
                if let Job::Save { state, .. } = job {
                    live.state_buf = Some(state);
                }
                Err(StateRequestError::Busy)
            }
        }
    }

    /// Loads the state of slot `slot` (1 to 10). The worker reads and
    /// checks it; a later frame gives it to the core, after the save RAM
    /// rule, and keeps the moment before as the undo state. The result
    /// comes as a [`StateEvent`].
    ///
    /// # Errors
    ///
    /// [`StateRequestError`]: nothing changed.
    pub fn load_state(&mut self, slot: u8) -> Result<(), StateRequestError> {
        let file = slot_file(slot)?;
        self.ready_for_state(false)?;
        let Some(live) = self.states.as_mut() else {
            return Err(StateRequestError::Off(StatesOff::NotForThisGame));
        };
        let buffer = live.load_buf.take().ok_or(StateRequestError::Busy)?;
        match live.worker.send(Job::Read { file, buffer }) {
            Ok(()) => {
                live.view.busy = Some(StateBusy::Loading(file));
                Ok(())
            }
            Err(job) => {
                if let Job::Read { buffer, .. } = job {
                    live.load_buf = Some(buffer);
                }
                Err(StateRequestError::Busy)
            }
        }
    }

    /// Gives the core the moment before the last load. The result comes
    /// as a [`StateEvent`].
    ///
    /// # Errors
    ///
    /// [`StateRequestError::NoUndo`] with no undo state, or another
    /// [`StateRequestError`].
    pub fn undo_load(&mut self) -> Result<(), StateRequestError> {
        self.ready_for_state(false)?;
        let Some(live) = self.states.as_mut() else {
            return Err(StateRequestError::Off(StatesOff::NotForThisGame));
        };
        if !live.view.undo {
            return Err(StateRequestError::NoUndo);
        }
        live.pending = Some(PendingLoad::Undo);
        live.backup_done = false;
        live.view.busy = Some(StateBusy::Undoing);
        self.finish_load();
        Ok(())
    }

    /// The oldest state event the app has not taken.
    pub fn take_state_event(&mut self) -> Option<StateEvent> {
        let live = self.states.as_mut()?;
        (!live.events.is_empty()).then(|| live.events.remove(0))
    }

    /// What "Resume on start" did at the launch; `None` when the launch
    /// did not ask for it.
    pub fn resume_outcome(&self) -> Option<&ResumeOutcome> {
        self.resume.as_ref()
    }

    /// Whether [`Session::quit`] writes the resume state: the setting
    /// "Resume on start" as it is when the player quits.
    pub fn set_resume_on_quit(&mut self, on: bool) {
        if let Some(live) = self.states.as_mut() {
            live.resume_on_quit = on;
        }
    }

    /// Takes the answers of the worker and runs a load that waits. Called
    /// once per frame; it never blocks.
    pub(super) fn poll_states(&mut self) {
        let Some(live) = self.states.as_mut() else {
            return;
        };
        while let Some(done) = live.worker.poll() {
            match done {
                Done::Saved {
                    file,
                    state,
                    result,
                } => {
                    live.state_buf = Some(state);
                    live.view.busy = None;
                    let slot = file.slot().unwrap_or(0);
                    live.push(match result {
                        Ok(written) => StateEvent::Saved {
                            slot,
                            free_bytes: written.free_bytes,
                        },
                        Err(e) => StateEvent::SaveFailed {
                            slot,
                            full: matches!(e, crate::states::StoreError::Full { .. }),
                            reason: e.to_string(),
                        },
                    });
                    live.relist = true;
                }
                Done::Read {
                    file,
                    buffer,
                    result,
                } => match result {
                    Ok(disc) => {
                        live.pending = Some(PendingLoad::File {
                            file,
                            state: buffer,
                            disc,
                        });
                        live.backup_done = false;
                    }
                    Err(failure) => {
                        live.load_buf = Some(buffer);
                        live.view.busy = None;
                        live.push(StateEvent::LoadFailed {
                            slot: file.slot(),
                            fault: load_fault(failure),
                        });
                    }
                },
                Done::Listed(slots) => {
                    live.listing = false;
                    live.listed(&slots[..]);
                }
            }
        }
        if live.relist && !live.listing && live.worker.send(Job::List).is_ok() {
            live.listing = true;
            live.relist = false;
        }
        if live.pending.is_some() {
            self.finish_load();
        }
    }

    /// Starts the states of a game at launch, after the save RAM writer:
    /// the worker, the buffers, the first list, and the resume state when
    /// the launch asks for it. A game whose core makes no state, or whose
    /// content has no save name, gets none, and the quick menu says so.
    pub(super) fn start_states(&mut self, game: &GameLaunch<'_>) {
        let Some(setup) = game.states else {
            return;
        };
        if self.host.serialization_quirks().unusable() {
            return;
        }
        let Ok(size) = self.host.state_size() else {
            return;
        };
        let Some(dir) = states_folder(game, &self.save_root) else {
            return;
        };
        let info = self.host.system_info();
        let identity = StateIdentity {
            core_id: info.name.clone(),
            core_version: info.version.clone(),
            platform: std::env::consts::ARCH.to_owned(),
            game: setup.game.to_owned(),
            platform_bound: self.host.serialization_quirks().platform_bound(),
        };
        let worker_setup = WorkerSetup {
            identity: identity.clone(),
            discs: self.host.disc_state().map(|d| d.count),
            now_s: setup.now_s,
        };
        let store = StateStore::new(RealFs, dir);
        let Ok(worker) = StateWorker::start(store.clone(), worker_setup.clone()) else {
            return;
        };
        let mut live = LiveStates::new(worker, identity, size);
        if live.worker.send(Job::List).is_ok() {
            live.listing = true;
            live.relist = false;
        }
        self.states = Some(live);
        if setup.resume {
            self.resume = Some(self.resume_now(&store, &worker_setup));
        }
    }

    /// Loads the resume state at launch. The read is here, on the launch
    /// thread, before the frame loop.
    fn resume_now(&mut self, store: &StateStore<RealFs>, setup: &WorkerSetup) -> ResumeOutcome {
        let Some(live) = self.states.as_mut() else {
            return ResumeOutcome::NoState;
        };
        let mut buffer = live.load_buf.take().unwrap_or_default();
        let disc = match read_state(store, setup, StateFile::Resume, &mut buffer) {
            Ok(disc) => disc,
            Err(ReadFailure::Missing) => {
                live.load_buf = Some(buffer);
                return ResumeOutcome::NoState;
            }
            Err(failure) => {
                live.load_buf = Some(buffer);
                return ResumeOutcome::Failed(load_fault(failure));
            }
        };
        live.pending = Some(PendingLoad::File {
            file: StateFile::Resume,
            state: buffer,
            disc,
        });
        live.backup_done = false;
        live.view.busy = Some(StateBusy::Loading(StateFile::Resume));
        // The writer has just started, so the flush and the backup find
        // room at once; a few tries cover a writer that is slow to answer.
        for _ in 0..RESUME_TRIES {
            self.finish_load();
            if self.states.as_ref().is_none_or(|l| l.pending.is_none()) {
                break;
            }
        }
        let Some(live) = self.states.as_mut() else {
            return ResumeOutcome::NoState;
        };
        let outcome = match live.events.pop() {
            Some(StateEvent::Loaded { .. }) => ResumeOutcome::Resumed,
            Some(StateEvent::LoadFailed { fault, .. }) => ResumeOutcome::Failed(fault),
            _ => ResumeOutcome::Failed(LoadFault::Io(
                "the save RAM writer did not take the backup".to_owned(),
            )),
        };
        live.pending = None;
        live.view.busy = None;
        outcome
    }

    /// Writes the resume state at the end of a game, when the setting asks
    /// for it, and waits for the write: the game has ended, so the wait
    /// stops no frame. `None` when no resume state is written.
    pub(super) fn write_resume(&mut self) -> Option<Result<(), String>> {
        if !self.states.as_ref().is_some_and(|l| l.resume_on_quit) {
            return None;
        }
        // A job in flight holds a buffer; its answer comes first.
        while self
            .states
            .as_ref()
            .is_some_and(|l| l.view.busy.is_some() && l.pending.is_none())
        {
            let live = self.states.as_mut()?;
            let done = live.worker.wait()?;
            match done {
                Done::Saved { state, .. } => live.state_buf = Some(state),
                Done::Read { buffer, .. } => live.load_buf = Some(buffer),
                Done::Listed(_) => live.listing = false,
            }
            live.view.busy = None;
        }
        if let Some(live) = self.states.as_mut() {
            live.pending = None;
        }
        let state = match self.make_state() {
            Ok(state) => state,
            Err(e) => return Some(Err(e.to_string())),
        };
        let header = self.header_now();
        let live = self.states.as_mut()?;
        if let Err(job) = live.worker.send(Job::Save {
            file: StateFile::Resume,
            header: Box::new(header),
            state,
        }) {
            if let Job::Save { state, .. } = job {
                live.state_buf = Some(state);
            }
            return Some(Err("the state worker is busy".to_owned()));
        }
        loop {
            match live.worker.wait() {
                Some(Done::Saved {
                    file: StateFile::Resume,
                    state,
                    result,
                }) => {
                    live.state_buf = Some(state);
                    return Some(result.map(|_| ()).map_err(|e| e.to_string()));
                }
                Some(_) => {}
                None => return Some(Err("the state worker stopped".to_owned())),
            }
        }
    }

    /// The checks before a state job: a game with states, not ended, no
    /// job in flight, and for a save no tray open: a load ends a change of
    /// disc with the disc of its state.
    fn ready_for_state(&self, save: bool) -> Result<(), StateRequestError> {
        if self.ended() {
            return Err(StateRequestError::Ended);
        }
        match self.states_off() {
            Some(StatesOff::TrayOpen) if !save => {}
            Some(off) => return Err(StateRequestError::Off(off)),
            None => {}
        }
        let busy = self
            .states
            .as_ref()
            .is_some_and(|l| l.view.busy.is_some() || l.pending.is_some());
        if busy {
            return Err(StateRequestError::Busy);
        }
        Ok(())
    }

    /// The core makes a state into the save buffer, in its context, and
    /// the picture of the moment is scaled. Gives the buffer.
    fn make_state(&mut self) -> Result<Vec<u8>, StateRequestError> {
        let Some(mut buffer) = self.states.as_mut().and_then(|l| l.state_buf.take()) else {
            return Err(StateRequestError::Busy);
        };
        let made = self.with_core_context(|host| host.save_state(&mut buffer));
        let result = match made {
            Some(Ok(_)) => Ok(()),
            Some(Err(e)) => Err(StateRequestError::Core(e)),
            None => Err(StateRequestError::Core(
                neptron_libretro::StateError::Refused,
            )),
        };
        if let Err(e) = result {
            if let Some(live) = self.states.as_mut() {
                live.state_buf = Some(buffer);
            }
            return Err(e);
        }
        let mut picture = self
            .states
            .as_mut()
            .map(|l| std::mem::replace(&mut l.picture, crate::states::StatePicture::black()));
        if let Some(picture) = picture.as_mut() {
            let frame = if self.hw.is_some() {
                self.read_picture()
            } else {
                self.picture.frame()
            };
            match frame {
                Some(frame) => scale_picture(&frame, picture),
                None => *picture = crate::states::StatePicture::black(),
            }
        }
        if let (Some(live), Some(picture)) = (self.states.as_mut(), picture) {
            live.picture = picture;
        }
        Ok(buffer)
    }

    /// The header of a state made now. The worker sets the time.
    fn header_now(&mut self) -> StateHeader {
        let disc = self.host.disc_state().map(|d| d.index);
        let Some(live) = self.states.as_ref() else {
            return StateHeader {
                saved_at_s: 0,
                sequence: 0,
                disc,
                core_id: String::new(),
                core_version: String::new(),
                platform: String::new(),
                game: String::new(),
                picture: None,
            };
        };
        StateHeader {
            saved_at_s: 0,
            sequence: live.next_sequence,
            disc,
            core_id: live.identity.core_id.clone(),
            core_version: live.identity.core_version.clone(),
            platform: live.identity.platform.clone(),
            game: live.identity.game.clone(),
            picture: Some(live.picture.clone()),
        }
    }

    /// Runs the load that waits: the save RAM rule, then the undo state,
    /// the disc and the state. A save RAM writer with no room leaves the
    /// load for the next frame.
    fn finish_load(&mut self) {
        if !self.states.as_ref().is_some_and(|l| l.pending.is_some()) {
            return;
        }
        if !self.save_ram_rule() {
            return;
        }
        let Some(live) = self.states.as_mut() else {
            return;
        };
        let Some(pending) = live.pending.take() else {
            return;
        };
        match pending {
            PendingLoad::File { file, state, disc } => self.load_file(file, state, disc),
            PendingLoad::Undo => self.load_undo(),
        }
        if let Some(live) = self.states.as_mut() {
            live.view.busy = None;
        }
    }

    /// The save RAM rule (`docs/spec/save-states.md`, section 8): the save
    /// RAM of now goes to the writer, then the writer copies the save file
    /// to its backup. False while the writer has no room: try again.
    fn save_ram_rule(&mut self) -> bool {
        if self.states.as_ref().is_some_and(|l| l.backup_done) {
            return true;
        }
        let Some(writer) = self.writer.as_mut() else {
            if let Some(live) = self.states.as_mut() {
                live.backup_done = true;
            }
            return true;
        };
        let host = &mut self.host;
        if writer.flush(|out| host.copy_save_ram(out)) == Flush::Busy {
            return false;
        }
        // The save RAM as the last load left it is no newer save: the
        // backup of that load stays.
        let mut now = self
            .states
            .as_mut()
            .map(|l| std::mem::take(&mut l.ram_scratch))
            .unwrap_or_default();
        let copied = self.host.copy_save_ram(&mut now).is_ok();
        let unchanged = copied
            && self
                .states
                .as_ref()
                .is_some_and(|l| l.ram_after_load.as_deref() == Some(now.as_slice()));
        if let Some(live) = self.states.as_mut() {
            live.ram_scratch = now;
        }
        let writer = self.writer.as_mut();
        if !unchanged && let Some(writer) = writer {
            match writer.back_up() {
                BackupRequest::Busy => return false,
                BackupRequest::Queued | BackupRequest::Stopped => {}
            }
        }
        if let Some(live) = self.states.as_mut() {
            live.backup_done = true;
        }
        true
    }

    fn load_file(&mut self, file: StateFile, mut state: Vec<u8>, disc: Option<u32>) {
        let first_with_save_ram = file != StateFile::Resume
            && self.writer.is_some()
            && self.states.as_ref().is_some_and(|l| l.loads == 0);
        let Some(mut undo) = self.states.as_mut().map(|l| std::mem::take(&mut l.undo)) else {
            return;
        };
        let undo_disc = self.host.disc_state().map(|d| d.index);
        let kept = self.with_core_context(|host| host.save_state(&mut undo));
        let event = if !matches!(kept, Some(Ok(_))) {
            StateEvent::LoadFailed {
                slot: file.slot(),
                fault: LoadFault::NoUndo,
            }
        } else {
            self.set_disc_of_state(disc);
            match self.with_core_context(|host| host.load_state(&mut state)) {
                Some(Ok(())) => StateEvent::Loaded {
                    slot: file.slot(),
                    first_with_save_ram,
                },
                _ => {
                    // The core may have changed part of its state before it
                    // refused: the moment before goes back.
                    self.set_disc_of_state(undo_disc);
                    // The core took this moment a frame ago; if it refuses
                    // it now, nothing better is left, and the notice of the
                    // refused load says the load failed.
                    let _ = self.with_core_context(|host| host.load_state(&mut undo));
                    undo.clear();
                    StateEvent::LoadFailed {
                        slot: file.slot(),
                        fault: LoadFault::Refused,
                    }
                }
            }
        };
        let loaded = matches!(event, StateEvent::Loaded { .. });
        let ram_after_load = if loaded {
            let mut ram = self
                .states
                .as_mut()
                .and_then(|l| l.ram_after_load.take())
                .unwrap_or_default();
            self.host.copy_save_ram(&mut ram).is_ok().then_some(ram)
        } else {
            None
        };
        if loaded {
            self.start_after_load();
        }
        let Some(live) = self.states.as_mut() else {
            return;
        };
        if loaded {
            live.ram_after_load = ram_after_load;
            live.undo_disc = undo_disc;
            if file != StateFile::Resume {
                live.loads += 1;
            }
        }
        live.view.undo = loaded;
        live.undo = undo;
        live.load_buf = Some(state);
        live.push(event);
    }

    fn load_undo(&mut self) {
        let Some((mut undo, disc)) = self
            .states
            .as_mut()
            .map(|l| (std::mem::take(&mut l.undo), l.undo_disc))
        else {
            return;
        };
        self.set_disc_of_state(disc);
        let loaded = matches!(
            self.with_core_context(|host| host.load_state(&mut undo)),
            Some(Ok(()))
        );
        if loaded {
            self.start_after_load();
        }
        let Some(live) = self.states.as_mut() else {
            return;
        };
        live.view.undo = false;
        live.undo = undo;
        live.push(if loaded {
            StateEvent::Loaded {
                slot: None,
                first_with_save_ram: false,
            }
        } else {
            StateEvent::LoadFailed {
                slot: None,
                fault: LoadFault::Refused,
            }
        });
    }

    /// The start rule after a load (`docs/spec/save-states.md`, section
    /// 6.7): the first frame of the core after the load runs now, at the
    /// load, and is never presented. A load comes from the quick menu,
    /// whose opaque canvas covers the picture, or from the launch, before
    /// the first picture; so the screen keeps what it shows, also for a GL
    /// core, whose frame goes into the image of the display. Its sound is
    /// the first silent frame of the rule, and the pipeline does not run
    /// in that time.
    fn start_after_load(&mut self) {
        self.after_load
            .start(u64::from(self.timing.sample_rate_mhz));
        // A failure of the core shows again at the next frame of the
        // loop, which calls the core again and reports it.
        if self.run_core(false).is_ok() {
            self.counters.core_frames += 1;
        }
        self.hidden_in_image = self.hw.is_some();
    }

    /// Puts the disc of a state in the drive when another one is there:
    /// tray open, index, tray closed, with no frame between. A change of
    /// disc in progress ends with it.
    fn set_disc_of_state(&mut self, disc: Option<u32>) {
        let Some(index) = disc else {
            return;
        };
        let Some(now) = self.host.disc_state() else {
            return;
        };
        if now.index == index && !now.tray_open {
            return;
        }
        let steps = [
            if now.tray_open {
                Ok(())
            } else {
                self.host.set_disc_tray(true)
            },
            self.host.set_disc_index(index),
            self.host.set_disc_tray(false),
        ];
        self.disc_close_frames = 0;
        for step in steps {
            if let Err(e) = step {
                self.disc_issues
                    .push(format!("the disc of a state was not put in the drive: {e}"));
            }
        }
    }
}

/// Tries of the resume load at launch: the save RAM writer answers in
/// well under a millisecond, and each try waits for nothing.
const RESUME_TRIES: u32 = 1_000;

fn slot_file(slot: u8) -> Result<StateFile, StateRequestError> {
    if (1..=STATE_SLOTS).contains(&slot) {
        Ok(StateFile::Slot(slot))
    } else {
        Err(StateRequestError::NoSlot(slot))
    }
}

fn load_fault(failure: ReadFailure) -> LoadFault {
    match failure {
        ReadFailure::Missing => LoadFault::Missing,
        ReadFailure::Fault(fault) => LoadFault::File(fault),
        ReadFailure::Io(text) => LoadFault::Io(text),
    }
}

/// The states folder of a game: `<save folder>/<save name>.states`. `None`
/// when the game has no content, no usable save name, or a save folder
/// that cannot be made.
fn states_folder(game: &GameLaunch<'_>, root: &std::path::Path) -> Option<PathBuf> {
    let content = game.content?;
    let name = match game.save_name {
        Some(name) => name.to_owned(),
        None => content.file_stem()?.to_str()?.to_owned(),
    };
    if name.is_empty() || name.starts_with('.') || name.contains(['/', '\\', '\0']) {
        return None;
    }
    let folders: Vec<&str> = game.save_folders.iter().map(String::as_str).collect();
    let folder = save_folder(root, &folders).ok()?;
    Some(folder.join(format!("{name}.states")))
}
