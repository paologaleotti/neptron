//! The rows, the pages and the texts of the save states
//! (`docs/spec/save-states.md`, section 9): the rows of the quick menu,
//! the slot lists of "Save state" and "Load state", the dates, and the
//! notices of the state events. Pure: the shell reads the session and
//! calls these.

use std::time::{SystemTime, UNIX_EPOCH};

use neptron_session::states::{STATE_SLOTS, StateFault, StateFile, StatePicture};
use neptron_session::{
    LoadFault, ResumeOutcome, SlotView, StateBusy, StateEvent, StateRequestError, StateSlots,
    StatesOff,
};
use neptron_settings::GAME_RESUME_ON_START;
use neptron_ui::icons::Icon;
use neptron_ui::screens::{QUIT_GAME, SETTINGS_PAGE};
use neptron_ui::snapshot::{
    ActionId, MenuItem, NoticeKind, PageId, RowPicture, SettingKey, SettingValue, SettingsPage,
};

use crate::config::Config;
use crate::pages::{ACTION_KEY_BASE, Names};

/// The page of the slots to save into.
pub const SAVE_STATE_PAGE: PageId = PageId(0x0204);
/// The page of the slots to load from.
pub const LOAD_STATE_PAGE: PageId = PageId(0x0205);
/// The label of the quick menu row that opens [`SAVE_STATE_PAGE`], and its
/// title.
pub const SAVE_STATE_LABEL: &str = "Save state";
/// The label of the quick menu row that opens [`LOAD_STATE_PAGE`], and its
/// title.
pub const LOAD_STATE_LABEL: &str = "Load state";
/// The label of the row that gives back the moment before the last load.
pub const UNDO_LOAD_LABEL: &str = "Undo load";
/// The action of the Undo load row.
pub const UNDO_LOAD: ActionId = ActionId(0x0420);

/// Why both state rows are disabled: the core makes no state.
pub const NOT_FOR_THIS_GAME: &str = "Not for this game";
/// Why the Save state row is disabled while a disc change waits.
pub const TRAY_OPEN: &str = "Disc tray is open";
/// Why the Load state row is disabled with no state in any slot.
pub const NO_STATES_YET: &str = "No states yet";
/// The text of an empty slot.
pub const EMPTY: &str = "Empty";
/// The text of a slot whose file is damaged.
pub const DAMAGED: &str = "Damaged";
/// The text of a slot of another version.
pub const OTHER_VERSION: &str = "Another version";
/// The text of a slot of another game.
pub const OTHER_GAME: &str = "Another game";
/// The text of a slot whose file cannot be read.
pub const UNREADABLE: &str = "Cannot be read";
/// The text of a slot in a write.
pub const SAVING: &str = "Saving...";
/// The text of a slot in a read or a load.
pub const LOADING: &str = "Loading...";

/// The help of the Save state row.
pub const SAVE_STATE_HELP: &str = "Keep this moment of the game in a slot.";
/// The help of the Load state row.
pub const LOAD_STATE_HELP: &str = "Go back to a moment kept in a slot.";
/// The help of the Undo load row.
pub const UNDO_LOAD_HELP: &str = "Go back to the moment before the last load.";
/// The help of the Continue next time row.
pub const RESUME_HELP: &str = "Quit game keeps your place. The next start continues from there.";

/// The notice of the first load of a session in a game with save RAM
/// (OP-131, point 6).
pub const SAVE_RAM_NOTICE: &str =
    "Loading a state can replace in-game saves. The save from before is kept as a backup.";
