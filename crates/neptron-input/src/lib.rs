//! Input: SDL3 gamepads, evdev keyboards, RetroPad mapping and hotplug.
//!
//! The pure parts decide: device ids and ports, the mapping of raw device
//! input to the RetroPad, the port of each device across hotplug, and the
//! hotkeys of the frontend. The device backends behind the `sdl3` and
//! `evdev` features only read devices and feed the pure parts.

// `unsafe` is denied in every module but `ffi`, the one call into SDL3
// that the `sdl3` crate does not wrap.
#![deny(unsafe_code)]

#[cfg(all(feature = "evdev", target_os = "linux"))]
mod caps_lock;
mod control_table;
mod device;
mod facts;
#[cfg(feature = "sdl3")]
#[allow(unsafe_code)]
mod ffi;
mod game_layout;
mod generic_layout;
mod guided;
mod hotkeys;
mod key_map;
#[cfg(all(feature = "evdev", target_os = "linux"))]
mod keyboards;
mod kind;
mod letter_prompt;
mod mapper;
mod mapping_file;
mod notice;
mod overrides;
mod pad_map;
mod pad_maps;
mod pad_test;
mod player_map;
mod port_table;
mod ports;
mod raw;
mod raw_state;
mod roster;
mod scan;
mod scripted;
#[cfg(feature = "sdl3")]
mod sdl;
mod silent;
mod state;
mod stick_dpad;

#[cfg(all(feature = "evdev", target_os = "linux"))]
pub use caps_lock::{CapsLockError, CapsLockLights};
pub use control_table::{ControlTable, LETTER_COUNT, LETTERS, TableError};
pub use device::{
    DeviceIdentity, GAMEPAD_DEVICE_BASE, KEYBOARD_DEVICE_BASE, MAX_KEYBOARDS, MAX_PORTS, port_of,
};
pub use facts::{PadFacts, PrintedLabel, UsbId, raw_map_of_mapping};
pub use game_layout::{AUTO_LAYOUT, GameLayout, NO_LAYOUT, Offered, SystemLayouts};
pub use generic_layout::{
    AxisRole, GENERIC_AXES, GENERIC_BUTTON_ORDER, GENERIC_DPAD_THRESHOLD, GenericLayout,
    JoystickCounts, MIN_GENERIC_BUTTONS, NotAGamepad, dpad_axis_values,
};
pub use guided::{
    AxisEnd, Guided, GuidedMapping, GuidedNote, MAP_AXIS_RELEASE, MAP_IDLE_TIMEOUT_NS,
    MAP_RELEASE_HINT_NS, MAP_SKIP_HOLD_NS, MAP_SKIP_REST_HOLD_NS, MAP_TOTAL_TIMEOUT_NS, Prompt,
    guided_steps,
};
pub use hotkeys::{
    BLIND_RECOVERY_COMBO, BLIND_RECOVERY_HOLD_NS, Hotkey, Hotkeys, QUICK_MENU_COMBO,
    QUICK_MENU_HOLD_NS, START_HOLD_BLOCKER, START_HOLD_BUTTON,
};
pub use key_map::{KEY_MAP, key_control, looks_like_keyboard, mapped_keys_down};
#[cfg(all(feature = "evdev", target_os = "linux"))]
pub use keyboards::{EvdevKeyboards, INPUT_DIR, KEYBOARD_SCAN_INTERVAL_POLLS};
pub use kind::{
    ControllerKind, KIND_PAD_MIN_AXES, KIND_STICK_MAX_AXES, KIND_STICK6_MAX_BUTTONS,
    KIND_STICK6_MIN_BUTTONS, KIND_STICK8_MIN_BUTTONS, KINDS, KindSource, ListedController, Place,
    STICK_WORDS, kind_of, propose_kind,
};
pub use letter_prompt::{LetterPrompt, LetterStep};
pub use mapper::{Mapper, MapperError};
pub use mapping_file::{
    COMMUNITY_MAPPING_FILE, MAPPING_FILE, MappingLineError, Mappings, parse_mappings,
    read_mapping_file,
};
pub use notice::{InputNotice, MAX_NOTICES};
pub use overrides::{ControlsLevel, GameControls, LetterOverrides, OverrideLayers};
pub use pad_map::{
    AxisTarget, PAD_BUTTON_MAP, STANDARD_AXES, STICK_DEAD_ZONE, TRIGGER_DEAD_ZONE, TRIGGER_FULL,
    TRIGGER_THRESHOLD, axis_target, hat_values, pad_control, stick_value, trigger_axis,
    trigger_travel, trigger_value,
};
pub use pad_maps::{BuiltinMaps, MapKind, PadLayout, PadMap, PadMaps, PlayerMaps};
pub use pad_test::{
    PadTest, TEST_AXIS_MOVE, TEST_DRIFT_END, TEST_DRIFT_NS, TEST_IDLE_TIMEOUT_NS,
    TEST_LEAVE_HOLD_NS, TEST_STUCK_NS, TEST_TOTAL_TIMEOUT_NS, TestInput, TestLeave, TestStep,
    test_bindings,
};
pub use player_map::{
    Binding, BindingError, CONTROL_KEYS, Digital, HatDirection, MAP_AXIS_THRESHOLD, MENU_CONTROLS,
    PlayerMap, control_key, control_of_key, is_axis,
};
pub use port_table::PadId;
pub use ports::PortStates;
pub use raw::{HatState, KeyAction, KeyCode, PadAxis, PadButton, RawInput};
pub use raw_state::{MAX_RAW_AXES, MAX_RAW_BUTTONS, MAX_RAW_HATS, RawReads, RawState};
pub use roster::{
    Capture, PLAYER_PORTS, PadInfo, PadKey, PadRoster, PortRule, Roster, RosterEntry, RosterError,
    Watch, Watched,
};
pub use scripted::{ScriptedPad, ScriptedPads};
#[cfg(feature = "sdl3")]
pub use sdl::{SCAN_INTERVAL_POLLS, SdlGamepads, SdlInputError};
pub use silent::{
    PadActivity, PadSignal, SILENT_PAD_AFTER_NS, SILENT_PAD_OTHER_PRESSES, SilentPad, SilentPads,
};
pub use stick_dpad::{STICK_DPAD_PRESS, STICK_DPAD_RELEASE, StickDpad};
