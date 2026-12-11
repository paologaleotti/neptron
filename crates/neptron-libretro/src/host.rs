//! The safe host: one core, one game, one thread.

use std::ffi::{CStr, CString};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use neptron_backend::{ContextOffer, ContextRequest};
use neptron_libretro_sys::{RETRO_API_VERSION, RETRO_DEVICE_JOYPAD};
use neptron_types::{PixelFormat, Rotation};

use crate::content::{ContentRequest, ContentRules, LoadedContent, c_path};
use crate::controller::ControllerType;
use crate::descriptor::InputDescriptor;
use crate::error::{LoadError, OpenError, RunError, StateError};
use crate::ffi::{self, Core, CoreSystemInfo, OpenFailure, Poisoned};
use crate::foreign;
use crate::geometry::AvInfo;
use crate::hw::HwRefusal;
use crate::log::LogRecord;
use crate::options::{CoreOption, OptionError};
use crate::output::FrameOutput;
use crate::pad::{InputError, MAX_PORTS, Pad};
use crate::save::{SaveRamError, SaveRamLoad};
use crate::serial::{SerializationQuirks, checked_state_size};
use crate::state::State;

mod disc;

pub use disc::DiscState;

/// Set by the first [`Host::open`] of the process and never cleared.
static PROCESS_USED: AtomicBool = AtomicBool::new(false);

/// The ports that get `RETRO_DEVICE_JOYPAD` after the load: every port
/// the host answers for, as RetroArch does for each of its players. Some
/// cores read a port only after the frontend has set its device.
const JOYPAD_PORTS: u32 = MAX_PORTS as u32;

/// The folders that the core asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostConfig {
    /// The BIOS folder, for `GET_SYSTEM_DIRECTORY`.
    pub system_dir: PathBuf,
    /// The save folder of the system (`state/saves/<system>/`), for
    /// `GET_SAVE_DIRECTORY`.
    pub save_dir: PathBuf,
}

/// What `retro_get_system_info` says about the core.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SystemInfo {
    /// The core name.
    pub name: String,
    /// The core version.
    pub version: String,
    /// The content extensions that the core takes, lower case, without
    /// dots.
    pub extensions: Vec<String>,
    /// The core reads content from its path and gets no data.
    pub need_fullpath: bool,
    /// The core wants archives as they are, not one entry of them.
    pub block_extract: bool,
}

/// A loaded libretro core.
///
/// One process opens one core, once. `Host` is neither `Send` nor `Sync`:
/// the thread that opens it makes every call into the core, as libretro.h
/// asks. Dropping it unloads the game and calls `retro_deinit`; the library
/// stays mapped until the process exits.
pub struct Host {
    core: Core,
    /// `None` only while it is lent to a call into the core, or after a
    /// call lost it.
    state: Option<Box<State>>,
    system_info: SystemInfo,
    initialized: bool,
    game_loaded: bool,
    /// `context_reset` ran and `context_destroy` did not run after it.
    context_live: bool,
    /// The content of the loaded game. The core can keep pointers into it
    /// until `retro_unload_game`.
    content: Option<LoadedContent>,
    /// The paths of the discs added with [`Host::add_disc`]. A core can
    /// keep the pointer, so each one lives as long as the host.
    disc_paths: Vec<CString>,
    /// The device of [`Host::set_pad_device`].
    pad_device: Option<u32>,
    /// The device that each port got after the load.
    port_devices: [u32; MAX_PORTS],
    /// The receiving ends of the queues of the core threads. `None` only
    /// for a second host in the same process, which a test can make.
    foreign: Option<foreign::Queues>,
    _one_thread: PhantomData<*const ()>,
}

impl Host {
    /// Opens the core at `path`: loads the library, checks the entry points
    /// and the API version, gives the callbacks, calls `retro_init` and
    /// reads the system info.
    pub fn open(path: &Path, config: HostConfig) -> Result<Self, OpenError> {
        Self::open_holding(path, config, &[])
    }

