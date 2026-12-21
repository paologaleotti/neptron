//! The scenes of the screens: each one drives a [`Screens`] router with
//! fixture data and actions to the state it shows.

use crate::frame::UiFrame;
use crate::input::UiAction;
use crate::metrics::Form;
use crate::registry::{BOTH, LANDSCAPE, SceneDef};
use crate::snapshot::{
    ActionId, MappingId, MappingStage, PadMapping, PageId, PicturePosition, PictureScope,
    SessionInfo, VideoStatus,
};
use crate::snapshot::{
    ChoiceOption, ConfirmId, DisplayInfo, GameEntry, GameId, GameMarks, GameSource, GameWindow,
    Level, MenuItem, Notice, NoticeId, NoticeKind, PendingConfirm, ProfileEntry, ProfileId, Scopes,
    SettingKey, SettingValue, SettingsPage, Snapshot, SystemEntry, SystemId,
};
use crate::theme::Theme;

use super::game_list::WINDOW_ROWS;
use super::option_scenes;
use super::pad_test_scenes;
use super::pi_scenes;
use super::picture_scenes::{
    SceneDisplay, picture_texts as texts, quick_dos_modes, quick_reset_modes, settings_modes,
    settings_rates,
};
use super::router::Screen;
use super::row_help;
use super::scene_icons::{fill_icons, scene_page};
use super::{
    ADVANCED_PAGE, AUDIO_PAGE, DISPLAY_PAGE, GRID_PAGE, INPUT_PAGE, LIBRARY_PAGE, NETWORK_PAGE,
    POSITION_GAME_PAGE, POSITION_MONITOR_PAGE, POSITION_SYSTEM_PAGE, QUICK_MENU_PAGE, QUIT_GAME,
    RESUME, SETTINGS_PAGE, SYSTEM_PAGE, Screens, VIDEO_PAGE,
};

pub(super) const SCENES: &[SceneDef] = &[
    SceneDef {
        name: "screens/screensaver-start",
        build: screensaver_start,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/screensaver-wall",
        build: screensaver_wall,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/screensaver-later",
        build: screensaver_later,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/home",
        build: home,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/home-empty",
        build: home_empty,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/settings",
        build: settings,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/breadcrumb-long",
        build: breadcrumb_long,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/games-top",
        build: games_top,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/games-middle",
        build: games_middle,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/games-end",
        build: games_end,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/games-one",
        build: games_one,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/games-empty",
        build: games_empty,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/games-arcade",
        build: games_arcade,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/games-versions",
        build: games_versions,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/display",
        build: display,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/display-style",
        build: display_style,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/picture-mode",
        build: picture_mode_crt,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/picture-mode-panel",
        build: picture_mode_panel,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/picture-mode-tv",
        build: picture_mode_tv,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/picture-mode-speed-not-held",
        build: picture_mode_speed_not_held,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/refresh-rate",
        build: refresh_rate_crt,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/picture-mode-reset",
        build: picture_mode_reset,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/picture-mode-judging",
        build: picture_mode_judging,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/picture-mode-judging-last",
        build: picture_mode_judging_last,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/notice-picture-long",
        build: notice_picture_long,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/scanlines-crt",
        build: scanlines_crt,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/flicker-filter",
        build: flicker_filter,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/display-safe-mode",
        build: display_safe_mode,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/display-tv",
        build: display_tv,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/display-tv-standard",
        build: display_tv_standard,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/display-tv-pal",
        build: display_tv_pal,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/tv-60hz-games",
        build: tv_60hz_games,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/notice-tv-60hz",
        build: notice_tv_60hz,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/confirm-10s",
        build: confirm_10s,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/confirm-3s",
        build: confirm_3s,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/confirm-0s",
        build: confirm_0s,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/notice",
        build: notice,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/notice-warning",
        build: notice_warning,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/notice-choice",
        build: notice_choice,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/notice-generic-pad",
        build: notice_generic_pad,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/notice-set-files",
        build: notice_set_files,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/notice-wrong-set",
        build: notice_wrong_set,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/notice-set-disk",
        build: notice_set_disk,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/notice-game-stopped",
        build: notice_game_stopped,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/notice-game-refused",
        build: notice_game_refused,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/notice-game-ended",
        build: notice_game_ended,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/notice-slow-speed",
        build: notice_slow_speed,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/notice-slow-internal-resolution",
        build: notice_slow_internal_resolution,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/notice-slow-speed-sound-off",
        build: notice_slow_speed_sound_off,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/notice-display-late",
        build: notice_display_late,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/quick-menu",
        build: quick_menu,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/quick-menu-panel",
        build: quick_menu_panel,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/quick-menu-keep",
        build: quick_menu_keep,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/quick-menu-video",
        build: quick_menu_video,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/quick-menu-video-filtered",
        build: quick_menu_video_filtered,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/quick-menu-video-long",
        build: quick_menu_video_long,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/display-video",
        build: display_video,
        forms: BOTH,
    },
    SceneDef {
        name: "pattern/grid",
        build: grid,
        forms: BOTH,
    },
    SceneDef {
        name: "pattern/position",
        build: position_monitor,
        forms: BOTH,
    },
    SceneDef {
        name: "pattern/position-game-limit",
        build: position_game_limit,
        forms: BOTH,
    },
    SceneDef {
        name: "pattern/position-tv",
        build: position_tv,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/audio",
        build: audio,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/systems",
        build: option_scenes::systems,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/system-page",
        build: option_scenes::system_page,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/game-options",
        build: option_scenes::game_options,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/restart-notice",
        build: option_scenes::restart_notice,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/internal-resolution-system",
        build: option_scenes::resolution_system_page,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/internal-resolution-game",
        build: option_scenes::resolution_game_options,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/internal-resolution-values",
        build: option_scenes::resolution_values_list,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/audio-output",
        build: audio_output,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/quick-menu-volume",
        build: quick_menu_volume,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/library-scanning",
        build: library_scanning,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/network",
        build: network,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/network-two-ports",
        build: network_two_ports,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/network-no-address",
        build: network_no_address,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/network-unknown",
        build: network_unknown,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/network-share-off",
        build: network_share_off,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/network-name",
        build: network_name,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/input",
        build: input,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/input-empty",
        build: input_empty,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/pad-page",
        build: pad_page,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/pad-mapping",
        build: pad_mapping,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/pad-mapping-note",
        build: pad_mapping_note,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/pad-mapping-review",
        build: pad_mapping_review,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/pad-mapping-incomplete",
        build: pad_mapping_incomplete,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/pad-test-stick8",
        build: pad_test_scenes::stick8,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/pad-test-stick6",
        build: pad_test_scenes::stick6,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/pad-test-pad6",
        build: pad_test_scenes::pad6,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/pad-test-gamepad",
        build: pad_test_scenes::gamepad,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/pad-test-other",
        build: pad_test_scenes::other,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/pad-test-in-game",
        build: pad_test_scenes::in_game_stick8,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/pad-test-stuck",
        build: pad_test_scenes::stuck_in_game,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/pad-test-other-full",
        build: pad_test_scenes::other_full,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/system",
        build: system,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/system-shutdown-confirm",
        build: system_shutdown_confirm,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/system-shutting-down",
        build: system_shutting_down,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/system-format",
        build: system_format,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/system-format-confirm",
        build: system_format_confirm,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/bios-files",
        build: bios_files,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/advanced",
        build: advanced,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/advanced-screen-buffer",
        build: advanced_screen_buffer,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/bios-files-missing",
        build: bios_files_missing,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/bios-files-none",
        build: bios_files_none,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/bios-files-boards",
        build: bios_files_boards,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/bios-files-board-missing",
        build: bios_files_board_missing,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/save-state",
        build: save_state,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/load-state",
        build: load_state,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/quick-menu-disc",
        build: quick_menu_disc,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/disc",
        build: disc,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/notice-bios-missing",
        build: notice_bios_missing,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/notice-bios-wrong",
        build: notice_bios_wrong,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/notice-board-bios-missing",
        build: notice_board_bios_missing,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/notice-disc-missing",
        build: notice_disc_missing,
        forms: LANDSCAPE,
    },
    SceneDef {
        name: "screens/output-pi4-hdmi",
        build: pi_scenes::output_pi4_hdmi,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/output-pi4-composite",
        build: pi_scenes::output_pi4_composite,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/output-pi4-confirm",
        build: pi_scenes::output_pi4_confirm,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/output-pi4-confirm-app",
        build: pi_scenes::output_pi4_confirm_app,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/output-pi4-blocked",
        build: pi_scenes::output_pi4_blocked,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/output-pc",
        build: pi_scenes::output_pc,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/notice-output-no-effect",
        build: pi_scenes::notice_output_no_effect,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/output-pi4-restarting",
        build: pi_scenes::output_pi4_restarting,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/output-pi4-boards",
        build: pi_scenes::output_pi4_boards,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/output-pi4-board-confirm",
        build: pi_scenes::output_pi4_board_confirm,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/output-pi4-rgb-dual-confirm",
        build: pi_scenes::output_pi4_rgb_dual_confirm,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/display-pi4-board-interlace",
        build: pi_scenes::display_pi4_board_interlace,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/display-pi4-board-screen-type",
        build: pi_scenes::display_pi4_board_screen_type,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/notice-output-stays-hdmi",
        build: pi_scenes::notice_output_stays_hdmi,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/notice-output-stays-composite",
        build: pi_scenes::notice_output_stays_composite,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/notice-output-not-here",
        build: pi_scenes::notice_output_not_here,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/notice-output-not-here-hdmi",
        build: pi_scenes::notice_output_not_here_hdmi,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/notice-output-not-written",
        build: pi_scenes::notice_output_not_written,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/notice-output-next-start",
        build: pi_scenes::notice_output_next_start,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/notice-no-board-sound",
        build: pi_scenes::notice_no_board_sound,
        forms: BOTH,
    },
    SceneDef {
        name: "screens/display-tv-secam-pi5",
        build: pi_scenes::display_tv_secam_pi5,
        forms: BOTH,
    },
];

/// The settings of the fixtures.
pub(super) const OUTPUT: SettingKey = SettingKey(1);
pub(super) const MONITOR: SettingKey = SettingKey(2);
pub(super) const STYLE: SettingKey = SettingKey(3);
pub(super) const REFRESH: SettingKey = SettingKey(4);
pub(super) const VOLUME: SettingKey = SettingKey(6);
pub(super) const AUDIO_OUTPUT: SettingKey = SettingKey(7);

/// The path from home to the Settings page with the fixture systems.
pub(super) const TO_SETTINGS: [UiAction; 6] = [
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Accept,
];

/// The path from home to the display panel with the fixture systems.
pub(super) const TO_DISPLAY: [UiAction; 7] = [
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Accept,
    UiAction::Accept,
];

/// The path from home to the audio panel with the fixture systems.
pub(super) const TO_AUDIO: [UiAction; 8] = [
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Accept,
    UiAction::Down,
    UiAction::Accept,
];

/// The path from home to the Input panel with the fixture systems.
pub(super) const TO_INPUT: [UiAction; 9] = [
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Accept,
    UiAction::Down,
    UiAction::Down,
    UiAction::Accept,
];

/// The path from home to the Systems panel with the fixture systems.
pub(super) const TO_SYSTEMS: [UiAction; 10] = [
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Accept,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Accept,
];

/// The path from home to the Library panel with the fixture systems.
pub(super) const TO_LIBRARY: [UiAction; 11] = [
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Accept,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Accept,
];

