//! Navigation tests: sequences of actions against the intents and the
//! widget tree they give. No test looks at pixels.

use crate::frame::UiFrame;
use crate::input::UiAction::{self, Accept, Back, Down, Left, Menu, Right, Up};
use crate::intent::{Intent, Value};
use crate::snapshot::{
    ChoiceOption, ConfirmId, DisplayInfo, GameId, GameSource, GameWindow, Level, MappingStage,
    MenuItem, Notice, NoticeId, NoticeKind, PadMapping, PendingConfirm, Scopes, SessionInfo,
    SettingKey, SettingValue, SettingsPage, Snapshot, VideoStatus,
};
use crate::theme::Theme;

use super::game_list::{PREFETCH_ROWS, WINDOW_ROWS};
use super::scenes::{
    AUDIO_OUTPUT, LONG_LIST, MEGA_DRIVE, REBOOT, REFRESH, SETTINGS_ROW, SHUT_DOWN, SNES, STYLE,
    TO_AUDIO, TO_DISPLAY, TO_GAME_DISPLAY, TO_SYSTEM, TO_VIDEO, VOLUME, exact_status,
    filtered_status, in_game, in_game_with, long_status, video_page, volume_row, window,
    with_audio, with_display, with_system, with_systems,
};
use super::{
    AUDIO_PAGE, DISPLAY_PAGE, QUICK_MENU_PAGE, Screens, VIDEO_GAME_ROW, VIDEO_MODE_ROW, VIDEO_PAGE,
    VIDEO_RESULT_ROW,
};

pub(super) struct Run {
    pub screens: Screens,
    pub frame: UiFrame,
    /// True for a test whose texts are cut on purpose: the check of each
    /// frame then looks only for overlaps and texts outside the safe area.
    pub cuts: bool,
}

impl Run {
    pub fn new() -> Self {
        Self {
            screens: Screens::new(Theme::default()),
            frame: UiFrame::new(),
            cuts: false,
        }
    }

    /// The same run, for texts that are cut on purpose.
    pub fn allowing_cuts(mut self) -> Self {
        self.cuts = true;
        self
    }

    /// Runs one frame and checks that it cuts no text and that no text
    /// overlaps another or leaves the safe area.
    pub fn step(&mut self, snap: &Snapshot, actions: &[UiAction]) -> &UiFrame {
        self.screens.update(snap, actions, &mut self.frame);
        let mut faults = crate::fit::check(&self.frame, self.screens.metrics()).faults;
        if self.cuts {
            faults.retain(|f| !matches!(f, crate::fit::Fault::Clipped { .. }));
        }
        assert!(
            faults.is_empty(),
            "{}: {faults:?}",
            self.frame.tree.screen()
        );
        &self.frame
    }

    pub fn screen(&self) -> &'static str {
        self.frame.tree.screen()
    }

    pub fn focused(&self) -> Option<&str> {
        self.frame.tree.focused().map(|r| r.label)
    }

    pub fn labels(&self) -> Vec<&str> {
        self.frame.tree.rows().map(|r| r.label).collect()
    }

    pub fn intents(&self) -> &[Intent] {
        &self.frame.intents
    }

    pub fn loads(&self) -> Vec<(usize, usize)> {
        self.frame
            .intents
            .iter()
            .filter_map(|i| match *i {
                Intent::LoadGames { first, count, .. } => Some((first, count)),
                _ => None,
            })
            .collect()
    }
}

const SNES_LIST: GameSource = GameSource::System(SNES);

/// A run on the game list of the Super Nintendo, with its first window.
fn snes_list() -> (Run, Snapshot) {
    let mut run = Run::new();
    let mut snap = with_systems();
    run.step(&snap, &[Down, Accept]);
    snap.games = window(SNES_LIST, 0, LONG_LIST, WINDOW_ROWS);
    run.step(&snap, &[]);
    (run, snap)
}

#[test]
fn a_game_with_other_versions_opens_them_and_a_version_starts() {
    use super::scenes::{ARCADE, STAR_PATROL, arcade_rows, with_arcade};
    use crate::snapshot::GameEntry;
    let mut run = Run::new();
    let mut snap = with_arcade();
    run.step(&snap, &[Accept]);
    let rows = arcade_rows();
    snap.games = GameWindow::new(GameSource::System(ARCADE), 0, rows.len(), rows);
    run.step(&snap, &[Down]);
    assert_eq!(run.focused(), Some("Star Patrol - Mission One"));
    run.step(&snap, &[Accept]);
    assert_eq!(run.screen(), "games");
    assert!(
        !run.intents()
            .iter()
            .any(|i| matches!(i, Intent::Launch { .. })),
        "Accept opens the versions, it does not start the game"
    );
    let versions = GameSource::Versions(STAR_PATROL);
    assert!(
        run.intents()
            .iter()
            .any(|i| matches!(i, Intent::LoadGames { source, .. } if *source == versions))
    );
    let rows = vec![
        GameEntry::new(STAR_PATROL, ARCADE, "Star Patrol (World)").with_versions(2),
        GameEntry::new(GameId(911), ARCADE, "Star Patrol (Japan)"),
    ];
    snap.games = GameWindow::new(versions, 0, 2, rows);
    run.step(&snap, &[Accept]);
    assert_eq!(
        run.intents(),
        [Intent::Launch { game: STAR_PATROL }],
        "in the versions list every row starts its game"
    );
    run.step(&snap, &[Down, Accept]);
    assert_eq!(run.intents(), [Intent::Launch { game: GameId(911) }]);
    run.step(&snap, &[Back]);
    assert_eq!(run.screen(), "games");
}

#[test]
fn the_marks_show_in_the_detail_column() {
    use super::scenes::{ARCADE, arcade_rows, with_arcade};
    let mut run = Run::new();
    let mut snap = with_arcade();
    run.step(&snap, &[Accept]);
    let rows = arcade_rows();
    snap.games = GameWindow::new(GameSource::System(ARCADE), 0, rows.len(), rows);
    run.step(&snap, &[]);
    let details: Vec<Option<&str>> = run
        .frame
        .tree
        .rows()
        .filter(|r| r.kind == Some(crate::RowKind::Action))
        .map(|r| r.value)
        .collect();
    assert_eq!(
        details,
        [None, Some("V"), Some("!"), Some("?"), Some("V!")],
        "{:?}",
        run.labels()
    );
}

#[test]
fn home_lists_the_systems_then_favourites_recents_and_settings() {
    let mut run = Run::new();
    run.step(&with_systems(), &[]);
    assert_eq!(run.screen(), "home");
    let rows: Vec<_> = run
        .frame
        .tree
        .rows()
        .filter(|r| r.widget == crate::WidgetKind::List)
        .map(|r| (r.label, r.value))
        .collect();
    assert_eq!(
        rows,
        [
            ("Nintendo Entertainment System", Some("312 games")),
            ("Super Nintendo", Some("10000 games")),
            ("Mega Drive", Some("1 game")),
            ("Favourites", None),
            ("Recent games", None),
            ("Settings", None),
        ]
    );
    assert!(
        run.frame
            .tree
            .rows()
            .filter(|r| r.widget == crate::WidgetKind::List)
            .all(|r| r.kind == Some(crate::RowKind::Page)),
        "every home row opens a page"
    );
    assert_eq!(run.focused(), Some("Nintendo Entertainment System"));
    assert!(run.intents().is_empty());
}

#[test]
fn home_with_no_systems_says_where_the_games_go() {
    let mut run = Run::new();
    run.step(&Snapshot::default(), &[Down, Up, Back, Menu]);
    assert_eq!(run.screen(), "home");
    assert_eq!(run.focused(), Some("Settings"));
    assert_eq!(
        run.frame.tree.focused().and_then(|r| r.kind),
        Some(crate::RowKind::Page),
        "the same row rule as the home with games"
    );
    let text = run.labels().join(" ");
    for folder in [
        "a folder for each system",
        "roms/snes",
        "roms/arcade",
        ".zip",
    ] {
        assert!(text.contains(folder), "{folder} is missing from {text:?}");
    }
    assert!(
        run.frame.tree.rows().all(|r| !r.clipped),
        "{:?}",
        run.labels()
    );

    // Settings and every panel are one press away on a new stick.
    let empty = Snapshot {
        settings: with_display().settings,
        ..Snapshot::default()
    };
    run.step(&empty, &[Accept]);
    assert_eq!(run.screen(), "settings");
    run.step(&empty, &[Accept]);
    assert_eq!(run.screen(), "display");
    run.step(&empty, &[Back, Back]);
    assert_eq!((run.screen(), run.focused()), ("home", Some("Settings")));
}

#[test]
fn a_system_opens_its_game_list_and_back_returns_home() {
    let mut run = Run::new();
    let snap = with_systems();
    run.step(&snap, &[Down, Accept]);
    assert_eq!(run.screen(), "games");
    assert_eq!(
        run.intents(),
        [Intent::LoadGames {
            source: SNES_LIST,
            first: 0,
            count: WINDOW_ROWS
        }]
    );
    run.step(&snap, &[Back]);
    assert_eq!(run.screen(), "home");
    assert_eq!(run.focused(), Some("Super Nintendo"));
    run.step(&snap, &[Back, Back]);
    assert_eq!(run.screen(), "home");
}

#[test]
fn favourites_and_recents_open_their_lists() {
    let mut run = Run::new();
    let snap = with_systems();
    run.step(&snap, &[Down, Down, Down, Accept]);
    assert_eq!(run.loads(), [(0, WINDOW_ROWS)]);
    assert!(matches!(
        run.intents()[0],
        Intent::LoadGames {
            source: GameSource::Favourites,
            ..
        }
    ));
    run.step(&snap, &[Back, Down, Accept]);
    assert!(matches!(
        run.intents()[0],
        Intent::LoadGames {
            source: GameSource::Recents,
            ..
        }
    ));
}

#[test]
fn the_game_list_asks_for_nothing_while_the_window_covers_the_need() {
    let (mut run, snap) = snes_list();
    assert!(run.loads().is_empty());
    assert_eq!(run.focused(), Some(super::scenes::title(0).as_str()));
    let visible = run
        .frame
        .tree
        .rows()
        .filter(|r| r.widget == crate::WidgetKind::List)
        .count();
    // The need is the visible rows plus the margin; the window of 128
    // rows covers it until the top row passes 128 - visible - margin.
    let quiet = WINDOW_ROWS - visible - PREFETCH_ROWS;
    for step in 0..quiet + visible - 1 {
        run.step(&snap, &[Down]);
        assert!(run.loads().is_empty(), "step {step}");
    }
    run.step(&snap, &[Down]);
    let top = quiet + 1;
    let first = top + visible / 2 - WINDOW_ROWS / 2;
    assert_eq!(run.loads(), [(first, WINDOW_ROWS)]);
}

#[test]
fn the_game_list_asks_once_per_frame_and_never_shows_a_blank_row() {
    let (mut run, mut snap) = snes_list();
    for _ in 0..200 {
        run.step(&snap, &[Right, Right, Down, Right]);
        let loads = run.loads();
        assert!(loads.len() <= 1, "{loads:?}");
        assert!(
            run.labels().iter().all(|l| *l != "..."),
            "a blank row at {:?}",
            run.focused()
        );
        if let Some(&(first, count)) = loads.first() {
            snap.games = window(SNES_LIST, first, LONG_LIST, count);
        }
    }
}

#[test]
fn the_end_of_a_long_list_asks_for_a_full_window() {
    let (mut run, snap) = snes_list();
    if let Some(super::router::Screen::Games(list)) = run.screens.top_mut() {
        list.select(LONG_LIST - 1, LONG_LIST);
    }
    run.step(&snap, &[]);
    assert_eq!(run.loads(), [(LONG_LIST - WINDOW_ROWS, WINDOW_ROWS)]);
    run.step(&snap, &[Down, Right]);
    assert_eq!(run.focused(), Some("..."));
}

#[test]
fn the_cursor_survives_a_window_of_a_different_list() {
    let (mut run, mut snap) = snes_list();
    run.step(&snap, &[Down, Down, Down]);
    snap.games = GameWindow::new(GameSource::Recents, 0, 0, Vec::new());
    run.step(&snap, &[Down]);
    assert_eq!(run.loads(), [(0, WINDOW_ROWS)]);
    snap.games = window(SNES_LIST, 0, LONG_LIST, WINDOW_ROWS);
    run.step(&snap, &[]);
    assert_eq!(run.focused(), Some(super::scenes::title(3).as_str()));
}

/// The first window of the Super Nintendo list after a scan: the games
/// with the ids of `ids`, in that order, with the fixture titles of the ids.
fn changed_list(ids: &[u64]) -> GameWindow {
    let rows = ids
        .iter()
        .map(|&id| {
            crate::snapshot::GameEntry::new(GameId(id), SNES, super::scenes::title(id as usize))
        })
        .collect();
    GameWindow::new(SNES_LIST, 0, ids.len(), rows)
}

#[test]
fn the_focus_follows_its_game_when_the_list_changes() {
    let (mut run, mut snap) = snes_list();
    run.step(&snap, &[Down, Down, Down]);
    let mut ids: Vec<u64> = (0..WINDOW_ROWS as u64).collect();
    ids.insert(1, 9_000);
    ids.insert(0, 9_001);
    snap.games = changed_list(&ids);
    run.step(&snap, &[]);
    assert_eq!(run.focused(), Some(super::scenes::title(3).as_str()));
    run.step(&snap, &[Accept]);
    assert_eq!(run.intents(), [Intent::Launch { game: GameId(3) }]);
    // The player moves on: the new row is the focus, and stays it.
    run.step(&snap, &[Up]);
    run.step(&snap, &[]);
    assert_eq!(run.focused(), Some(super::scenes::title(2).as_str()));
}

#[test]
fn a_gone_game_leaves_the_cursor_at_its_index() {
    let (mut run, mut snap) = snes_list();
    run.step(&snap, &[Down, Down, Down]);
    let ids: Vec<u64> = (0..WINDOW_ROWS as u64).filter(|i| *i != 3).collect();
    snap.games = changed_list(&ids);
    run.step(&snap, &[]);
    assert_eq!(run.focused(), Some(super::scenes::title(4).as_str()));
    run.step(&snap, &[Accept]);
    assert_eq!(run.intents(), [Intent::Launch { game: GameId(4) }]);
}

#[test]
fn accept_launches_and_menu_marks_a_favourite() {
    let (mut run, snap) = snes_list();
    run.step(&snap, &[Down, Accept]);
    assert_eq!(run.intents(), [Intent::Launch { game: GameId(1) }]);
    run.step(&snap, &[Menu, Left]);
    assert_eq!(run.intents(), [Intent::ToggleFavourite { game: GameId(1) }]);
}

#[test]
fn the_ui_hides_while_a_game_runs_and_returns_to_the_list() {
    let (mut run, mut snap) = snes_list();
    run.step(&snap, &[Down, Down, Accept]);
    snap.session = Some(SessionInfo::new(GameId(2), "Astro Saga"));
    run.step(&snap, &[]);
    assert_eq!(run.screen(), "game");
    assert!(!run.screens.shows_ui());
    assert!(run.frame.scene.commands().is_empty());
    assert!(run.intents().is_empty());
    run.step(&snap, &[Down, Accept, Back]);
    assert_eq!(run.screen(), "game");
    snap.session = None;
    run.step(&snap, &[]);
    assert!(run.screens.shows_ui());
    assert_eq!(run.screen(), "games");
    assert_eq!(run.focused(), Some(super::scenes::title(2).as_str()));
}

#[test]
fn a_list_with_one_game_and_an_empty_list() {
    let mut run = Run::new();
    let mut snap = with_systems();
    run.step(&snap, &[Down, Down, Accept]);
    snap.games = window(GameSource::System(MEGA_DRIVE), 0, 1, WINDOW_ROWS);
    run.step(&snap, &[Down, Down, Right, Up]);
    assert_eq!(run.focused(), Some(super::scenes::title(0).as_str()));
    assert!(run.loads().is_empty());

    snap.games = window(GameSource::System(MEGA_DRIVE), 0, 0, WINDOW_ROWS);
    run.step(&snap, &[Accept, Menu]);
    assert!(run.intents().is_empty());
    assert_eq!(run.focused(), None);
    assert!(run.labels().iter().any(|l| l.contains("no games")));
}

fn field<'a>(run: &'a Run, name: &str) -> Option<&'a str> {
    run.frame
        .tree
        .rows()
        .find(|r| r.label == name)
        .and_then(|r| r.value)
}

#[test]
fn the_display_panel_names_a_monitor_that_is_not_a_preset() {
    let mut run = Run::new();
    let mut snap = with_display();
    snap.active_profile = None;
    snap.display = Some(DisplayInfo::new("HDMI-A-1", "1920x1080p 60.00 Hz").monitor("NPT FHD 24"));
    run.step(&snap, &TO_DISPLAY);
    assert_eq!(field(&run, "Screen"), Some("NPT FHD 24"));
    snap.display = Some(DisplayInfo::new("VGA-1", "640x480 59.94 Hz"));
    run.step(&snap, &[]);
    assert_eq!(field(&run, "Screen"), Some("not set"));
}

#[test]
fn the_display_panel_asks_for_its_page_and_shows_the_mode() {
    let mut run = Run::new();
    let mut snap = with_display();
    let page = core::mem::take(&mut snap.settings);
    run.step(&snap, &TO_DISPLAY);
    assert_eq!(run.screen(), "display");
    assert_eq!(run.intents(), [Intent::LoadSettings { page: DISPLAY_PAGE }]);
    run.step(&snap, &[Down, Accept]);
    assert_eq!(run.intents(), [Intent::LoadSettings { page: DISPLAY_PAGE }]);
    snap.settings = page;
    run.step(&snap, &[]);
    assert!(run.intents().is_empty());
    assert_eq!(field(&run, "Video output"), Some("VGA-1"));
    assert_eq!(field(&run, "Mode"), Some("640x480 59.94 Hz"));
    assert_eq!(field(&run, "Screen"), Some("PC 31 kHz"));
    assert_eq!(run.focused(), Some("Video output"));
    run.step(&snap, &[Back]);
    assert_eq!(run.screen(), "settings");
    assert_eq!(run.focused(), Some("Display"));
    run.step(&snap, &[Back]);
    assert_eq!(run.screen(), "home");
    assert_eq!(run.focused(), Some("Settings"));
}

#[test]
fn the_display_panel_never_changes_a_choice_in_place() {
    let mut run = Run::new();
    let snap = with_display();
    run.step(&snap, &TO_DISPLAY);
    run.step(&snap, &[Down, Down]);
    assert_eq!(run.focused(), Some("Picture style"));
    for action in [Left, Right, Left, Right] {
        run.step(&snap, &[action]);
        assert!(run.intents().is_empty(), "{action:?}");
        assert_eq!(run.screen(), "display");
    }
}

#[test]
fn a_picture_style_applies_only_from_its_option_list() {
    let mut run = Run::new();
    let snap = with_display();
    run.step(&snap, &TO_DISPLAY);
    run.step(&snap, &[Down, Down, Accept]);
    assert_eq!(run.screen(), "options");
    assert_eq!(run.focused(), Some("Auto"));
    assert_eq!(field(&run, "In use"), Some("Auto"));
    let rows: Vec<_> = run
        .frame
        .tree
        .rows()
        .filter(|r| r.widget == crate::WidgetKind::List)
        .map(|r| (r.label, r.value))
        .collect();
    // Settings > Display writes for every game: no rate detail, the tag
    // of an option that some games do not get.
    let tag = Some("Not all games");
    assert_eq!(
        rows,
        [
            ("Auto", None),
            ("Sharp lines", None),
            ("Game speed", None),
            ("Fit", None),
            ("Native", None),
            ("2x", tag),
            ("3x", tag),
            ("4x", Some("Not available")),
        ]
    );

    run.step(&snap, &[Down; 7]);
    run.step(&snap, &[Accept]);
    assert_eq!(run.screen(), "options");
    assert!(run.intents().is_empty());
    assert!(
        run.labels()
            .join(" ")
            .contains("Not available. Not possible with this screen and video output."),
        "{:?}",
        run.labels()
    );

    run.step(&snap, &[Up, Accept]);
    assert_eq!(
        run.intents(),
        [Intent::SetValue {
            key: STYLE,
            level: Level::Global,
            value: Value::Choice(6)
        }]
    );
    assert_eq!(run.screen(), "display");
}

#[test]
fn the_help_line_shows_the_help_of_the_focused_option_or_its_detail() {
    let mut run = Run::new();
    let mut snap = with_display();
    for row in &mut snap.settings.rows {
        if let SettingValue::Choice { options, .. } = &mut row.value
            && row.key == STYLE
        {
            options[0] = ChoiceOption::new("Auto")
                .with_detail("31.5 kHz  59.94 Hz")
                .with_help("Exact lines first.");
            options[1] = ChoiceOption::new("Sharp lines").with_detail("31.41 kHz  59.72 Hz");
        }
    }
    run.step(&snap, &TO_DISPLAY);
    run.step(&snap, &[Down, Down, Accept]);
    assert_eq!(run.focused(), Some("Auto"));
    let labels = run.labels();
    assert!(labels.contains(&"Exact lines first."), "{labels:?}");
    let auto = run
        .frame
        .tree
        .rows()
        .find(|r| r.widget == crate::WidgetKind::List && r.label == "Auto")
        .map(|r| r.value);
    assert_eq!(
        auto,
        Some(Some("31.5 kHz  59.94 Hz")),
        "the row keeps the detail"
    );
    // An option with no help: the help line shows its detail.
    run.step(&snap, &[Down]);
    assert_eq!(run.focused(), Some("Sharp lines"));
    assert!(!run.labels().contains(&"Exact lines first."));
    assert!(run.labels().join(" ").contains("31.41 kHz  59.72 Hz"));
}