    /// Opens the core as [`Host::open`] does, with `values` held from the
    /// start, as [`Host::hold_options`] holds them. A core that declares its
    /// options in `retro_set_environment` and reads some of them only in
    /// `retro_init` (PCSX ReARMed reads its BIOS and boot logo options
    /// there) gets the held values, not its defaults.
    pub fn open_holding(
        path: &Path,
        config: HostConfig,
        values: &[(String, String)],
    ) -> Result<Self, OpenError> {
        if PROCESS_USED.swap(true, Ordering::SeqCst) {
            return Err(OpenError::ProcessAlreadyUsed);
        }
        let system_dir = config_path(&config.system_dir)?;
        let save_dir = config_path(&config.save_dir)?;
        let core = Core::open(path).map_err(|failure| match failure {
            OpenFailure::Library(reason) => OpenError::Library {
                path: path.to_owned(),
                reason,
            },
            OpenFailure::MissingSymbol(name) => OpenError::MissingSymbol {
                path: path.to_owned(),
                name,
            },
        })?;
        let mut state = State::new(system_dir, save_dir);
        state.hold_options(values);
        Self::start(core, state)
    }

    /// Checks the API version, gives the callbacks, calls `retro_init`,
    /// and reads the system info.
    pub(crate) fn start(core: Core, state: State) -> Result<Self, OpenError> {
        let found = core.api_version();
        if found != RETRO_API_VERSION {
            return Err(OpenError::ApiVersion {
                found,
                expected: RETRO_API_VERSION,
            });
        }
        ffi::install_log_sink();
        let queues = foreign::install();
        let mut host = Self {
            core,
            state: Some(Box::new(state)),
            system_info: SystemInfo::default(),
            initialized: false,
            game_loaded: false,
            context_live: false,
            content: None,
            disc_paths: Vec::new(),
            pad_device: None,
            port_devices: [RETRO_DEVICE_JOYPAD; MAX_PORTS],
            foreign: queues,
            _one_thread: PhantomData,
        };
        host.begin_call();
        host.call(|core| {
            core.set_callbacks();
            core.init();
        })
        .map_err(|Poisoned| OpenError::HostPoisoned)?;
        host.initialized = true;
        let raw = host
            .call(Core::system_info)
            .map_err(|Poisoned| OpenError::HostPoisoned)?;
        host.system_info = system_info(raw)?;
        Ok(host)
    }

    /// What the core says about itself.
    pub fn system_info(&self) -> &SystemInfo {
        &self.system_info
    }

    /// The options that the core declared, with their current values.
    pub fn options(&self) -> &[CoreOption] {
        self.state().map_or(&[], State::options)
    }

    /// The input descriptors of the last `SET_INPUT_DESCRIPTORS`: what each
    /// input does in the game. At most
    /// [`MAX_INPUT_DESCRIPTORS`](crate::MAX_INPUT_DESCRIPTORS); the rest is
    /// cut and logged once.
    pub fn input_descriptors(&self) -> &[InputDescriptor] {
        self.state().map_or(&[], State::input_descriptors)
    }

    /// The controller types of the last `SET_CONTROLLER_INFO`: the devices
    /// that each port can take. At most
    /// [`MAX_CONTROLLER_TYPES`](crate::MAX_CONTROLLER_TYPES) per port; the
    /// rest is cut and logged once.
    pub fn controllers(&self) -> &[ControllerType] {
        self.state().map_or(&[], State::controllers)
    }

    /// Names the device that ports 0 to 3 get after the load: `Some(id)`,
    /// a device that the core lists in `SET_CONTROLLER_INFO` (its analog
    /// pad), or `None` for `RETRO_DEVICE_JOYPAD`. A port whose list does
    /// not hold the id gets `RETRO_DEVICE_JOYPAD`, with one warning in the
    /// log of the load. Call it before [`Host::load_game`].
    pub fn set_pad_device(&mut self, device: Option<u32>) {
        self.pad_device = device;
    }