/// The notice of a state of another version (OP-131, point 7).
pub const OTHER_VERSION_NOTICE: &str = "This state is from another version and cannot load.";
/// The notice of a damaged state.
pub const DAMAGED_NOTICE: &str = "This state is damaged and cannot load.";
/// The notice of a state of another game.
pub const OTHER_GAME_NOTICE: &str = "This state is from another game and cannot load.";
/// The notice of a state the core refused.
pub const REFUSED_NOTICE: &str = "This state cannot load. The game goes on from where it was.";
/// The notice of a save onto a full disk.
pub const FULL_NOTICE: &str = "The state was not saved. The disk is full.";
/// The first sentence of the notice of a save that the session refused,
/// and the whole notice of a save that failed for a cause with no words.
pub const NOT_SAVED: &str = "The state was not saved.";
/// The notice of a save onto a read-only share or drive.
pub const READ_ONLY_NOTICE: &str = "The state was not saved. The drive is read-only.";
/// The notice of a save onto a share or a drive that is gone.
pub const GONE_NOTICE: &str = "The state was not saved. The drive is not there.";
/// The notice of a start that could not continue from the resume state.
pub const RESUME_FAILED_NOTICE: &str =
    "The game could not continue from where you left it. It starts from its beginning.";

/// The time at or after which the clock of the machine is known, in Unix
/// seconds: 2026-01-01 00:00 UTC. A Raspberry Pi with no network starts in
/// 1970, so a state saved then shows its place in the order.
pub const CLOCK_KNOWN_AFTER_S: u64 = 1_767_225_600;

/// Below this free space after a save, the app says that space is low, in
/// bytes.
pub const LOW_SPACE_NOTICE_BYTES: u64 = neptron_session::states::LOW_SPACE_BYTES;

/// The first action of a slot row of the Save state page; slot `n` has
/// `SAVE_ACTION_FIRST + n`.
const SAVE_ACTION_FIRST: u32 = 0x0400;
/// The first action of a slot row of the Load state page.
const LOAD_ACTION_FIRST: u32 = 0x0410;
/// The first key of the slot rows.
const SLOT_KEY_FIRST: u32 = ACTION_KEY_BASE + 0x0300;
/// The row numbers of the quick menu rows.
const SAVE_ROW: u32 = 40;
const LOAD_ROW: u32 = 41;
const UNDO_ROW: u32 = 42;

/// What a state action of the UI asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateAction {
    /// Save into a slot, from 1.
    Save(u8),
    /// Load a slot, from 1.
    Load(u8),
    /// Give back the moment before the last load.
    Undo,
}

impl StateAction {
    /// The action of the row that asks for this.
    pub fn id(self) -> ActionId {
        match self {
            Self::Save(slot) => ActionId(SAVE_ACTION_FIRST + u32::from(slot)),
            Self::Load(slot) => ActionId(LOAD_ACTION_FIRST + u32::from(slot)),
            Self::Undo => UNDO_LOAD,
        }
    }
}

/// The action of a row that `event` ends, for the answer to the UI. The
/// save of the resume state at a quit has no row.
pub fn ended_action(event: &StateEvent) -> Option<ActionId> {
    let action = match event {
        StateEvent::Saved { slot, .. } | StateEvent::SaveFailed { slot, .. } => {
            StateAction::Save(*slot)
        }
        StateEvent::Loaded { slot, .. } | StateEvent::LoadFailed { slot, .. } => {
            slot.map_or(StateAction::Undo, StateAction::Load)
        }
    };
    let id = action.id();
    state_action(id).is_some().then_some(id)
}

/// The notice of a state request that the session refused: a save says
/// that the state was not saved and why, in the words of the player. The
/// log keeps the error itself. A load that is refused has no notice.
pub fn refused_notice(
    action: StateAction,
    error: &StateRequestError,
) -> Option<(NoticeKind, String)> {
    let StateAction::Save(slot) = action else {
        return None;
    };
    let why = match error {
        StateRequestError::Off(StatesOff::NotForThisGame) => {
            "This game cannot save states.".to_owned()
        }
        StateRequestError::Off(StatesOff::TrayOpen) => "The disc tray is open.".to_owned(),
        StateRequestError::Busy => {
            "Another save or load is not finished yet. Try again.".to_owned()
        }
        StateRequestError::NoSlot(_) => format!("Slot {slot} does not exist."),
        StateRequestError::Core(_) => "The emulator could not make the state.".to_owned(),
        StateRequestError::Ended => "The game has ended.".to_owned(),
        StateRequestError::NoUndo => "Try again.".to_owned(),
    };
    Some((NoticeKind::Error, format!("{NOT_SAVED} {why}")))
}