#[test]
fn the_option_in_use_or_back_closes_the_list_with_no_change() {
    let mut run = Run::new();
    let snap = with_display();
    run.step(&snap, &TO_DISPLAY);
    run.step(&snap, &[Down, Down, Accept]);
    run.step(&snap, &[Accept]);
    assert!(run.intents().is_empty());
    assert_eq!(run.screen(), "display");
    run.step(&snap, &[Accept, Down, Down, Back]);
    assert!(run.intents().is_empty());
    assert_eq!(run.screen(), "display");
}

#[test]
fn the_option_list_waits_for_its_page() {
    let mut run = Run::new();
    let mut snap = with_display();
    run.step(&snap, &TO_DISPLAY);
    run.step(&snap, &[Down, Down, Accept]);
    snap.settings = SettingsPage::default();
    run.step(&snap, &[Down, Accept]);
    assert_eq!(run.intents(), [Intent::LoadSettings { page: DISPLAY_PAGE }]);
    assert_eq!(run.screen(), "options");
    snap = with_display();
    run.step(&snap, &[]);
    assert!(run.intents().is_empty());
    assert_eq!(run.focused(), Some("Auto"));
}

const SECOND_NS: u64 = 1_000_000_000;

/// A run on the display panel with a confirmation of `remaining_ns`.
fn confirming(remaining_ns: u64) -> (Run, Snapshot) {
    let mut run = Run::new();
    let mut snap = with_display();
    run.step(&snap, &TO_DISPLAY);
    snap.confirm = Some(PendingConfirm::new(
        ConfirmId(1),
        "640x480 at 59.94 Hz",
        remaining_ns,
    ));
    run.step(&snap, &[]);
    (run, snap)
}

fn message(run: &Run) -> &str {
    run.frame
        .tree
        .rows()
        .find(|r| r.widget == crate::WidgetKind::Dialog)
        .map_or("", |r| r.label)
}

#[test]
fn a_blind_press_reverts_the_signal_change() {
    let (mut run, snap) = confirming(10 * SECOND_NS);
    assert_eq!(run.screen(), "confirm");
    assert_eq!(run.focused(), Some("Revert"));
    run.step(&snap, &[Accept]);
    assert_eq!(run.intents(), [Intent::RevertMode]);

    let (mut run, snap) = confirming(10 * SECOND_NS);
    run.step(&snap, &[Back]);
    assert_eq!(run.intents(), [Intent::RevertMode]);

    let (mut run, snap) = confirming(10 * SECOND_NS);
    for action in [Up, Down, Menu, Left] {
        run.step(&snap, &[action]);
        assert!(run.intents().is_empty(), "{action:?}");
    }
    assert_eq!(run.focused(), Some("Revert"));
}

#[test]
fn keep_needs_a_move_to_keep_then_accept() {
    let (mut run, snap) = confirming(10 * SECOND_NS);
    run.step(&snap, &[Right]);
    assert!(run.intents().is_empty());
    assert_eq!(run.focused(), Some("Keep"));
    run.step(&snap, &[Accept]);
    assert_eq!(run.intents(), [Intent::KeepMode]);
    assert!(message(&run).contains("One moment."));
}

#[test]
fn one_answer_per_frame_and_the_dialog_takes_input_again_while_it_stays() {
    let (mut run, snap) = confirming(10 * SECOND_NS);
    run.step(&snap, &[Right, Accept, Back, Left, Accept]);
    assert_eq!(run.intents(), [Intent::KeepMode]);
    assert!(message(&run).contains("One moment."));

    // The app refused the keep: the same confirmation is still in the
    // snapshot, so the player can keep again.
    run.step(&snap, &[]);
    assert!(message(&run).contains("returns in 10 s."));
    assert_eq!(run.focused(), Some("Keep"));
    run.step(&snap, &[Accept]);
    assert_eq!(run.intents(), [Intent::KeepMode]);
    run.step(&snap, &[Left, Accept]);
    assert_eq!(run.intents(), [Intent::RevertMode]);
}

#[test]
fn a_fresh_right_then_accept_keeps() {
    let (mut run, snap) = confirming(10 * SECOND_NS);
    run.step(&snap, &[Right]);
    assert_eq!(run.focused(), Some("Keep"), "a fresh press moves at once");
    run.step(&snap, &[Accept]);
    assert_eq!(run.intents(), [Intent::KeepMode]);

    let (mut run, snap) = confirming(10 * SECOND_NS);
    run.step(&snap, &[Right, Accept]);
    assert_eq!(run.intents(), [Intent::KeepMode], "in one frame too");
}

#[test]
fn with_no_time_left_only_revert_shows() {
    let (mut run, snap) = confirming(0);
    let buttons: Vec<&str> = run
        .frame
        .tree
        .rows()
        .filter(|r| r.widget == crate::WidgetKind::Button)
        .map(|r| r.label)
        .collect();
    assert_eq!(buttons, ["Revert"]);
    assert_eq!(hints(&run), ["Accept: revert"]);
    run.step(&snap, &[Right, Accept]);
    assert_eq!(run.intents(), [Intent::RevertMode], "no keep at 0 s");
}

#[test]
fn keep_turns_into_revert_when_the_time_runs_out() {
    let (mut run, mut snap) = confirming(SECOND_NS);
    run.step(&snap, &[Right]);
    assert_eq!(run.focused(), Some("Keep"));
    snap.confirm = Some(PendingConfirm::new(ConfirmId(1), "640x480 at 59.94 Hz", 0));
    run.step(&snap, &[]);
    assert_eq!(run.focused(), Some("Revert"));
    run.step(&snap, &[Accept]);
    assert_eq!(run.intents(), [Intent::RevertMode]);
}

#[test]
fn every_new_confirmation_starts_on_revert() {
    let (mut run, mut snap) = confirming(10 * SECOND_NS);
    run.step(&snap, &[Right]);
    snap.confirm = None;
    run.step(&snap, &[]);
    assert_eq!(run.screen(), "display");
    snap.confirm = Some(PendingConfirm::new(
        ConfirmId(1),
        "640x480 at 59.94 Hz",
        9 * SECOND_NS,
    ));
    run.step(&snap, &[Accept]);
    assert_eq!(run.intents(), [Intent::RevertMode]);
}

#[test]
fn a_confirmation_that_replaces_another_at_once_starts_again() {
    let (mut run, mut snap) = confirming(4 * SECOND_NS);
    run.step(&snap, &[Right]);
    assert_eq!(run.focused(), Some("Keep"));
    snap.confirm = Some(PendingConfirm::new(
        ConfirmId(2),
        "320x240 at 60 Hz",
        2 * SECOND_NS,
    ));
    run.step(&snap, &[]);
    assert_eq!(run.focused(), Some("Revert"));

    run.step(&snap, &[Back]);
    assert_eq!(run.intents(), [Intent::RevertMode]);
    snap.confirm = Some(PendingConfirm::new(
        ConfirmId(3),
        "288 lines at 50 Hz",
        10 * SECOND_NS,
    ));
    run.step(&snap, &[Accept]);
    assert_eq!(
        run.intents(),
        [Intent::RevertMode],
        "the new one takes an answer"
    );
}

#[test]
fn more_time_left_with_the_same_id_is_the_same_confirmation() {
    let (mut run, mut snap) = confirming(4 * SECOND_NS);
    run.step(&snap, &[Right]);
    snap.confirm = Some(PendingConfirm::new(
        ConfirmId(1),
        "640x480 at 59.94 Hz",
        9 * SECOND_NS,
    ));
    run.step(&snap, &[]);
    assert_eq!(run.focused(), Some("Keep"));
}

#[test]
fn the_countdown_comes_from_the_snapshot() {
    for (remaining_ns, text) in [
        (10 * SECOND_NS, "returns in 10 s."),
        (2_400_000_000, "returns in 3 s."),
        (1, "returns in 1 s."),
        (0, "comes back now."),
    ] {
        let (run, _) = confirming(remaining_ns);
        assert!(
            message(&run).contains(text),
            "{remaining_ns}: {:?}",
            message(&run)
        );
        assert!(message(&run).starts_with("640x480 at 59.94 Hz"));
    }
}

#[test]
fn a_confirmation_shows_over_a_running_game() {
    let (mut run, mut snap) = snes_list();
    snap.session = Some(SessionInfo::new(GameId(0), "Astro Quest"));
    run.step(&snap, &[]);
    assert!(!run.screens.shows_ui());
    snap.confirm = Some(PendingConfirm::new(
        ConfirmId(7),
        "288 lines at 50 Hz",
        10 * SECOND_NS,
    ));
    run.step(&snap, &[]);
    assert!(run.screens.shows_ui());
    assert_eq!(run.screen(), "confirm");
    run.step(&snap, &[Accept]);
    assert_eq!(run.intents(), [Intent::RevertMode]);
    snap.confirm = None;
    run.step(&snap, &[]);
    assert!(!run.screens.shows_ui());
}

fn notice(id: u32, text: &str) -> Notice {
    Notice::new(NoticeId(id), text, NoticeKind::Error)
}

#[test]
fn notices_show_one_at_a_time_until_dismissed() {
    let (mut run, mut snap) = snes_list();
    snap.notices = vec![notice(4, "First"), notice(9, "Second")];
    run.step(&snap, &[]);
    assert_eq!(run.screen(), "notice");
    assert_eq!(message(&run), "First");
    run.step(&snap, &[Down, Right, Menu]);
    assert!(
        run.intents()
            .iter()
            .all(|i| matches!(i, Intent::LoadGames { .. }))
    );
    assert_eq!(message(&run), "First");
    run.step(&snap, &[Accept]);
    assert_eq!(run.intents(), [Intent::DismissNotice(NoticeId(4))]);
    assert_eq!(message(&run), "Second");
    run.step(&snap, &[Back]);
    assert_eq!(run.intents(), [Intent::DismissNotice(NoticeId(9))]);
    assert_eq!(run.screen(), "games");
    snap.notices.clear();
    run.step(&snap, &[]);
    assert_eq!(run.screen(), "games");
    snap.notices = vec![notice(4, "First again")];
    run.step(&snap, &[]);
    assert_eq!(message(&run), "First again");
}

#[test]
fn a_notice_with_a_choice_starts_on_cancel() {
    let (mut run, mut snap) = snes_list();
    let choice = |id| notice(id, "Start anyway?").with_choice("Start");
    snap.notices = vec![choice(1), choice(2), choice(3)];
    run.step(&snap, &[]);
    assert_eq!(run.screen(), "notice");
    run.step(&snap, &[Accept]);
    assert_eq!(run.intents(), [Intent::DismissNotice(NoticeId(1))]);
    run.step(&snap, &[Right, Accept]);
    assert_eq!(run.intents(), [Intent::AcceptNotice(NoticeId(2))]);
    // The next notice starts on Cancel again, also in the same frame, and
    // Back does nothing in a notice with a choice.
    run.step(&snap, &[Right, Left, Back]);
    assert_eq!(run.intents(), []);
    assert_eq!(run.focused(), Some("Cancel"));
    run.step(&snap, &[Accept]);
    assert_eq!(run.intents(), [Intent::DismissNotice(NoticeId(3))]);
    assert_eq!(run.screen(), "games");

    snap.notices = vec![choice(4), choice(5)];
    run.step(&snap, &[Right, Accept, Accept]);
    assert_eq!(
        run.intents(),
        [
            Intent::AcceptNotice(NoticeId(4)),
            Intent::DismissNotice(NoticeId(5))
        ]
    );
}

#[test]
fn notices_wait_while_a_game_runs_and_yield_to_a_confirmation() {
    let (mut run, mut snap) = snes_list();
    snap.session = Some(SessionInfo::new(GameId(0), "Astro Quest"));
    snap.notices = vec![notice(1, "Forced to 60 Hz")];
    run.step(&snap, &[Accept]);
    assert_eq!(run.screen(), "game");
    assert!(run.intents().is_empty());
    snap.confirm = Some(PendingConfirm::new(
        ConfirmId(7),
        "288 lines at 50 Hz",
        SECOND_NS,
    ));
    run.step(&snap, &[]);
    assert_eq!(run.screen(), "confirm");
    snap.session = None;
    snap.confirm = None;
    run.step(&snap, &[]);
    assert_eq!(run.screen(), "notice");
}

#[test]
fn the_title_bar_of_a_notice_has_the_colour_of_its_kind() {
    let theme = Theme::default();
    let kinds = [
        (NoticeKind::Info, "Note", theme.colors.accent),
        (NoticeKind::Warning, "Warning", theme.colors.warning),
        (NoticeKind::Error, "Error", theme.colors.error),
    ];
    for (kind, title, colour) in kinds {
        let (mut run, mut snap) = snes_list();
        snap.notices = vec![Notice::new(NoticeId(1), "Text", kind)];
        run.step(&snap, &[]);
        let bar = run
            .frame
            .tree
            .rows()
            .find(|r| r.label == title)
            .map(|r| r.rect)
            .expect("title row");
        let fill = run.frame.scene.commands().iter().find_map(|c| match *c {
            crate::DrawCommand::Rect { rect, color } if rect == bar => Some(color),
            _ => None,
        });
        assert_eq!(fill, Some(colour), "{title}");
    }
}

/// A run with the quick menu open over a running game.
fn quick_menu() -> (Run, Snapshot) {
    let mut run = Run::new();
    let snap = in_game();
    run.step(&snap, &[]);
    run.step(&snap, &[Menu]);
    (run, snap)
}

/// A run on the video page of the quick menu of a game with `status`: the
/// run, the snapshot with the first page of the quick menu, and the
/// snapshot with the video page.
fn video_menu(status: Option<VideoStatus>) -> (Run, Snapshot, Snapshot) {
    video_menu_in(Run::new(), status)
}

/// The video page of the quick menu in `run`.
fn video_menu_in(mut run: Run, status: Option<VideoStatus>) -> (Run, Snapshot, Snapshot) {
    let mut first = in_game();
    first.video = status;
    run.step(&first, &[]);
    run.step(&first, &TO_VIDEO);
    assert_eq!(run.intents(), [Intent::LoadSettings { page: VIDEO_PAGE }]);
    let mut video = first.clone();
    video.settings = video_page();
    run.step(&video, &[]);
    assert_eq!(run.screen(), "quick-menu/video");
    (run, first, video)
}

/// The path from the top of the video page to the refresh rate "60 Hz".
const TO_FORCE_60: [UiAction; 6] = [Down, Accept, Down, Down, Down, Accept];

/// Changes the refresh rate to "60 Hz" on the video page, the app
/// applies it, and the player goes back to the first page of the quick
/// menu. Returns the snapshot of the first page.
fn force_60_and_back() -> (Run, Snapshot) {
    let (mut run, first, video) = video_menu(None);
    run.step(&video, &TO_FORCE_60);
    assert_eq!(run.intents(), [force_60(Level::Game)]);
    run.step(&with_force_60(&video), &[Back]);
    assert_eq!(run.screen(), "quick-menu");
    run.step(&first, &[]);
    assert_eq!(
        run.focused(),
        Some("Picture"),
        "the row the player came from"
    );
    (run, first)
}

fn force_60(level: Level) -> Intent {
    Intent::SetValue {
        key: REFRESH,
        level,
        value: Value::Choice(3),
    }
}

#[test]
fn menu_opens_the_quick_menu_over_the_game_and_back_resumes() {
    let mut run = Run::new();
    let mut snap = in_game();
    snap.settings = SettingsPage::default();
    run.step(&snap, &[Up, Accept, Back]);
    assert!(!run.screens.shows_ui());
    run.step(&snap, &[Menu]);
    assert!(run.screens.shows_ui());
    assert_eq!(run.screen(), "quick-menu");
    assert_eq!(
        run.intents(),
        [Intent::LoadSettings {
            page: QUICK_MENU_PAGE
        }]
    );
    snap = in_game();
    run.step(&snap, &[]);
    assert_eq!(run.focused(), Some("Resume"));
    run.step(&snap, &[Back]);
    assert_eq!(run.intents(), [Intent::Resume]);
    assert!(!run.screens.shows_ui());
    run.step(&snap, &[Menu, Accept]);
    assert_eq!(run.intents(), [Intent::Resume]);
    assert_eq!(run.screen(), "game");
}

#[test]
fn quit_stops_the_game_and_the_list_comes_back() {
    let (mut run, mut snap) = quick_menu();
    run.step(&snap, &[Up, Down]);
    assert_eq!(run.focused(), Some("Quit game"));
    run.step(&snap, &[Accept]);
    assert_eq!(run.intents(), [Intent::QuitGame]);
    run.step(&snap, &[Accept, Back]);
    assert!(run.intents().is_empty());
    assert_eq!(run.screen(), "quick-menu");
    snap.session = None;
    run.step(&snap, &[]);
    assert_eq!(run.screen(), "home");
}

#[test]
fn a_change_in_the_quick_menu_is_written_for_the_game() {
    let (mut run, _, video) = video_menu(None);
    run.step(&video, &TO_FORCE_60);
    assert_eq!(run.intents(), [force_60(Level::Game)]);
    assert_eq!(run.screen(), "quick-menu/video");
    assert_eq!(
        run.focused(),
        Some("Refresh rate"),
        "the row the player came from"
    );
}

/// `snap` after the app applied the refresh rate "60 Hz" at the game level.
fn with_force_60(snap: &Snapshot) -> Snapshot {
    let mut applied = snap.clone();
    if let Some(row) = applied.settings.rows.iter_mut().find(|r| r.key == REFRESH) {
        row.source = Level::Game;
        if let SettingValue::Choice { index, .. } = &mut row.value {
            *index = 3;
        }
    }
    applied
}

#[test]
fn a_change_that_the_app_took_back_is_not_kept() {
    let (mut run, first, video) = video_menu(None);
    run.step(&video, &TO_FORCE_60);
    assert_eq!(run.intents(), [force_60(Level::Game)]);
    // The guard reverted the change: the video page holds the old value
    // when the player leaves it.
    run.step(&video, &[Back]);
    run.step(&first, &[Back]);
    assert_eq!(run.intents(), [Intent::Resume], "nothing is left to keep");

    // The first page does not hold the row, so a kept change stays noted.
    let (mut run, first) = force_60_and_back();
    run.step(&first, &[Back]);
    assert_eq!(run.screen(), "quick-menu/keep");
}

/// The keep buttons hold their labels whole in both forms: `Run::step`
/// fails on a cut text.
#[test]
fn the_keep_buttons_fit_in_landscape_and_in_portrait() {
    use crate::metrics::Form;
    for form in [Form::Landscape, Form::Portrait] {
        let (mut run, snap) = force_60_and_back();
        run.screens.set_form(form);
        run.step(&snap, &[]);
        run.step(&snap, &[Back]);
        assert_eq!(run.screen(), "quick-menu/keep", "{form:?}");
        let buttons: Vec<(&str, bool)> = run
            .frame
            .tree
            .rows()
            .filter(|r| r.widget == crate::WidgetKind::Button)
            .map(|r| (r.label, r.clipped))
            .collect();
        assert_eq!(
            buttons,
            [
                ("This game", false),
                ("System", false),
                ("All games", false)
            ],
            "{form:?}"
        );
    }
}

#[test]
fn leaving_after_a_change_asks_where_to_keep_it() {
    for (presses, level) in [
        (&[Accept][..], Level::Game),
        (&[Right, Accept][..], Level::System),
        (&[Right, Right, Accept][..], Level::Global),
    ] {
        let (mut run, snap) = force_60_and_back();
        run.step(&snap, &[Back]);
        assert_eq!(run.screen(), "quick-menu/keep");
        assert_eq!(run.focused(), Some("This game"));
        assert!(run.intents().is_empty());
        run.step(&snap, presses);
        let mut expected = Vec::new();
        if level != Level::Game {
            expected.push(force_60(level));
            expected.push(Intent::ResetValue {
                key: REFRESH,
                level: Level::Game,
            });
        }
        expected.push(Intent::Resume);
        assert_eq!(run.intents(), expected, "{level:?}");
        assert!(!run.screens.shows_ui());
        run.step(&snap, &[Menu, Back]);
        assert_eq!(run.intents(), [Intent::Resume], "nothing is left to keep");
    }
}

/// A level whose answers the app still makes takes no choice: its button
/// shows "..." in the tree and Accept on it does nothing. Once the answers
/// are there, the same press keeps the change there.
#[test]
fn a_waiting_level_of_the_keep_prompt_takes_no_choice() {
    let (mut run, mut snap) = force_60_and_back();
    if let Some(session) = &mut snap.session {
        session.keep_waits.global = true;
    }
    run.step(&snap, &[Back]);
    assert_eq!(run.screen(), "quick-menu/keep");
    let value = |run: &Run, label: &str| {
        run.frame
            .tree
            .rows()
            .find(|r| r.label == label)
            .and_then(|r| r.value)
            .map(str::to_owned)
    };
    assert_eq!(value(&run, "All games").as_deref(), Some("..."));
    assert_eq!(value(&run, "System"), None, "System does not wait");
    run.step(&snap, &[Right, Right, Accept]);
    assert!(run.intents().is_empty(), "no choice while it waits");
    assert_eq!(run.screen(), "quick-menu/keep");
    if let Some(session) = &mut snap.session {
        session.keep_waits.global = false;
    }
    run.step(&snap, &[Accept]);
    assert_eq!(
        run.intents(),
        [
            force_60(Level::Global),
            Intent::ResetValue {
                key: REFRESH,
                level: Level::Game,
            },
            Intent::Resume
        ]
    );
}