    /// The device that each port got after the load, by port.
    pub fn port_devices(&self) -> [u32; MAX_PORTS] {
        self.port_devices
    }

    /// Sets the value of a declared option. The core sees the change at its
    /// next `GET_VARIABLE_UPDATE`. After a change the host calls the update
    /// display callback of the core, if it gave one, so the core can show
    /// or hide its options.
    pub fn set_option(&mut self, key: &str, value: &str) -> Result<(), OptionError> {
        let Some(state) = self.state.as_deref_mut() else {
            return Err(OptionError::UnknownKey {
                key: key.to_owned(),
            });
        };
        let changed = state.set_option(key, value)?;
        if let Some(callback) = state.display_callback().filter(|_| changed) {
            // A lost state shows as `HostPoisoned` at the next call that
            // returns one; the value is set either way.
            let _ = self.call(|_| callback.call());
        }
        Ok(())
    }

    /// Keeps `values`, `(key, value)` pairs, as the initial option values,
    /// in place of the ones held before. A declared key that lists its
    /// value gets it at once, as [`Host::set_option`] gives it. A held value
    /// that has not applied yet applies at a later `SET_VARIABLES` that
    /// offers it, during `load_game` for example, before the core reads it.
    /// A key whose held value applied once, or that `set_option` changed,
    /// keeps its current value at a later declaration.
    ///
    /// At most [`MAX_OPTIONS`](crate::MAX_OPTIONS) keys are kept; the rest
    /// is cut and logged once. A later pair for the same key wins. Call it
    /// after [`Host::open`] and before [`Host::load_game`].
    pub fn hold_options(&mut self, values: &[(String, String)]) {
        if let Some(state) = self.state.as_deref_mut() {
            state.hold_options(values);
        }
    }

    /// The held values that never applied: a key that the core has not
    /// declared ([`OptionError::UnknownKey`]), or a value that the list of
    /// its key does not have ([`OptionError::UnknownValue`]). Read it after
    /// [`Host::load_game`].
    pub fn held_option_report(&self) -> Vec<OptionError> {
        self.state()
            .map_or_else(Vec::new, State::held_option_report)
    }

    /// Loads content, or no content when the core supports that. Returns
    /// the geometry and timing of the game.
    pub fn load_game(&mut self, request: Option<ContentRequest<'_>>) -> Result<AvInfo, LoadError> {
        if self.game_loaded {
            return Err(LoadError::GameAlreadyLoaded);
        }
        let content = match request {
            Some(request) => Some(self.prepare(&request)?),
            None if self.state().is_some_and(State::supports_no_game) => None,
            None => return Err(LoadError::NoContent),
        };
        self.begin_call();
        let info_ext = content
            .as_ref()
            .map_or(std::ptr::null(), LoadedContent::info_ext);
        self.content = content;
        if let Some(state) = self.state.as_deref_mut() {
            state.set_game_info_ext(info_ext);
            state.begin_load();
        }
        let core = &self.core;
        let content = self.content.as_ref();
        let loaded =
            ffi::lend(&mut self.state, || core.load_game(content)).map_err(poisoned_load)?;
        if let Some(state) = self.state.as_deref_mut() {
            state.end_load();
            foreign::drain_load(self.foreign.as_ref(), state);
        }
        if !loaded {
            self.drop_content();
            return Err(LoadError::Refused);
        }
        self.game_loaded = true;
        // Taken before the read: an event of a core thread placed after it
        // is newer than the value read.
        let read_sequence = foreign::next_sequence();
        let av = self.call(Core::system_av_info).map_err(poisoned_load)?;
        let av = match av.convert() {
            Ok(av) => av,
            Err(e) => {
                self.unload();
                return Err(LoadError::InvalidAvInfo(e));
            }
        };
        let buffers = match self.state.as_deref_mut() {
            Some(state) => state
                .set_loaded_av(av)
                .map(|()| state.mark_av(read_sequence)),
            None => return Err(LoadError::HostPoisoned),
        };
        if let Err(bytes) = buffers {
            self.unload();
            return Err(LoadError::OutOfMemory { bytes });
        }
        let mut devices = [RETRO_DEVICE_JOYPAD; MAX_PORTS];
        if let Some(state) = self.state.as_deref_mut() {
            for (port, device) in (0..JOYPAD_PORTS).zip(&mut devices) {
                *device = state.port_device(port, self.pad_device);
            }
        }
        self.call(|core| {
            for (port, device) in (0..JOYPAD_PORTS).zip(devices) {
                core.set_controller_port_device(port, device);
            }
        })
        .map_err(poisoned_load)?;
        self.port_devices = devices;
        Ok(av)
    }