/// The path from home to the Network panel with the fixture systems.
pub(super) const TO_NETWORK: [UiAction; 12] = [
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Accept,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Accept,
];

/// The path from home to the Machine panel with the fixture systems.
pub(super) const TO_SYSTEM: [UiAction; 13] = [
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Accept,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Accept,
];

/// The action of the fixture `Restart` row.
pub(super) const REBOOT: crate::snapshot::ActionId = crate::snapshot::ActionId(2);
/// The action of the fixture `Shut down` row.
pub(super) const SHUT_DOWN: crate::snapshot::ActionId = crate::snapshot::ActionId(3);

/// The rows of the Machine panel as the app gives them: the BIOS files page,
/// always enabled, then the power rows, enabled or disabled for `reason`,
/// then the Advanced page, always enabled.
pub(super) fn system_rows(reason: Option<&str>) -> Vec<MenuItem> {
    let bios = MenuItem::new(
        SettingKey(9),
        "BIOS files",
        SettingValue::Page(BIOS_FILES_PAGE),
    );
    let rows = [
        (
            10,
            "Restart",
            REBOOT,
            "Restart NEPTRON?",
            "Settings and saves are written first. Then the machine starts again.",
            "Restarting...",
        ),
        (
            11,
            "Shut down",
            SHUT_DOWN,
            "Shut down NEPTRON?",
            "Settings and saves are written first. Then the machine turns off.",
            "Shutting down...",
        ),
    ];
    let power = rows
        .into_iter()
        .map(|(key, label, action, question, message, working)| {
            let row = MenuItem::new(SettingKey(key), label, SettingValue::Action(action))
                .with_confirm(question, message, working);
            match reason {
                Some(reason) => row.unavailable(reason),
                None => row,
            }
        });
    let advanced = MenuItem::new(
        SettingKey(13),
        "Advanced",
        SettingValue::Page(ADVANCED_PAGE),
    );
    std::iter::once(bios)
        .chain(power)
        .chain(std::iter::once(advanced))
        .collect()
}

/// The BIOS files page of the app, under Settings > Machine.
pub(super) const BIOS_FILES_PAGE: crate::snapshot::PageId = crate::snapshot::PageId(0x0200);

/// The Disc page of the app, under the quick menu.
pub(super) const DISC_PAGE: crate::snapshot::PageId = crate::snapshot::PageId(0x0201);

/// The Save state page of the app, under the quick menu.
pub(super) const SAVE_STATE_PAGE: crate::snapshot::PageId = crate::snapshot::PageId(0x0203);
/// The Load state page of the app, under the quick menu.
pub(super) const LOAD_STATE_PAGE: crate::snapshot::PageId = crate::snapshot::PageId(0x0204);

/// A test card of 64 by 48 pixels for the picture of a state: a dark
/// field, a white border, a green diagonal from the top-left to the
/// bottom-right corner, and a red block at the top-left, so the shape and
/// the direction show. `hue` moves the colour of the field.
pub(super) fn state_card(hue: u32) -> crate::snapshot::RowPicture {
    let (w, h) = (64u32, 48u32);
    let pixels = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| {
            if x == 0 || y == 0 || x == w - 1 || y == h - 1 {
                0x00FF_FFFF
            } else if x < 12 && y < 9 {
                0x00E0_2020
            } else if x * h / w == y {
                0x0020_E020
            } else {
                0x0010_1840 + (hue << 16)
            }
        })
        .collect();
    crate::snapshot::RowPicture::new(w, h, pixels).unwrap_or_else(crate::snapshot::RowPicture::none)
}

/// The ten slots of a game: two states with a date, one with no clock, a
/// damaged file, a save in flight, the rest empty. On the Save state page
/// a used slot asks first; on the Load state page a slot that cannot load
/// is disabled with its reason.
pub(super) fn state_rows(save: bool) -> Vec<MenuItem> {
    let slot = |n: u32| {
        MenuItem::new(
            SettingKey(0x0500 + n),
            format!("Slot {n}"),
            SettingValue::Action(crate::snapshot::ActionId(0x0300 + n)),
        )
    };
    let used = |n: u32, note: &str, help: &str, hue: u32| {
        let row = slot(n)
            .with_note(note)
            .with_picture(state_card(hue))
            .with_help(if save {
                format!("{help} A save here replaces it.")
            } else {
                help.to_owned()
            });
        if save {
            row.with_confirm(
                "Replace this state?",
                format!("The state in slot {n} goes, and this moment takes its place."),
                "Saving...",
            )
        } else {
            row
        }
    };
    let empty = |n: u32| {
        let row = slot(n)
            .with_picture(crate::snapshot::RowPicture::none())
            .with_help("No state in this slot.");
        if save {
            row.with_note("Empty")
        } else {
            row.unavailable("Empty")
        }
    };
    let mut rows = vec![
        used(1, "02 Dec 14:30", "Saved on 2 Dec 2026 at 14:30.", 0),
        used(2, "15 Jan 08:00", "Saved on 15 Jan 2027 at 08:00.", 0x30),
        used(3, "2nd newest", "The 2nd newest state.", 0x60),
    ];
    let damaged = slot(4)
        .with_picture(crate::snapshot::RowPicture::none())
        .with_help("The file of this state is damaged. It is kept.");
    rows.push(if save {
        damaged.with_note("Damaged")
    } else {
        damaged.unavailable("Damaged")
    });
    rows.push(
        slot(5)
            .with_picture(crate::snapshot::RowPicture::none())
            .unavailable("Saving..."),
    );
    rows.extend((6..=10).map(empty));
    rows
}

/// A page of the slots, opened from the quick menu over the game.
fn state_page(frame: &mut UiFrame, theme: &Theme, form: Form, save: bool) {
    let (page, label) = if save {
        (SAVE_STATE_PAGE, "Save state")
    } else {
        (LOAD_STATE_PAGE, "Load state")
    };
    let mut snap = in_game();
    let mut rows = quick_rows();
    rows.insert(
        2,
        MenuItem::new(SettingKey(0x0600), label, SettingValue::Page(page)),
    );
    snap.settings = scene_page(QUICK_MENU_PAGE, "Quick menu", rows);
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &[], frame);
    screens.update(
        &snap,
        &[
            UiAction::Menu,
            UiAction::Down,
            UiAction::Down,
            UiAction::Accept,
        ],
        frame,
    );
    // A slot is a data row: the app gives it no icon.
    snap.settings = SettingsPage::new(page, label, state_rows(save));
    screens.update(&snap, &[], frame);
    screens.update(&snap, &[UiAction::Down], frame);
}

/// The Save state page, with the focus on slot 2.
fn save_state(frame: &mut UiFrame, theme: &Theme, form: Form) {
    state_page(frame, theme, form, true);
}

/// The Load state page, with the focus on slot 2.
fn load_state(frame: &mut UiFrame, theme: &Theme, form: Form) {
    state_page(frame, theme, form, false);
}

/// The fixture systems with the Machine panel in the snapshot.
pub(super) fn with_system(reason: Option<&str>) -> Snapshot {
    let mut snap = with_systems();
    snap.settings = scene_page(SYSTEM_PAGE, "Machine", system_rows(reason));
    snap
}

/// The path from a running game to the video page of the quick menu.
pub(super) const TO_VIDEO: [UiAction; 5] = [
    UiAction::Menu,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Accept,
];

/// The path from a running game to the display panel, through the
/// Settings page of the quick menu.
pub(super) const TO_GAME_DISPLAY: [UiAction; 7] = [
    UiAction::Menu,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Down,
    UiAction::Accept,
    UiAction::Accept,
];

pub(super) const NES: SystemId = SystemId(1);
pub(super) const SNES: SystemId = SystemId(2);
pub(super) const MEGA_DRIVE: SystemId = SystemId(3);
/// The size of the long list of the fixtures.
pub(super) const LONG_LIST: usize = 10_000;
/// A title that is too long for a row, at the middle of the long list.
pub(super) const LONG_TITLE: &str =
    "The Legend of the Mystical Ninja: Ganbare Goemon, Special Collector's Edition";

const FIRST_WORDS: [&str; 24] = [
    "Astro", "Bit", "Castle", "Crystal", "Dragon", "Electric", "Final", "Galaxy", "Hyper", "Iron",
    "Jungle", "Kung-Fu", "Lunar", "Mega", "Neo", "Ocean", "Pixel", "Quantum", "Rocket", "Shadow",
    "Turbo", "Ultra", "Vector", "Wonder",
];
const SECOND_WORDS: [&str; 16] = [
    "Quest", "Racer", "Fighter", "Saga", "Patrol", "Blaster", "Legend", "Rally", "Warriors",
    "Panic", "Strike", "Odyssey", "Heroes", "Tactics", "Raiders", "Story",
];
const SUFFIXES: [&str; 5] = ["", "", " II", " 3", " Deluxe"];

/// The systems of the fixtures.
pub(super) fn systems() -> Vec<SystemEntry> {
    vec![
        SystemEntry::new(NES, "Nintendo Entertainment System", 312),
        SystemEntry::new(SNES, "Super Nintendo", LONG_LIST as u32),
        SystemEntry::new(MEGA_DRIVE, "Mega Drive", 1),
    ]
}

/// The title of game `index` of a fixture list: made up, sorted by its
/// first word, and the same on every run.
pub(super) fn title(index: usize) -> String {
    if index == LONG_LIST / 2 {
        return LONG_TITLE.to_owned();
    }
    let first = FIRST_WORDS[index * FIRST_WORDS.len() / LONG_LIST % FIRST_WORDS.len()];
    let second = SECOND_WORDS[index % SECOND_WORDS.len()];
    let suffix = SUFFIXES[index / SECOND_WORDS.len() % SUFFIXES.len()];
    format!("{first} {second}{suffix}")
}

/// A window of `count` rows from `first` of a fixture list of `total`
/// games.
pub(super) fn window(source: GameSource, first: usize, total: usize, count: usize) -> GameWindow {
    let system = match source {
        GameSource::System(id) => id,
        _ => NES,
    };
    let rows = (first..total.min(first + count))
        .map(|i| {
            let mut game = GameEntry::new(GameId(i as u64), system, title(i));
            game.favourite = i % 11 == 3;
            game
        })
        .collect();
    GameWindow::new(source, first, total, rows)
}

/// The version in the home title of the scenes: fixed, so a new version
/// of the workspace changes no golden.
pub(super) const SCENE_VERSION: &str = "0.2.0";

/// A snapshot with the fixture systems.
pub(super) fn with_systems() -> Snapshot {
    Snapshot {
        systems: systems(),
        version: SCENE_VERSION,
        ..Snapshot::default()
    }
}

/// The screensaver over the home screen, `frames` UI frames after its
/// start.
fn screensaver_at(frame: &mut UiFrame, theme: &Theme, form: Form, frames: u64) {
    let mut snap = with_systems();
    snap.screensaver = Some(frames);
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &[], frame);
}

/// The start: the centre, in red.
fn screensaver_start(frame: &mut UiFrame, theme: &Theme, form: Form) {
    screensaver_at(frame, theme, form, 0);
}

/// The first wall: the bottom edge, in orange.
fn screensaver_wall(frame: &mut UiFrame, theme: &Theme, form: Form) {
    screensaver_at(frame, theme, form, 108);
}

/// 1200 frames in: eleven walls, in green.
fn screensaver_later(frame: &mut UiFrame, theme: &Theme, form: Form) {
    screensaver_at(frame, theme, form, 1_200);
}

fn home(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let snap = with_systems();
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &[UiAction::Down], frame);
}

fn home_empty(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&Snapshot::default(), &[], frame);
}