/// The state action of `id`, if it is one.
pub fn state_action(id: ActionId) -> Option<StateAction> {
    if id == UNDO_LOAD {
        return Some(StateAction::Undo);
    }
    let slot = |first: u32| {
        id.0.checked_sub(first)
            .filter(|n| (1..=u32::from(STATE_SLOTS)).contains(n))
            .and_then(|n| u8::try_from(n).ok())
    };
    slot(SAVE_ACTION_FIRST)
        .map(StateAction::Save)
        .or_else(|| slot(LOAD_ACTION_FIRST).map(StateAction::Load))
}

/// The time now in Unix seconds, or 0 when the clock is not known.
pub fn now_s() -> u64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    if now >= CLOCK_KNOWN_AFTER_S { now } else { 0 }
}

/// The rows of the save states in the quick menu, and the row that
/// continues the game at the next start.
#[derive(Debug, Clone, PartialEq)]
pub struct QuickRows {
    /// Save state, Load state, and Undo load while a load can be undone.
    pub states: Vec<MenuItem>,
    /// Continue next time at the game level, when the display shows it.
    pub resume_on_start: Option<MenuItem>,
}

/// The rows of the quick menu: Save state, Load state, Undo load while a
/// load can be undone, and Continue next time at the game level. `states` is
/// `None` for a game with no states.
pub fn quick_rows(
    config: &Config,
    names: Names<'_>,
    states: Option<&StateSlots>,
    off: Option<StatesOff>,
) -> QuickRows {
    let page = |n: u32, label: &str, page: PageId, help: &str, icon: Icon| {
        MenuItem::new(
            SettingKey(ACTION_KEY_BASE + n),
            label,
            SettingValue::Page(page),
        )
        .with_help(help)
        .with_icon(icon)
    };
    let mut save = page(
        SAVE_ROW,
        SAVE_STATE_LABEL,
        SAVE_STATE_PAGE,
        SAVE_STATE_HELP,
        Icon::Save,
    );
    let mut load = page(
        LOAD_ROW,
        LOAD_STATE_LABEL,
        LOAD_STATE_PAGE,
        LOAD_STATE_HELP,
        Icon::Load,
    );
    match off {
        Some(StatesOff::NotForThisGame) => {
            save = save.unavailable(NOT_FOR_THIS_GAME);
            load = load.unavailable(NOT_FOR_THIS_GAME);
        }
        Some(StatesOff::TrayOpen) => save = save.unavailable(TRAY_OPEN),
        None => {}
    }
    let listed = states.is_some_and(|s| s.slots.len() == usize::from(STATE_SLOTS));
    let none_used =
        states.is_some_and(|s| !s.slots.iter().any(|v| matches!(v, SlotView::Used { .. })));
    if off != Some(StatesOff::NotForThisGame) && listed && none_used {
        load = load.unavailable(NO_STATES_YET);
    }
    let mut rows = vec![save, load];
    if states.is_some_and(|s| s.undo) {
        rows.push(
            MenuItem::new(
                SettingKey(ACTION_KEY_BASE + UNDO_ROW),
                UNDO_LOAD_LABEL,
                SettingValue::Action(UNDO_LOAD),
            )
            .with_help(UNDO_LOAD_HELP)
            .with_icon(Icon::Undo),
        );
    }
    QuickRows {
        states: rows,
        resume_on_start: crate::pages::game_row(config, names, GAME_RESUME_ON_START)
            .map(|r| r.with_help(RESUME_HELP)),
    }
}

/// Puts `rows` into the first page of the quick menu: the save state rows
/// after Quit game, and Continue next time before Settings. A page with no
/// such row gets them at its end.
pub fn place_quick_rows(page: &mut SettingsPage, rows: QuickRows) {
    let after_quit = page
        .rows
        .iter()
        .position(|r| r.value == SettingValue::Action(QUIT_GAME))
        .map_or(page.rows.len(), |at| at + 1);
    page.rows.splice(after_quit..after_quit, rows.states);
    let before_settings = page
        .rows
        .iter()
        .position(|r| r.value == SettingValue::Page(SETTINGS_PAGE))
        .unwrap_or(page.rows.len());
    page.rows
        .splice(before_settings..before_settings, rows.resume_on_start);
}