#[test]
fn back_in_the_keep_prompt_does_nothing() {
    let (mut run, snap) = force_60_and_back();
    run.step(&snap, &[Back, Back, Back]);
    assert!(run.intents().is_empty());
    assert_eq!(run.screen(), "quick-menu/keep");
    assert_eq!(run.focused(), Some("This game"));
    run.step(&snap, &[Right, Back]);
    assert!(run.intents().is_empty());
    assert_eq!(run.focused(), Some("System"), "back keeps the focus");
    run.step(&snap, &[Left, Accept]);
    assert_eq!(run.intents(), [Intent::Resume]);
}

#[test]
fn a_reset_leaves_nothing_to_keep() {
    let (mut run, first, snap) = video_menu(None);
    run.step(&snap, &TO_FORCE_60);
    let mut reset = snap.clone();
    if let Some(row) = reset.settings.rows.iter_mut().find(|r| r.key == REFRESH) {
        row.source = Level::Game;
    }
    run.step(&reset, &[Menu]);
    assert_eq!(
        run.intents(),
        [Intent::ResetValue {
            key: REFRESH,
            level: Level::Game
        }]
    );
    run.step(&snap, &[Back]);
    run.step(&first, &[Back]);
    assert_eq!(run.intents(), [Intent::Resume]);
}

#[test]
fn the_display_panel_opens_from_the_quick_menu_and_returns_to_it() {
    let (mut run, mut snap) = quick_menu();
    run.step(&snap, &[Down, Down, Down, Down, Down, Accept]);
    assert_eq!(run.screen(), "settings");
    assert!(run.intents().is_empty(), "the UI shows the Settings page");
    run.step(&snap, &[Accept]);
    assert_eq!(run.screen(), "display");
    assert_eq!(run.intents(), [Intent::LoadSettings { page: DISPLAY_PAGE }]);
    snap.settings = with_display().settings;
    run.step(&snap, &[Down, Right]);
    assert!(
        run.intents().is_empty(),
        "a choice of the display panel never changes in place"
    );
    run.step(&snap, &[Back]);
    assert_eq!(run.screen(), "settings");
    assert_eq!(run.focused(), Some("Display"));
    run.step(&snap, &[Back]);
    assert_eq!(run.screen(), "quick-menu");
    assert_eq!(
        run.intents(),
        [Intent::LoadSettings {
            page: QUICK_MENU_PAGE
        }]
    );
    assert!(run.screens.shows_ui());
}

#[test]
fn the_head_line_of_a_page_takes_no_focus() {
    let (mut run, mut snap) = quick_menu();
    run.step(&snap, &[Down, Down, Down, Accept]);
    let rows = vec![
        MenuItem::new(SettingKey(1), "First", SettingValue::Toggle(false)),
        MenuItem::new(SettingKey(2), "Second", SettingValue::Toggle(false)),
    ];
    snap.settings = SettingsPage::new(super::scenes::CONTROLS_PAGE, "Controls", rows)
        .with_head("Player 1", "USB Encoder");
    run.step(&snap, &[]);
    assert_eq!(run.focused(), Some("First"));
    let head = run.frame.tree.rows().find(|r| r.label == "Player 1");
    assert_eq!(head.and_then(|r| r.value), Some("USB Encoder"));
    run.step(&snap, &[Down]);
    assert_eq!(run.focused(), Some("Second"));
    run.step(&snap, &[Up, Up]);
    assert_eq!(run.focused(), Some("First"));
}

const LAYOUT: SettingKey = SettingKey(0x0007_0000);
const SWITCH: SettingKey = SettingKey(0x0007_0001);

/// The quick menu on a page with the row of a layout, which has no global
/// level, and a switch that has every level.
fn layout_page() -> (Run, Snapshot, Snapshot) {
    let (mut run, first) = quick_menu();
    run.step(&first, &[Down, Down, Down, Accept]);
    let options = ["Row", "Box", "None"].map(ChoiceOption::new).to_vec();
    let mut layout = MenuItem::new(LAYOUT, "Layout", SettingValue::Choice { index: 0, options });
    layout.scopes = Scopes {
        global: false,
        ..Scopes::ALL
    };
    layout.keep_widest = true;
    let mut switch = MenuItem::new(SWITCH, "Switch", SettingValue::Toggle(false));
    switch.scopes = Scopes::ALL;
    let mut snap = first.clone();
    let rows = vec![layout, switch];
    snap.settings = SettingsPage::new(super::scenes::CONTROLS_PAGE, "Controls", rows);
    run.step(&snap, &[]);
    assert_eq!(run.focused(), Some("Layout"));
    (run, first, snap)
}

#[test]
fn a_stored_value_that_is_not_in_use_can_go_or_be_replaced() {
    let reset = Intent::ResetValue {
        key: LAYOUT,
        level: Level::Game,
    };
    let (mut run, _, mut snap) = layout_page();
    run.step(&snap, &[Menu]);
    assert_eq!(run.intents(), [], "nothing is stored");
    snap.settings.rows[0].waiting = Some(Level::System);
    run.step(&snap, &[Menu]);
    assert_eq!(run.intents(), [], "the game level stores nothing");
    snap.settings.rows[0].waiting = Some(Level::Game);
    run.step(&snap, &[Menu]);
    assert_eq!(run.intents(), [reset]);

    run.step(&snap, &[Accept, Accept]);
    let pick = Intent::SetValue {
        key: LAYOUT,
        level: Level::Game,
        value: Value::Choice(0),
    };
    assert_eq!(run.intents(), [pick], "the option in use replaces it");
    snap.settings.rows[0].waiting = None;
    run.step(&snap, &[Accept, Accept]);
    assert_eq!(run.intents(), [], "the option in use is stored");
}

#[test]
fn all_games_keeps_a_layout_at_its_widest_level_and_the_rest_at_every_game() {
    let (mut run, first, mut snap) = layout_page();
    run.step(&snap, &[Accept, Down, Accept]);
    if let SettingValue::Choice { index, .. } = &mut snap.settings.rows[0].value {
        *index = 1;
    }
    snap.settings.rows[0].source = Level::Game;
    run.step(&snap, &[Down, Accept]);
    snap.settings.rows[1].value = SettingValue::Toggle(true);
    snap.settings.rows[1].source = Level::Game;
    run.step(&snap, &[Back]);
    run.step(&first, &[Back]);
    assert_eq!(run.screen(), "quick-menu/keep");
    run.step(&first, &[Right, Right, Accept]);
    let kept = |key, level, value| {
        let reset = Intent::ResetValue {
            key,
            level: Level::Game,
        };
        [Intent::SetValue { key, level, value }, reset]
    };
    let mut expected = kept(LAYOUT, Level::System, Value::Choice(1)).to_vec();
    expected.extend(kept(SWITCH, Level::Global, Value::Toggle(true)));
    expected.push(Intent::Resume);
    assert_eq!(run.intents(), expected);
}

#[test]
fn a_button_of_a_stick_or_a_six_button_pad_has_room_for_three_characters() {
    use crate::snapshot::{DrawKind, LayoutPicture, PAD_LETTERS, PadDrawing, PadNames};
    for kind in [DrawKind::Stick8, DrawKind::Stick6, DrawKind::Pad6] {
        let (mut run, _, mut snap) = layout_page();
        let mut names = PadNames::default();
        for letter in PAD_LETTERS {
            names.set(letter, "WWW");
        }
        let picture = LayoutPicture::new("Player 1: Pad", PadDrawing::new(kind), names);
        let options = vec![ChoiceOption::new("Row").with_layout(picture)];
        snap.settings.rows[0].value = SettingValue::Choice { index: 0, options };
        run.step(&snap, &[Accept]);
        assert_eq!(run.screen(), "options", "{kind:?}");
    }
}

#[test]
fn the_grid_pattern_opens_from_the_display_panel_and_the_quick_menu() {
    let mut run = Run::new();
    let snap = with_display();
    run.step(&snap, &TO_DISPLAY);
    run.step(&snap, &[Up, Accept]);
    assert_eq!(run.screen(), "options", "the list stops at its first row");
    run.step(&snap, &[Back, Down, Down, Down, Down, Down, Accept]);
    assert_eq!(run.screen(), "pattern/grid");
    assert!(run.intents().is_empty());
    run.step(&snap, &[Up, Left, Menu]);
    assert_eq!(run.screen(), "pattern/grid");
    run.step(&snap, &[Back]);
    assert_eq!(run.screen(), "display");

    let (mut run, mut snap) = quick_menu();
    if let Some(row) = snap
        .settings
        .rows
        .iter_mut()
        .find(|r| r.key == SETTINGS_ROW)
    {
        row.value = crate::snapshot::SettingValue::Page(super::GRID_PAGE);
    }
    run.step(&snap, &[Down, Down, Down, Down, Down, Accept]);
    assert_eq!(run.screen(), "pattern/grid");
    assert!(run.screens.shows_ui());
    run.step(&snap, &[Accept]);
    assert_eq!(run.screen(), "quick-menu");
}

/// The memory that one frame holds: scene, tree and intents.
fn capacities(frame: &UiFrame) -> ((usize, usize), (usize, usize), usize) {
    (
        frame.scene.capacity(),
        frame.tree.capacity(),
        frame.intents.capacity(),
    )
}

#[test]
fn a_static_screen_allocates_nothing_after_its_first_frame() {
    let quick = in_game();
    let mut confirm = with_display();
    confirm.confirm = Some(PendingConfirm::new(
        ConfirmId(1),
        "640x480 at 59.94 Hz",
        5 * SECOND_NS,
    ));
    let mut noticed = with_systems();
    noticed.notices = vec![notice(1, "The scan found 12 new games.")];
    let (_, games) = snes_list();
    let video = in_game_with(long_status());
    let cases: [(&Snapshot, &[UiAction], &str); 12] = [
        (&with_systems(), &[], "home"),
        (&Snapshot::default(), &[], "home"),
        (&games, &[Down, Accept], "games"),
        (&with_display(), &TO_DISPLAY, "display"),
        (&confirm, &TO_DISPLAY, "confirm"),
        (&noticed, &[], "notice"),
        (&quick, &[Menu], "quick-menu"),
        (
            &quick,
            &[Menu, Down, Down, Down, Down, Down, Accept],
            "settings",
        ),
        (&video, &TO_VIDEO, "quick-menu/video"),
        (
            &video,
            &[Menu, Down, Down, Down, Down, Down, Accept, Down],
            "settings",
        ),
        (&video, &TO_GAME_DISPLAY, "display"),
        (
            &with_display(),
            &[
                Down, Down, Down, Down, Down, Accept, Accept, Down, Down, Down, Down, Accept,
            ],
            "pattern/grid",
        ),
    ];
    for (snap, path, screen) in cases {
        let mut run = Run::new();
        run.step(snap, &[]);
        run.step(snap, path);
        run.step(snap, &[]);
        assert_eq!(run.screen(), screen);
        let before = capacities(&run.frame);
        let stack = run.screens.stack_capacity();
        for _ in 0..10 {
            run.step(snap, &[]);
        }
        assert_eq!(capacities(&run.frame), before, "{screen}");
        assert_eq!(run.screens.stack_capacity(), stack, "{screen}");
    }

    // A page of the quick menu with its rows, and the options of one row.
    for path in [&[][..], &[Down, Accept]] {
        let (mut run, _, snap) = video_menu(Some(long_status()));
        run.step(&snap, path);
        run.step(&snap, &[]);
        let before = capacities(&run.frame);
        for _ in 0..10 {
            run.step(&snap, &[]);
        }
        assert_eq!(capacities(&run.frame), before, "{}", run.screen());
    }
}

mod fuzz {
    use super::*;
    use crate::screens::{GRID_PAGE, QUIT_GAME, RESUME};
    use crate::snapshot::{
        ActionId, ChoiceOption, DisplayInfo, GameEntry, MenuItem, PageId, ProfileEntry, ProfileId,
        Scopes, SettingKey, SettingValue, SystemEntry, SystemId, VideoStatus,
    };
    use crate::theme::SAFE_AREA;
    use crate::{CpuCanvas, WidgetKind};

    const SEED: u64 = 0x5EED_0020_5C2E_E115;
    const RUNS: usize = 40;
    const FRAMES: usize = 240;
    const ACTIONS: [UiAction; 7] = [Up, Down, Left, Right, Accept, Back, Menu];
    const LONG: &str =
        "A name that is far too long for any row of the canvas, with more words after it";

    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: u64) -> u64 {
            self.next() % n.max(1)
        }
        fn chance(&mut self, percent: u64) -> bool {
            self.below(100) < percent
        }
        fn count(&mut self) -> usize {
            let edges = [
                0,
                1,
                2,
                11,
                12,
                13,
                127,
                128,
                129,
                10_000,
                usize::MAX - 1,
                usize::MAX,
            ];
            match self.below(3) {
                0 => edges[self.below(edges.len() as u64) as usize],
                _ => self.below(300) as usize,
            }
        }
        fn text(&mut self) -> &'static str {
            [
                "",
                "x",
                "Mega Drive",
                LONG,
                "\u{e9}\u{e8}\u{3a9}\u{2603} \n line",
            ][self.below(5) as usize]
        }
        fn source(&mut self) -> GameSource {
            match self.below(4) {
                0 => GameSource::Favourites,
                1 => GameSource::Recents,
                _ => GameSource::System(SystemId(self.below(4) as u32)),
            }
        }
        fn page(&mut self) -> PageId {
            [DISPLAY_PAGE, QUICK_MENU_PAGE, PageId(3)][self.below(3) as usize]
        }
        fn action_id(&mut self) -> ActionId {
            [RESUME, QUIT_GAME, ActionId(7)][self.below(3) as usize]
        }
        fn value(&mut self) -> SettingValue {
            match self.below(5) {
                0 => SettingValue::Toggle(self.chance(50)),
                1 => SettingValue::Number {
                    value: self.next() as i64,
                    min: -(self.below(100) as i64),
                    max: self.next() as i64,
                    step: self.next() as i64,
                    unit: self.text().into(),
                },
                2 => SettingValue::Choice {
                    index: self.count(),
                    options: (0..self.below(7))
                        .map(|_| {
                            let option = ChoiceOption::new(self.text()).with_detail(self.text());
                            if self.chance(40) {
                                option.unavailable(self.text())
                            } else {
                                option
                            }
                        })
                        .collect(),
                },
                3 => SettingValue::Action(self.action_id()),
                _ => {
                    SettingValue::Page([DISPLAY_PAGE, GRID_PAGE, PageId(3)][self.below(3) as usize])
                }
            }
        }
        fn levels(&mut self) -> Scopes {
            Scopes {
                global: self.chance(70),
                system: self.chance(50),
                game: self.chance(50),
            }
        }
        fn snapshot(&mut self) -> Snapshot {
            let systems = (0..self.below(5))
                .map(|i| SystemEntry::new(SystemId(i as u32), self.text(), self.next() as u32))
                .collect();
            let mut snap = Snapshot {
                systems,
                ..Snapshot::default()
            };
            if self.chance(80) {
                let source = self.source();
                let first = self.count();
                let total = self.count();
                let rows = (0..self.below(150))
                    .map(|i| {
                        let id = GameId(first.wrapping_add(i as usize) as u64);
                        GameEntry::new(id, SystemId(0), self.text())
                    })
                    .collect();
                snap.games = GameWindow::new(source, first, total, rows);
            }
            if self.chance(80) {
                let rows = (0..self.below(20))
                    .map(|k| {
                        let mut item =
                            MenuItem::new(SettingKey(k as u32 % 5), self.text(), self.value());
                        item.scopes = self.levels();
                        item.source = [Level::Default, Level::Global, Level::System, Level::Game]
                            [self.below(4) as usize];
                        item
                    })
                    .collect();
                snap.settings = SettingsPage::new(self.page(), self.text(), rows);
            }
            snap.profiles = (0..self.below(3))
                .map(|i| ProfileEntry::new(ProfileId(i as u32), self.text()))
                .collect();
            snap.active_profile = self.chance(50).then(|| ProfileId(self.below(4) as u32));
            if self.chance(70) {
                snap.display = Some(DisplayInfo::new(self.text(), self.text()));
            }
            if self.chance(25) {
                let remaining = [0, 1, SECOND_NS, 10 * SECOND_NS, u64::MAX][self.below(5) as usize];
                let id = ConfirmId(self.below(3) as u32);
                snap.confirm = Some(PendingConfirm::new(id, self.text(), remaining));
            }
            if self.chance(30) {
                snap.session = Some(SessionInfo::new(GameId(1), self.text()));
            }
            if self.chance(40) {
                let status = VideoStatus::new(self.text(), self.text(), self.text());
                snap.video = Some(status.with_alert(self.chance(50)));
            }
            snap.notices = (0..self.below(3))
                .map(|i| {
                    Notice::new(
                        NoticeId(self.below(3) as u32 + i as u32),
                        self.text(),
                        NoticeKind::Info,
                    )
                })
                .collect();
            snap
        }
    }

    fn requests(intents: &[Intent]) -> usize {
        intents
            .iter()
            .filter(|i| matches!(i, Intent::LoadGames { .. } | Intent::LoadSettings { .. }))
            .count()
    }

    #[test]
    fn random_snapshots_and_actions_never_break_a_rule() {
        let mut rng = Rng(SEED);
        let mut canvas = CpuCanvas::new();
        let mut keeps = 0;
        for _ in 0..RUNS {
            // Random names have no bound, so they are cut.
            let mut run = Run::new().allowing_cuts();
            let mut snap = rng.snapshot();
            let mut keep = KeepModel::default();
            let mut idle_frames = 0;
            let mut next_id = 100;
            for frame in 0..FRAMES {
                if idle_frames == 0 && rng.chance(15) {
                    snap = rng.snapshot();
                }
                if idle_frames == 0 && rng.chance(4) {
                    idle_frames = 10;
                    if rng.chance(50) {
                        next_id += 1;
                        let pending = PendingConfirm::new(ConfirmId(next_id), "2x", SECOND_NS);
                        snap.confirm = Some(pending);
                    }
                }
                let actions: Vec<_> = if idle_frames > 1 {
                    idle_frames -= 1;
                    Vec::new()
                } else if idle_frames == 1 {
                    idle_frames = 0;
                    if rng.chance(50) {
                        vec![Right, Accept]
                    } else {
                        Vec::new()
                    }
                } else {
                    (0..rng.below(5))
                        .map(|_| ACTIONS[rng.below(ACTIONS.len() as u64) as usize])
                        .collect()
                };
                let may_keep = keep.before_frame(&snap, &actions);
                run.step(&snap, &actions);
                let out = &run.frame;
                assert!(
                    requests(&out.intents) <= 1,
                    "frame {frame}: {:?}",
                    out.intents
                );
                if out.intents.contains(&Intent::KeepMode) {
                    assert!(
                        may_keep,
                        "frame {frame}: keep without the dialog, time left, right, then accept: {actions:?}"
                    );
                    keeps += 1;
                }
                for row in out.tree.rows() {
                    assert!(SAFE_AREA.contains(&row.rect), "frame {frame}: {row:?}");
                }
                if snap.confirm.is_some() {
                    assert_eq!(run.screen(), "confirm");
                    assert!(run.screens.shows_ui());
                }
                assert!(run.screens.depth() <= crate::screens::MAX_DEPTH);
                if frame % 8 == 0 {
                    out.render(&mut canvas);
                }
                let buttons = out
                    .tree
                    .rows()
                    .filter(|r| r.widget == WidgetKind::Button)
                    .count();
                assert!(buttons <= 3);
            }
        }
        assert!(keeps > 0, "the fuzz never reached a deliberate keep");
    }

    /// The focus of the confirm dialog as its rule sets it: Revert for a
    /// new confirmation, Revert alone when no time is left, and each left
    /// or right moves it at once.
    #[derive(Default)]
    struct KeepModel {
        id: Option<ConfirmId>,
        on_keep: bool,
    }

    impl KeepModel {
        /// True when an accept of this frame may keep: a confirmation with
        /// time left is on screen and the focus is on Keep at that accept.
        fn before_frame(&mut self, snap: &Snapshot, actions: &[UiAction]) -> bool {
            let id = snap.confirm.as_ref().map(|c| c.id);
            if id != self.id {
                *self = Self {
                    id,
                    ..Self::default()
                };
            }
            let Some(confirm) = &snap.confirm else {
                return false;
            };
            let keep_shown = confirm.remaining_ns > 0;
            // After one answer the dialog ignores the rest of the frame.
            for action in actions {
                self.on_keep &= keep_shown;
                match action {
                    Left => self.on_keep = false,
                    Right => self.on_keep = keep_shown,
                    Accept => return self.on_keep,
                    Back => return false,
                    _ => {}
                }
            }
            false
        }
    }
}

/// The footer hints: the labels in the form `Control: action`. A line of
/// a row help can also hold `: `, so a part of a help line is not a hint.
fn hints(run: &Run) -> Vec<&str> {
    let band = run.screens.metrics().hint_band;
    let rows = run.frame.tree.rows();
    rows.filter(|r| r.rect.y >= band.y && r.label.contains(": "))
        .map(|r| r.label)
        .collect()
}

#[test]
fn a_dialog_shows_its_own_hints() {
    let (mut run, snap) = confirming(10 * SECOND_NS);
    assert_eq!(hints(&run), ["Accept: revert", "Right, then Accept: keep"]);
    run.step(&snap, &[Accept]);
    assert!(hints(&run).is_empty());

    let (mut run, mut snap) = snes_list();
    snap.notices = vec![notice(1, "The scan found 12 new games.")];
    run.step(&snap, &[]);
    assert_eq!(hints(&run), ["Accept: OK"]);

    let (mut run, snap) = force_60_and_back();
    run.step(&snap, &[Back]);
    assert_eq!(hints(&run), ["Accept: choose"]);
}