/// The Settings page, with the focus on the audio panel.
fn settings(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let snap = with_systems();
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_SETTINGS, frame);
    screens.update(&snap, &[UiAction::Down], frame);
}

/// The game list of `system` at `cursor`, with the window the screen asks
/// for there.
fn games_at(frame: &mut UiFrame, theme: &Theme, form: Form, system: usize, cursor: usize) {
    let mut snap = with_systems();
    let entry = &snap.systems[system];
    let (source, total) = (GameSource::System(entry.id), entry.game_count as usize);
    let mut screens = Screens::with_form(theme.clone(), form);
    let mut path = vec![UiAction::Down; system];
    path.push(UiAction::Accept);
    screens.update(&snap, &path, frame);
    if let Some(Screen::Games(list)) = screens.top_mut() {
        list.select(cursor, total);
    }
    let first = cursor
        .saturating_sub(WINDOW_ROWS / 2)
        .min(total.saturating_sub(WINDOW_ROWS));
    snap.games = window(source, first, total, WINDOW_ROWS);
    screens.update(&snap, &[], frame);
}

fn games_top(frame: &mut UiFrame, theme: &Theme, form: Form) {
    games_at(frame, theme, form, 1, 0);
}

fn games_middle(frame: &mut UiFrame, theme: &Theme, form: Form) {
    games_at(frame, theme, form, 1, LONG_LIST / 2);
}

fn games_end(frame: &mut UiFrame, theme: &Theme, form: Form) {
    games_at(frame, theme, form, 1, LONG_LIST - 1);
}

fn games_one(frame: &mut UiFrame, theme: &Theme, form: Form) {
    games_at(frame, theme, form, 2, 0);
}

/// The fixture arcade system, first on the home screen.
pub(super) const ARCADE: SystemId = SystemId(9);
/// The game of the arcade fixture with other versions.
pub(super) const STAR_PATROL: GameId = GameId(901);

/// The rows of the arcade fixture: a game with two other versions and a
/// vertical screen, one that does not work, one with a name that is not a
/// set, and one with two marks.
pub(super) fn arcade_rows() -> Vec<GameEntry> {
    let marks = |vertical, not_working, unknown_set| GameMarks {
        vertical,
        not_working,
        unknown_set,
    };
    let game = |id, title: &str| GameEntry::new(GameId(id), ARCADE, title);
    vec![
        game(900, "Alpine Racer"),
        game(STAR_PATROL.0, "Star Patrol - Mission One")
            .with_versions(2)
            .with_marks(marks(true, false, false)),
        game(902, "Wreck Race").with_marks(marks(false, true, false)),
        game(903, "mystery").with_marks(marks(false, false, true)),
        game(904, "Zed Blaster").with_marks(marks(true, true, false)),
    ]
}

/// The fixture systems with the arcade system first.
pub(super) fn with_arcade() -> Snapshot {
    let mut snap = with_systems();
    snap.systems.insert(
        0,
        SystemEntry::new(ARCADE, "Arcade", arcade_rows().len() as u32),
    );
    snap
}

/// The arcade list, with the focus on the game with other versions.
fn games_arcade(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut snap = with_arcade();
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &[UiAction::Accept], frame);
    let rows = arcade_rows();
    snap.games = GameWindow::new(GameSource::System(ARCADE), 0, rows.len(), rows);
    screens.update(&snap, &[UiAction::Down], frame);
}

/// The other versions of the arcade game, opened from the list.
fn games_versions(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut snap = with_arcade();
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &[UiAction::Accept], frame);
    let rows = arcade_rows();
    snap.games = GameWindow::new(GameSource::System(ARCADE), 0, rows.len(), rows);
    screens.update(&snap, &[UiAction::Down, UiAction::Accept], frame);
    let versions = ["World", "Japan", "USA, bootleg"]
        .iter()
        .enumerate()
        .map(|(i, region)| {
            let id = if i == 0 {
                STAR_PATROL
            } else {
                GameId(910 + i as u64)
            };
            GameEntry::new(id, ARCADE, format!("Star Patrol - Mission One ({region})")).with_marks(
                GameMarks {
                    vertical: true,
                    ..GameMarks::default()
                },
            )
        })
        .collect::<Vec<_>>();
    snap.games = GameWindow::new(
        GameSource::Versions(STAR_PATROL),
        0,
        versions.len(),
        versions,
    );
    screens.update(&snap, &[UiAction::Down], frame);
}

fn games_empty(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut snap = with_systems();
    let mut screens = Screens::with_form(theme.clone(), form);
    let favourites = [UiAction::Down; 3];
    screens.update(&snap, &favourites, frame);
    screens.update(&snap, &[UiAction::Accept], frame);
    snap.games = GameWindow::new(GameSource::Favourites, 0, 0, Vec::new());
    screens.update(&snap, &[], frame);
}

pub(super) fn choice(index: usize, options: Vec<ChoiceOption>) -> SettingValue {
    SettingValue::Choice { index, options }
}

pub(super) fn setting(
    key: SettingKey,
    label: &str,
    value: SettingValue,
    source: Level,
    scopes: Scopes,
) -> MenuItem {
    let mut item = MenuItem::new(key, label, value);
    item.source = source;
    item.scopes = scopes;
    item.live = true;
    item
}

/// The options of the picture mode on Settings > Display on `display`,
/// with the cursor `down` options below `Auto`.
fn picture_mode(
    frame: &mut UiFrame,
    theme: &Theme,
    form: Form,
    display: SceneDisplay,
    down: usize,
) {
    choice_scene(
        frame,
        theme,
        form,
        STYLE,
        "Picture style",
        settings_modes(display),
        down,
    );
}

/// The options of a row of the display panel, with the cursor `down`
/// options below the first.
fn choice_scene(
    frame: &mut UiFrame,
    theme: &Theme,
    form: Form,
    key: SettingKey,
    label: &str,
    options: Vec<ChoiceOption>,
    down: usize,
) {
    let mut snap = with_display();
    for row in &mut snap.settings.rows {
        if row.key == key {
            row.label = label.to_owned();
            row.value = choice(0, options.clone());
        }
    }
    let to_row = if key == STYLE { 2 } else { 3 };
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_DISPLAY, frame);
    let mut actions = vec![UiAction::Down; to_row];
    actions.push(UiAction::Accept);
    screens.update(&snap, &actions, frame);
    screens.update(&snap, &vec![UiAction::Down; down], frame);
}

/// The options of the picture mode on the Video page of the quick menu, as
/// the app gives them for the running game, with the cursor `down` options
/// below `Auto`.
fn quick_picture_mode(
    frame: &mut UiFrame,
    theme: &Theme,
    form: Form,
    options: Vec<ChoiceOption>,
    down: usize,
) {
    let mut snap = in_game();
    let mut screens = video_page_of(frame, theme, form, &mut snap);
    for row in &mut snap.settings.rows {
        if row.key == STYLE {
            row.value = choice(0, options.clone());
        }
    }
    screens.update(&snap, &[UiAction::Accept], frame);
    screens.update(&snap, &vec![UiAction::Down; down], frame);
}

/// Sharp lines on Settings > Display on a 15 kHz tube: the multiples are
/// greyed for every game, and Native is not for every game.
fn picture_mode_crt(frame: &mut UiFrame, theme: &Theme, form: Form) {
    picture_mode(frame, theme, form, SceneDisplay::Crt15, 1);
}

/// Game speed on Settings > Display on a flat panel at 60 Hz: not for
/// every game, with its tag; its own help line stays.
fn picture_mode_panel(frame: &mut UiFrame, theme: &Theme, form: Form) {
    picture_mode(frame, theme, form, SceneDisplay::Panel, 2);
}

/// Game speed on Settings > Display on a TV: greyed, with its reason.
fn picture_mode_tv(frame: &mut UiFrame, theme: &Theme, form: Form) {
    picture_mode(frame, theme, form, SceneDisplay::Tv, 2);
}

/// Game speed on the quick menu for a DOS game at 70.086 Hz on a 15 kHz
/// tube: greyed with the longest reason, which the row shortens and the
/// help line gives in full.
fn picture_mode_speed_not_held(frame: &mut UiFrame, theme: &Theme, form: Form) {
    quick_picture_mode(frame, theme, form, quick_dos_modes(), 2);
}

/// Game speed on the quick menu for the SNES on a 15 kHz tube with the
/// refresh rate at 50 Hz: its tag says that a pick also sets the refresh
/// rate to Auto, and its help line keeps its own text.
fn picture_mode_reset(frame: &mut UiFrame, theme: &Theme, form: Form) {
    quick_picture_mode(frame, theme, form, quick_reset_modes(), 2);
}

/// The picture modes on the quick menu while their first answers are in
/// work: every option shows "..." and takes no pick.
fn picture_mode_judging(frame: &mut UiFrame, theme: &Theme, form: Form) {
    quick_picture_mode(
        frame,
        theme,
        form,
        super::picture_scenes::quick_judging_modes(),
        2,
    );
}

/// The picture modes on the quick menu after a pick, while the new
/// answers are in work: the last answers stay, with their tags and
/// reasons, and the offered options show "..." until the new ones are
/// there.
fn picture_mode_judging_last(frame: &mut UiFrame, theme: &Theme, form: Form) {
    quick_picture_mode(
        frame,
        theme,
        form,
        super::picture_scenes::quick_last_modes(),
        2,
    );
}

/// The refresh choices on Settings > Display on `pc_31_120`: Double rate
/// is not for every game, with its tag.
fn refresh_rate_crt(frame: &mut UiFrame, theme: &Theme, form: Form) {
    choice_scene(
        frame,
        theme,
        form,
        REFRESH,
        "Refresh rate",
        settings_rates(SceneDisplay::Crt31),
        1,
    );
}

/// The scanline modes on a CRT, Auto focused: the longest help line of the
/// display rows fits the two lines of the help box.
fn scanlines_crt(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let options = vec![
        ChoiceOption::new("Auto").with_help(super::picture_scenes::SCANLINES_AUTO_CRT_HELP),
        ChoiceOption::new("Off").with_help("No scanlines."),
        ChoiceOption::new("On").with_help(
            "Dark lines where each game line is on two or more screen lines, with no interlace.",
        ),
    ];
    choice_scene(frame, theme, form, REFRESH, "Scanlines", options, 0);
}

/// The options of the flicker filter, On focused: its help is the longer
/// one and fits the two lines of the help box.
fn flicker_filter(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let options = vec![
        ChoiceOption::new("Off").with_help(texts::FLICKER_FILTER_OFF_HELP),
        ChoiceOption::new("On").with_help(texts::FLICKER_FILTER_ON_HELP),
    ];
    choice_scene(frame, theme, form, REFRESH, "Flicker filter", options, 1);
}

/// The longest picture notice: a declined stored pair, the speed change
/// and the scanlines in one dialog.
fn notice_picture_long(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_list(
        frame,
        theme,
        form,
        texts::LONGEST_PICTURE_NOTICE,
        NoticeKind::Warning,
    );
}