/// The slot list of the Save state page (`save`) or of the Load state
/// page. With no states or before the first list, the page has no rows.
pub fn slot_page(save: bool, states: Option<&StateSlots>) -> SettingsPage {
    let (page, label) = if save {
        (SAVE_STATE_PAGE, SAVE_STATE_LABEL)
    } else {
        (LOAD_STATE_PAGE, LOAD_STATE_LABEL)
    };
    let rows = states.map_or_else(Vec::new, |states| {
        (1..=STATE_SLOTS)
            .zip(&states.slots)
            .map(|(slot, view)| slot_row(save, slot, view, states.busy))
            .collect()
    });
    SettingsPage::new(page, label, rows)
}

/// One slot row.
fn slot_row(save: bool, slot: u8, view: &SlotView, busy: Option<StateBusy>) -> MenuItem {
    let first = if save {
        SAVE_ACTION_FIRST
    } else {
        LOAD_ACTION_FIRST
    };
    let row = MenuItem::new(
        SettingKey(SLOT_KEY_FIRST + u32::from(slot)),
        format!("Slot {slot}"),
        SettingValue::Action(ActionId(first + u32::from(slot))),
    );
    let file = StateFile::Slot(slot);
    match busy {
        Some(StateBusy::Saving(f)) if f == file => {
            return row.with_picture(RowPicture::none()).unavailable(SAVING);
        }
        Some(StateBusy::Loading(f)) if f == file => {
            return row.with_picture(RowPicture::none()).unavailable(LOADING);
        }
        _ => {}
    }
    match view {
        SlotView::Used {
            saved_at_s,
            rank,
            picture,
        } => {
            let picture = picture.as_ref().map_or_else(RowPicture::none, row_picture);
            let note = if *saved_at_s >= CLOCK_KNOWN_AFTER_S {
                date_short(*saved_at_s)
            } else {
                rank_text(*rank)
            };
            let when = if *saved_at_s >= CLOCK_KNOWN_AFTER_S {
                format!("Saved on {}.", date_long(*saved_at_s))
            } else if *rank == 1 {
                "The newest state.".to_owned()
            } else {
                format!("The {} newest state.", ordinal(*rank))
            };
            let row = row.with_note(note).with_picture(picture);
            if save {
                row.with_help(format!("{when} A save here replaces it."))
                    .with_confirm(
                        "Replace this state?",
                        format!("The state in slot {slot} goes, and this moment takes its place."),
                        SAVING,
                    )
            } else {
                row.with_help(when)
            }
        }
        other => {
            let (text, help) = match other {
                SlotView::Bad(StateFault::Damaged(_)) => {
                    (DAMAGED, "The file of this state is damaged. It is kept.")
                }
                SlotView::Bad(StateFault::OtherVersion) => (
                    OTHER_VERSION,
                    "This state is from another version. It is kept.",
                ),
                SlotView::Bad(StateFault::OtherGame) => {
                    (OTHER_GAME, "This state is from another game. It is kept.")
                }
                SlotView::Unreadable => (UNREADABLE, "The file of this state cannot be read."),
                _ => (EMPTY, "No state in this slot."),
            };
            let row = row.with_picture(RowPicture::none()).with_help(help);
            if !save {
                return row.unavailable(text);
            }
            // A save onto a kept bad file replaces it: ask first.
            let row = row.with_note(text);
            if text == EMPTY {
                row
            } else {
                row.with_confirm(
                    "Replace this state?",
                    format!("The file in slot {slot} goes, and this moment takes its place."),
                    SAVING,
                )
            }
        }
    }
}