#[test]
fn the_hint_follows_the_focused_row_of_the_quick_menu() {
    let (mut run, snap) = quick_menu();
    let expected = [
        ("Resume", "Accept: choose"),
        ("Quit game", "Accept: choose"),
        ("Volume", "Left/Right: change"),
        ("Controls", "Accept: open"),
        ("Picture", "Accept: open"),
        ("Settings", "Accept: open"),
    ];
    for (row, hint) in expected {
        assert_eq!(run.focused(), Some(row));
        assert_eq!(hints(&run), [hint, "Back: resume"], "on {row}");
        run.step(&snap, &[Down]);
    }
}

#[test]
fn a_focused_disabled_row_has_no_accept_hint() {
    let (mut run, _, mut snap) = video_menu(None);
    for row in &mut snap.settings.rows {
        if row.key == STYLE {
            *row = row.clone().unavailable("Not used on a flat panel");
        }
    }
    run.step(&snap, &[]);
    assert_eq!(hints(&run), ["Back: return"], "on the disabled style row");
    run.step(&snap, &[Down]);
    assert_eq!(hints(&run), ["Accept: open", "Back: return"], "on Refresh");
}

#[test]
fn the_hint_of_a_number_row_names_left_and_right() {
    let mut run = Run::new();
    let snap = with_audio();
    run.step(&snap, &TO_AUDIO);
    assert_eq!(hints(&run), ["Left/Right: change", "Back: return"]);
    run.step(&snap, &[Down]);
    assert_eq!(hints(&run), ["Accept: open", "Back: return"]);
}

#[test]
fn a_change_whose_row_allows_no_wider_level_stays_for_the_game() {
    let (mut run, first, mut video) = video_menu(None);
    if let Some(row) = video.settings.rows.iter_mut().find(|r| r.key == REFRESH) {
        row.scopes = crate::snapshot::Scopes {
            game: true,
            ..crate::snapshot::Scopes::NONE
        };
    }
    run.step(&video, &TO_FORCE_60);
    run.step(&with_force_60(&video), &[Back]);
    run.step(&first, &[Back]);
    assert_eq!(run.screen(), "quick-menu/keep");
    run.step(&first, &[Right, Accept]);
    assert_eq!(run.intents(), [Intent::Resume]);
}

#[test]
fn the_options_of_a_sub_page_wait_for_it_and_their_change_can_move() {
    let (mut run, first, video) = video_menu(None);
    run.step(&video, &[Down, Accept]);
    // The page went out of the snapshot before the choice.
    run.step(&first, &[Down, Down, Down, Accept]);
    assert_eq!(run.intents(), [Intent::LoadSettings { page: VIDEO_PAGE }]);
    run.step(&video, &[Down, Down, Down, Accept]);
    assert_eq!(run.intents(), [force_60(Level::Game)]);
    run.step(&with_force_60(&video), &[Back]);
    run.step(&first, &[Back]);
    run.step(&first, &[Right, Right, Accept]);
    assert_eq!(
        run.intents(),
        [
            force_60(Level::Global),
            Intent::ResetValue {
                key: REFRESH,
                level: Level::Game
            },
            Intent::Resume
        ],
        "the scopes come from the page of the change"
    );
}

#[test]
fn back_after_a_quit_request_gives_the_quick_menu_back() {
    let (mut run, snap) = quick_menu();
    run.step(&snap, &[Down, Accept]);
    assert_eq!(run.intents(), [Intent::QuitGame]);
    run.step(&snap, &[Up, Accept]);
    assert!(
        run.intents().is_empty(),
        "the menu waits for the session to end"
    );
    run.step(&snap, &[Back]);
    assert!(run.intents().is_empty());
    assert_eq!(run.screen(), "quick-menu");
    run.step(&snap, &[Up, Up, Up, Up, Accept]);
    assert_eq!(run.intents(), [Intent::Resume]);
}

#[test]
fn many_dismissed_notices_never_come_back() {
    let (mut run, mut snap) = snes_list();
    let texts: Vec<String> = (0..20).map(|i| format!("Notice {i}")).collect();
    snap.notices = texts
        .iter()
        .enumerate()
        .map(|(i, t)| notice(i as u32, t))
        .collect();
    run.step(&snap, &[]);
    for (i, text) in texts.iter().enumerate() {
        assert_eq!(message(&run), text);
        run.step(&snap, &[Accept]);
        assert_eq!(run.intents(), [Intent::DismissNotice(NoticeId(i as u32))]);
    }
    assert_eq!(run.screen(), "games");
    snap.notices.drain(..5);
    snap.notices.push(notice(99, "New"));
    run.step(&snap, &[]);
    assert_eq!(message(&run), "New");
}

/// Scrolls the long list to its end and back to its top, loading each
/// window that the screen asks for.
fn scroll_round_trip(run: &mut Run, snap: &mut Snapshot) {
    for direction in [Right, Left] {
        for _ in 0..LONG_LIST / 8 {
            run.step(snap, &[direction]);
            if let Some(&(first, count)) = run.loads().first() {
                snap.games = window(SNES_LIST, first, LONG_LIST, count);
            }
        }
    }
}

#[test]
fn scrolling_a_long_list_allocates_nothing_after_a_warm_up() {
    let (mut run, mut snap) = snes_list();
    scroll_round_trip(&mut run, &mut snap);
    let before = (capacities(&run.frame), run.screens.stack_capacity());
    scroll_round_trip(&mut run, &mut snap);
    assert_eq!(run.focused(), Some(super::scenes::title(0).as_str()));
    assert_eq!(
        (capacities(&run.frame), run.screens.stack_capacity()),
        before
    );
}

/// Opens and closes a confirmation, a notice and the quick menu over a
/// running game.
fn overlay_round_trip(run: &mut Run, base: &Snapshot, round: u32) {
    let mut snap = base.clone();
    snap.confirm = Some(PendingConfirm::new(ConfirmId(round), "2x", 3 * SECOND_NS));
    run.step(&snap, &[]);
    run.step(&snap, &[Back]);
    snap.confirm = None;
    snap.notices = vec![notice(round, "Forced to 60 Hz")];
    run.step(&snap, &[Menu]);
    run.step(&snap, &[Accept]);
    snap.notices.clear();
    run.step(&snap, &[Down, Back]);
    run.step(&snap, &[]);
}

#[test]
fn overlays_that_open_and_close_allocate_nothing_after_a_warm_up() {
    for snap in [in_game(), in_game_with(long_status())] {
        overlays_allocate_nothing_after_a_warm_up(&snap);
    }
}

fn overlays_allocate_nothing_after_a_warm_up(snap: &Snapshot) {
    let mut run = Run::new();
    let snap = snap.clone();
    run.step(&snap, &[]);
    overlay_round_trip(&mut run, &snap, 1);
    let before = (capacities(&run.frame), run.screens.stack_capacity());
    for round in 2..6 {
        overlay_round_trip(&mut run, &snap, round);
        assert_eq!(run.screen(), "game");
        assert_eq!(
            (capacities(&run.frame), run.screens.stack_capacity()),
            before,
            "round {round}"
        );
    }
}

fn video_rows(run: &Run) -> Vec<(&str, Option<&str>)> {
    run.frame
        .tree
        .rows()
        // The heading of the block is a label under the title band.
        .filter(|r| {
            r.label.starts_with("video/")
                || (r.label == "Video"
                    && r.widget == crate::WidgetKind::Label
                    && r.rect.y > crate::theme::SAFE_AREA.y)
        })
        .map(|r| (r.label, r.value))
        .collect()
}

#[test]
fn the_video_page_shows_the_video_block_only_with_a_status() {
    let (run, _) = {
        let mut run = Run::new();
        let snap = in_game_with(exact_status());
        run.step(&snap, &[]);
        run.step(&snap, &[Menu]);
        (run, snap)
    };
    assert_eq!(run.screen(), "quick-menu");
    assert!(
        video_rows(&run).is_empty(),
        "the block is on the video page"
    );
    let (run, _, _) = video_menu(None);
    assert!(video_rows(&run).is_empty());

    let (run, _, _) = video_menu(Some(exact_status()));
    assert_eq!(
        video_rows(&run),
        [
            ("Video", None),
            (VIDEO_GAME_ROW, Some("256x224             60.099 Hz")),
            (VIDEO_MODE_ROW, Some("768x448p  30.05 kHz 60.099 Hz  2x")),
            (VIDEO_RESULT_ROW, Some("exact")),
        ]
    );
    assert!(run.frame.tree.rows().all(|r| !r.clipped));
}

#[test]
fn the_fixture_columns_fit_the_value_column() {
    for status in [exact_status(), filtered_status(), long_status()] {
        let (run, _, _) = video_menu_in(Run::new().allowing_cuts(), Some(status.clone()));
        let clipped: Vec<_> = run
            .frame
            .tree
            .rows()
            .filter(|r| r.label == VIDEO_GAME_ROW || r.label == VIDEO_MODE_ROW)
            .map(|r| r.clipped)
            .collect();
        assert_eq!(clipped, [false, false], "{status:?}");
    }
}

#[test]
fn the_video_block_takes_no_focus_and_changes_no_navigation() {
    let paths: [&[UiAction]; 7] = [
        &[],
        &[Up, Up],
        &[Down, Down, Down, Down, Down, Down],
        &[Down, Up, Up, Accept],
        &TO_FORCE_60,
        &[Down, Accept, Up, Accept, Back],
        &[Left, Right, Menu, Back],
    ];
    for path in paths {
        let (mut plain, _, snap) = video_menu(None);
        let (mut run, _, with) = video_menu(Some(long_status()));
        assert_eq!(run.focused(), Some("Picture style"));
        for &action in path.iter().chain(&[Back, Accept, Back]) {
            plain.step(&snap, &[action]);
            run.step(&with, &[action]);
            assert_eq!(run.screen(), plain.screen(), "{path:?} {action:?}");
            assert_eq!(run.focused(), plain.focused(), "{path:?} {action:?}");
            assert_eq!(run.intents(), plain.intents(), "{path:?} {action:?}");
            assert_eq!(run.screens.shows_ui(), plain.screens.shows_ui());
        }
    }
}

#[test]
fn a_status_that_comes_or_goes_keeps_the_cursor() {
    let (mut run, _, mut snap) = video_menu(None);
    run.step(&snap, &[Down]);
    assert_eq!(run.focused(), Some("Refresh rate"));
    snap.video = Some(filtered_status());
    run.step(&snap, &[]);
    assert_eq!(run.focused(), Some("Refresh rate"));
    assert_eq!(video_rows(&run).len(), 4);
    run.step(&snap, &[Up]);
    snap.video = None;
    run.step(&snap, &[]);
    assert_eq!(run.focused(), Some("Picture style"));
    assert!(video_rows(&run).is_empty());
}