/// `rows` of the Display panel or the Picture page with the help line of
/// each row, as the app gives them: the texts of [`row_help`].
pub(super) fn with_helps(rows: Vec<MenuItem>) -> Vec<MenuItem> {
    rows.into_iter()
        .map(|row| {
            let help = match row.label.as_str() {
                "Video output" => row_help::VIDEO_OUTPUT,
                "Screen type" => row_help::SCREEN_TYPE,
                "TV standard" => row_help::TV_STANDARD,
                "60 Hz games" => row_help::SIXTY_HZ_GAMES,
                "Orientation" => row_help::ORIENTATION,
                "Picture shape" => row_help::PICTURE_SHAPE,
                "Picture style" => row_help::PICTURE_STYLE,
                "Refresh rate" => row_help::REFRESH_RATE,
                "Scanlines" => row_help::SCANLINES,
                "Scanline strength" => row_help::SCANLINE_STRENGTH,
                "Flicker filter" => row_help::FLICKER_FILTER,
                "Game rotation" => row_help::GAME_ROTATION,
                "Grid pattern" => row_help::GRID_PATTERN,
                "Picture position" => row_help::SCREEN_POSITION,
                "Keep this picture" => row_help::KEEP_PICTURE,
                "Try my settings again" => row_help::TRY_SETTINGS,
                _ => return row,
            };
            row.with_help(help)
        })
        .collect()
}

/// The rows of a settings page with the display settings, written at the
/// levels of `scopes`.
pub(super) fn display_rows(scopes: Scopes) -> Vec<MenuItem> {
    let global = Scopes {
        global: true,
        ..Scopes::NONE
    };
    let names = |names: &[&str]| names.iter().map(|n| ChoiceOption::new(*n)).collect();
    with_helps(vec![
        setting(
            OUTPUT,
            "Video output",
            choice(1, names(&["Auto", "VGA-1", "HDMI-A-1"])),
            Level::Global,
            global,
        ),
        setting(
            MONITOR,
            "Screen type",
            choice(
                2,
                names(&["Auto", "Generic 15 kHz", "PC 31 kHz", "vesa_480"]),
            ),
            Level::Global,
            global,
        ),
        setting(
            STYLE,
            "Picture style",
            choice(0, settings_modes(SceneDisplay::Crt31)),
            Level::Default,
            scopes,
        ),
        setting(
            REFRESH,
            "Refresh rate",
            choice(0, settings_rates(SceneDisplay::Crt31)),
            Level::Default,
            scopes,
        ),
        MenuItem::new(SettingKey(5), "Grid pattern", SettingValue::Page(GRID_PAGE)),
    ])
}

/// A snapshot with the fixture systems, the display, the monitor profiles
/// and the display page.
pub(super) fn with_display() -> Snapshot {
    let mut snap = with_systems();
    snap.display = Some(DisplayInfo::new("VGA-1", "640x480 59.94 Hz"));
    snap.profiles = vec![
        ProfileEntry::new(ProfileId(1), "Generic 15 kHz"),
        ProfileEntry::new(ProfileId(2), "PC 31 kHz"),
        ProfileEntry::new(ProfileId(3), "vesa_480"),
    ];
    snap.active_profile = Some(ProfileId(2));
    snap.settings = scene_page(DISPLAY_PAGE, "Display", display_rows(Scopes::ALL));
    snap
}

fn display(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let snap = with_display();
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_DISPLAY, frame);
    screens.update(&snap, &[UiAction::Down, UiAction::Down], frame);
}

/// The actions of the fixture rows that end safe mode.
const KEEP_PICTURE: crate::snapshot::ActionId = crate::snapshot::ActionId(5);
const TRY_SETTINGS: crate::snapshot::ActionId = crate::snapshot::ActionId(6);

/// The display panel in safe mode after failed boots, as the app gives it:
/// the rows that end safe mode at its end, with the focus on the first.
fn display_safe_mode(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut snap = with_display();
    snap.display = Some(DisplayInfo::new("VGA-1", "320x240 59.94 Hz (safe mode)"));
    snap.active_profile = Some(ProfileId(1));
    snap.settings.rows.extend(with_helps(vec![
        MenuItem::new(
            SettingKey(0x0001_0009),
            "Keep this picture",
            SettingValue::Action(KEEP_PICTURE),
        ),
        MenuItem::new(
            SettingKey(0x0001_000A),
            "Try my settings again",
            SettingValue::Action(TRY_SETTINGS),
        ),
    ]));
    fill_icons(&mut snap.settings);
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_DISPLAY, frame);
    screens.update(&snap, &[UiAction::Down; 32], frame);
    screens.update(&snap, &[UiAction::Up], frame);
}

/// The picture modes of Settings > Display on `pc_31_120`, the monitor of
/// the fixture, with the focus on 2x: not for every game, and its help
/// line says why.
fn display_style(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let snap = with_display();
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_DISPLAY, frame);
    screens.update(
        &snap,
        &[UiAction::Down, UiAction::Down, UiAction::Accept],
        frame,
    );
    screens.update(&snap, &[UiAction::Down; 5], frame);
}

/// The rows of the display page on the composite output of a Raspberry
/// Pi: the TV standard and the Picture shape show, and the monitor
/// profile has no effect. `standard` is the index of the standard in use
/// in the option list; the row of 60 Hz games is disabled on every
/// standard but PAL.
pub(super) fn display_tv_rows(standard: usize) -> Vec<MenuItem> {
    let global = Scopes {
        global: true,
        ..Scopes::NONE
    };
    let names = |names: &[&str]| names.iter().map(|n| ChoiceOption::new(*n)).collect();
    let mut standards = vec![ChoiceOption::new("Auto").with_detail("NTSC (60 Hz)")];
    standards.extend(
        [
            ("NTSC (60 Hz)", "NTSC"),
            ("NTSC-J (60 Hz)", "NTSC-J"),
            ("NTSC 4.43 (60 Hz)", "NTSC 4.43"),
            ("PAL 60 (60 Hz)", "PAL 60"),
            ("PAL-M (60 Hz)", "PAL-M"),
            ("PAL (50 Hz)", "PAL"),
            ("PAL-N (50 Hz)", "PAL-N"),
            ("SECAM (50 Hz)", "SECAM"),
            ("Mono (60 Hz)", "Mono 60"),
            ("Mono (50 Hz)", "Mono 50"),
        ]
        .map(|(label, short)| ChoiceOption::new(label).with_short(short)),
    );
    with_helps(vec![
        setting(
            OUTPUT,
            "Video output",
            // Auto names the connector in use, which the info box shows.
            choice(
                0,
                vec![
                    ChoiceOption::new("Auto").with_detail("Composite-1"),
                    ChoiceOption::new("HDMI-A-1"),
                    ChoiceOption::new("Composite-1"),
                ],
            ),
            Level::Default,
            Scopes::NONE,
        ),
        setting(
            MONITOR,
            "Screen type",
            choice(
                0,
                names(&["Auto", "Generic 15 kHz", "15 kHz NTSC", "15 kHz PAL"]),
            ),
            Level::Default,
            global,
        )
        .unavailable(texts::NOT_USED_ON_A_TV),
        setting(
            TV_STANDARD,
            "TV standard",
            choice(standard, standards),
            Level::Global,
            global,
        ),
        sixty_hz_row(standard == PAL_OPTION),
        setting(
            TV_WIDTH,
            "Picture shape",
            choice(0, names(&["Console shape", "Whole steps", "Full width"])),
            Level::Default,
            global,
        ),
        setting(
            STYLE,
            "Picture style",
            choice(0, settings_modes(SceneDisplay::Tv)),
            Level::Default,
            global,
        ),
        setting(
            REFRESH,
            "Refresh rate",
            choice(0, settings_rates(SceneDisplay::Tv)),
            Level::Default,
            global,
        )
        .unavailable(texts::NOT_USED_ON_A_TV),
        MenuItem::new(SettingKey(5), "Grid pattern", SettingValue::Page(GRID_PAGE)),
    ])
}

/// The key of the TV standard row of the TV scenes.
pub(super) const TV_STANDARD: SettingKey = SettingKey(30);
/// The key of the Picture shape row of the TV scenes.
const TV_WIDTH: SettingKey = SettingKey(31);
/// The key of the row of 60 Hz games on a PAL TV in the TV scenes.
const TV_60HZ_GAMES: SettingKey = SettingKey(32);
/// The index of PAL 60 in the option list of the TV standard.
pub(super) const PAL_60_OPTION: usize = 4;
/// The index of PAL in the option list of the TV standard.
const PAL_OPTION: usize = 6;

/// The options of the row of 60 Hz games on a PAL TV, as the app gives
/// them.
fn sixty_hz_options() -> Vec<ChoiceOption> {
    vec![
        ChoiceOption::new("60 Hz").with_help(texts::TV_60HZ_GAMES_60_HELP),
        ChoiceOption::new("50 Hz").with_help(texts::TV_60HZ_GAMES_50_HELP),
    ]
}

/// The row of 60 Hz games on a PAL TV at its default, `60 Hz`. It applies
/// at the next game, and only on PAL.
fn sixty_hz_row(pal: bool) -> MenuItem {
    let mut row = setting(
        TV_60HZ_GAMES,
        "60 Hz games",
        choice(0, sixty_hz_options()),
        Level::Default,
        Scopes {
            global: true,
            ..Scopes::NONE
        },
    );
    row.live = false;
    if pal {
        row
    } else {
        row.unavailable(texts::ONLY_WITH_PAL)
    }
}

/// A snapshot of the display panel on the composite output of a
/// Raspberry Pi, in PAL 60 240p.
fn with_display_tv() -> Snapshot {
    let mut snap = with_systems();
    snap.display =
        Some(DisplayInfo::new("Composite-1", "PAL 60 240p 60.05 Hz").monitor("Composite TV"));
    snap.settings = scene_page(DISPLAY_PAGE, "Display", display_tv_rows(PAL_60_OPTION));
    snap
}

/// A snapshot of the display panel on the composite output in PAL 288p,
/// where the row of 60 Hz games applies.
fn with_display_tv_pal() -> Snapshot {
    let mut snap = with_systems();
    snap.display =
        Some(DisplayInfo::new("Composite-1", "PAL 288p 50.08 Hz").monitor("Composite TV"));
    snap.settings = scene_page(DISPLAY_PAGE, "Display", display_tv_rows(PAL_OPTION));
    snap
}

/// The display panel on a PAL TV, with the focus on the row of 60 Hz
/// games: its label takes two lines in landscape.
fn display_tv_pal(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let snap = with_display_tv_pal();
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_DISPLAY, frame);
    screens.update(&snap, &[UiAction::Down; 3], frame);
}

/// The options of the row of 60 Hz games on a PAL TV, `60 Hz` focused:
/// its help is the longer one and fits the help box.
fn tv_60hz_games(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let snap = with_display_tv_pal();
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_DISPLAY, frame);
    screens.update(
        &snap,
        &[
            UiAction::Down,
            UiAction::Down,
            UiAction::Down,
            UiAction::Accept,
        ],
        frame,
    );
    screens.update(&snap, &[], frame);
}

/// The display panel on a TV, with the focus on the TV standard.
fn display_tv(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let snap = with_display_tv();
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_DISPLAY, frame);
    screens.update(&snap, &[UiAction::Down, UiAction::Down], frame);
}

/// The option list of the TV standard, with the focus on the standard in
/// use, PAL 60.
fn display_tv_standard(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let snap = with_display_tv();
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_DISPLAY, frame);
    screens.update(
        &snap,
        &[UiAction::Down, UiAction::Down, UiAction::Accept],
        frame,
    );
    screens.update(&snap, &[], frame);
}

/// The Library panel with the app's rescan row while a scan runs: a
/// disabled action row with the focus and its reason.
fn library_scanning(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut snap = with_systems();
    let scanning = MenuItem::new(
        SettingKey(9),
        "Rescan games",
        SettingValue::Action(crate::snapshot::ActionId(1)),
    )
    .unavailable("Scanning...");
    snap.settings = scene_page(LIBRARY_PAGE, "Library", vec![scanning]);
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_LIBRARY, frame);
    screens.update(&snap, &[], frame);
}