    /// Sets the context types and versions that the display can make, for
    /// the answers to `SET_HW_RENDER` and `GET_PREFERRED_HW_RENDER`. Call
    /// it before [`Host::load_game`]. Until then the offer is empty, and
    /// every `SET_HW_RENDER` is refused.
    pub fn set_hw_offer(&mut self, offer: ContextOffer) {
        if let Some(state) = self.state.as_deref_mut() {
            state.set_hw_offer(offer);
        }
    }

    /// The context of the last `SET_HW_RENDER` of the load, when the host
    /// accepted it. `None` for a core that draws in memory.
    pub fn hw_request(&self) -> Option<ContextRequest> {
        self.state().and_then(State::hw).map(|hw| hw.request)
    }

    /// The last `SET_HW_RENDER` call, when the host refused it: what the
    /// core asked for and why it got `false`. A later accepted call clears
    /// it.
    pub fn hw_refusal(&self) -> Option<HwRefusal> {
        self.state().and_then(State::hw_refusal)
    }

    /// Sets what the two hardware callbacks give the core: the name of the
    /// framebuffer it draws into, and the lookup of GL functions. Call it
    /// after the display made the context, before
    /// [`Host::context_reset`]. The first lookup stays for the process.
    ///
    /// The contract of `lookup`, which the core relies on when it calls the
    /// address: for a name, it gives 0 or the address of a C function with
    /// the signature of the GL function of that name, valid while the
    /// process runs. It reads no state of the display, so a core can call
    /// it on any thread. [`CoreTarget::lookup`] of a display keeps it.
    ///
    /// [`CoreTarget::lookup`]: neptron_backend::CoreTarget::lookup
    pub fn set_hw_target(&mut self, framebuffer: u32, lookup: fn(&CStr) -> usize) {
        ffi::set_hw_target(framebuffer, lookup);
    }

    /// Calls the `context_reset` of the core: its context is new, and it
    /// makes its GL objects. The caller makes the context current first.
    /// A core with a null callback gets no call.
    pub fn context_reset(&mut self) -> Result<(), RunError> {
        let callback = self.hw_callbacks()?.context_reset;
        self.begin_call();
        if let Some(callback) = callback {
            self.call(|_| callback.call())
                .map_err(|Poisoned| RunError::HostPoisoned)?;
        }
        self.context_live = true;
        Ok(())
    }

    /// Calls the `context_destroy` of the core, once after each
    /// [`Host::context_reset`]: the context goes away. The caller makes
    /// the context current first, and calls it before the host drops.
    /// After a lost context the host calls `context_reset` again with no
    /// `context_destroy`, as libretro.h says.
    pub fn context_destroy(&mut self) -> Result<(), RunError> {
        let callback = self.hw_callbacks()?.context_destroy;
        if !self.context_live {
            return Ok(());
        }
        self.begin_call();
        if let Some(callback) = callback {
            self.call(|_| callback.call())
                .map_err(|Poisoned| RunError::HostPoisoned)?;
        }
        ffi::clear_hw_framebuffer();
        self.context_live = false;
        Ok(())
    }