/// The picture of a state as a row picture: RGB565 to XRGB8888.
fn row_picture(picture: &StatePicture) -> RowPicture {
    let pixels = picture
        .pixels
        .iter()
        .map(|&p| {
            let r = u32::from(p >> 11) * 255 / 31;
            let g = u32::from((p >> 5) & 0x3F) * 255 / 63;
            let b = u32::from(p & 0x1F) * 255 / 31;
            (r << 16) | (g << 8) | b
        })
        .collect();
    RowPicture::new(u32::from(picture.width), u32::from(picture.height), pixels)
        .unwrap_or_else(RowPicture::none)
}

/// "Newest", "2nd newest", ... for a state saved with no known clock.
fn rank_text(rank: u8) -> String {
    if rank == 1 {
        "Newest".to_owned()
    } else {
        format!("{} newest", ordinal(rank))
    }
}

fn ordinal(n: u8) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The date and time of `s` Unix seconds, UTC: (year, month 1 to 12, day,
/// hour, minute).
fn civil(s: u64) -> (u64, usize, u64, u64, u64) {
    let days = s / 86_400;
    let rest = s % 86_400;
    // The days-to-civil rule of Howard Hinnant, for days since 1970-01-01.
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    let month = usize::try_from(month).unwrap_or(1);
    (year, month, day, rest / 3_600, rest % 3_600 / 60)
}

/// `02 Dec 14:30`.
pub fn date_short(s: u64) -> String {
    let (_, month, day, hour, minute) = civil(s);
    let name = MONTHS.get(month - 1).copied().unwrap_or("?");
    format!("{day:02} {name} {hour:02}:{minute:02}")
}

/// `2 Dec 2026 at 14:30`.
pub fn date_long(s: u64) -> String {
    let (year, month, day, hour, minute) = civil(s);
    let name = MONTHS.get(month - 1).copied().unwrap_or("?");
    format!("{day} {name} {year} at {hour:02}:{minute:02}")
}

/// The notice of a state event, if it has one. A good save has none: its
/// row shows it, unless the space is now low (`low_space_said` says
/// whether this session said it already).
pub fn event_notice(event: &StateEvent, low_space_said: bool) -> Option<(NoticeKind, String)> {
    match event {
        StateEvent::Saved {
            free_bytes: Some(free),
            ..
        } if *free < LOW_SPACE_NOTICE_BYTES && !low_space_said => Some((
            NoticeKind::Warning,
            format!("Space for saves is low: {} MB free.", free / (1024 * 1024)),
        )),
        StateEvent::Saved { .. } => None,
        StateEvent::SaveFailed { full: true, .. } => {
            Some((NoticeKind::Error, FULL_NOTICE.to_owned()))
        }
        StateEvent::SaveFailed { reason, .. } => {
            Some((NoticeKind::Error, save_failed_notice(reason).to_owned()))
        }
        StateEvent::Loaded {
            first_with_save_ram: true,
            ..
        } => Some((NoticeKind::Info, SAVE_RAM_NOTICE.to_owned())),
        StateEvent::Loaded { .. } => None,
        StateEvent::LoadFailed { fault, .. } => Some((NoticeKind::Warning, load_notice(fault))),
    }
}

/// The notice of a save that failed in the worker, from the text of its
/// error: a full share or drive, a read-only one, or one that is gone, in
/// the words of the player, and [`NOT_SAVED`] alone for any other cause.
/// The session gives the error as text only, so the known causes are found
/// by the number of the system error in it. The log keeps the whole error.
pub fn save_failed_notice(reason: &str) -> &'static str {
    let errno = |codes: &[u32]| {
        codes
            .iter()
            .any(|code| reason.contains(&format!("(os error {code})")))
    };
    if errno(&[ENOSPC, EDQUOT]) {
        FULL_NOTICE
    } else if errno(&[EROFS]) {
        READ_ONLY_NOTICE
    } else if errno(&[ENOENT, ENXIO, ENODEV]) {
        GONE_NOTICE
    } else {
        NOT_SAVED
    }
}