/// The Machine panel with the focus on `Shut down`.
fn system(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let snap = with_system(None);
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_SYSTEM, frame);
    screens.update(&snap, &[UiAction::Down, UiAction::Down], frame);
}

/// The confirm question of `Shut down`, with the focus on `Cancel`.
fn system_shutdown_confirm(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let snap = with_system(None);
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_SYSTEM, frame);
    screens.update(
        &snap,
        &[UiAction::Down, UiAction::Down, UiAction::Accept],
        frame,
    );
}

/// The last frame after the confirm of `Shut down`: the box that says
/// what happens, with no buttons.
fn system_shutting_down(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let snap = with_system(None);
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_SYSTEM, frame);
    screens.update(
        &snap,
        &[
            UiAction::Down,
            UiAction::Down,
            UiAction::Accept,
            UiAction::Right,
            UiAction::Accept,
        ],
        frame,
    );
}

/// The action of the fixture `Format share` row.
const FORMAT_SHARE: crate::snapshot::ActionId = crate::snapshot::ActionId(4);

/// The Machine panel as the app gives it when the storage script offers a
/// format of the share partition: the fourth row, before Advanced.
fn with_format_offer() -> Snapshot {
    let mut snap = with_system(None);
    let before_advanced = snap.settings.rows.len() - 1;
    snap.settings.rows.insert(
        before_advanced,
        MenuItem::new(
            SettingKey(12),
            "Format share",
            SettingValue::Action(FORMAT_SHARE),
        )
        .with_confirm(
            "Format the share partition?",
            "NEPTRON finds no file system it can read on the partition for games (56.6 GB). Formatting it erases everything on it.",
            "Formatting at the next start...",
        ),
    );
    fill_icons(&mut snap.settings);
    snap
}

/// The Machine panel with the format row, with the focus on it.
fn system_format(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let snap = with_format_offer();
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_SYSTEM, frame);
    screens.update(
        &snap,
        &[UiAction::Down, UiAction::Down, UiAction::Down],
        frame,
    );
}

/// The confirm question of the format row, with the focus on `Cancel`.
fn system_format_confirm(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let snap = with_format_offer();
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_SYSTEM, frame);
    screens.update(
        &snap,
        &[
            UiAction::Down,
            UiAction::Down,
            UiAction::Down,
            UiAction::Accept,
        ],
        frame,
    );
}

/// The rows of the BIOS files page as the app gives them: one row for each
/// BIOS file of each system, with its state, the file name and its help
/// line, the longest label and the longest value of a region.
pub(super) fn bios_rows() -> Vec<MenuItem> {
    [
        (
            "PlayStation (Japan)",
            "Found: scph5500.bin",
            "6 versions of this BIOS work. Games use the file shown.",
        ),
        (
            "PlayStation (USA)",
            "Missing: scph5501.bin",
            "4 versions of this BIOS work. Put a good copy in the bios folder.",
        ),
        (
            "PlayStation (Europe)",
            "Wrong file: scph5502.bin",
            "5 versions of this BIOS work. The file shown is not a good copy.",
        ),
    ]
    .into_iter()
    .zip(40..)
    .map(|((label, text, help), key)| {
        MenuItem::new(SettingKey(key), label, SettingValue::Text(text.to_owned())).with_help(help)
    })
    .collect()
}

/// The Machine panel, then the BIOS files page with `rows`.
fn bios_files_with(frame: &mut UiFrame, theme: &Theme, form: Form, rows: Vec<MenuItem>) {
    let mut snap = with_system(None);
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_SYSTEM, frame);
    screens.update(&snap, &[UiAction::Accept], frame);
    snap.settings = scene_page(BIOS_FILES_PAGE, "BIOS files", rows);
    screens.update(&snap, &[], frame);
}

/// The BIOS files page: a found, a missing and a wrong file.
fn bios_files(frame: &mut UiFrame, theme: &Theme, form: Form) {
    bios_files_with(frame, theme, form, bios_rows());
}

/// The row of the Advanced page as the app gives it: the layout of the
/// screen buffers at `index` (0 Auto, 1 Linear), the same help on both
/// options.
pub(super) fn screen_buffer_row(index: usize) -> MenuItem {
    let options = ["Auto", "Linear"]
        .into_iter()
        .map(|label| ChoiceOption::new(label).with_help(texts::SCREEN_BUFFER_HELP))
        .collect();
    let mut row = MenuItem::new(
        SettingKey(26),
        "Screen buffer",
        SettingValue::Choice { index, options },
    );
    row.source = Level::Default;
    row
}

/// The Machine panel, then the Advanced page with the row of the screen
/// buffers on Auto.
fn advanced_with(frame: &mut UiFrame, theme: &Theme, form: Form) -> (Snapshot, Screens) {
    let mut snap = with_system(None);
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_SYSTEM, frame);
    screens.update(
        &snap,
        &[
            UiAction::Down,
            UiAction::Down,
            UiAction::Down,
            UiAction::Accept,
        ],
        frame,
    );
    snap.settings = scene_page(ADVANCED_PAGE, "Advanced", vec![screen_buffer_row(0)]);
    screens.update(&snap, &[], frame);
    (snap, screens)
}

/// The Advanced page: the row of the screen buffers on Auto, with its help
/// line.
fn advanced(frame: &mut UiFrame, theme: &Theme, form: Form) {
    advanced_with(frame, theme, form);
}

/// The options of the row of the screen buffers, open, with the cursor on
/// Linear.
fn advanced_screen_buffer(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let (snap, mut screens) = advanced_with(frame, theme, form);
    screens.update(&snap, &[UiAction::Accept, UiAction::Down], frame);
}

/// The BIOS files page with the cursor on the missing file: the longest
/// help line.
fn bios_files_missing(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut snap = with_system(None);
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_SYSTEM, frame);
    screens.update(&snap, &[UiAction::Accept], frame);
    snap.settings = scene_page(BIOS_FILES_PAGE, "BIOS files", bios_rows());
    screens.update(&snap, &[UiAction::Down], frame);
}

/// The rows of the BIOS files page with the BIOS sets of Naomi and
/// Atomiswave as the app gives them: the Dreamcast file, a found set, a
/// set missing in a subfolder, and a missing Atomiswave set.
pub(super) fn board_bios_rows() -> Vec<MenuItem> {
    [
        (
            "Dreamcast",
            "Found: dc_boot.bin",
            "1 version of this BIOS works. Games use the file shown.",
        ),
        (
            "Naomi",
            "Found: naomi.zip",
            "12 games use it. It is next to the games.",
        ),
        (
            "Naomi",
            "Missing: naomi2.zip",
            "Put it in roms/naomi/vertical, next to the games.",
        ),
        (
            "Atomiswave",
            "Missing: awbios.zip",
            "Put it in roms/atomiswave, next to the game.",
        ),
    ]
    .into_iter()
    .zip(40..)
    .map(|((label, text, help), key)| {
        MenuItem::new(SettingKey(key), label, SettingValue::Text(text.to_owned())).with_help(help)
    })
    .collect()
}

/// The BIOS files page with the BIOS sets of Naomi and Atomiswave, the
/// cursor on the Dreamcast file.
fn bios_files_boards(frame: &mut UiFrame, theme: &Theme, form: Form) {
    bios_files_with(frame, theme, form, board_bios_rows());
}

/// The BIOS files page with the cursor on the Naomi set that a subfolder
/// lacks: the help line names the subfolder.
fn bios_files_board_missing(frame: &mut UiFrame, theme: &Theme, form: Form) {
    board_missing_with(frame, theme, form, board_bios_rows());
}

/// The BIOS files page of `rows` with the cursor on the third row.
fn board_missing_with(frame: &mut UiFrame, theme: &Theme, form: Form, rows: Vec<MenuItem>) {
    let mut snap = with_system(None);
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_SYSTEM, frame);
    screens.update(&snap, &[UiAction::Accept], frame);
    snap.settings = scene_page(BIOS_FILES_PAGE, "BIOS files", rows);
    screens.update(&snap, &[UiAction::Down, UiAction::Down], frame);
}

/// The BIOS files page when no system needs a BIOS file.
fn bios_files_none(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let row = MenuItem::new(
        SettingKey(40),
        "BIOS files",
        SettingValue::Text("None needed".to_owned()),
    );
    bios_files_with(frame, theme, form, vec![row]);
}

/// The quick menu of a game of several discs: the Disc row after Video.
pub(super) fn in_disc_game() -> Snapshot {
    let mut snap = in_game();
    let disc = MenuItem::new(SettingKey(15), "Disc", SettingValue::Page(DISC_PAGE));
    snap.settings.rows.insert(4, disc);
    fill_icons(&mut snap.settings);
    snap
}

/// The first page of the quick menu of a game of several discs, with the
/// focus on the Disc row.
fn quick_menu_disc(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let snap = in_disc_game();
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &[], frame);
    screens.update(
        &snap,
        &[
            UiAction::Menu,
            UiAction::Down,
            UiAction::Down,
            UiAction::Down,
            UiAction::Down,
        ],
        frame,
    );
}

/// The Disc page of a game of three discs with disc 1 in the drive, and
/// the focus on disc 2.
fn disc(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut snap = in_disc_game();
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &[], frame);
    screens.update(
        &snap,
        &[
            UiAction::Menu,
            UiAction::Down,
            UiAction::Down,
            UiAction::Down,
            UiAction::Down,
            UiAction::Accept,
        ],
        frame,
    );
    let rows = (0..3u32)
        .map(|i| {
            let row = MenuItem::new(
                SettingKey(50 + i),
                format!("Disc {}", i + 1),
                SettingValue::Action(crate::snapshot::ActionId(0x0200 + i)),
            );
            if i == 0 {
                row.unavailable("In the drive")
            } else {
                row
            }
        })
        .collect();
    snap.settings = scene_page(DISC_PAGE, "Disc", rows);
    screens.update(&snap, &[], frame);
    screens.update(&snap, &[UiAction::Down], frame);
}

/// The notice of a missing BIOS file.
fn notice_bios_missing(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_list(
        frame,
        theme,
        form,
        "Astro Racer did not start: the PlayStation BIOS is missing. Put scph5501.bin in the bios folder.",
        NoticeKind::Warning,
    );
}

/// The notice of a wrong BIOS file, the longest BIOS text, with a long
/// game name.
fn notice_bios_wrong(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_list(
        frame,
        theme,
        form,
        "Final Mission: The Long Road Home (Europe) did not start: scph5502.bin is not a good PlayStation BIOS. Put a good copy of scph5502.bin in the bios folder.",
        NoticeKind::Warning,
    );
}

/// The notice of a Naomi game whose BIOS zip is in no place where the
/// core looks, with the longest BIOS set name.
fn notice_board_bios_missing(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_list(
        frame,
        theme,
        form,
        "This game needs the BIOS file hod2bios.zip. Put it in the folder of the game.",
        NoticeKind::Warning,
    );
}

/// The notice of a missing disc file of an m3u list.
fn notice_disc_missing(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_list(
        frame,
        theme,
        form,
        "Astro Racer did not start: the disc file Astro Racer (Europe) (Disc 2).chd is missing. Put it beside Astro Racer (Europe).m3u.",
        NoticeKind::Warning,
    );
}