    /// The line that a drop logs: `Some` while a core context is live,
    /// because `context_reset` ran and `context_destroy` did not.
    pub(crate) fn drop_warning(&self) -> Option<&'static str> {
        self.context_live
            .then_some("the host drops with a live core context: context_destroy did not run")
    }

    fn hw_callbacks(&self) -> Result<crate::state::HwRender, RunError> {
        if !self.game_loaded {
            return Err(RunError::NoGame);
        }
        let state = self.state().ok_or(RunError::HostPoisoned)?;
        state.hw().copied().ok_or(RunError::NoHwRender)
    }

    /// The geometry and timing in force, after `load_game`.
    pub fn av_info(&self) -> Option<AvInfo> {
        self.state().and_then(State::av)
    }

    /// The pixel format in force.
    pub fn pixel_format(&self) -> PixelFormat {
        self.state()
            .map_or(PixelFormat::Xrgb1555, State::pixel_format)
    }

    /// The turn, counter-clockwise, that the core asked for with
    /// `SET_ROTATION`: the picture needs it to be upright. `R0` until the
    /// core asks. A change in a frame is also an [`Event::Rotation`] of
    /// that frame.
    ///
    /// [`Event::Rotation`]: crate::Event::Rotation
    pub fn rotation(&self) -> Rotation {
        self.state().map_or(Rotation::R0, State::rotation)
    }

    /// Sets what the core reads from `port` in the next frame.
    pub fn set_pad(&mut self, port: usize, pad: Pad) -> Result<(), InputError> {
        let set = self
            .state
            .as_deref_mut()
            .is_some_and(|state| state.set_pad(port, pad));
        if set {
            Ok(())
        } else {
            Err(InputError::NoSuchPort { port })
        }
    }

    /// Runs one frame of the core and returns what it produced. The output
    /// borrows the host until the next call. The calls that a thread of the
    /// core made between two frames (the AV info, the geometry, messages,
    /// log lines) come before the calls of this frame; those made during
    /// the frame come after them.
    pub fn run_frame(&mut self) -> Result<FrameOutput<'_>, RunError> {
        if !self.game_loaded {
            return Err(RunError::NoGame);
        }
        let state = self.state.as_deref_mut().ok_or(RunError::HostPoisoned)?;
        state.begin_call();
        state.begin_run();
        self.drain_foreign()?;
        self.call(Core::run)
            .map_err(|Poisoned| RunError::HostPoisoned)?;
        self.drain_foreign()?;
        let state = self.state.as_deref_mut().ok_or(RunError::HostPoisoned)?;
        state.end_run();
        Ok(state.output())
    }

    /// Gives the state the calls of the threads of the core. After a full
    /// event queue it reads the AV info of the core again, since a dropped
    /// event may hold the last rate; the read gives the timing and the
    /// maximum, and the base size and aspect in force stay when they fit.
    fn drain_foreign(&mut self) -> Result<(), RunError> {
        let state = self.state.as_deref_mut().ok_or(RunError::HostPoisoned)?;
        if !foreign::drain(self.foreign.as_ref(), state) {
            return Ok(());
        }
        // Taken before the read, as in `load_game`.
        let sequence = foreign::next_sequence();
        let raw = self
            .call(Core::system_av_info)
            .map_err(|Poisoned| RunError::HostPoisoned)?;
        let state = self.state.as_deref_mut().ok_or(RunError::HostPoisoned)?;
        state.resync_av_info(sequence, &raw);
        Ok(())
    }

    /// Calls `retro_reset`.
    pub fn reset(&mut self) -> Result<(), RunError> {
        if !self.game_loaded {
            return Err(RunError::NoGame);
        }
        self.begin_call();
        self.call(Core::reset)
            .map_err(|Poisoned| RunError::HostPoisoned)
    }

    /// Copies the save RAM of the core into `out` and returns its length.
    /// 0 means the core has no save RAM. The session writes `out` with
    /// [`write_save_file`](crate::write_save_file) off the frame thread.
    pub fn copy_save_ram(&mut self, out: &mut Vec<u8>) -> Result<usize, SaveRamError> {
        if !self.game_loaded {
            return Err(SaveRamError::NoGame);
        }
        self.call(|core| core.read_save_ram(out))
            .map_err(|Poisoned| SaveRamError::HostPoisoned)?
    }

    /// Copies `bytes` (a save file) into the save RAM of the core, after
    /// `load_game`. A length that differs from the core's loads the smaller
    /// of the two.
    pub fn load_save_ram(&mut self, bytes: &[u8]) -> Result<SaveRamLoad, SaveRamError> {
        if !self.game_loaded {
            return Err(SaveRamError::NoGame);
        }
        self.call(|core| core.write_save_ram(bytes))
            .map_err(|Poisoned| SaveRamError::HostPoisoned)?
    }

    /// The flags of the last `SET_SERIALIZATION_QUIRKS` of the core, as
    /// the host answered them. All clear when the core sent none.
    pub fn serialization_quirks(&self) -> SerializationQuirks {
        self.state()
            .map_or_else(SerializationQuirks::default, State::serialization_quirks)
    }

    /// The size of a state of the core now (`retro_serialize_size`).
    ///
    /// # Errors
    ///
    /// [`StateError::NoStates`] for 0, [`StateError::TooLarge`] above
    /// [`MAX_CORE_STATE_BYTES`](crate::MAX_CORE_STATE_BYTES),
    /// [`StateError::NoGame`] before a load.
    pub fn state_size(&mut self) -> Result<usize, StateError> {
        if !self.game_loaded {
            return Err(StateError::NoGame);
        }
        self.begin_call();
        let size = self
            .call(Core::serialize_size)
            .map_err(|Poisoned| StateError::HostPoisoned)?;
        checked_state_size(size)
    }

    /// Makes a state of the core into `out` and returns its length: the
    /// size of [`Host::state_size`] at this call. `out` grows only when it
    /// has less room; a buffer made with that room does not allocate. A
    /// GL core needs its context current, as for `run_frame`.
    ///
    /// # Errors
    ///
    /// The errors of [`Host::state_size`], [`StateError::OutOfMemory`],
    /// and [`StateError::Refused`] when `retro_serialize` returns false;
    /// `out` is then empty.
    pub fn save_state(&mut self, out: &mut Vec<u8>) -> Result<usize, StateError> {
        let size = self.state_size()?;
        out.clear();
        out.try_reserve_exact(size)
            .map_err(|_| StateError::OutOfMemory { bytes: size })?;
        out.resize(size, 0);
        let made = self
            .call(|core| core.serialize(out))
            .map_err(|Poisoned| StateError::HostPoisoned)?;
        if !made {
            out.clear();
            return Err(StateError::Refused);
        }
        Ok(size)
    }

    /// Gives the core the state in `state` (`retro_unserialize`). A state
    /// shorter than [`Host::state_size`] goes to the core padded with
    /// zeros to that size, since a core may read that many bytes whatever
    /// the length (PCSX ReARMed does); `state` has its length again after
    /// the call. A longer state goes as it is: the core decides. A GL core
    /// needs its context current.
    ///
    /// # Errors
    ///
    /// The errors of [`Host::state_size`], [`StateError::OutOfMemory`] for
    /// the padding, and [`StateError::Refused`] when the core refuses the
    /// state. A core that refuses a state may have changed its own state
    /// already; the caller gives it a good state again.
    pub fn load_state(&mut self, state: &mut Vec<u8>) -> Result<(), StateError> {
        let size = self.state_size()?;
        let len = state.len();
        if len < size {
            state
                .try_reserve_exact(size - len)
                .map_err(|_| StateError::OutOfMemory { bytes: size })?;
            state.resize(size, 0);
        }
        let taken = self.call(|core| core.unserialize(state));
        state.truncate(len);
        match taken {
            Ok(true) => Ok(()),
            Ok(false) => Err(StateError::Refused),
            Err(Poisoned) => Err(StateError::HostPoisoned),
        }
    }

    /// The log records of the last call into the core.
    pub fn logs(&self) -> &[LogRecord] {
        self.state().map_or(&[], State::logs)
    }

    /// The error-level records of the last call into the core, the first
    /// [`ERROR_LOG_CAPACITY`](crate::ERROR_LOG_CAPACITY) of them. They are
    /// kept also when [`Host::logs`] was full and dropped them.
    pub fn error_logs(&self) -> &[LogRecord] {
        self.state().map_or(&[], State::error_logs)
    }

    /// The records of the last call that [`Host::logs`] dropped because it
    /// was full.
    pub fn dropped_logs(&self) -> usize {
        self.state().map_or(0, State::dropped_logs)
    }

    fn prepare(&self, request: &ContentRequest<'_>) -> Result<LoadedContent, LoadError> {
        let rules = ContentRules {
            need_fullpath: self.system_info.need_fullpath,
            block_extract: self.system_info.block_extract,
            overrides: self.state().map_or(&[], State::content_overrides),
        };
        LoadedContent::prepare(request, &rules)
    }

    fn unload(&mut self) {
        if self.game_loaded {
            self.call_for_teardown(Core::unload_game);
            self.game_loaded = false;
        }
        self.drop_content();
    }

    /// Clears the state's pointer to the content before the content goes.
    fn drop_content(&mut self) {
        if let Some(state) = self.state.as_deref_mut() {
            state.set_game_info_ext(std::ptr::null());
        }
        self.content = None;
    }

    /// Starts a public call that is not a frame.
    fn begin_call(&mut self) {
        if let Some(state) = self.state.as_deref_mut() {
            state.begin_call();
            state.begin_outside_run();
        }
    }

    fn state(&self) -> Option<&State> {
        self.state.as_deref()
    }

    /// Calls into the core for teardown, also when the state is lost: then
    /// the call runs with no state lent, and every callback returns its
    /// default. The core must never keep a game loaded after its content is
    /// freed.
    fn call_for_teardown(&mut self, f: impl Fn(&Core)) {
        let core = &self.core;
        let mut ran = false;
        // A state lost after the call is reported by `ran`; nothing else can
        // use the error here.
        let _ = ffi::lend(&mut self.state, || {
            ran = true;
            f(core);
        });
        if !ran {
            f(core);
        }
    }

    /// Drops the state, as a call that loses it does. For tests only.
    #[cfg(test)]
    pub(crate) fn lose_state(&mut self) {
        self.state = None;
    }

    /// Calls into the core with the state lent to the callbacks.
    fn call<R>(&mut self, f: impl FnOnce(&Core) -> R) -> Result<R, Poisoned> {
        let core = &self.core;
        ffi::lend(&mut self.state, || f(core))
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        // The session owns the order of the teardown; a drop with a live
        // context means it skipped `context_destroy`, and the core frees its
        // GL objects in a context that is no longer current. Nothing reads
        // the log of the state after the drop, so the line goes to stderr.
        if let Some(warning) = self.drop_warning() {
            eprintln!("neptron-libretro: {warning}");
        }
        self.unload();
        if self.initialized {
            self.call_for_teardown(Core::deinit);
        }
    }
}

fn poisoned_load(_: Poisoned) -> LoadError {
    LoadError::HostPoisoned
}

fn config_path(path: &Path) -> Result<CString, OpenError> {
    c_path(path).map_err(|_| OpenError::InvalidPath {
        path: path.to_owned(),
    })
}

fn system_info(raw: CoreSystemInfo) -> Result<SystemInfo, OpenError> {
    let text = |bytes: Option<Vec<u8>>, field| {
        bytes
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .ok_or(OpenError::InvalidSystemInfo { field })
    };
    let extensions = text(raw.extensions, "valid_extensions")?;
    Ok(SystemInfo {
        name: text(raw.name, "library_name")?,
        version: text(raw.version, "library_version")?,
        extensions: extensions
            .split('|')
            .filter(|e| !e.is_empty())
            .map(str::to_ascii_lowercase)
            .collect(),
        need_fullpath: raw.need_fullpath,
        block_extract: raw.block_extract,
    })
}