/// The Linux error numbers of the causes that [`save_failed_notice`]
/// names: no such file, no such device or address, no such device, no
/// space, a read-only file system, and a quota that is used up.
const ENOENT: u32 = 2;
const ENXIO: u32 = 6;
const ENODEV: u32 = 19;
const ENOSPC: u32 = 28;
const EROFS: u32 = 30;
const EDQUOT: u32 = 122;

/// The text of a load that failed.
pub fn load_notice(fault: &LoadFault) -> String {
    match fault {
        LoadFault::File(StateFault::OtherVersion) => OTHER_VERSION_NOTICE.to_owned(),
        LoadFault::File(StateFault::OtherGame) => OTHER_GAME_NOTICE.to_owned(),
        LoadFault::File(StateFault::Damaged(_)) | LoadFault::Missing => DAMAGED_NOTICE.to_owned(),
        LoadFault::Refused | LoadFault::NoUndo => REFUSED_NOTICE.to_owned(),
        LoadFault::Io(reason) => format!("This state cannot be read: {reason}."),
    }
}

/// The notice of the resume at launch, if it has one.
pub fn resume_notice(outcome: &ResumeOutcome) -> Option<String> {
    matches!(outcome, ResumeOutcome::Failed(_)).then(|| RESUME_FAILED_NOTICE.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labelled(label: &str, value: SettingValue) -> MenuItem {
        MenuItem::new(SettingKey(0), label, value)
    }

    fn text(label: &str) -> MenuItem {
        labelled(label, SettingValue::Text(String::new()))
    }

    fn rows_of(states: &[&str], resume: Option<&str>) -> QuickRows {
        QuickRows {
            states: states.iter().map(|l| text(l)).collect(),
            resume_on_start: resume.map(text),
        }
    }

    fn labels(page: &SettingsPage) -> Vec<&str> {
        page.rows.iter().map(|r| r.label.as_str()).collect()
    }

    #[test]
    fn the_states_follow_quit_and_continue_comes_before_settings() {
        let mut page = SettingsPage::new(
            neptron_ui::screens::QUICK_MENU_PAGE,
            "Quick menu",
            vec![
                labelled("Resume", SettingValue::Action(neptron_ui::screens::RESUME)),
                labelled("Quit game", SettingValue::Action(QUIT_GAME)),
                text("Volume"),
                text("Disc"),
                labelled("Settings", SettingValue::Page(SETTINGS_PAGE)),
            ],
        );
        place_quick_rows(
            &mut page,
            rows_of(
                &["Save state", "Load state", "Undo load"],
                Some("Continue next time"),
            ),
        );
        assert_eq!(
            labels(&page),
            [
                "Resume",
                "Quit game",
                "Save state",
                "Load state",
                "Undo load",
                "Volume",
                "Disc",
                "Continue next time",
                "Settings",
            ]
        );
    }

    #[test]
    fn absent_rows_stay_absent_and_a_page_with_no_anchor_gets_them_at_its_end() {
        let mut page = SettingsPage::new(
            neptron_ui::screens::QUICK_MENU_PAGE,
            "Quick menu",
            vec![
                labelled("Quit game", SettingValue::Action(QUIT_GAME)),
                labelled("Settings", SettingValue::Page(SETTINGS_PAGE)),
            ],
        );
        place_quick_rows(&mut page, rows_of(&[], None));
        assert_eq!(labels(&page), ["Quit game", "Settings"]);
        let mut bare = SettingsPage::new(
            neptron_ui::screens::QUICK_MENU_PAGE,
            "Quick menu",
            vec![text("Volume")],
        );
        place_quick_rows(
            &mut bare,
            rows_of(&["Save state"], Some("Continue next time")),
        );
        assert_eq!(
            labels(&bare),
            ["Volume", "Save state", "Continue next time"]
        );
    }

    #[test]
    fn dates_are_utc_and_short() {
        assert_eq!(date_short(1_800_000_000), "15 Jan 08:00");
        assert_eq!(date_long(1_800_000_000), "15 Jan 2027 at 08:00");
        assert_eq!(date_short(1_796_221_800), "02 Dec 14:30");
        assert_eq!(date_long(951_782_400), "29 Feb 2000 at 00:00");
        assert_eq!(date_long(CLOCK_KNOWN_AFTER_S), "1 Jan 2026 at 00:00");
    }

    #[test]
    fn ranks_and_ordinals() {
        assert_eq!(rank_text(1), "Newest");
        assert_eq!(rank_text(2), "2nd newest");
        assert_eq!(rank_text(3), "3rd newest");
        assert_eq!(rank_text(10), "10th newest");
        assert_eq!(ordinal(11), "11th");
        assert_eq!(ordinal(21), "21st");
    }

    #[test]
    fn every_reason_fits_its_column() {
        for text in [
            NOT_FOR_THIS_GAME,
            TRAY_OPEN,
            NO_STATES_YET,
            EMPTY,
            DAMAGED,
            OTHER_VERSION,
            OTHER_GAME,
            UNREADABLE,
            SAVING,
            LOADING,
            "10th newest",
            "02 Dec 14:30",
        ] {
            assert!(text.len() <= 24, "{text}");
        }
    }

    #[test]
    fn actions_name_their_slot() {
        assert_eq!(state_action(ActionId(0x0401)), Some(StateAction::Save(1)));
        assert_eq!(state_action(ActionId(0x040A)), Some(StateAction::Save(10)));
        assert_eq!(state_action(ActionId(0x0411)), Some(StateAction::Load(1)));
        assert_eq!(state_action(UNDO_LOAD), Some(StateAction::Undo));
        assert_eq!(state_action(ActionId(0x0400)), None);
        assert_eq!(state_action(ActionId(0x040B)), None);
        assert_eq!(state_action(ActionId(0x0201)), None);
    }

    #[test]
    fn each_action_names_its_row() {
        for slot in 1..=STATE_SLOTS {
            for action in [StateAction::Save(slot), StateAction::Load(slot)] {
                assert_eq!(state_action(action.id()), Some(action));
            }
        }
        assert_eq!(StateAction::Save(3).id(), ActionId(0x0403));
        assert_eq!(StateAction::Undo.id(), UNDO_LOAD);
    }

    /// A save that ends, saved or failed, answers the row of its slot, so
    /// the box after the confirm of a replace closes.
    #[test]
    fn a_state_event_answers_the_row_it_ends() {
        let saved = StateEvent::Saved {
            slot: 3,
            free_bytes: None,
        };
        assert_eq!(ended_action(&saved), Some(ActionId(0x0403)));
        let failed = StateEvent::SaveFailed {
            slot: 3,
            full: true,
            reason: "no space".to_owned(),
        };
        assert_eq!(ended_action(&failed), Some(ActionId(0x0403)));
        let loaded = StateEvent::Loaded {
            slot: Some(2),
            first_with_save_ram: false,
        };
        assert_eq!(ended_action(&loaded), Some(ActionId(0x0412)));
        let undone = StateEvent::LoadFailed {
            slot: None,
            fault: LoadFault::NoUndo,
        };
        assert_eq!(ended_action(&undone), Some(UNDO_LOAD));
        let resume = StateEvent::Saved {
            slot: 0,
            free_bytes: None,
        };
        assert_eq!(ended_action(&resume), None, "the resume state has no row");
    }

    #[test]
    fn a_refused_save_says_why_in_the_words_of_the_player() {
        let cases = [
            (
                StateRequestError::Busy,
                "The state was not saved. Another save or load is not finished yet. Try again.",
            ),
            (
                StateRequestError::Off(StatesOff::NotForThisGame),
                "The state was not saved. This game cannot save states.",
            ),
            (
                StateRequestError::Off(StatesOff::TrayOpen),
                "The state was not saved. The disc tray is open.",
            ),
            (
                StateRequestError::NoSlot(3),
                "The state was not saved. Slot 3 does not exist.",
            ),
            (
                StateRequestError::Core(neptron_session::StateError::Refused),
                "The state was not saved. The emulator could not make the state.",
            ),
            (
                StateRequestError::Ended,
                "The state was not saved. The game has ended.",
            ),
            (
                StateRequestError::NoUndo,
                "The state was not saved. Try again.",
            ),
        ];
        for (error, text) in cases {
            assert_eq!(
                refused_notice(StateAction::Save(3), &error),
                Some((NoticeKind::Error, text.to_owned())),
                "{error:?}"
            );
            let internal = error.to_string();
            assert!(!text.contains(&internal), "{internal}");
        }
        let busy = StateRequestError::Busy;
        assert_eq!(refused_notice(StateAction::Load(3), &busy), None);
        assert_eq!(refused_notice(StateAction::Undo, &busy), None);
    }

    #[test]
    fn a_save_that_failed_in_the_worker_says_why_in_plain_words() {
        let failed = |full: bool, reason: &str| StateEvent::SaveFailed {
            slot: 3,
            full,
            reason: reason.to_owned(),
        };
        let path = "cannot write /share/saves/states/nes/Game/3.state (Data)";
        let cases = [
            (
                failed(true, "the disk is full: x needs 9 bytes and 1 are free"),
                FULL_NOTICE,
            ),
            (
                failed(
                    false,
                    &format!("{path}: No space left on device (os error 28)"),
                ),
                FULL_NOTICE,
            ),
            (
                failed(
                    false,
                    &format!("{path}: Disk quota exceeded (os error 122)"),
                ),
                FULL_NOTICE,
            ),
            (
                failed(
                    false,
                    &format!("{path}: Read-only file system (os error 30)"),
                ),
                READ_ONLY_NOTICE,
            ),
            (
                failed(
                    false,
                    &format!("{path}: No such file or directory (os error 2)"),
                ),
                GONE_NOTICE,
            ),
            (
                failed(false, &format!("{path}: No such device (os error 19)")),
                GONE_NOTICE,
            ),
            (
                failed(false, &format!("{path}: Input/output error (os error 5)")),
                NOT_SAVED,
            ),
            (
                failed(false, &format!("{path}: Read-only (os error 300)")),
                NOT_SAVED,
            ),
            (failed(false, "something else"), NOT_SAVED),
        ];
        for (event, text) in cases {
            assert_eq!(
                event_notice(&event, false),
                Some((NoticeKind::Error, text.to_owned())),
                "{event:?}"
            );
        }
    }

    fn slots(views: Vec<SlotView>, busy: Option<StateBusy>, undo: bool) -> StateSlots {
        StateSlots {
            slots: views,
            busy,
            undo,
        }
    }

    #[test]
    fn the_slot_rows_follow_the_spec() {
        let mut views = vec![SlotView::Empty; 10];
        views[0] = SlotView::Used {
            saved_at_s: 1_800_000_000,
            rank: 2,
            picture: Some(StatePicture::black()),
        };
        views[1] = SlotView::Used {
            saved_at_s: 0,
            rank: 1,
            picture: None,
        };
        views[2] = SlotView::Bad(StateFault::OtherVersion);
        let states = slots(views, Some(StateBusy::Saving(StateFile::Slot(4))), false);
        let load = slot_page(false, Some(&states));
        assert_eq!(load.rows.len(), 10);
        assert_eq!(load.rows[0].note.as_deref(), Some("15 Jan 08:00"));
        assert_eq!(load.rows[0].help, "Saved on 15 Jan 2027 at 08:00.");
        assert_eq!(load.rows[1].note.as_deref(), Some("Newest"));
        assert_eq!(load.rows[2].unavailable.as_deref(), Some(OTHER_VERSION));
        assert_eq!(load.rows[3].unavailable.as_deref(), Some(SAVING));
        assert_eq!(load.rows[4].unavailable.as_deref(), Some(EMPTY));
        let save = slot_page(true, Some(&states));
        assert!(save.rows[0].confirm.is_some());
        assert!(save.rows[2].confirm.is_some(), "a bad file asks too");
        assert!(save.rows[4].confirm.is_none());
        assert!(save.rows[4].is_enabled());
        assert!(save.rows.iter().all(|r| r.picture.is_some()));
    }
}