/// The rows of the Input panel as the app gives them: the text of each
/// player row, then one row for each extra pad, the keyboard and the Start
/// hold.
pub(super) fn input_rows(players: [&str; 4], extra: &[&str]) -> Vec<MenuItem> {
    let text = |key: u32, label: String, text: &str| {
        MenuItem::new(SettingKey(key), label, SettingValue::Text(text.to_owned()))
    };
    // A present pad opens its page; no pad and an away pad are text.
    let pad = |key: u32, label: String, name: &str| {
        if name == "None" || name.ends_with("(away)") {
            return text(key, label, name);
        }
        MenuItem::new(
            SettingKey(key),
            label,
            SettingValue::Link {
                page: PageId(PAD_PAGE_FIRST + key),
                text: name.to_owned(),
            },
        )
    };
    let mut rows: Vec<MenuItem> = players
        .iter()
        .zip(1..)
        .map(|(name, n)| pad(40 + n, format!("Player {n}"), name))
        .collect();
    rows.extend(
        extra
            .iter()
            .zip(45..)
            .map(|(name, key)| pad(key, "Extra controller".to_owned(), name)),
    );
    rows.push(text(49, "Keyboard".to_owned(), "Player 1"));
    rows.push(setting(
        SettingKey(50),
        "Hold Start for menu",
        choice(
            0,
            std::iter::once(ChoiceOption::new("Off"))
                .chain((1..=10).map(|s| ChoiceOption::new(format!("{s} s"))))
                .collect(),
        ),
        Level::Default,
        Scopes {
            global: true,
            system: false,
            game: false,
        },
    ));
    rows
}

/// The Input panel with `rows`, the focus on the first row.
fn input_with(frame: &mut UiFrame, theme: &Theme, form: Form, rows: Vec<MenuItem>) {
    let mut snap = with_systems();
    snap.settings = scene_page(INPUT_PAGE, "Input", rows);
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_INPUT, frame);
    screens.update(&snap, &[], frame);
}

/// Four players, player 1 with a layout of the player, player 2 away in a
/// game, player 3 with the generic layout, and a fifth pad with the
/// generic layout. A present pad opens its page, so its row has the arrow.
/// The longest names the app keeps after the room of the icon: 32
/// characters on a row with the arrow, 33 with ` (away)` (26 before it),
/// 22 before ` (generic)` and 23 before ` (custom)`. An Extra controller
/// row has 8 characters less.
fn input(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let rows = input_rows(
        [
            "Arcade Stick (custom)",
            "Nintendo Switch Pro Con... (away)",
            "USB Joystick (generic)",
            "8BitDo SN30 Pro+ Bluetooth Ga...",
        ],
        &["USB Gamepad (generic)"],
    );
    input_with(frame, theme, form, rows);
}

/// The first page id of the page of a controller in the fixtures.
const PAD_PAGE_FIRST: u32 = 100;

/// The page of the controller of player 1, as the app gives it.
pub(super) fn pad_page_rows() -> Vec<MenuItem> {
    let text = |key: u32, label: &str, text: &str| {
        MenuItem::new(SettingKey(key), label, SettingValue::Text(text.to_owned()))
    };
    let action = |key: u32, label: &str| {
        MenuItem::new(SettingKey(key), label, SettingValue::Action(ActionId(key)))
    };
    let mut rows = vec![
        text(60, "Controller", "Arcade Stick"),
        text(61, "Layout", "Custom"),
        action(62, "Map buttons"),
        action(63, "Reset layout").with_confirm(
            "Reset the layout?",
            "Your layout of this model is removed. The default layout comes back.",
            "Resetting...",
        ),
    ];
    let bindings = [
        ("Up", "Hat 0 up"),
        ("Down", "Hat 0 down"),
        ("Left", "Hat 0 left"),
        ("Right", "Hat 0 right"),
        ("A", "Button 2"),
        ("B", "Button 1"),
        ("Start", "Button 9"),
        ("Select", "Button 8"),
        ("L2", "Axis 4 + (from its end)"),
        ("Left stick X", "Axis 0"),
        ("Left stick Y", "Axis 1 inverted"),
        ("R3", "None"),
    ];
    rows.extend(
        bindings
            .iter()
            .zip(64..)
            .map(|((label, binding), key)| text(key, label, binding)),
    );
    rows
}

/// The page of a controller, opened from its row on the Input panel.
fn pad_page(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut snap = with_systems();
    snap.settings = scene_page(
        INPUT_PAGE,
        "Input",
        input_rows(["Arcade Stick (custom)", "None", "None", "None"], &[]),
    );
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_INPUT, frame);
    screens.update(&snap, &[UiAction::Accept], frame);
    snap.settings = scene_page(PageId(PAD_PAGE_FIRST + 41), "Player 1", pad_page_rows());
    screens.update(&snap, &[], frame);
    screens.update(&snap, &[UiAction::Down, UiAction::Down], frame);
}

/// The guided mapping over the page of the controller, at `stage`.
fn pad_mapping_at(
    frame: &mut UiFrame,
    theme: &Theme,
    form: Form,
    stage: MappingStage,
    remaining_ns: u64,
) {
    let mut snap = with_systems();
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &[], frame);
    snap.pad_mapping = Some(PadMapping::new(
        MappingId(1),
        "Arcade Stick",
        stage,
        remaining_ns,
    ));
    screens.update(&snap, &[], frame);
}

/// The third step, with 12 s left.
fn pad_mapping(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let stage = MappingStage::Prompt {
        prompt: "Press Left".to_owned(),
        step: 3,
        steps: 20,
        note: String::new(),
    };
    pad_mapping_at(frame, theme, form, stage, 11_200_000_000);
}

/// A press that the mapping refused, at the longest note the app gives.
fn pad_mapping_note(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let stage = MappingStage::Prompt {
        prompt: "Press L2 (left trigger)".to_owned(),
        step: 13,
        steps: 20,
        note: "Select uses it already. Try another.".to_owned(),
    };
    pad_mapping_at(frame, theme, form, stage, 15_000_000_000);
}

/// The review of a map that can be kept, with the focus on Cancel.
fn pad_mapping_review(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let stage = MappingStage::Review {
        message: "16 of 20 controls are set. Skipped: L3, R3, Right stick X, Right stick Y."
            .to_owned(),
        can_keep: true,
    };
    pad_mapping_at(frame, theme, form, stage, 15_000_000_000);
}

/// The review of a map that lacks what the menus need, with its warning
/// about the quick menu.
fn pad_mapping_incomplete(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let stage = MappingStage::Review {
        message:
            "This layout has no Left and no B. A controller needs the four directions, A and B."
                .to_owned(),
        can_keep: false,
    };
    pad_mapping_at(frame, theme, form, stage, 9_000_000_000);
}

/// No pad: the four player rows stay, so the panel has one shape.
fn input_empty(frame: &mut UiFrame, theme: &Theme, form: Form) {
    input_with(frame, theme, form, input_rows(["None"; 4], &[]));
}

/// The automatic name of the machine of the Network scenes.
const MACHINE_NAME: &str = "neptron-7f3a";

/// The `Machine name` row of the Network panel as the app gives it: `Auto`
/// with the automatic name, then the pick list, at `index`.
fn name_row(index: usize) -> MenuItem {
    let mut options = vec![ChoiceOption::new(format!("Auto ({MACHINE_NAME})")).with_short("Auto")];
    options.extend(
        [
            "neptron",
            "neptron-living",
            "neptron-den",
            "neptron-office",
            "neptron-study",
            "neptron-kids",
            "neptron-games",
            "neptron-attic",
            "neptron-garage",
        ]
        .map(ChoiceOption::new),
    );
    MenuItem::new(SettingKey(23), "Machine name", choice(index, options))
}

/// The rows of the Network panel as the app gives them for `addresses`
/// (port and address), with the share on or off. No address gives the row
/// of a valid file with no lease. The network name is announced only with
/// the share on.
pub(super) fn network_rows(addresses: &[(&str, &str)], share_on: bool) -> Vec<MenuItem> {
    network_rows_named(addresses, share_on, MACHINE_NAME, Vec::new())
}

/// [`network_rows`] for the host name `host`, with `name_rows` after the
/// `Machine name` row.
pub(super) fn network_rows_named(
    addresses: &[(&str, &str)],
    share_on: bool,
    host: &str,
    name_rows: Vec<MenuItem>,
) -> Vec<MenuItem> {
    let text = |key: u32, label: String, text: &str| {
        MenuItem::new(SettingKey(key), label, SettingValue::Text(text.to_owned()))
    };
    let mut rows: Vec<MenuItem> = addresses
        .iter()
        .zip(20..)
        .map(|(&(port, ipv4), key)| text(key, format!("Address {port}"), ipv4))
        .collect();
    if rows.is_empty() {
        rows.push(text(
            20,
            "Address".to_owned(),
            "None (no cable or no network)",
        ));
    }
    let mdns = format!("{host}.local");
    let target = addresses.first().map_or(mdns.as_str(), |&(_, ipv4)| ipv4);
    rows.push(name_row(0));
    rows.extend(name_rows);
    rows.push(text(30, "Name in use".to_owned(), host));
    if share_on {
        rows.push(text(31, "Local name".to_owned(), &mdns));
    }
    rows.push(text(
        32,
        "Share".to_owned(),
        if share_on { "On" } else { "Off" },
    ));
    if share_on {
        rows.push(text(
            33,
            "Windows".to_owned(),
            &format!("\\\\{target}\\share"),
        ));
        rows.push(text(
            34,
            "macOS, Linux".to_owned(),
            &format!("smb://{target}/share"),
        ));
        rows.push(text(35, "Share user".to_owned(), "neptron"));
        rows.push(text(36, "Share password".to_owned(), "neptron"));
    }
    rows
}

/// The Network panel with `rows`, the focus on the first row.
fn network_with(frame: &mut UiFrame, theme: &Theme, form: Form, rows: Vec<MenuItem>) {
    let mut snap = with_systems();
    snap.settings = scene_page(NETWORK_PAGE, "Network", rows);
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_NETWORK, frame);
    screens.update(&snap, &[], frame);
}

/// One port with an address, the share on.
fn network(frame: &mut UiFrame, theme: &Theme, form: Form) {
    network_with(
        frame,
        theme,
        form,
        network_rows(&[("eth0", "192.168.0.112")], true),
    );
}

/// Two ports with addresses: the longest port name and the longest
/// address, so the share lines are the longest they get.
fn network_two_ports(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let rows = network_rows(
        &[
            ("enx001122334455", "255.255.255.255"),
            ("eth0", "192.168.0.112"),
        ],
        true,
    );
    network_with(frame, theme, form, rows);
}

/// A valid file with no address: no cable, or no lease yet.
fn network_no_address(frame: &mut UiFrame, theme: &Theme, form: Form) {
    network_with(frame, theme, form, network_rows(&[], true));
}

/// No file, a damaged file, or a file of another version: the address row
/// and the name row.
fn network_unknown(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let row = MenuItem::new(
        SettingKey(20),
        "Address",
        SettingValue::Text("Not known".to_owned()),
    );
    network_with(frame, theme, form, vec![row, name_row(0)]);
}

/// The longest name in use (14 characters) with no address, so the share
/// paths are the longest they get; a picked name for the next start, and
/// the collision warning.
fn network_name(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let text = |key: u32, label: &str, text: &str| {
        MenuItem::new(SettingKey(key), label, SettingValue::Text(text.to_owned()))
    };
    let mut rows = network_rows_named(
        &[],
        true,
        "neptron-office",
        vec![
            text(40, "Name at next start", "neptron-garage"),
            text(41, "Warning", "Another machine has this name"),
        ],
    );
    let mut picked = name_row(9);
    picked.source = crate::snapshot::Level::Global;
    rows[1] = picked;
    network_with(frame, theme, form, rows);
}