/// The text runs of the frame with their left edge, top edge and width.
fn text_runs(run: &Run) -> Vec<(i32, i32, u32, &str)> {
    let scene = &run.frame.scene;
    scene
        .commands()
        .iter()
        .filter_map(|c| match *c {
            crate::DrawCommand::Text { x, y, span, .. } => {
                let text = scene.text(span);
                Some((x, y, crate::font::text_width(text), text))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn long_video_text_is_cut_and_stays_in_its_line() {
    const LONG: &str = "1920x240p 15.73 kHz 59.940 Hz  native  and much more text after it";
    let mut status = long_status();
    status.game = LONG.into();
    status.mode = LONG.into();
    status.result = format!("{LONG} {LONG}");
    let (run, _, _) = video_menu_in(Run::new().allowing_cuts(), Some(status.clone()));
    let rows: Vec<_> = run
        .frame
        .tree
        .rows()
        .filter(|r| r.label.starts_with("video/"))
        .collect();
    assert_eq!(rows.len(), 3);
    for row in &rows {
        assert!(row.clipped, "{row:?}");
        let inside: Vec<_> = text_runs(&run)
            .into_iter()
            .filter(|&(x, y, _, _)| {
                x >= row.rect.x
                    && i64::from(y) >= i64::from(row.rect.y)
                    && i64::from(y) < row.rect.bottom()
            })
            .collect();
        assert!(!inside.is_empty(), "{row:?}");
        for (x, _, w, text) in inside {
            assert!(
                i64::from(x) + i64::from(w) <= row.rect.right(),
                "{text:?} leaves {row:?}"
            );
        }
    }
    assert_eq!(rows[2].value, Some(status.result.as_str()));
    let ellipses = text_runs(&run)
        .iter()
        .filter(|&&(_, _, _, t)| t == crate::text::ELLIPSIS)
        .count();
    assert_eq!(ellipses, 3, "one cut for each field");
    let menu_top = run
        .frame
        .tree
        .rows()
        .find(|r| r.label == "Picture style")
        .map(|r| r.rect.y);
    assert!(menu_top.is_some_and(|top| i64::from(top) > rows[2].rect.bottom()));
}

#[test]
fn an_alert_result_has_the_warning_colour() {
    let theme = Theme::default();
    assert_ne!(theme.colors.warning, theme.colors.focus);
    for (status, colour) in [
        (exact_status(), theme.colors.text),
        (filtered_status(), theme.colors.warning),
    ] {
        let (run, _, _) = video_menu_in(Run::new().allowing_cuts(), Some(status.clone()));
        let scene = &run.frame.scene;
        let drawn = scene.commands().iter().find_map(|c| match *c {
            crate::DrawCommand::Text { color, span, .. } if scene.text(span) == status.result => {
                Some(color)
            }
            _ => None,
        });
        assert_eq!(drawn, Some(colour), "{}", status.result);
    }
}

/// A run on the display panel, opened from the quick menu of a game with
/// `status`.
fn display_in_game(status: Option<VideoStatus>) -> (Run, Snapshot) {
    let mut run = Run::new();
    let mut snap = in_game();
    snap.video = status;
    run.step(&snap, &[]);
    run.step(&snap, &TO_GAME_DISPLAY);
    snap.settings = with_display().settings;
    run.step(&snap, &[]);
    assert_eq!(run.screen(), "display");
    (run, snap)
}

#[test]
fn the_display_panel_shows_the_video_block_while_a_game_runs() {
    let (run, _) = display_in_game(Some(exact_status()));
    assert_eq!(field(&run, "Video output"), Some("VGA-1"));
    assert_eq!(field(&run, "Screen"), Some("PC 31 kHz"));
    assert_eq!(field(&run, "Mode"), None, "the block shows the mode");
    assert_eq!(
        field(&run, VIDEO_MODE_ROW),
        Some("768x448p  30.05 kHz 60.099 Hz  2x")
    );
    assert_eq!(run.focused(), Some("Video output"));
    let block = run
        .frame
        .tree
        .rows()
        .find(|r| r.label == VIDEO_RESULT_ROW)
        .map(|r| r.rect.bottom());
    let first_row = run
        .frame
        .tree
        .rows()
        .find(|r| r.label == "Video output" && r.widget == crate::WidgetKind::SettingsList)
        .map(|r| i64::from(r.rect.y));
    assert!(block < first_row, "{block:?} {first_row:?}");

    let (run, _) = display_in_game(None);
    assert!(video_rows(&run).is_empty());
    assert_eq!(field(&run, "Mode"), Some("640x480 59.94 Hz"));

    let mut run = Run::new();
    let mut snap = with_display();
    snap.video = Some(exact_status());
    run.step(&snap, &TO_DISPLAY);
    assert!(video_rows(&run).is_empty(), "no game runs");
}

#[test]
fn the_video_block_changes_no_navigation_of_the_display_panel() {
    let paths: [&[UiAction]; 4] = [
        &[Up, Down, Down, Down, Down, Down, Down],
        &[Down, Down, Accept, Down, Accept],
        &[Down, Down, Down, Down, Accept, Back],
        &[Right, Left, Back, Back],
    ];
    for path in paths {
        let (mut plain, snap) = display_in_game(None);
        let (mut run, with) = display_in_game(Some(long_status()));
        for &action in path {
            plain.step(&snap, &[action]);
            run.step(&with, &[action]);
            assert_eq!(run.screen(), plain.screen(), "{path:?} {action:?}");
            assert_eq!(run.focused(), plain.focused(), "{path:?} {action:?}");
            assert_eq!(run.intents(), plain.intents(), "{path:?} {action:?}");
        }
    }
}

/// Checks that the rows of the settings list sit inside the content area
/// and cover no text of a box above or below them (the info box, the video
/// block, the help box), and that the focused row is one of them.
fn assert_rows_in_their_box(run: &Run, theme: &Theme, what: &str) {
    let content =
        super::chrome::Layout::of(&crate::Metrics::of(crate::Form::Landscape, theme)).content;
    let boxes: Vec<_> = run
        .frame
        .tree
        .rows()
        .filter(|r| r.widget == crate::WidgetKind::Label && content.contains(&r.rect))
        .map(|r| r.rect)
        .collect();
    let rows: Vec<_> = run
        .frame
        .tree
        .rows()
        .filter(|r| r.widget == crate::WidgetKind::SettingsList)
        .collect();
    assert!(!rows.is_empty(), "{what}");
    for row in &rows {
        assert!(content.contains(&row.rect), "{what}: {row:?} {content:?}");
        for text in &boxes {
            assert!(
                row.rect.intersect(text).is_none(),
                "{what}: {row:?} covers {text:?}"
            );
        }
    }
    assert!(rows.iter().any(|r| r.focused), "{what}: no focused row");
}

/// The rows of the settings list on the screen.
fn list_rows(run: &Run) -> usize {
    run.frame
        .tree
        .rows()
        .filter(|r| r.widget == crate::WidgetKind::SettingsList)
        .count()
}

/// A label that is a part of a row help line.
fn help_labels(run: &Run) -> Vec<&str> {
    run.labels()
        .into_iter()
        .filter(|l| super::row_help::ALL.iter().any(|help| help.contains(l)))
        .collect()
}

/// `snap` with no help line on any row.
fn without_help(mut snap: Snapshot) -> Snapshot {
    for row in &mut snap.settings.rows {
        row.help.clear();
    }
    snap
}

#[test]
fn a_page_under_the_video_block_has_no_help_box_and_keeps_its_rows() {
    let (mut run, _, snap) = video_menu(Some(filtered_status()));
    run.step(&snap, &[]);
    assert_eq!(video_rows(&run).len(), 4);
    assert!(help_labels(&run).is_empty(), "{:?}", help_labels(&run));
    let (mut plain, _, plain_snap) = video_menu(Some(filtered_status()));
    let plain_snap = without_help(plain_snap);
    plain.step(&plain_snap, &[]);
    assert_eq!(list_rows(&run), list_rows(&plain), "the Picture page");

    let (mut run, _, snap) = video_menu(None);
    run.step(&snap, &[]);
    assert!(video_rows(&run).is_empty());
    assert!(
        !help_labels(&run).is_empty(),
        "no block: the help box shows"
    );

    let game_display = |helps: bool| {
        let mut snap = in_game_with(filtered_status());
        let mut run = Run::new();
        run.step(&snap, &[]);
        run.step(&snap, &TO_GAME_DISPLAY);
        snap.settings = with_display().settings;
        if !helps {
            snap = without_help(snap);
        }
        run.step(&snap, &[]);
        assert_eq!(run.screen(), "display");
        run
    };
    let run = game_display(true);
    assert!(!video_rows(&run).is_empty(), "the block shows");
    assert!(help_labels(&run).is_empty(), "{:?}", help_labels(&run));
    let plain = game_display(false);
    assert_eq!(list_rows(&run), list_rows(&plain), "the Display panel");
}

#[test]
fn the_largest_skin_keeps_the_rows_in_their_box() {
    let theme = Theme::new(
        Theme::default().colors,
        crate::theme::ROW_HEIGHT_MAX_PX,
        crate::theme::PADDING_MAX_PX,
    )
    .expect("the limits are valid");
    for status in [None, Some(long_status())] {
        let what = if status.is_some() { "status" } else { "none" };
        let mut snap = in_game();
        snap.video = status;
        // The padding leaves the mode line of the video block too narrow,
        // so its text is cut.
        let mut run = Run {
            screens: Screens::new(theme.clone()),
            frame: UiFrame::new(),
            cuts: true,
        };
        run.step(&snap, &[]);
        run.step(&snap, &[Menu]);
        let rows = |run: &Run| {
            run.frame
                .tree
                .rows()
                .filter(|r| r.widget == crate::WidgetKind::SettingsList)
                .count()
        };
        assert!(video_rows(&run).is_empty(), "{what}");
        assert_eq!(rows(&run), 5, "{what}");
        for step in 0..6 {
            assert_rows_in_their_box(&run, &theme, &format!("quick menu {what} {step}"));
            run.step(&snap, &[Down]);
        }
        let first = snap.clone();
        run.step(&snap, &[Up, Accept]);
        snap.settings = video_page();
        run.step(&snap, &[]);
        assert_eq!(run.screen(), "quick-menu/video");
        let block = if snap.video.is_some() { 4 } else { 0 };
        assert_eq!(video_rows(&run).len(), block, "{what}");
        // The padding leaves a label column of 15 characters: the value
        // rows stack, two lines each. Under the block the page has no help
        // box, and the box holds three lines, as before the help lines;
        // with no block the help box of the focused row takes the room of
        // the second row.
        assert_eq!(
            crate::Metrics::of(crate::Form::Landscape, &theme).settings_row,
            crate::RowShape::Stacked
        );
        assert_eq!(rows(&run), 1, "{what}");
        for step in 0..3 {
            assert_rows_in_their_box(&run, &theme, &format!("video page {what} {step}"));
            run.step(&snap, &[Down]);
        }
        run.step(&snap, &[Back]);
        snap = first;
        run.step(&snap, &[Down, Accept, Accept]);
        snap.settings = with_display().settings;
        run.step(&snap, &[]);
        assert_eq!(run.screen(), "display");
        assert!(video_rows(&run).is_empty(), "no room for the block: {what}");
        assert_eq!(field(&run, "Mode"), Some("640x480 59.94 Hz"));
        for step in 0..6 {
            assert_rows_in_their_box(&run, &theme, &format!("display {what} {step}"));
            run.step(&snap, &[Down]);
        }
    }
}

#[test]
fn the_audio_panel_asks_for_its_page_and_returns_to_settings() {
    let mut run = Run::new();
    let mut snap = with_audio();
    let page = core::mem::take(&mut snap.settings);
    run.step(&snap, &TO_AUDIO);
    assert_eq!(run.screen(), "audio");
    assert_eq!(run.intents(), [Intent::LoadSettings { page: AUDIO_PAGE }]);
    snap.settings = page;
    run.step(&snap, &[]);
    assert!(run.intents().is_empty());
    assert!(
        run.labels().ends_with(&["Volume", "Audio output"]),
        "{:?}",
        run.labels()
    );
    assert_eq!(run.focused(), Some("Volume"));
    run.step(&snap, &[Back]);
    assert_eq!(run.screen(), "settings");
    assert_eq!(run.focused(), Some("Audio"));
    run.step(&snap, &[Back]);
    assert_eq!(run.screen(), "home");
    assert_eq!(run.focused(), Some("Settings"));
}

#[test]
fn the_volume_steps_by_5_at_the_global_level() {
    let mut run = Run::new();
    let snap = with_audio();
    run.step(&snap, &TO_AUDIO);
    run.step(&snap, &[Right]);
    assert_eq!(
        run.intents(),
        [Intent::SetValue {
            key: VOLUME,
            level: Level::Global,
            value: Value::Number(80),
        }]
    );
    run.step(&snap, &[Left]);
    assert_eq!(
        run.intents(),
        [Intent::SetValue {
            key: VOLUME,
            level: Level::Global,
            value: Value::Number(70),
        }]
    );
    run.step(&snap, &[Accept]);
    assert!(run.intents().is_empty(), "accept changes no number");
    assert_eq!(run.screen(), "audio");
}

#[test]
fn the_audio_output_applies_from_its_option_list_with_auto_first() {
    let mut run = Run::new();
    let snap = with_audio();
    run.step(&snap, &TO_AUDIO);
    run.step(&snap, &[Down, Right]);
    assert!(run.intents().is_empty(), "a choice never changes in place");
    run.step(&snap, &[Accept]);
    assert_eq!(run.screen(), "options");
    let labels = run.labels();
    let auto = labels.iter().position(|l| *l == "Auto").expect("Auto");
    assert_eq!(
        labels[auto..auto + 3],
        [
            "Auto",
            "Analog (HDA Intel PCH)",
            "HDMI/DP 1 (HDA Intel PCH)"
        ]
    );
    assert_eq!(run.focused(), Some("HDMI/DP 1 (HDA Intel PCH)"));
    run.step(&snap, &[Up, Up, Accept]);
    assert_eq!(
        run.intents(),
        [Intent::SetValue {
            key: AUDIO_OUTPUT,
            level: Level::Global,
            value: Value::Choice(0),
        }]
    );
}

#[test]
fn the_quick_menu_volume_writes_the_game_level_at_once() {
    let mut run = Run::new();
    let mut snap = in_game();
    if let Some(volume) = snap.settings.rows.iter_mut().find(|r| r.key == VOLUME) {
        *volume = volume_row(60, Level::System, crate::snapshot::Scopes::ALL);
    }
    run.step(&snap, &[]);
    run.step(&snap, &[Menu, Down, Down]);
    assert_eq!(run.focused(), Some("Volume"));
    run.step(&snap, &[Left]);
    assert_eq!(
        run.intents(),
        [Intent::SetValue {
            key: VOLUME,
            level: Level::Game,
            value: Value::Number(55),
        }]
    );
}

#[test]
fn back_closes_one_level_and_gives_the_focus_back_to_its_row() {
    let mut run = Run::new();
    let snap = with_audio();
    run.step(&snap, &TO_AUDIO);
    run.step(&snap, &[Down, Accept]);
    assert_eq!(run.screen(), "options");
    assert_eq!(run.focused(), Some("HDMI/DP 1 (HDA Intel PCH)"));
    run.step(&snap, &[Back]);
    assert_eq!(
        (run.screen(), run.focused()),
        ("audio", Some("Audio output"))
    );
    run.step(&snap, &[Back]);
    assert_eq!((run.screen(), run.focused()), ("settings", Some("Audio")));
    run.step(&snap, &[Back]);
    assert_eq!(run.screen(), "home");
    assert_eq!(run.focused(), Some("Settings"));
    run.step(&snap, &[Back]);
    assert_eq!(run.screen(), "home", "back on home does nothing");

    // In a game: the quick menu, Settings, the display panel, its options.
    let (mut run, first) = quick_menu();
    let mut display = first.clone();
    display.settings = with_display().settings;
    run.step(&first, &[Down, Down, Down, Down, Down, Accept, Accept]);
    run.step(&display, &[Down, Down, Accept]);
    assert_eq!(run.screen(), "options");
    run.step(&display, &[Back]);
    assert_eq!(
        (run.screen(), run.focused()),
        ("display", Some("Picture style"))
    );
    run.step(&display, &[Back]);
    assert_eq!((run.screen(), run.focused()), ("settings", Some("Display")));
    run.step(&display, &[Back]);
    run.step(&first, &[]);
    assert_eq!(
        (run.screen(), run.focused()),
        ("quick-menu", Some("Settings"))
    );
}

#[test]
fn a_page_that_is_not_loaded_takes_only_back() {
    let (mut run, first, video) = video_menu(None);
    run.step(&video, &[Down]);
    run.step(&video, &[Back]);
    // The first page is not in the snapshot yet.
    run.step(&video, &[Up, Up, Down, Accept]);
    assert_eq!(run.screen(), "quick-menu");
    assert_eq!(
        run.intents(),
        [Intent::LoadSettings {
            page: QUICK_MENU_PAGE
        }]
    );
    run.step(&first, &[]);
    assert_eq!(run.focused(), Some("Picture"), "the cursor did not move");
    run.step(&video, &[Back]);
    assert_eq!(run.intents(), [Intent::Resume], "back still works");
}

/// The title row of the frame: the first label of the tree.
fn title(run: &Run) -> (&str, Option<&str>) {
    run.frame
        .tree
        .rows()
        .find(|r| r.widget == crate::WidgetKind::Label)
        .map(|r| (r.label, r.value))
        .unwrap_or_default()
}

#[test]
fn the_title_band_shows_where_the_player_is() {
    let mut run = Run::new();
    let snap = with_audio();
    run.step(&snap, &[]);
    assert_eq!(title(&run), ("NEPTRON", None));
    run.step(&snap, &[Down, Down, Down, Down, Down, Accept]);
    assert_eq!(title(&run), ("Settings", None));
    run.step(&snap, &[Down, Accept]);
    assert_eq!(title(&run), ("Settings > Audio", None));
    run.step(&snap, &[Down, Accept]);
    assert_eq!(title(&run), ("Settings > Audio > Audio output", None));
    run.step(&snap, &[Back, Back, Back]);
    assert_eq!(title(&run), ("NEPTRON", None));

    let (mut run, first) = quick_menu();
    assert_eq!(title(&run), ("Astro Racer", None));
    let mut display = first.clone();
    display.settings = with_display().settings;
    run.step(&first, &[Down, Down, Down, Down, Down, Accept, Accept]);
    run.step(&display, &[Down, Accept]);
    assert_eq!(
        title(&run),
        ("Astro Racer > Settings > Display > Screen type", None)
    );
}

#[test]
fn a_long_breadcrumb_keeps_its_end_and_the_tree_keeps_it_whole() {
    let mut snap = in_game();
    snap.session = Some(SessionInfo::new(GameId(1), super::scenes::LONG_TITLE));
    let mut run = Run::new();
    run.step(&snap, &[]);
    run.step(&snap, &[Menu]);
    let (shown, whole) = title(&run);
    assert!(shown.starts_with("The Legend of the Mystical") && shown.ends_with("..."));
    assert_eq!(shown.chars().count(), 38, "the room left of Paused");
    assert_eq!(whole, Some(super::scenes::LONG_TITLE));
    assert!(run.frame.tree.rows().all(|r| !r.clipped));

    run.step(&snap, &[Down, Down, Down, Down, Accept]);
    snap.settings = super::scenes::video_page();
    run.step(&snap, &[Down, Accept]);
    let (shown, whole) = title(&run);
    assert_eq!(shown, "... > Picture > Refresh rate");
    let full = format!("{} > Picture > Refresh rate", super::scenes::LONG_TITLE);
    assert_eq!(whole, Some(full.as_str()));
}

/// `snap` with the volume of the game at `percent`, set at `source`.
fn with_volume(snap: &Snapshot, percent: i64, source: Level) -> Snapshot {
    let mut changed = snap.clone();
    if let Some(row) = changed.settings.rows.iter_mut().find(|r| r.key == VOLUME) {
        *row = volume_row(percent, source, crate::snapshot::Scopes::ALL);
    }
    changed
}

fn volume_75(level: Level) -> Intent {
    Intent::SetValue {
        key: VOLUME,
        level,
        value: Value::Number(75),
    }
}

#[test]
fn a_global_panel_opened_after_a_change_does_not_forget_it() {
    // The volume of the game, then Settings > Audio, which holds the volume
    // at the global level.
    let (mut run, first) = quick_menu();
    run.step(&first, &[Down, Down, Left]);
    assert_eq!(run.intents(), [volume_75(Level::Game)]);
    let first = with_volume(&first, 75, Level::Game);
    run.step(&first, &[Down, Down, Down, Accept, Down, Accept]);
    assert_eq!(run.screen(), "audio");
    let mut audio = with_audio();
    audio.session = first.session.clone();
    run.step(&audio, &[Back, Back]);
    run.step(&first, &[Back]);
    assert_eq!(run.screen(), "quick-menu/keep", "the volume change is kept");

    // The style of the game, then Settings > Display, which holds the
    // style at the global level.
    let (mut run, first) = force_60_and_back();
    let mut display = first.clone();
    display.settings = with_display().settings;
    run.step(&first, &[Down, Accept, Accept]);
    run.step(&display, &[Back, Back]);
    run.step(&first, &[Back]);
    assert_eq!(
        run.screen(),
        "quick-menu/keep",
        "the refresh change is kept"
    );
}

#[test]
fn a_stale_page_in_the_snapshot_does_not_forget_a_change() {
    let (mut run, first) = quick_menu();
    run.step(&first, &[Down, Down, Left]);
    let first = with_volume(&first, 75, Level::Game);
    run.step(&first, &[Down, Down, Accept, Down, Accept]);
    let mut audio = with_audio();
    audio.session = first.session.clone();
    // Back to the first page before the app loads its rows again.
    run.step(&audio, &[Back, Back, Back]);
    assert_eq!(run.screen(), "quick-menu/keep");
}

#[test]
fn a_change_and_back_in_one_frame_asks_where_to_keep_it() {
    let (mut run, first) = quick_menu();
    run.step(&first, &[Down, Down, Left, Back]);
    assert_eq!(run.intents(), [volume_75(Level::Game)]);
    assert_eq!(
        run.screen(),
        "quick-menu",
        "the Back of that frame is dropped"
    );
    run.step(&with_volume(&first, 75, Level::Game), &[Back]);
    assert_eq!(run.screen(), "quick-menu/keep");
}

#[test]
fn a_change_taken_back_while_the_prompt_is_open_is_not_moved() {
    let (mut run, first) = quick_menu();
    run.step(&first, &[Down, Down, Left]);
    let applied = with_volume(&first, 75, Level::Game);
    run.step(&applied, &[Back]);
    assert_eq!(run.screen(), "quick-menu/keep");
    // The app took the change back: the row shows the system value.
    let taken_back = with_volume(&first, 60, Level::System);
    run.step(&taken_back, &[Right, Accept]);
    assert_eq!(run.intents(), [Intent::Resume]);
}

#[test]
fn a_change_whose_row_is_not_in_the_snapshot_stays_for_the_game() {
    let mut menu = super::quick_menu::QuickMenu::new(&crate::Metrics::default(), &Theme::default());
    let mut snap = in_game();
    snap.settings.rows.retain(|r| r.key != VOLUME);
    menu.record(&volume_75(Level::Game), &snap);
    let mut out = Vec::new();
    menu.handle(Back, &snap, &mut out);
    assert!(out.is_empty(), "the prompt asks first");
    menu.handle(Right, &snap, &mut out);
    menu.handle(Right, &snap, &mut out);
    menu.handle(Accept, &snap, &mut out);
    assert_eq!(out, [Intent::Resume], "no level is known for the row");
}

#[test]
fn a_very_long_path_in_the_tree_ends_with_an_ellipsis() {
    let long = "\u{c9}t\u{e9} \u{e0} la plage, le jeu ".repeat(12);
    assert!(long.len() > super::breadcrumb::BREADCRUMB_BYTES);
    let mut snap = in_game();
    snap.session = Some(SessionInfo::new(GameId(1), long.as_str()));
    let mut run = Run::new();
    run.step(&snap, &[]);
    run.step(&snap, &[Menu]);
    let (shown, whole) = title(&run);
    assert_eq!(shown.chars().count(), 38);
    let whole = whole.expect("the whole path");
    assert!(whole.ends_with("..."), "{whole:?}");
    assert!(whole.len() <= super::breadcrumb::BREADCRUMB_BYTES);
    assert!(long.starts_with(whole.trim_end_matches("...")));
}

#[test]
fn the_library_panel_is_a_page_of_the_settings_page() {
    let mut run = Run::new();
    let snap = with_systems();
    run.step(&snap, &super::scenes::TO_LIBRARY);
    assert_eq!(run.screen(), "library");
    assert_eq!(
        run.intents(),
        [Intent::LoadSettings {
            page: super::LIBRARY_PAGE
        }]
    );
    assert_eq!(title(&run), ("Settings > Library", None));
    run.step(&snap, &[Back]);
    assert_eq!((run.screen(), run.focused()), ("settings", Some("Library")));
    let panels: Vec<_> = run
        .frame
        .tree
        .rows()
        .filter(|r| r.widget == crate::WidgetKind::List)
        .map(|r| (r.label, r.kind))
        .collect();
    let page = Some(crate::RowKind::Page);
    assert_eq!(
        panels,
        [
            ("Display", page),
            ("Audio", page),
            ("Input", page),
            ("Systems", page),
            ("Library", page),
            ("Network", page),
            ("Machine", page)
        ]
    );
}

#[test]
fn the_input_panel_shows_the_players_and_the_start_hold() {
    let mut run = Run::new();
    let empty = with_systems();
    run.step(&empty, &super::scenes::TO_INPUT);
    assert_eq!(run.screen(), "input");
    assert_eq!(
        run.intents(),
        [Intent::LoadSettings {
            page: super::INPUT_PAGE
        }]
    );
    let mut snap = with_systems();
    snap.settings = crate::snapshot::SettingsPage::new(
        super::INPUT_PAGE,
        "Input",
        super::scenes::input_rows(
            [
                "Xbox 360 Controller",
                "Nintendo Switch Pro Controller (away)",
                "None",
                "None",
            ],
            &["8BitDo SN30 Pro+ Blueto..."],
        ),
    );
    run.step(&snap, &[]);
    assert_eq!(title(&run), ("Settings > Input", None));
    assert_eq!(run.focused(), Some("Player 1"));
    let rows: Vec<_> = run
        .frame
        .tree
        .rows()
        .filter(|r| r.widget == crate::WidgetKind::SettingsList)
        .map(|r| (r.label, r.kind, r.clipped))
        .collect();
    let info = Some(crate::RowKind::Info);
    let page = Some(crate::RowKind::Page);
    assert_eq!(
        rows,
        [
            ("Player 1", page, false),
            ("Player 2", info, false),
            ("Player 3", info, false),
            ("Player 4", info, false),
            ("Extra controller", page, false),
            ("Keyboard", info, false),
            ("Hold Start for menu", page, false),
        ]
    );
    run.step(&snap, &[Down, Accept, Left, Right, Menu]);
    assert_eq!(run.intents(), [], "an away pad takes no change");
    run.step(&snap, &[Back]);
    assert_eq!((run.screen(), run.focused()), ("settings", Some("Input")));
    run.step(&snap, &[Accept]);
    run.step(&snap, &[Accept]);
    assert_eq!(
        run.intents(),
        [Intent::LoadSettings {
            page: crate::snapshot::PageId(141)
        }],
        "the row of a present pad opens the page of the pad"
    );
}

#[test]
fn the_network_panel_shows_information_rows_and_takes_no_change() {
    let mut run = Run::new();
    let empty = with_systems();
    run.step(&empty, &super::scenes::TO_NETWORK);
    assert_eq!(run.screen(), "network");
    assert_eq!(
        run.intents(),
        [Intent::LoadSettings {
            page: super::NETWORK_PAGE
        }]
    );
    let mut snap = with_systems();
    snap.settings = crate::snapshot::SettingsPage::new(
        super::NETWORK_PAGE,
        "Network",
        super::scenes::network_rows(&[("eth0", "192.168.0.112")], true),
    );
    run.step(&snap, &[]);
    assert_eq!(title(&run), ("Settings > Network", None));
    assert_eq!(run.focused(), Some("Address eth0"));
    let rows: Vec<_> = run
        .frame
        .tree
        .rows()
        .filter(|r| r.widget == crate::WidgetKind::SettingsList)
        .map(|r| (r.label, r.value, r.kind, r.clipped))
        .collect();
    let info = Some(crate::RowKind::Info);
    assert_eq!(
        rows,
        [
            ("Address eth0", Some("192.168.0.112"), info, false),
            (
                "Machine name",
                Some("Auto"),
                Some(crate::RowKind::Page),
                false
            ),
            ("Name in use", Some("neptron-7f3a"), info, false),
            ("Local name", Some("neptron-7f3a.local"), info, false),
            ("Share", Some("On"), info, false),
            ("Windows", Some("\\\\192.168.0.112\\share"), info, false),
            (
                "macOS, Linux",
                Some("smb://192.168.0.112/share"),
                info,
                false
            ),
            ("Share user", Some("neptron"), info, false),
            ("Share password", Some("neptron"), info, false),
        ]
    );
    run.step(&snap, &[Accept, Left, Right, Menu]);
    assert_eq!(run.intents(), []);
    assert_eq!(run.screen(), "network");
    run.step(&snap, &[Down, Down, Down, Down, Down, Down, Down, Down]);
    assert_eq!(run.focused(), Some("Share password"));
    run.step(&snap, &[Back]);
    assert_eq!((run.screen(), run.focused()), ("settings", Some("Network")));
}

#[test]
fn the_longest_network_rows_fit() {
    let mut run = Run::new();
    let mut snap = with_systems();
    snap.settings = crate::snapshot::SettingsPage::new(
        super::NETWORK_PAGE,
        "Network",
        super::scenes::network_rows(
            &[
                ("enx001122334455", "255.255.255.255"),
                ("eth0", "192.168.0.112"),
            ],
            true,
        ),
    );
    run.step(&snap, &super::scenes::TO_NETWORK);
    let clipped: Vec<_> = run
        .frame
        .tree
        .rows()
        .filter(|r| r.clipped)
        .map(|r| r.label)
        .collect();
    assert_eq!(clipped, Vec::<&str>::new());
    assert!(
        run.frame
            .tree
            .rows()
            .any(|r| r.value == Some("smb://255.255.255.255/share"))
    );
}

#[test]
fn the_rows_of_the_longest_name_fit() {
    let mut run = Run::new();
    let mut snap = with_systems();
    snap.settings = crate::snapshot::SettingsPage::new(
        super::NETWORK_PAGE,
        "Network",
        super::scenes::network_rows_named(&[], true, "neptron-office", Vec::new()),
    );
    run.step(&snap, &super::scenes::TO_NETWORK);
    let clipped: Vec<_> = run
        .frame
        .tree
        .rows()
        .filter(|r| r.clipped)
        .map(|r| r.label)
        .collect();
    assert_eq!(clipped, Vec::<&str>::new());
    assert!(
        run.frame
            .tree
            .rows()
            .any(|r| r.value == Some("smb://neptron-office.local/share"))
    );
}

#[test]
fn the_system_panel_is_the_last_page_of_the_settings_page() {
    let mut run = Run::new();
    let snap = with_system(None);
    run.step(&snap, &TO_SYSTEM);
    assert_eq!(run.screen(), "system");
    assert_eq!(title(&run), ("Settings > Machine", None));
    assert_eq!(run.focused(), Some("BIOS files"));
    let rows: Vec<_> = run
        .frame
        .tree
        .rows()
        .filter(|r| r.widget == crate::WidgetKind::SettingsList)
        .map(|r| (r.label, r.kind))
        .collect();
    let action = Some(crate::RowKind::Action);
    assert_eq!(
        rows,
        [
            ("BIOS files", Some(crate::RowKind::Page)),
            ("Restart", action),
            ("Shut down", action),
            ("Advanced", Some(crate::RowKind::Page))
        ]
    );
    run.step(&snap, &[Back]);
    assert_eq!((run.screen(), run.focused()), ("settings", Some("Machine")));
    let empty = with_systems();
    let mut run = Run::new();
    run.step(&empty, &TO_SYSTEM);
    assert_eq!(
        run.intents(),
        [Intent::LoadSettings {
            page: super::SYSTEM_PAGE
        }]
    );
}

/// A page whose rows have help shows the help of the focused row under
/// its rows, whole; a page with no help keeps every line for its rows.
#[test]
fn a_page_with_help_shows_the_help_of_the_focused_row() {
    use super::scenes::{BIOS_FILES_PAGE, bios_rows};
    let mut run = Run::new();
    let mut snap = with_system(None);
    run.step(&snap, &TO_SYSTEM);
    let help_of = |run: &Run, text: &str| run.labels().iter().any(|l| text.starts_with(*l));
    assert!(
        !help_of(&run, "6 versions"),
        "the Machine panel has no help"
    );
    run.step(&snap, &[Accept]);
    snap.settings = SettingsPage::new(BIOS_FILES_PAGE, "BIOS files", bios_rows());
    run.step(&snap, &[]);
    let rows = bios_rows();
    assert!(help_of(&run, &rows[0].help), "{:?}", run.labels());
    run.step(&snap, &[Down, Down]);
    assert_eq!(run.focused(), Some("PlayStation (Europe)"));
    assert!(help_of(&run, &rows[2].help), "{:?}", run.labels());
    assert!(!help_of(&run, &rows[0].help));
    assert!(run.frame.tree.rows().all(|r| !r.clipped));
    let plain: Vec<_> = rows
        .into_iter()
        .map(|mut r| {
            r.help.clear();
            r
        })
        .collect();
    snap.settings = SettingsPage::new(BIOS_FILES_PAGE, "BIOS files", plain);
    run.step(&snap, &[]);
    assert!(!help_of(&run, "5 versions"));
}

#[test]
fn a_confirm_question_opens_with_the_focus_on_cancel_and_sends_nothing() {
    let mut run = Run::new();
    let snap = with_system(None);
    run.step(&snap, &TO_SYSTEM);
    run.step(&snap, &[Down, Down, Accept]);
    assert_eq!(run.intents(), []);
    assert_eq!(run.screen(), "confirm-action");
    assert_eq!(run.focused(), Some("Cancel"));
    assert_eq!(
        run.labels()[..4],
        [
            "Shut down NEPTRON?",
            "Settings and saves are written first. Then the machine turns off.",
            "Cancel",
            "Shut down"
        ]
    );
    assert_eq!(hints(&run), ["Accept: choose"]);
    // Accept on Cancel closes the question with no intent.
    run.step(&snap, &[Accept]);
    assert_eq!(run.intents(), []);
    assert_eq!((run.screen(), run.focused()), ("system", Some("Shut down")));
    // Back does nothing: the question stays, with the focus where it was.
    run.step(&snap, &[Accept]);
    assert_eq!(run.screen(), "confirm-action");
    run.step(&snap, &[Back]);
    assert_eq!(run.intents(), []);
    assert_eq!(
        (run.screen(), run.focused()),
        ("confirm-action", Some("Cancel"))
    );
    run.step(&snap, &[Right, Back]);
    assert_eq!(run.intents(), []);
    assert_eq!(
        (run.screen(), run.focused()),
        ("confirm-action", Some("Shut down"))
    );
}

#[test]
fn only_right_then_accept_sends_the_action_of_the_row_once() {
    let mut run = Run::new();
    let snap = with_system(None);
    run.step(&snap, &TO_SYSTEM);
    run.step(&snap, &[Down, Accept]);
    assert_eq!(run.screen(), "confirm-action");
    assert_eq!(run.labels().first().copied(), Some("Restart NEPTRON?"));
    run.step(&snap, &[Right]);
    assert_eq!(run.focused(), Some("Restart"));
    assert_eq!(run.intents(), []);
    run.step(&snap, &[Accept, Accept]);
    assert_eq!(
        run.intents(),
        [Intent::Action(REBOOT)],
        "the second accept reaches the box after the confirm, which takes only back"
    );
    assert_eq!(run.screen(), "confirm-action/working");
    assert_eq!(run.labels()[..2], ["Restart", "Restarting..."]);
    run.step(&snap, &[Accept]);
    assert_eq!(run.intents(), []);
    assert_eq!(run.screen(), "confirm-action/working");
}

#[test]
fn a_confirmed_question_shows_what_happens_with_no_buttons() {
    let mut run = Run::new();
    let snap = with_system(None);
    run.step(&snap, &TO_SYSTEM);
    run.step(&snap, &[Down, Down, Accept, Right, Accept]);
    assert_eq!(run.intents(), [Intent::Action(SHUT_DOWN)]);
    assert_eq!(run.screen(), "confirm-action/working");
    assert_eq!(run.labels()[..2], ["Shut down", "Shutting down..."]);
    let buttons = run
        .frame
        .tree
        .rows()
        .filter(|r| r.widget == crate::WidgetKind::Button)
        .count();
    assert_eq!(buttons, 0);
    assert!(hints(&run).is_empty());
    run.step(&snap, &[Accept, Down, Right]);
    assert_eq!(run.intents(), [], "the box takes nothing but back");
    assert_eq!(run.screen(), "confirm-action/working");
    // An app that does not end the run leaves no box the player cannot
    // close.
    run.step(&snap, &[Back]);
    assert_eq!(run.intents(), []);
    assert_eq!((run.screen(), run.focused()), ("system", Some("Shut down")));
}

#[test]
fn a_row_that_goes_away_or_is_disabled_closes_its_question() {
    let mut run = Run::new();
    let snap = with_system(None);
    run.step(&snap, &TO_SYSTEM);
    run.step(&snap, &[Down, Accept, Right]);
    assert_eq!(run.screen(), "confirm-action");
    let disabled = with_system(Some("Not during a game"));
    run.step(&disabled, &[]);
    assert_eq!(run.screen(), "system", "no question over a disabled row");
    run.step(&snap, &[]);
    assert_eq!(run.screen(), "system", "the old question stays closed");
    run.step(&disabled, &[Accept]);
    assert_eq!(run.intents(), [], "a disabled row asks nothing");
    run.step(&snap, &[Accept]);
    assert_eq!(
        run.intents(),
        [],
        "a new question, with the focus on Cancel"
    );
    assert_eq!(run.focused(), Some("Cancel"));
    let mut gone = with_system(None);
    gone.settings.rows.clear();
    run.step(&gone, &[Right, Accept]);
    assert_eq!(run.intents(), []);
    run.step(&snap, &[]);
    assert_eq!(run.screen(), "system");
}

#[test]
fn a_disabled_system_row_opens_no_question() {
    let mut run = Run::new();
    let snap = with_system(Some("Not during a game"));
    run.step(&snap, &TO_SYSTEM);
    run.step(&snap, &[Down, Accept, Down, Accept]);
    assert_eq!(run.intents(), []);
    assert_eq!(run.screen(), "system");
    let values: Vec<_> = run
        .frame
        .tree
        .rows()
        .filter(|r| r.widget == crate::WidgetKind::SettingsList)
        .map(|r| (r.value, r.kind))
        .collect();
    let disabled = (Some("Not during a game"), Some(crate::RowKind::Disabled));
    let page = (None, Some(crate::RowKind::Page));
    assert_eq!(
        values,
        [page, disabled, disabled, page],
        "the BIOS files and Advanced pages change nothing at once, so they stay enabled"
    );
}

#[test]
fn the_advanced_row_is_last_in_the_machine_panel_and_opens_its_page() {
    use super::scenes::screen_buffer_row;
    let mut run = Run::new();
    let mut snap = with_system(Some("Not during a game"));
    run.step(&snap, &TO_SYSTEM);
    run.step(&snap, &[Down, Down, Down]);
    assert_eq!(run.focused(), Some("Advanced"));
    run.step(&snap, &[Accept]);
    assert_eq!(
        run.intents(),
        [Intent::LoadSettings {
            page: super::ADVANCED_PAGE
        }]
    );
    snap.settings = SettingsPage::new(super::ADVANCED_PAGE, "Advanced", vec![screen_buffer_row(0)]);
    run.step(&snap, &[]);
    assert_eq!(run.screen(), super::ADVANCED_SCREEN);
    assert_eq!(title(&run), ("Settings > Machine > Advanced", None));
    assert_eq!(run.focused(), Some("Screen buffer"));
    run.step(&snap, &[Accept]);
    assert!(
        run.labels()
            .iter()
            .any(|l| super::picture_texts::SCREEN_BUFFER_HELP.starts_with(*l)),
        "the list of the values shows the help: {:?}",
        run.labels()
    );
    run.step(&snap, &[Back]);
    assert_eq!(run.focused(), Some("Screen buffer"));
    run.step(&snap, &[Back]);
    snap = with_system(Some("Not during a game"));
    run.step(&snap, &[]);
    assert_eq!((run.screen(), run.focused()), ("system", Some("Advanced")));
}

/// The help box of the portrait menu holds 2 lines of 34 characters, and
/// the help line wraps with `text::wrap`.
#[test]
fn the_help_of_the_screen_buffer_row_fits_two_lines_of_34_characters() {
    const HELP_LINE_CHARS: u32 = 34;
    let lines: Vec<&str> = crate::text::wrap(
        super::picture_texts::SCREEN_BUFFER_HELP,
        HELP_LINE_CHARS * crate::font::ADVANCE,
    )
    .collect();
    assert_eq!(
        lines,
        [
            "Linear can fix a faulty picture.",
            "It applies at the next start."
        ]
    );
}

#[test]
fn a_page_takes_no_more_actions_in_the_frame_of_a_game_change() {
    let (mut run, first, video) = video_menu(None);
    run.step(&video, &[Down, Accept]);
    assert_eq!(run.screen(), "options");
    // One frame: choose the refresh rate "60 Hz", then Back.
    run.step(&video, &[Down, Down, Down, Accept, Back]);
    assert_eq!(run.intents(), [force_60(Level::Game)]);
    assert_eq!(
        run.screen(),
        "quick-menu/video",
        "the Back of that frame is dropped"
    );

    // The app applies the change and the confirm dialog opens over the page.
    let mut pending = with_force_60(&video);
    pending.confirm = Some(PendingConfirm::new(ConfirmId(7), "60 Hz", 10 * SECOND_NS));
    run.step(&pending, &[]);
    assert_eq!(run.screen(), "confirm");
    // The player reverts: the row shows the old value again.
    run.step(&pending, &[Accept]);
    assert_eq!(run.intents(), [Intent::RevertMode]);
    run.step(&video, &[]);
    assert_eq!(run.screen(), "quick-menu/video");
    run.step(&video, &[Back]);
    run.step(&first, &[Back]);
    assert_eq!(
        run.intents(),
        [Intent::Resume],
        "a reverted change is not asked about"
    );
}

/// The Input panel with four players, as the app gives it.
fn input_snapshot(mut snap: Snapshot) -> Snapshot {
    snap.settings = SettingsPage::new(
        super::INPUT_PAGE,
        "Input",
        super::scenes::input_rows(
            ["Pad A", "Pad B", "USB Joystick (generic)", "None"],
            &["Pad E"],
        ),
    );
    snap
}

#[test]
fn open_panel_shows_the_input_panel_with_the_focus_on_the_row_of_the_pad() {
    let mut run = Run::new();
    let empty = with_systems();
    run.step(&empty, &[]);
    let key = Some(crate::snapshot::SettingKey(43));
    assert!(run.screens.open_panel(super::INPUT_PAGE, key));
    run.step(&empty, &[]);
    assert_eq!(run.screen(), "input");
    assert_eq!(
        run.intents(),
        [Intent::LoadSettings {
            page: super::INPUT_PAGE
        }]
    );
    let snap = input_snapshot(with_systems());
    run.step(&snap, &[]);
    assert_eq!(title(&run), ("Settings > Input", None));
    assert_eq!(run.focused(), Some("Player 3"));
    run.step(&snap, &[Down]);
    assert_eq!(run.focused(), Some("Player 4"), "the player moves on");
    run.step(&snap, &[Back]);
    assert_eq!((run.screen(), run.focused()), ("settings", Some("Input")));
    run.step(&snap, &[Back]);
    assert_eq!(
        (run.screen(), run.focused()),
        ("home", Some("Nintendo Entertainment System")),
        "the home screen keeps its place"
    );
}

#[test]
fn open_panel_on_the_panel_on_show_moves_its_focus_and_a_lost_row_gives_the_first() {
    let mut run = Run::new();
    let snap = input_snapshot(with_systems());
    run.step(&snap, &super::scenes::TO_INPUT);
    run.step(&snap, &[Down, Down, Down, Down]);
    assert_eq!(run.focused(), Some("Extra controller"));
    let depth = run.screens.depth();
    assert!(
        run.screens
            .open_panel(super::INPUT_PAGE, Some(crate::snapshot::SettingKey(42)))
    );
    run.step(&snap, &[]);
    assert_eq!(run.screens.depth(), depth, "no second panel");
    assert_eq!(run.focused(), Some("Player 2"));
    assert!(
        run.screens
            .open_panel(super::INPUT_PAGE, Some(crate::snapshot::SettingKey(999)))
    );
    run.step(&snap, &[]);
    assert_eq!(run.focused(), Some("Player 1"));
}

#[test]
fn open_panel_works_over_the_quick_menu_and_never_over_a_running_game() {
    let mut run = Run::new();
    let game = in_game();
    run.step(&game, &[]);
    assert_eq!(run.screen(), "game");
    let key = Some(crate::snapshot::SettingKey(41));
    assert!(!run.screens.open_panel(super::INPUT_PAGE, key));
    run.step(&game, &[Menu]);
    assert_eq!(run.screen(), "quick-menu");
    assert!(run.screens.open_panel(super::INPUT_PAGE, key));
    run.step(&input_snapshot(in_game()), &[]);
    assert_eq!(run.screen(), "input");
    assert_eq!(run.focused(), Some("Player 1"));
    assert!(
        !run.screens.open_panel(super::DISPLAY_PAGE, None),
        "the display panel has a screen of its own"
    );
    assert!(!run.screens.open_panel(super::VIDEO_PAGE, None), "no panel");
}

#[test]
fn open_panel_from_an_open_settings_page_closes_the_screens_above_it_and_stacks_no_second() {
    let mut run = Run::new();
    let snap = with_audio();
    run.step(&snap, &TO_AUDIO);
    assert_eq!(run.screen(), "audio");
    let depth = run.screens.depth();
    let key = Some(crate::snapshot::SettingKey(43));
    assert!(run.screens.open_panel(super::INPUT_PAGE, key));
    run.step(&snap, &[]);
    assert_eq!(run.screen(), "input");
    assert_eq!(run.screens.depth(), depth, "Input took the place of Audio");
    assert_eq!(title(&run), ("Settings > Input", None));
    run.step(&input_snapshot(with_systems()), &[]);
    assert_eq!(run.focused(), Some("Player 3"));
    run.step(&snap, &[Back]);
    assert_eq!((run.screen(), run.focused()), ("settings", Some("Input")));
}

#[test]
fn open_panel_from_a_page_of_the_quick_menu_keeps_the_quick_menu() {
    let mut run = Run::new();
    let game = in_game();
    run.step(&game, &[]);
    run.step(&game, &TO_VIDEO);
    let deep = run.screen();
    assert_ne!(deep, "quick-menu");
    assert!(run.screens.open_panel(super::INPUT_PAGE, None));
    run.step(&input_snapshot(in_game()), &[]);
    assert_eq!(run.screen(), "input");
    assert_eq!(run.focused(), Some("Player 1"));
    run.step(&game, &[Back]);
    assert_eq!(run.screen(), "settings");
    run.step(&game, &[Back]);
    assert_eq!(
        run.screen(),
        deep,
        "the page the player was on is still under it"
    );
}

fn mapping(id: u32, stage: MappingStage) -> PadMapping {
    PadMapping::new(
        crate::snapshot::MappingId(id),
        "USB Joystick",
        stage,
        10_000_000_000,
    )
}

fn prompt_stage() -> MappingStage {
    MappingStage::Step {
        prompt: "Press Up".to_owned(),
        step: 1,
        steps: 20,
        note: String::new(),
    }
}

fn incomplete_stage() -> MappingStage {
    MappingStage::Incomplete {
        message: "Missing: Left, B.".to_owned(),
    }
}

fn shared_stage() -> MappingStage {
    MappingStage::Shared {
        title: "Button 4 is L".to_owned(),
        message: "Swap: Button 4 is R, Button 5 is L.".to_owned(),
    }
}

#[test]
fn the_guided_mapping_takes_every_action_and_back_cancels_it() {
    let mut run = Run::new();
    let mut snap = with_systems();
    snap.notices = vec![Notice::new(NoticeId(1), "A notice", NoticeKind::Info)];
    snap.pad_mapping = Some(mapping(1, prompt_stage()));
    run.step(&snap, &[Up, Down, Left, Right, Accept, Menu]);
    assert_eq!(run.screen(), "pad-mapping");
    assert_eq!(run.intents(), [], "the prompt takes no action but back");
    assert!(run.labels().contains(&"Press Up"), "{:?}", run.labels());
    assert!(
        run.labels().contains(&"No input: cancel in 10 s"),
        "{:?}",
        run.labels()
    );
    run.step(&snap, &[Back, Back]);
    assert_eq!(
        run.intents(),
        [Intent::CancelPadMapping],
        "one answer per frame"
    );
    snap.pad_mapping = None;
    run.step(&snap, &[]);
    assert_eq!(run.screen(), "notice", "the notice waited under it");
}

#[test]
fn an_accept_right_after_the_trial_opens_keeps_the_map() {
    let mut run = Run::new();
    let mut snap = with_systems();
    snap.pad_mapping = Some(mapping(1, MappingStage::Trial));
    run.step(&snap, &[]);
    assert_eq!(run.screen(), "pad-mapping/trial");
    assert_eq!(run.focused(), Some("Keep"));
    run.step(&snap, &[Accept]);
    assert_eq!(run.intents(), [Intent::KeepPadMapping]);
}

#[test]
fn back_in_the_trial_gives_the_old_map_back_at_any_focus() {
    for keys in [vec![], vec![Left], vec![Left, Left]] {
        let mut run = Run::new();
        let mut snap = with_systems();
        snap.pad_mapping = Some(mapping(1, MappingStage::Trial));
        run.step(&snap, &keys);
        run.step(&snap, &[Back, Accept]);
        assert_eq!(run.intents(), [Intent::CancelPadMapping], "{keys:?}");
    }
}

#[test]
fn redo_starts_the_steps_again_and_the_next_trial_opens_on_keep() {
    let mut run = Run::new();
    let mut snap = with_systems();
    snap.pad_mapping = Some(mapping(1, MappingStage::Trial));
    run.step(&snap, &[Left]);
    assert_eq!(run.focused(), Some("Redo"));
    run.step(&snap, &[Accept]);
    assert_eq!(run.intents(), [Intent::RedoPadMapping]);
    snap.pad_mapping = Some(mapping(1, prompt_stage()));
    run.step(&snap, &[]);
    snap.pad_mapping = Some(mapping(1, MappingStage::Trial));
    run.step(&snap, &[]);
    assert_eq!(run.focused(), Some("Keep"));
}

#[test]
fn the_kind_picker_opens_on_its_kind_and_gives_the_chosen_one() {
    use crate::snapshot::DrawKind;
    let mut run = Run::new();
    let mut snap = with_systems();
    snap.pad_mapping = Some(mapping(
        1,
        MappingStage::Kind {
            focus: DrawKind::Stick8,
            note: "Proposed",
        },
    ));
    run.step(&snap, &[]);
    assert_eq!(run.screen(), "pad-mapping/kind");
    assert_eq!(run.focused(), Some("8-button stick"));
    run.step(&snap, &[Down, Down, Down]);
    assert_eq!(run.focused(), Some("Other"), "the list ends there");
    run.step(&snap, &[Up, Up, Accept]);
    assert_eq!(run.intents(), [Intent::ChoosePadKind(DrawKind::Stick6)]);
    run.step(&snap, &[Up, Up, Up, Up]);
    assert_eq!(run.focused(), Some("Gamepad"));
    run.step(&snap, &[Back]);
    assert_eq!(run.intents(), [Intent::CancelPadMapping]);
}

#[test]
fn the_question_of_an_input_with_a_letter_offers_cancel_and_swap() {
    let mut run = Run::new();
    let mut snap = with_systems();
    snap.pad_mapping = Some(mapping(1, shared_stage()));
    run.step(&snap, &[]);
    assert_eq!(buttons(&run), ["Cancel", "Swap"]);
    assert_eq!(run.focused(), Some("Cancel"));
    run.step(&snap, &[Right, Right, Accept]);
    assert_eq!(run.intents(), [Intent::SwapPadInput]);
}

#[test]
fn a_map_below_the_minimum_offers_to_map_what_is_missing() {
    let mut run = Run::new();
    let mut snap = with_systems();
    snap.pad_mapping = Some(mapping(1, incomplete_stage()));
    run.step(&snap, &[Right, Accept]);
    assert_eq!(run.screen(), "pad-mapping/incomplete");
    assert_eq!(run.intents(), [Intent::MapMissingControls]);
    assert!(!run.labels().contains(&"Keep"), "{:?}", run.labels());
}

#[test]
fn the_guided_mapping_shows_over_a_running_game() {
    let mut run = Run::new();
    let mut snap = with_systems();
    snap.session = Some(crate::snapshot::SessionInfo::new(
        crate::snapshot::GameId(1),
        "Astro Racer",
    ));
    run.step(&snap, &[]);
    assert!(!run.screens.shows_ui());
    snap.pad_mapping = Some(mapping(1, prompt_stage()));
    run.step(&snap, &[]);
    assert!(run.screens.shows_ui());
    assert_eq!(run.screen(), "pad-mapping");
}

#[test]
fn open_panel_from_the_deepest_stack_with_no_settings_page_fills_it_and_comes_back() {
    let mut run = Run::new();
    let list = with_systems();
    run.step(&list, &[Accept]);
    assert_eq!(run.screen(), "games");
    let mut game = in_game();
    run.step(&game, &[]);
    run.step(&game, &TO_VIDEO);
    game.settings = super::scenes::video_page();
    run.step(&game, &[]);
    run.step(&game, &[Accept]);
    assert_eq!(run.screen(), "options");
    // Home, the game list, the game, the quick menu, its video page and
    // the options of a row: the Settings page and the panel take the two
    // places left, and nothing closes.
    assert_eq!(run.screens.depth(), super::MAX_DEPTH - 2);
    assert!(run.screens.open_panel(super::INPUT_PAGE, None));
    run.step(&input_snapshot(in_game()), &[]);
    assert_eq!(run.screen(), "input");
    assert_eq!(run.screens.depth(), super::MAX_DEPTH);
    run.step(&game, &[Back]);
    assert_eq!((run.screen(), run.focused()), ("settings", Some("Input")));
    run.step(&game, &[Back]);
    assert_eq!(run.screen(), "options", "nothing under the panel closed");
}

/// Home, the arcade list, the versions of a game, the game, the quick
/// menu, its video page and the options of a row: the deepest stack with
/// no Settings page, seven screens. Returns the snapshot of the game.
fn deepest_stack_with_versions(run: &mut Run) -> Snapshot {
    use super::scenes::{ARCADE, arcade_rows, with_arcade};
    let mut list = with_arcade();
    run.step(&list, &[Accept]);
    let rows = arcade_rows();
    list.games = GameWindow::new(GameSource::System(ARCADE), 0, rows.len(), rows);
    run.step(&list, &[Down, Accept]);
    assert_eq!(run.screen(), "games");
    let mut game = in_game();
    run.step(&game, &[]);
    run.step(&game, &TO_VIDEO);
    game.settings = super::scenes::video_page();
    run.step(&game, &[]);
    run.step(&game, &[Accept]);
    assert_eq!(run.screen(), "options");
    assert_eq!(run.screens.depth(), super::MAX_DEPTH - 1);
    game
}

#[test]
fn open_panel_from_the_deepest_stack_closes_the_screens_above_the_quick_menu() {
    let mut run = Run::new();
    let game = deepest_stack_with_versions(&mut run);
    assert!(run.screens.open_panel(super::INPUT_PAGE, None));
    run.step(&input_snapshot(in_game()), &[]);
    assert_eq!(run.screen(), "input", "the panel is on show");
    assert_eq!(run.screens.take_open_failure(), None);
    assert_eq!(run.screens.depth(), super::MAX_DEPTH);
    run.step(&game, &[Back]);
    assert_eq!((run.screen(), run.focused()), ("settings", Some("Input")));
    run.step(&game, &[Back]);
    assert_ne!(run.screen(), "options", "the options closed to make room");
}

#[test]
fn open_panel_on_a_full_stack_opens_the_panel_from_its_settings_page() {
    let mut run = Run::new();
    let mut game = deepest_stack_with_versions(&mut run);
    run.step(&game, &[Back]);
    run.step(&game, &[Back]);
    assert_eq!(run.screen(), "quick-menu");
    game = in_game();
    run.step(&game, &[]);
    assert_eq!(run.focused(), Some("Picture"));
    run.step(&game, &[Down, Accept, Accept]);
    game.settings = with_display().settings;
    run.step(&game, &[]);
    assert_eq!(run.screen(), "display");
    run.step(&game, &[Down, Down, Accept]);
    assert_eq!(run.screen(), "options");
    assert_eq!(run.screens.depth(), super::MAX_DEPTH, "the stack is full");
    assert!(run.screens.open_panel(super::INPUT_PAGE, None));
    run.step(&input_snapshot(in_game()), &[]);
    assert_eq!(run.screen(), "input");
    assert_eq!(run.screens.take_open_failure(), None);
    assert_eq!(run.screens.depth(), super::MAX_DEPTH - 1);
}

#[test]
fn a_panel_that_cannot_open_is_reported() {
    let mut run = Run::new();
    let list = with_systems();
    run.step(&list, &[]);
    assert!(run.screens.open_panel(super::INPUT_PAGE, None));
    // A game starts before the next frame: no panel over a running game.
    run.step(&in_game(), &[]);
    assert_eq!(run.screen(), "game");
    assert_eq!(run.screens.take_open_failure(), Some(super::INPUT_PAGE));
    assert_eq!(run.screens.take_open_failure(), None, "once");
}

/// A reason wider than half the row shows "Not available" in the row, so
/// the label never clips; the help line gives the reason in full, with a
/// period.
#[test]
fn a_long_reason_shows_not_available_in_the_row_and_in_full_below() {
    let mut run = Run::new();
    let mut snap = with_display();
    let long = "A reason far too long to fit in half of the row";
    for row in &mut snap.settings.rows {
        if let SettingValue::Choice { options, .. } = &mut row.value
            && row.key == STYLE
        {
            options[1] = ChoiceOption::new("Native").unavailable(long);
            options[2] = ChoiceOption::new("2x").unavailable("Short");
        }
    }
    run.step(&snap, &TO_DISPLAY);
    run.step(&snap, &[Down, Down, Accept]);
    let rows: Vec<_> = run
        .frame
        .tree
        .rows()
        .filter(|r| r.widget == crate::WidgetKind::List)
        .map(|r| (r.label, r.value))
        .collect();
    assert_eq!(rows[1], ("Native", Some("Not available")));
    assert_eq!(rows[2], ("2x", Some("Short")));
    assert!(run.frame.tree.rows().all(|r| !r.clipped));
    run.step(&snap, &[Down]);
    assert_eq!(run.focused(), Some("Native"));
    let help = run.labels().join(" ");
    assert!(help.contains(&format!("Not available. {long}.")), "{help}");
}

#[test]
fn the_screensaver_covers_the_screen_and_takes_no_action() {
    let mut run = Run::new();
    let mut snap = with_systems();
    run.step(&snap, &[Down]);
    let focus = run.focused().map(str::to_owned);
    snap.screensaver = Some(0);
    run.step(&snap, &[Accept, Down, Back, Menu]);
    assert_eq!(run.screen(), crate::screensaver::SCREENSAVER_SCREEN);
    assert!(run.labels().is_empty());
    assert!(
        !run.intents()
            .iter()
            .any(|i| matches!(i, Intent::LoadGames { .. }))
    );
    snap.screensaver = None;
    run.step(&snap, &[]);
    assert_eq!(run.screen(), "home");
    assert_eq!(run.focused().map(str::to_owned), focus);
}

#[test]
fn the_screensaver_covers_a_notice_that_shows_again_after_it() {
    let mut run = Run::new();
    let mut snap = with_systems();
    snap.notices = vec![Notice::new(NoticeId(1), "Scan done.", NoticeKind::Info)];
    run.step(&snap, &[]);
    assert_eq!(run.screen(), "notice");
    snap.screensaver = Some(5);
    run.step(&snap, &[Accept]);
    assert_eq!(run.screen(), crate::screensaver::SCREENSAVER_SCREEN);
    assert!(run.intents().is_empty());
    snap.screensaver = None;
    run.step(&snap, &[]);
    assert_eq!(run.screen(), "notice");
}

/// Turns the canvas to portrait and back under the screen on show: the
/// screen, its focused row and the rows in view stay, in both forms.
fn turn_and_back(run: &mut Run, snap: &Snapshot) {
    use crate::metrics::Form;
    run.step(snap, &[]);
    let (screen, focused) = (run.screen(), run.focused().map(str::to_owned));
    assert!(focused.is_some(), "{screen}: a row has the focus");
    for form in [Form::Portrait, Form::Landscape] {
        run.screens.set_form(form);
        assert_eq!(run.screens.form(), form);
        run.step(snap, &[]);
        assert_eq!(run.screen(), screen, "{form:?}");
        assert_eq!(
            run.focused().map(str::to_owned),
            focused,
            "{screen} {form:?}"
        );
        let canvas = run.screens.metrics().canvas;
        let focus = run.frame.tree.focused().map(|r| r.rect);
        let inside = focus.is_some_and(|r| {
            r.x >= 0
                && r.y >= 0
                && r.x as u32 + r.w <= canvas.width()
                && r.y as u32 + r.h <= canvas.height()
        });
        assert!(
            inside,
            "{screen} {form:?}: the focused row is on the canvas"
        );
    }
}

#[test]
fn a_change_of_form_keeps_the_screen_and_its_cursor_on_every_screen_kind() {
    let mut run = Run::new();
    let snap = with_systems();
    run.step(&snap, &[Down, Down]);
    assert_eq!(run.screen(), "home");
    turn_and_back(&mut run, &snap);

    let (mut run, snap) = snes_list();
    run.step(&snap, &[Down; 30]);
    assert_eq!(run.screen(), "games");
    turn_and_back(&mut run, &snap);

    let mut run = Run::new();
    let snap = with_display();
    run.step(&snap, &super::scenes::TO_SETTINGS);
    run.step(&snap, &[Down, Down]);
    assert_eq!(run.screen(), "settings");
    turn_and_back(&mut run, &snap);

    let mut run = Run::new();
    let snap = with_display();
    run.step(&snap, &TO_DISPLAY);
    run.step(&snap, &[Down, Down, Down]);
    assert_eq!(run.screen(), "display");
    turn_and_back(&mut run, &snap);
    run.step(&snap, &[Up, Accept]);
    assert_eq!(run.screen(), "options");
    turn_and_back(&mut run, &snap);

    let mut run = Run::new();
    let snap = with_audio();
    run.step(&snap, &TO_AUDIO);
    run.step(&snap, &[Down]);
    assert_eq!(run.screen(), "audio");
    turn_and_back(&mut run, &snap);

    let mut run = Run::new();
    let mut snap = in_game();
    run.step(&snap, &[]);
    run.step(&snap, &[Menu, Down, Down]);
    assert_eq!(run.screen(), "quick-menu");
    turn_and_back(&mut run, &snap);
    run.step(&snap, &[Down, Down, Accept]);
    snap.settings = video_page();
    run.step(&snap, &[Down]);
    assert_eq!(run.screen(), "quick-menu/video");
    turn_and_back(&mut run, &snap);
}

#[test]
fn the_same_form_lays_nothing_out_again() {
    use crate::metrics::Form;
    let mut run = Run::new();
    let snap = with_systems();
    run.step(&snap, &[Down]);
    let before = run.frame.scene.clone();
    run.screens.set_form(Form::Landscape);
    run.step(&snap, &[]);
    assert_eq!(run.frame.scene, before);
}

#[test]
fn a_system_page_opens_at_the_system_level_from_the_global_settings() {
    use super::option_scenes::{BIOS, NEO_GEO_PAGE, neo_geo_rows, with_systems_panel};
    use super::scenes::TO_SYSTEMS;
    let mut run = Run::new();
    let mut snap = with_systems_panel();
    run.step(&snap, &TO_SYSTEMS);
    assert!(
        run.labels().ends_with(&["Neo Geo", "PlayStation"]),
        "{:?}",
        run.labels()
    );
    run.step(&snap, &[Accept]);
    assert_eq!(run.intents(), [Intent::LoadSettings { page: NEO_GEO_PAGE }]);
    snap.settings = SettingsPage::new(NEO_GEO_PAGE, "Neo Geo", neo_geo_rows());
    run.step(&snap, &[]);
    assert!(
        run.labels().ends_with(&["Controller type", "BIOS"]),
        "{:?}",
        run.labels()
    );
    run.step(&snap, &[Down, Accept]);
    assert_eq!(run.screen(), "options");
    run.step(&snap, &[Up, Accept]);
    assert_eq!(
        run.intents(),
        [Intent::SetValue {
            key: BIOS,
            level: Level::System,
            value: Value::Choice(3),
        }],
        "a page row that names the system level writes there"
    );
}

#[test]
fn the_restart_notice_offers_later_first_and_restart_second() {
    use super::option_scenes::restart_notice_of;
    let (mut run, mut snap) = snes_list();
    snap.notices = vec![
        restart_notice_of(NoticeId(7)),
        restart_notice_of(NoticeId(8)),
    ];
    run.step(&snap, &[]);
    assert_eq!(run.screen(), "notice");
    let labels = run.labels();
    assert!(
        labels.contains(&"Later") && labels.contains(&"Restart"),
        "{labels:?}"
    );
    assert_eq!(run.focused(), Some("Later"));
    run.step(&snap, &[Accept]);
    assert_eq!(run.intents(), [Intent::DismissNotice(NoticeId(7))]);
    run.step(&snap, &[Right, Accept]);
    assert_eq!(run.intents(), [Intent::AcceptNotice(NoticeId(8))]);
}

mod states {
    //! The pages of the save states: the picture of the focused slot, the
    //! date in the value column, and the menu that the app closes after a
    //! load.

    use super::*;
    use crate::scene::DrawCommand;
    use crate::screens::scenes::{LOAD_STATE_PAGE, quick_rows, state_card, state_rows};
    use crate::snapshot::{ActionId, MenuItem, SettingKey};

    /// The quick menu with a Load state row, and the Load state page.
    fn load_page() -> (Run, Snapshot, Snapshot) {
        let mut run = Run::new();
        let mut first = in_game();
        let mut rows = quick_rows();
        rows.insert(
            2,
            MenuItem::new(
                SettingKey(0x0600),
                "Load state",
                SettingValue::Page(LOAD_STATE_PAGE),
            ),
        );
        first.settings = SettingsPage::new(QUICK_MENU_PAGE, "Quick menu", rows);
        run.step(&first, &[]);
        run.step(&first, &[Menu, Down, Down, Accept]);
        assert_eq!(
            run.intents(),
            [Intent::LoadSettings {
                page: LOAD_STATE_PAGE
            }]
        );
        let mut page = first.clone();
        page.settings = SettingsPage::new(LOAD_STATE_PAGE, "Load state", state_rows(false));
        run.step(&page, &[]);
        (run, first, page)
    }

    fn images(run: &Run) -> Vec<(crate::geom::Rect, Vec<u32>)> {
        run.frame
            .scene
            .commands()
            .iter()
            .filter_map(|c| match *c {
                DrawCommand::Image { rect, span } => {
                    Some((rect, run.frame.scene.pixels(span).to_vec()))
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_focused_slot_shows_its_picture_and_its_date() {
        let (mut run, _, page) = load_page();
        assert_eq!(run.focused(), Some("Slot 1"));
        let shown = images(&run);
        assert_eq!(shown.len(), 1);
        assert_eq!((shown[0].0.w, shown[0].0.h), (64, 48));
        assert_eq!(shown[0].1, state_card(0).pixels());
        let row = run.frame.tree.focused().expect("a focused row");
        assert_eq!(row.value, Some("02 Dec 14:30"));
        run.step(&page, &[Down]);
        assert_eq!(images(&run)[0].1, state_card(0x30).pixels());
        run.step(&page, &[Down, Down]);
        assert_eq!(run.focused(), Some("Slot 4"));
        assert!(
            images(&run).is_empty(),
            "a slot with no picture shows an empty frame"
        );
    }

    #[test]
    fn accept_on_a_slot_sends_its_action_and_a_disabled_slot_sends_nothing() {
        let (mut run, _, page) = load_page();
        run.step(&page, &[Accept]);
        assert_eq!(run.intents(), [Intent::Action(ActionId(0x0301))]);
        run.step(&page, &[Down, Down, Down, Accept]);
        assert!(run.intents().is_empty(), "slot 4 cannot load");
    }

    #[test]
    fn leave_menu_closes_the_page_and_the_quick_menu_as_resume_does() {
        let (mut run, _, page) = load_page();
        assert!(run.screens.leave_menu());
        run.step(&page, &[]);
        assert_eq!(run.intents(), [Intent::Resume]);
        assert!(!run.screens.shows_ui());
        assert_eq!(run.screen(), "game");
        assert!(!run.screens.leave_menu(), "no quick menu is open");
        run.step(&page, &[]);
        assert!(run.intents().is_empty());
    }

    /// The Save state page, opened from the quick menu, with the focus on
    /// slot 1.
    fn save_page() -> (Run, Snapshot) {
        use crate::screens::scenes::SAVE_STATE_PAGE;
        let mut run = Run::new();
        let mut snap = in_game();
        let mut rows = quick_rows();
        rows.insert(
            2,
            MenuItem::new(
                SettingKey(0x0600),
                "Save state",
                SettingValue::Page(SAVE_STATE_PAGE),
            ),
        );
        snap.settings = SettingsPage::new(QUICK_MENU_PAGE, "Quick menu", rows);
        run.step(&snap, &[]);
        run.step(&snap, &[Menu, Down, Down, Accept]);
        snap.settings = SettingsPage::new(SAVE_STATE_PAGE, "Save state", state_rows(true));
        run.step(&snap, &[]);
        assert_eq!(run.focused(), Some("Slot 1"));
        (run, snap)
    }

    /// [`save_page`] with the box after the confirm of a replace of slot 1
    /// on show.
    fn replacing_slot_1() -> (Run, Snapshot) {
        let (mut run, snap) = save_page();
        run.step(&snap, &[Accept]);
        assert_eq!(run.screen(), "confirm-action");
        run.step(&snap, &[Right, Accept]);
        assert_eq!(run.intents(), [Intent::Action(ActionId(0x0301))]);
        assert_eq!(run.screen(), "confirm-action/working");
        assert_eq!(run.labels()[..2], ["Slot 1", "Saving..."]);
        (run, snap)
    }

    #[test]
    fn the_replace_box_closes_when_the_app_answers_the_save() {
        let (mut run, snap) = replacing_slot_1();
        run.step(&snap, &[]);
        assert_eq!(
            run.screen(),
            "confirm-action/working",
            "no answer: the box stays over the enabled row"
        );
        let mut answered = snap.clone();
        answered.action_done = vec![ActionId(0x0301)];
        run.step(&answered, &[]);
        assert_eq!(run.screen(), "page");
        assert_eq!(run.focused(), Some("Slot 1"));
        assert_eq!(run.intents(), []);
        run.step(&snap, &[]);
        assert_eq!(run.screen(), "page", "the old box stays closed");
    }

    #[test]
    fn the_answer_of_another_action_leaves_the_box() {
        let (mut run, mut snap) = replacing_slot_1();
        snap.action_done = vec![ActionId(0x0302)];
        run.step(&snap, &[]);
        assert_eq!(run.screen(), "confirm-action/working");
    }

    /// While the save works, the row of the slot is disabled and has no
    /// question: the box keeps its texts until the answer.
    #[test]
    fn the_box_keeps_its_texts_while_the_row_is_busy() {
        let (mut run, mut snap) = replacing_slot_1();
        snap.settings.rows[0] = MenuItem::new(
            SettingKey(0x0501),
            "Slot 1",
            SettingValue::Action(ActionId(0x0301)),
        )
        .unavailable("Saving...");
        run.step(&snap, &[]);
        assert_eq!(run.screen(), "confirm-action/working");
        assert_eq!(run.labels()[..2], ["Slot 1", "Saving..."]);
        snap.settings.rows = state_rows(true);
        snap.action_done = vec![ActionId(0x0301)];
        run.step(&snap, &[]);
        assert_eq!(run.screen(), "page");
    }

    /// Two actions that end in one frame: the snapshot holds both answers,
    /// and the box of either closes.
    #[test]
    fn two_answers_in_one_snapshot_close_the_box_of_either() {
        let (mut run, mut snap) = replacing_slot_1();
        snap.action_done = vec![ActionId(0x0302), ActionId(0x0301)];
        run.step(&snap, &[]);
        assert_eq!(run.screen(), "page");
    }

    /// The answer of an earlier save of slot 1 comes in the update in which
    /// the player confirms a new replace of slot 1: the new box stays.
    #[test]
    fn an_answer_closes_no_box_that_opens_in_the_same_update() {
        let (mut run, mut snap) = save_page();
        snap.action_done = vec![ActionId(0x0301)];
        run.step(&snap, &[Accept, Right, Accept]);
        assert_eq!(run.intents(), [Intent::Action(ActionId(0x0301))]);
        assert_eq!(run.screen(), "confirm-action/working");
        snap.action_done.clear();
        run.step(&snap, &[]);
        assert_eq!(run.screen(), "confirm-action/working");
    }

    /// The page is loaded again while the save works and has no rows yet:
    /// the box draws its own texts and stays.
    #[test]
    fn the_box_draws_and_stays_while_the_page_has_no_rows() {
        let (mut run, mut snap) = replacing_slot_1();
        snap.settings.rows.clear();
        run.step(&snap, &[]);
        assert_eq!(run.screen(), "confirm-action/working");
        assert_eq!(run.labels()[..2], ["Slot 1", "Saving..."]);
    }

    #[test]
    fn a_picture_of_a_wrong_size_is_refused() {
        assert!(crate::snapshot::RowPicture::new(65, 1, vec![0; 65]).is_none());
        assert!(crate::snapshot::RowPicture::new(2, 2, vec![0; 3]).is_none());
    }
}

/// The Display panel whose Output options ask a confirm, but for the
/// option in use, `VGA-1`.
fn with_asked_output() -> Snapshot {
    let mut snap = with_display();
    for row in &mut snap.settings.rows {
        if let SettingValue::Choice { index, options } = &mut row.value
            && row.key == super::scenes::OUTPUT
        {
            for (i, option) in options.iter_mut().enumerate() {
                if i != *index {
                    *option = option.clone().with_confirm(
                        "Change the output?",
                        "The machine restarts.",
                        "Restarting...",
                    );
                }
            }
        }
    }
    snap
}

#[test]
fn an_option_with_a_question_asks_it_with_the_focus_on_cancel() {
    let mut run = Run::new();
    let snap = with_asked_output();
    run.step(&snap, &TO_DISPLAY);
    run.step(&snap, &[Accept, Down, Accept]);
    assert_eq!(run.intents(), []);
    assert_eq!(run.screen(), "confirm-action");
    assert_eq!(run.focused(), Some("Cancel"));
    assert_eq!(
        run.labels()[..4],
        [
            "Change the output?",
            "The machine restarts.",
            "Cancel",
            "HDMI-A-1"
        ]
    );
    assert_eq!(hints(&run), ["Accept: choose"]);
    run.step(&snap, &[Accept]);
    assert_eq!(run.intents(), []);
    assert_eq!((run.screen(), run.focused()), ("options", Some("HDMI-A-1")));
    run.step(&snap, &[Accept]);
    assert_eq!(run.screen(), "confirm-action");
    run.step(&snap, &[Back]);
    assert_eq!(run.intents(), []);
    assert_eq!(
        (run.screen(), run.focused()),
        ("confirm-action", Some("Cancel"))
    );
}

#[test]
fn only_the_second_button_applies_the_option_once() {
    let mut run = Run::new();
    let snap = with_asked_output();
    run.step(&snap, &TO_DISPLAY);
    run.step(&snap, &[Accept, Up, Accept, Right]);
    assert_eq!(run.focused(), Some("Auto"));
    assert_eq!(run.intents(), []);
    run.step(&snap, &[Accept, Accept]);
    assert_eq!(
        run.intents(),
        [Intent::SetValue {
            key: super::scenes::OUTPUT,
            level: Level::Global,
            value: Value::Choice(0),
        }],
        "the second accept reaches the box after the confirm, which takes only back"
    );
    assert_eq!(run.screen(), "confirm-action/working");
    assert_eq!(run.labels()[..2], ["Auto", "Restarting..."]);
    assert!(hints(&run).is_empty());
    // A run that does not end leaves no box the player cannot close.
    run.step(&snap, &[Back]);
    assert_eq!(run.intents(), []);
    assert_eq!(run.screen(), "options");
}

#[test]
fn a_new_notice_after_the_option_was_sent_closes_the_box() {
    let mut run = Run::new();
    let mut snap = with_asked_output();
    run.step(&snap, &TO_DISPLAY);
    run.step(&snap, &[Accept, Up, Accept, Right, Accept]);
    assert_eq!(run.intents().len(), 1);
    run.step(&snap, &[]);
    assert_eq!(run.screen(), "confirm-action/working", "the run ends soon");
    snap.notices = vec![notice(1, "The change failed.")];
    run.step(&snap, &[]);
    assert_eq!(run.screen(), "notice");
    snap.notices.clear();
    run.step(&snap, &[]);
    assert_eq!(run.screen(), "options", "the failed change closed the box");
    assert_eq!(run.intents(), []);
}

#[test]
fn the_option_in_use_and_an_option_with_no_question_ask_nothing() {
    let mut run = Run::new();
    let snap = with_asked_output();
    run.step(&snap, &TO_DISPLAY);
    run.step(&snap, &[Accept, Accept]);
    assert_eq!(run.intents(), [], "the option in use changes nothing");
    assert_eq!(run.screen(), "display");
    let plain = with_display();
    run.step(&plain, &[Accept, Down, Accept]);
    assert_eq!(
        run.intents(),
        [Intent::SetValue {
            key: super::scenes::OUTPUT,
            level: Level::Global,
            value: Value::Choice(2),
        }]
    );
    assert_eq!(run.screen(), "display");
}

#[test]
fn an_option_that_loses_its_question_or_goes_away_closes_it() {
    let mut run = Run::new();
    let snap = with_asked_output();
    run.step(&snap, &TO_DISPLAY);
    run.step(&snap, &[Accept, Down, Accept]);
    assert_eq!(run.screen(), "confirm-action");
    run.step(&with_display(), &[]);
    assert_eq!(run.screen(), "options", "no question with no confirm");
    run.step(&snap, &[Accept]);
    assert_eq!(run.screen(), "confirm-action");
    let mut disabled = with_asked_output();
    for row in &mut disabled.settings.rows {
        if let SettingValue::Choice { options, .. } = &mut row.value
            && row.key == super::scenes::OUTPUT
        {
            options[2] = options[2].clone().unavailable("Not now");
        }
    }
    run.step(&disabled, &[]);
    assert_eq!(
        run.screen(),
        "options",
        "no question over a disabled option"
    );
    run.step(&disabled, &[Accept]);
    assert_eq!(run.intents(), []);
    assert_eq!(run.screen(), "options");
}

#[test]
fn the_home_title_shows_the_version_in_dim_after_one_space() {
    let theme = Theme::default();
    let mut run = Run::new();
    let mut snap = with_systems();
    snap.version = "0.2.0-dev";
    run.step(&snap, &[]);
    let scene = &run.frame.scene;
    let texts: Vec<(i32, i32, crate::geom::Color, &str)> = scene
        .commands()
        .iter()
        .filter_map(|c| match *c {
            crate::DrawCommand::Text { x, y, color, span } => Some((x, y, color, scene.text(span))),
            _ => None,
        })
        .collect();
    let find = |want: &str| texts.iter().find(|t| t.3 == want).copied();
    let name = find("NEPTRON").expect("the title");
    let mark = find("v").expect("the mark of the version");
    let version = find("0.2.0-dev").expect("the version");
    let advance = crate::font::ADVANCE as i32;
    assert_eq!(mark.0, name.0 + 8 * advance, "one space after NEPTRON");
    assert_eq!(version.0, mark.0 + advance);
    assert_eq!((mark.1, version.1), (name.1, name.1));
    assert_eq!(
        (mark.2, version.2),
        (theme.colors.text_dim, theme.colors.text_dim)
    );
    assert_eq!(
        title(&run),
        ("NEPTRON", None),
        "the tree row does not change"
    );

    snap.version = "";
    run.step(&snap, &[]);
    let scene = &run.frame.scene;
    assert!(!scene.commands().iter().any(|c| matches!(
        *c,
        crate::DrawCommand::Text { span, .. } if scene.text(span) == "v"
    )));
}

/// How back acts in a kind of dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BackRule {
    /// Two buttons or more: back does nothing.
    Nothing,
    /// One button: back does what accept on it does.
    AsAccept,
    /// The confirm of a display change: back reverts at once.
    Reverts,
}

/// One kind of dialog: how to open it, its safe choice, and what accept on
/// the safe choice sends.
struct DialogCase {
    name: &'static str,
    open: fn() -> (Run, Snapshot),
    safe: &'static str,
    back: BackRule,
    accept: fn() -> Vec<Intent>,
}

fn open_system_question() -> (Run, Snapshot) {
    let mut run = Run::new();
    let snap = with_system(None);
    run.step(&snap, &TO_SYSTEM);
    run.step(&snap, &[Down, Down, Accept]);
    (run, snap)
}

fn open_option_question() -> (Run, Snapshot) {
    let mut run = Run::new();
    let snap = with_asked_output();
    run.step(&snap, &TO_DISPLAY);
    run.step(&snap, &[Accept, Down, Accept]);
    (run, snap)
}

fn open_keep_prompt() -> (Run, Snapshot) {
    let (mut run, snap) = force_60_and_back();
    run.step(&snap, &[Back]);
    (run, snap)
}

fn open_notice(notice: Notice) -> (Run, Snapshot) {
    let (mut run, mut snap) = snes_list();
    snap.notices = vec![notice];
    run.step(&snap, &[]);
    (run, snap)
}

fn open_mapping(stage: MappingStage) -> (Run, Snapshot) {
    let mut run = Run::new();
    let mut snap = with_systems();
    snap.pad_mapping = Some(mapping(1, stage));
    run.step(&snap, &[]);
    (run, snap)
}

/// The trial of a controller map: the one dialog that opens on its last
/// button. Its countdown gives the old map back with no answer.
const TRIAL: &str = "pad-mapping/trial";

/// Every kind of dialog of the UI. A new kind joins this table, and the
/// test over the scenes below fails for a dialog screen that is not here.
const DIALOGS: &[DialogCase] = &[
    DialogCase {
        name: "confirm-action",
        open: open_system_question,
        safe: "Cancel",
        back: BackRule::Nothing,
        accept: Vec::new,
    },
    DialogCase {
        name: "confirm-action (an option)",
        open: open_option_question,
        safe: "Cancel",
        back: BackRule::Nothing,
        accept: Vec::new,
    },
    DialogCase {
        name: "quick-menu/keep",
        open: open_keep_prompt,
        safe: "This game",
        back: BackRule::Nothing,
        accept: || vec![Intent::Resume],
    },
    DialogCase {
        name: "notice (a choice)",
        open: || open_notice(notice(1, "Start anyway?").with_choice("Start")),
        safe: "Cancel",
        back: BackRule::Nothing,
        accept: || vec![Intent::DismissNotice(NoticeId(1))],
    },
    DialogCase {
        name: "notice (a choice named Later)",
        open: || {
            open_notice(
                notice(1, "Restart the game now?")
                    .with_cancel("Later")
                    .with_choice("Restart"),
            )
        },
        safe: "Later",
        back: BackRule::Nothing,
        accept: || vec![Intent::DismissNotice(NoticeId(1))],
    },
    DialogCase {
        name: "notice",
        open: || open_notice(notice(1, "The scan found 12 new games.")),
        safe: "OK",
        back: BackRule::AsAccept,
        accept: || vec![Intent::DismissNotice(NoticeId(1))],
    },
    DialogCase {
        name: "pad-mapping/shared",
        open: || open_mapping(shared_stage()),
        safe: "Cancel",
        back: BackRule::Nothing,
        accept: || vec![Intent::CancelPadMapping],
    },
    DialogCase {
        name: "pad-mapping/incomplete",
        open: || open_mapping(incomplete_stage()),
        safe: "Cancel",
        back: BackRule::Nothing,
        accept: || vec![Intent::CancelPadMapping],
    },
    DialogCase {
        name: TRIAL,
        open: || open_mapping(MappingStage::Trial),
        safe: "Cancel",
        back: BackRule::Reverts,
        accept: || vec![Intent::CancelPadMapping],
    },
    DialogCase {
        name: "confirm",
        open: || confirming(10 * SECOND_NS),
        safe: "Revert",
        back: BackRule::Reverts,
        accept: || vec![Intent::RevertMode],
    },
    DialogCase {
        name: "confirm (no time left)",
        open: || confirming(0),
        safe: "Revert",
        back: BackRule::AsAccept,
        accept: || vec![Intent::RevertMode],
    },
];

/// The buttons of the dialog on screen, left to right.
fn buttons(run: &Run) -> Vec<&str> {
    run.frame
        .tree
        .rows()
        .filter(|r| r.widget == crate::WidgetKind::Button)
        .map(|r| r.label)
        .collect()
}

#[test]
fn every_dialog_opens_on_its_safe_choice_and_back_never_chooses() {
    for case in DIALOGS {
        let name = case.name;
        assert!(
            case.back != BackRule::Reverts || ["confirm", TRIAL].contains(&dialog_screen(name)),
            "{name}: back may choose only in the two dialogs with a countdown that reverts"
        );
        let (mut run, snap) = (case.open)();
        let screen = run.screen();
        let labels: Vec<String> = buttons(&run).into_iter().map(str::to_owned).collect();
        assert_eq!(
            labels.first().map(String::as_str),
            Some(case.safe),
            "{name}: {labels:?}"
        );
        if name == TRIAL {
            assert_eq!(run.focused(), Some("Keep"), "{name}: the focus at open");
            run.step(&snap, &vec![Left; labels.len()]);
        }
        assert_eq!(
            run.focused(),
            Some(case.safe),
            "{name}: the focus is on the choice that changes nothing"
        );
        if case.back == BackRule::Nothing {
            let shown = hints(&run);
            assert!(
                shown.iter().all(|h| !h.contains("Back")),
                "{name}: no hint of back in {shown:?}"
            );
        }
        assert_eq!(
            case.back == BackRule::AsAccept,
            labels.len() == 1,
            "{name}: one button and only one closes on back"
        );
        match case.back {
            BackRule::Nothing => {
                for focus in 0..labels.len() {
                    run.step(&snap, &[Back, Back]);
                    assert_eq!(run.intents(), [], "{name}: back on {focus}");
                    assert_eq!(run.screen(), screen, "{name}: back on {focus}");
                    assert_eq!(
                        run.focused(),
                        labels.get(focus).map(String::as_str),
                        "{name}"
                    );
                    run.step(&snap, &[Right]);
                }
                let back_to_safe = vec![Left; labels.len()];
                run.step(&snap, &back_to_safe);
                assert_eq!(run.focused(), Some(case.safe), "{name}");
            }
            BackRule::AsAccept => {
                let (mut other, snap) = (case.open)();
                other.step(&snap, &[Back]);
                assert_eq!(other.intents(), (case.accept)(), "{name}: back");
            }
            BackRule::Reverts => {
                let (mut other, snap) = (case.open)();
                other.step(&snap, &[Right, Back]);
                assert_eq!(other.intents(), (case.accept)(), "{name}: back");
            }
        }
        for action in [Menu, Up, Down] {
            run.step(&snap, &[action]);
            assert_eq!(run.intents(), [], "{name}: {action:?}");
            assert_eq!(run.focused(), Some(case.safe), "{name}: {action:?}");
        }
        run.step(&snap, &[Accept]);
        assert_eq!(
            run.intents(),
            (case.accept)(),
            "{name}: accept on the safe choice"
        );
    }
}

/// The screen id of each kind of dialog in [`DIALOGS`].
fn dialog_screen(name: &str) -> &str {
    name.split(' ').next().unwrap_or(name)
}

/// Every scene that shows a dialog shows a kind of [`DIALOGS`], with the
/// safe choice of that kind as its first button. So a new dialog cannot
/// come in without its row in the table, and the test above.
#[test]
fn every_dialog_of_the_scenes_is_in_the_table_with_its_safe_choice_first() {
    let theme = Theme::default();
    let mut frame = UiFrame::new();
    let mut seen = std::collections::BTreeSet::new();
    for scene in crate::registry::scenes() {
        // The template of the widget shows the widget alone, with no use.
        if scene.name.starts_with("widgets/") {
            continue;
        }
        frame.clear();
        (scene.build)(&mut frame, &theme, crate::metrics::Form::Landscape);
        let first = frame
            .tree
            .rows()
            .find(|r| r.widget == crate::WidgetKind::Button)
            .map(|r| r.label);
        let Some(first) = first else {
            continue;
        };
        let screen = frame.tree.screen();
        let safe: Vec<&str> = DIALOGS
            .iter()
            .filter(|c| dialog_screen(c.name) == screen)
            .map(|c| c.safe)
            .collect();
        assert!(
            !safe.is_empty(),
            "{}: the dialog screen {screen:?} is not in DIALOGS",
            scene.name
        );
        assert!(
            safe.contains(&first),
            "{}: the first button {first:?} is no safe choice of {screen:?}",
            scene.name
        );
        seen.insert(screen);
    }
    for case in DIALOGS {
        assert!(
            seen.contains(dialog_screen(case.name)),
            "{}: no scene shows this kind of dialog",
            case.name
        );
    }
}

/// The places that read `UiAction::Back` in each screen file that holds a
/// [`crate::widgets::Dialog`], each for a state where no dialog takes the
/// actions: the option list itself, a page with no rows, the prompt of the
/// mapping of a controller, and the wait of the quick menu after `Quit game`. A new
/// place fails this test: back in a dialog belongs to `Dialog::handle`.
#[test]
fn no_screen_reads_back_for_a_dialog() {
    let expected = [
        ("options.rs", 1),
        ("overlays.rs", 0),
        ("pad_mapping.rs", 1),
        ("page.rs", 1),
        ("quick_menu.rs", 1),
    ];
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/screens");
    let mut checked = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("the screens folder") {
        let path = entry.expect("an entry").path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_owned();
        if !name.ends_with(".rs") || name == "tests.rs" {
            continue;
        }
        let source = std::fs::read_to_string(&path).expect("a screen source");
        assert!(
            !source.contains("UiAction::*") && !source.contains("UiAction::{"),
            "{name}: import UiAction, not its variants, so this test sees each back"
        );
        if !source.contains("Dialog") {
            continue;
        }
        let places = source.matches("UiAction::Back").count();
        let allowed = expected
            .iter()
            .find(|(file, _)| *file == name)
            .map(|(_, count)| *count);
        assert_eq!(
            Some(places),
            allowed,
            "{name} holds a dialog and reads back in {places} places"
        );
        checked.push(name);
    }
    checked.sort();
    let mut files: Vec<&str> = expected.iter().map(|(file, _)| *file).collect();
    files.sort_unstable();
    assert_eq!(checked, files);
}

/// The quick menu on the Controls page of a game with an action that the
/// game set, one at its default, and a disabled reset.
fn action_page() -> (Run, Snapshot) {
    use super::layout_scenes::{STICK8, STREET, open};
    use crate::snapshot::{ActionButton, ActionId};
    let row = |key: u32, words: &str, letter: &str, level| {
        let button = ActionButton {
            letter: letter.to_owned(),
            place: "top row 3".to_owned(),
        };
        MenuItem::new(SettingKey(key), words, SettingValue::Action(ActionId(key)))
            .with_button(button, level)
    };
    let reset = SettingValue::Action(ActionId(7003));
    let rows = vec![
        row(7001, "Strong Punch", "R", Level::Game),
        row(7002, "Weak Punch", "", Level::Default),
        MenuItem::new(SettingKey(7003), "Reset this game", reset)
            .with_confirm("Reset?", "The buttons are removed.", "Resetting...")
            .with_go("Reset"),
    ];
    let mut run = Run::new();
    let form = crate::metrics::Form::Landscape;
    let names = (STREET, STICK8);
    let (screens, snap) = open(&mut run.frame, &Theme::default(), form, names, rows);
    run.screens = screens;
    (run, snap)
}

#[test]
fn an_action_row_opens_its_change_and_menu_removes_only_a_set_button() {
    use crate::snapshot::ActionId;
    let (mut run, snap) = action_page();
    assert_eq!(run.focused(), Some("Strong Punch"));
    run.step(&snap, &[Accept]);
    assert!(run.intents().contains(&Intent::Action(ActionId(7001))));
    run.step(&snap, &[Menu]);
    let reset = Intent::ResetValue {
        key: SettingKey(7001),
        level: Level::Game,
    };
    assert!(run.intents().contains(&reset), "{:?}", run.intents());
    run.step(&snap, &[Down]);
    run.step(&snap, &[Menu]);
    let sent = run.intents();
    assert!(
        !sent.iter().any(|i| matches!(i, Intent::ResetValue { .. })),
        "a default has nothing to remove: {sent:?}"
    );
}

#[test]
fn a_reset_asks_with_its_own_word_and_opens_on_cancel() {
    use crate::snapshot::ActionId;
    let (mut run, snap) = action_page();
    run.step(&snap, &[Down, Down, Accept]);
    run.step(&snap, &[]);
    assert_eq!(run.focused(), Some("Cancel"));
    assert!(run.labels().contains(&"Reset"));
    run.step(&snap, &[Right, Accept]);
    assert!(run.intents().contains(&Intent::Action(ActionId(7003))));
}

/// The first page of the quick menu of a game whose buttons `names`
/// changed, after back.
fn leaving_with(names: &[&str]) -> (Run, Snapshot) {
    let (mut run, mut snap) = quick_menu();
    if let Some(session) = &mut snap.session {
        session.changed_controls = names.iter().map(|&n| n.to_owned()).collect();
    }
    run.step(&snap, &[]);
    run.step(&snap, &[Back]);
    (run, snap)
}

#[test]
fn changed_buttons_ask_for_their_level_and_a_wider_one_moves_them() {
    for (moves, level) in [(0, Level::Game), (1, Level::System), (2, Level::Global)] {
        let (mut run, snap) = leaving_with(&["Strong Punch"]);
        assert_eq!(run.screen(), "quick-menu/keep");
        for _ in 0..moves {
            run.step(&snap, &[Right]);
        }
        run.step(&snap, &[Accept]);
        let sent = run.intents();
        assert_eq!(
            sent.contains(&Intent::KeepControls(level)),
            level != Level::Game,
            "{sent:?}"
        );
        assert!(sent.contains(&Intent::Resume));
    }
    let (run, _) = leaving_with(&[]);
    assert!(run.intents().contains(&Intent::Resume), "nothing to ask");
}

#[test]
fn the_keep_prompt_names_three_changes_and_counts_the_others() {
    let long = "Heavy attack with the left arm";
    let (run, _) = leaving_with(&[long, long, long, "Jump", "Run"]);
    let text = run.labels().join(" ");
    assert_eq!(text.matches("Heavy").count(), 3, "{text}");
    assert!(text.contains("and 2 more."), "{text}");
    assert!(!text.contains("Jump"), "{text}");
    let (run, _) = leaving_with(&["Jump", "Run"]);
    let text = run.labels().join(" ");
    assert!(text.contains("Changed: Jump, Run."), "{text}");
}