/// One address, the share switched off.
fn network_share_off(frame: &mut UiFrame, theme: &Theme, form: Form) {
    network_with(
        frame,
        theme,
        form,
        network_rows(&[("eth0", "192.168.0.112")], false),
    );
}

/// The text of the confirm dialog, as the app gives it.
pub(super) const CHANGE: &str = super::picture_scenes::picture_texts::CONFIRM_PICTURE;

/// The display panel after the player chose the 2x picture mode, with a
/// confirmation that has `remaining_ns` left.
fn confirm_at(frame: &mut UiFrame, theme: &Theme, form: Form, remaining_ns: u64) {
    let mut snap = with_display();
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_DISPLAY, frame);
    let choose_2x = [
        UiAction::Down,
        UiAction::Down,
        UiAction::Accept,
        UiAction::Down,
        UiAction::Down,
        UiAction::Accept,
    ];
    screens.update(&snap, &choose_2x, frame);
    snap.confirm = Some(PendingConfirm::new(ConfirmId(1), CHANGE, remaining_ns));
    screens.update(&snap, &[], frame);
}

fn confirm_10s(frame: &mut UiFrame, theme: &Theme, form: Form) {
    confirm_at(frame, theme, form, 10_000_000_000);
}

fn confirm_3s(frame: &mut UiFrame, theme: &Theme, form: Form) {
    confirm_at(frame, theme, form, 2_400_000_000);
}

/// No time left: the dialog shows Revert alone.
fn confirm_0s(frame: &mut UiFrame, theme: &Theme, form: Form) {
    confirm_at(frame, theme, form, 0);
}

fn notice(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_list(
        frame,
        theme,
        form,
        "Astro Racer did not start: the core for this system is missing.",
        NoticeKind::Error,
    );
}

/// The notice after the first 60 Hz game on a PAL TV went back to 50 Hz
/// with no answer.
fn notice_tv_60hz(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_list(
        frame,
        theme,
        form,
        texts::TV_60HZ_NOT_SHOWN,
        NoticeKind::Info,
    );
}

fn notice_warning(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_list(
        frame,
        theme,
        form,
        "The monitor cannot show 50 Hz. Astro Racer runs at 60 Hz, a little faster.",
        NoticeKind::Warning,
    );
}

/// A notice that asks the player to choose: an arcade game that cannot be
/// checked. `Cancel` has the focus.
fn notice_choice(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let notice = Notice::new(
        NoticeId(1),
        "NEPTRON cannot find its list of arcade games, so it cannot check this game.",
        NoticeKind::Warning,
    )
    .with_choice("Start");
    notice_over_list_with(frame, theme, form, notice);
}

/// A pad with no gamepad mapping came: the notice of the generic layout,
/// with the button that opens its row of the Input panel.
fn notice_generic_pad(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let notice = Notice::new(
        NoticeId(1),
        "USB Joystick has no known layout, so it uses a generic one. Some buttons can be in other places.",
        NoticeKind::Info,
    )
    .with_choice("Set up this controller");
    notice_over_list_with(frame, theme, form, notice);
}

/// The set check of an arcade game found a few files missing or wrong:
/// the message names two, at the longest the app gives, and the sets the
/// image needs.
fn notice_set_files(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_list(
        frame,
        theme,
        form,
        "1234 files of this game are missing or differ: abcdefghijklmnopqrstuvwx, abcdefghijklmnopqrstuvwx and 1232 more. This image needs sets for FinalBurn Neo 1.0.0.03 (commit d7450cf). The log lists every file.",
        NoticeKind::Warning,
    );
}

/// The set check of an arcade game found most files wrong: a set for
/// another emulator or version.
fn notice_wrong_set(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_list(
        frame,
        theme,
        form,
        "Most files of this game do not match. The set is for another emulator or another version. This image needs sets for FinalBurn Neo 1.0.0.03 (commit d7450cf).",
        NoticeKind::Warning,
    );
}

/// The set check of an arcade game found no file of its disk image:
/// message 8, for a clone of Killer Instinct, the longest form.
fn notice_set_disk(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_list(
        frame,
        theme,
        form,
        "This game needs the hard disk image kinst.chd. Put it in the folder kinst, next to kinst15ai.zip.",
        NoticeKind::Warning,
    );
}

/// The core stopped a game at its start, after an error line at the load,
/// as FinalBurn Neo does for Killer Instinct with no disk image.
fn notice_game_stopped(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_list(
        frame,
        theme,
        form,
        "kinst did not start: the core stopped it at the start. The core says: \"HDD: kinst.chd not found\". Check that the game has all its files.",
        NoticeKind::Error,
    );
}

/// The core refused the game file, with the longest words of the core
/// that the notice keeps (60 characters with the cut mark).
fn notice_game_refused(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_list(
        frame,
        theme,
        form,
        "Astro Racer did not start: the core refused the game file. The core says: \"abcdefghij abcdefghij abcdefghij abcdefghij abcdefghij abc...\". Check that the file is complete and is for this system.",
        NoticeKind::Error,
    );
}

/// The core ended a game that ran (S3), with the longest words of a core
/// that the notice keeps.
fn notice_game_ended(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_list(
        frame,
        theme,
        form,
        "Astro Racer stopped: the core ended the game. The core says: \"abcdefghij abcdefghij abcdefghij abcdefghij abcdefghij abc...\".",
        NoticeKind::Error,
    );
}

/// The notice of a game that the machine cannot keep at full speed, with
/// a speed of two digits, the longest text of the speed notices.
fn notice_slow_speed(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_list(
        frame,
        theme,
        form,
        "This game runs at 41% speed. This machine is too slow for it.",
        NoticeKind::Warning,
    );
}

/// The notice of a slow game whose sound turned off and whose core draws
/// above its native resolution, with a speed of two digits: the longest
/// text of the speed notices (106 characters).
fn notice_slow_speed_sound_off(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_list(
        frame,
        theme,
        form,
        "This game runs at 41% speed. Lower Internal resolution in Game options. The sound is off below half speed.",
        NoticeKind::Warning,
    );
}

/// The notice of a game that the display shows late, with a speed of two
/// digits.
fn notice_display_late(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_list(
        frame,
        theme,
        form,
        "This game runs at 81% speed. The display shows its frames late.",
        NoticeKind::Warning,
    );
}

/// The system of the fixture list of 3D games.
const PLAYSTATION: SystemId = SystemId(10);

/// The notice of a slow game whose core draws above its native resolution,
/// with a speed of two digits, the longest text of that notice, over the
/// list of a 3D system after a launch from it.
fn notice_slow_internal_resolution(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut snap = Snapshot {
        systems: vec![SystemEntry::new(PLAYSTATION, "PlayStation", 120)],
        ..Snapshot::default()
    };
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &[UiAction::Accept], frame);
    snap.games = window(GameSource::System(PLAYSTATION), 0, 120, WINDOW_ROWS);
    screens.update(&snap, &[UiAction::Down, UiAction::Accept], frame);
    snap.notices = vec![Notice::new(
        NoticeId(1),
        "This game runs at 99% speed. Lower Internal resolution in Game options.",
        NoticeKind::Warning,
    )];
    screens.update(&snap, &[], frame);
}

/// A notice over the NES list, after a launch from it.
pub(super) fn notice_over_list(
    frame: &mut UiFrame,
    theme: &Theme,
    form: Form,
    text: &str,
    kind: NoticeKind,
) {
    notice_over_list_with(frame, theme, form, Notice::new(NoticeId(1), text, kind));
}

fn notice_over_list_with(frame: &mut UiFrame, theme: &Theme, form: Form, notice: Notice) {
    let mut snap = with_systems();
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &[UiAction::Accept], frame);
    let nes = GameSource::System(NES);
    snap.games = window(nes, 0, 312, WINDOW_ROWS);
    screens.update(&snap, &[UiAction::Down, UiAction::Accept], frame);
    snap.notices = vec![notice];
    screens.update(&snap, &[], frame);
}

/// The row of the fixture quick menu that opens the video page.
pub(super) const VIDEO_ROW: SettingKey = SettingKey(13);
/// The row of the fixture quick menu that opens the Settings page.
pub(super) const SETTINGS_ROW: SettingKey = SettingKey(14);

/// The rows of the first page of the quick menu: resume, the volume of the
/// game, the video page, the Settings page and quit.
pub(super) fn quick_rows() -> Vec<MenuItem> {
    let action = |key, label, id| MenuItem::new(SettingKey(key), label, SettingValue::Action(id));
    let page = |key, label, id| MenuItem::new(key, label, SettingValue::Page(id));
    vec![
        action(10, "Resume", RESUME),
        action(12, "Quit game", QUIT_GAME),
        volume_row(80, Level::Default, Scopes::ALL),
        page(VIDEO_ROW, "Picture", VIDEO_PAGE),
        page(SETTINGS_ROW, "Settings", SETTINGS_PAGE),
    ]
}

/// The rows of the video page of the quick menu: the display settings of
/// the game, with the picture mode set for its system.
pub(super) fn video_rows() -> Vec<MenuItem> {
    let mut rows = display_rows(Scopes::ALL);
    rows.retain(|r| r.key == STYLE || r.key == REFRESH);
    if let Some(style) = rows.iter_mut().find(|r| r.key == STYLE) {
        style.source = Level::System;
    }
    rows
}

/// The video page of the quick menu.
pub(super) fn video_page() -> SettingsPage {
    scene_page(VIDEO_PAGE, "Picture", video_rows())
}

/// A snapshot of a running game with the first page of the quick menu.
pub(super) fn in_game() -> Snapshot {
    let mut snap = with_display();
    snap.session = Some(SessionInfo::new(GameId(1), "Astro Racer"));
    snap.settings = scene_page(QUICK_MENU_PAGE, "Quick menu", quick_rows());
    snap
}

/// The first page of the quick menu, with the focus on the video page.
fn quick_menu(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let snap = in_game();
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &[], frame);
    screens.update(
        &snap,
        &[
            UiAction::Menu,
            UiAction::Down,
            UiAction::Down,
            UiAction::Down,
        ],
        frame,
    );
}

/// The video page of the quick menu, opened over the game of `snap`. The
/// scene then puts the rows of the video page in `snap`, as the app does.
fn video_page_of(frame: &mut UiFrame, theme: &Theme, form: Form, snap: &mut Snapshot) -> Screens {
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(snap, &[], frame);
    screens.update(snap, &TO_VIDEO, frame);
    snap.settings = video_page();
    screens.update(snap, &[], frame);
    screens
}

/// A game with a title too long for the title band, on the video page: the
/// breadcrumb cuts the title and keeps the page.
fn breadcrumb_long(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut snap = in_game();
    snap.session = Some(SessionInfo::new(GameId(1), LONG_TITLE));
    let mut screens = video_page_of(frame, theme, form, &mut snap);
    screens.update(&snap, &[UiAction::Down], frame);
}

/// The video page of the quick menu on a flat panel: the panel keeps its own
/// rates, so the refresh rate row is disabled with the reason. The picture
/// mode has an effect there and stays open.
fn quick_menu_panel(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut snap = in_game();
    let mut screens = video_page_of(frame, theme, form, &mut snap);
    for row in &mut snap.settings.rows {
        if row.key == REFRESH {
            *row = row.clone().unavailable(texts::NOT_USED_ON_A_PANEL);
        }
    }
    screens.update(&snap, &[UiAction::Down], frame);
}

/// The keep prompt after a change of the refresh rate on the video page.
fn quick_menu_keep(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut snap = in_game();
    let mut screens = video_page_of(frame, theme, form, &mut snap);
    let force_60 = [
        UiAction::Down,
        UiAction::Accept,
        UiAction::Down,
        UiAction::Down,
        UiAction::Down,
        UiAction::Accept,
    ];
    screens.update(&snap, &force_60, frame);
    if let Some(refresh) = snap.settings.rows.iter_mut().find(|r| r.key == REFRESH) {
        refresh.value = SettingValue::Choice {
            index: 3,
            options: match &refresh.value {
                SettingValue::Choice { options, .. } => options.clone(),
                _ => Vec::new(),
            },
        };
        refresh.source = Level::Game;
    }
    screens.update(&snap, &[UiAction::Back], frame);
    snap.settings = in_game().settings;
    screens.update(&snap, &[UiAction::Back], frame);
}

/// A game at its exact rate on a 2x mode.
pub(super) fn exact_status() -> VideoStatus {
    VideoStatus::new(
        "256x224             60.099 Hz",
        "768x448p  30.05 kHz 60.099 Hz  2x",
        "exact",
    )
}

/// A game that the mode cannot show at an integer scale.
pub(super) fn filtered_status() -> VideoStatus {
    VideoStatus::new(
        "320x224             59.923 Hz",
        "640x480p  31.47 kHz 59.923 Hz  2x",
        "[!] filtered",
    )
    .with_alert(true)
}

/// The longest status of the fixtures: a mode line that fills its column
/// and a result that needs two lines. The speed changes by 4.15 %, above
/// the alert threshold.
pub(super) fn long_status() -> VideoStatus {
    VideoStatus::new(
        "256x240             57.550 Hz",
        "1920x238p 15.73 kHz 59.940 Hz  native",
        "[!] cropped 2 lines, speed (57.550 to 59.940 Hz)",
    )
    .with_alert(true)
}

/// A board at 57.550 Hz sped up to the 59.940 Hz of a 31 kHz mode that
/// the fixture monitor `pc_31_120` shows: 4.15 % faster, above the alert
/// threshold.
pub(super) fn sped_up_status() -> VideoStatus {
    VideoStatus::new(
        "320x240             57.550 Hz",
        "640x480p  31.47 kHz 59.940 Hz  2x",
        "[!] speed (57.550 to 59.940 Hz)",
    )
    .with_alert(true)
}

/// A snapshot of a running game with the quick menu page and `status`.
pub(super) fn in_game_with(status: VideoStatus) -> Snapshot {
    let mut snap = in_game();
    snap.video = Some(status);
    snap
}

/// The video page of the quick menu with the video block of `status`.
fn quick_menu_with(frame: &mut UiFrame, theme: &Theme, form: Form, status: VideoStatus) {
    let mut snap = in_game_with(status);
    video_page_of(frame, theme, form, &mut snap);
}

fn quick_menu_video(frame: &mut UiFrame, theme: &Theme, form: Form) {
    quick_menu_with(frame, theme, form, exact_status());
}

fn quick_menu_video_filtered(frame: &mut UiFrame, theme: &Theme, form: Form) {
    quick_menu_with(frame, theme, form, filtered_status());
}

fn quick_menu_video_long(frame: &mut UiFrame, theme: &Theme, form: Form) {
    quick_menu_with(frame, theme, form, long_status());
}

/// The display panel opened from the quick menu, with the video block of
/// a 31 kHz mode.
fn display_video(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut snap = in_game_with(sped_up_status());
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &[], frame);
    screens.update(&snap, &TO_GAME_DISPLAY, frame);
    snap.settings = with_display().settings;
    screens.update(&snap, &[UiAction::Down, UiAction::Down], frame);
}

/// The display snapshot with a 15 kHz mode on screen, as the app gives it,
/// for the plate of the grid pattern.
fn with_live_mode() -> Snapshot {
    let mut snap = with_display();
    snap.display = Some(DisplayInfo::new("DPI-1", "320x240p 60.00 Hz").line_rate("15.73 kHz"));
    snap
}

fn grid(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let snap = with_live_mode();
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_DISPLAY, frame);
    let to_grid = [
        UiAction::Down,
        UiAction::Down,
        UiAction::Down,
        UiAction::Down,
        UiAction::Accept,
    ];
    screens.update(&snap, &to_grid, frame);
}

/// The row of the Display panel that opens the picture position of the
/// monitor, after the grid pattern.
pub(super) const POSITION_ROW: SettingKey = SettingKey(0x0001_0010);

/// The picture position of the monitor on the grid pattern, as the app
/// shows it after three presses right, one up and two wider.
fn position_monitor(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut snap = with_live_mode();
    snap.settings.rows.insert(
        5,
        MenuItem::new(
            POSITION_ROW,
            "Picture position",
            SettingValue::Page(POSITION_MONITOR_PAGE),
        )
        .with_help(row_help::SCREEN_POSITION),
    );
    fill_icons(&mut snap.settings);
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_DISPLAY, frame);
    let to_position = [
        UiAction::Down,
        UiAction::Down,
        UiAction::Down,
        UiAction::Down,
        UiAction::Down,
        UiAction::Accept,
    ];
    screens.update(&snap, &to_position, frame);
    snap.picture = Some(PicturePosition {
        scope: PictureScope::Monitor,
        h: 3,
        v: -1,
        width: Some(2),
        limit: false,
    });
    screens.update(&snap, &[], frame);
}

/// The quick menu of `snap` with a row that opens `page` after Video, and
/// the screens on that page with the values `values`.
fn position_in_game(
    frame: &mut UiFrame,
    theme: &Theme,
    form: Form,
    page: PageId,
    values: PicturePosition,
) {
    let mut snap = in_game();
    snap.settings.rows.insert(
        4,
        MenuItem::new(SettingKey(13), "Picture position", SettingValue::Page(page)),
    );
    fill_icons(&mut snap.settings);
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &[], frame);
    let to_position = [
        UiAction::Menu,
        UiAction::Down,
        UiAction::Down,
        UiAction::Down,
        UiAction::Down,
        UiAction::Accept,
    ];
    screens.update(&snap, &to_position, frame);
    snap.picture = Some(values);
    screens.update(&snap, &[], frame);
}

/// The picture position of a game over the live game, after a press that
/// stopped at a limit of the monitor.
fn position_game_limit(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let values = PicturePosition {
        scope: PictureScope::Game,
        h: -4,
        v: 0,
        width: Some(11),
        limit: true,
    };
    position_in_game(frame, theme, form, POSITION_GAME_PAGE, values);
}

/// The picture position of a system on a TV: no width.
fn position_tv(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let values = PicturePosition {
        scope: PictureScope::System,
        h: 2,
        v: 5,
        width: None,
        limit: false,
    };
    position_in_game(frame, theme, form, POSITION_SYSTEM_PAGE, values);
}

/// The volume row at `percent`, from `source`, written at the levels of
/// `scopes`.
pub(super) fn volume_row(percent: i64, source: Level, scopes: Scopes) -> MenuItem {
    setting(
        VOLUME,
        "Volume",
        SettingValue::Number {
            value: percent,
            min: 0,
            max: 100,
            step: 5,
            unit: "%".to_owned(),
        },
        source,
        scopes,
    )
}

/// The rows of the audio page: the volume, and the output device of the
/// bench PC: one HDA card with three HDMI/DP outputs whose monitor
/// `/proc` cannot place, and the first of them chosen.
pub(super) fn audio_rows() -> Vec<MenuItem> {
    let global = Scopes {
        global: true,
        ..Scopes::NONE
    };
    let mut output = setting(
        AUDIO_OUTPUT,
        "Audio output",
        choice(
            2,
            vec![
                ChoiceOption::new("Auto"),
                ChoiceOption::new("Analog (HDA Intel PCH)")
                    .with_detail("ALC221 Analog")
                    .with_short("Analog"),
                ChoiceOption::new("HDMI/DP 1 (HDA Intel PCH)").with_short("HDMI/DP 1"),
                ChoiceOption::new("HDMI/DP 2 (HDA Intel PCH)").with_short("HDMI/DP 2"),
                ChoiceOption::new("HDMI/DP 3 (HDA Intel PCH)").with_short("HDMI/DP 3"),
            ],
        ),
        Level::Global,
        global,
    );
    output.live = false;
    vec![volume_row(75, Level::Global, global), output]
}

/// A snapshot with the fixture systems and the audio page.
pub(super) fn with_audio() -> Snapshot {
    let mut snap = with_systems();
    snap.settings = scene_page(AUDIO_PAGE, "Audio", audio_rows());
    snap
}

fn audio(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let snap = with_audio();
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_AUDIO, frame);
    screens.update(&snap, &[], frame);
}

fn audio_output(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let snap = with_audio();
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_AUDIO, frame);
    screens.update(&snap, &[UiAction::Down, UiAction::Accept], frame);
    screens.update(&snap, &[UiAction::Down], frame);
}

/// The quick menu with the volume of the game, set for its system.
fn quick_menu_volume(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut snap = in_game();
    if let Some(volume) = snap.settings.rows.iter_mut().find(|r| r.key == VOLUME) {
        *volume = volume_row(60, Level::System, Scopes::ALL);
    }
    fill_icons(&mut snap.settings);
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &[], frame);
    screens.update(
        &snap,
        &[UiAction::Menu, UiAction::Down, UiAction::Down],
        frame,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::DrawCommand;
    use crate::text::ELLIPSIS;

    /// The texts of the BIOS files page in portrait, with the cursor on a
    /// missing Naomi set whose help names `folder`.
    fn missing_in(folder: &str) -> Vec<String> {
        let mut rows = board_bios_rows();
        rows[2] = MenuItem::new(
            SettingKey(42),
            "Naomi",
            SettingValue::Text("Missing: naomi2.zip".to_owned()),
        )
        .with_help(format!("Put it in roms/{folder}, next to the games."));
        let mut frame = UiFrame::new();
        board_missing_with(&mut frame, &Theme::default(), Form::Portrait, rows);
        frame
            .scene
            .commands()
            .iter()
            .filter_map(|command| match *command {
                DrawCommand::Text { span, .. } => Some(frame.scene.text(span).to_owned()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_help_of_a_missing_bios_set_fits_in_portrait() {
        let shown = missing_in("naomi/vertical");
        assert!(
            shown.iter().any(|t| t.contains("roms/naomi/vertical,")),
            "{shown:?}"
        );
        assert!(
            shown.iter().any(|t| t.ends_with("next to the games.")),
            "{shown:?}"
        );
        assert!(!shown.iter().any(|t| t == ELLIPSIS), "{shown:?}");
    }

    /// A folder too long for a help line: the path starts on the second
    /// line, and the help box cuts it there with an ellipsis.
    #[test]
    fn a_long_folder_shows_the_start_of_its_path_in_portrait() {
        let folder = "naomi/shmups/vertical/japan/rare-and-odd";
        assert_eq!(folder.len(), 40);
        let shown = missing_in(folder);
        assert!(shown.iter().any(|t| t == "Put it in"), "{shown:?}");
        assert!(
            shown.iter().any(|t| t.starts_with("roms/naomi/shmups/")),
            "{shown:?}"
        );
        assert!(shown.iter().any(|t| t == ELLIPSIS), "{shown:?}");
        assert!(
            !shown
                .iter()
                .any(|t| t.contains("rare-and-odd") || t.contains("next to")),
            "{shown:?}"
        );
    }
}
