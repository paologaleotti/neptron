//! The icons of the rows of the scene fixtures. The app gives each row its
//! icon by setting key or by row identity, and the UI never picks an icon
//! from a label. The fixtures have no schema, so they give the icon of the
//! same row by its label, as the app shows it. A test of the app checks
//! this table against the rows of its real pages
//! ([`fixture_row_icon`], [`fixture_row_labels`]).

use crate::icons::Icon;
use crate::snapshot::{MenuItem, PageId, SettingsPage};

use super::SYSTEMS_PAGE;
use super::option_scenes::{GAME_OPTIONS_PAGE, NEO_GEO_PAGE, PLAYSTATION_PAGE};
use super::scenes::BIOS_FILES_PAGE;

/// The icon that the scene fixtures give to the row `label`, from its label
/// alone: for the scene fixtures and the drift test of the app only.
pub fn fixture_row_icon(label: &str) -> Option<Icon> {
    if let Some(icon) = LABEL_ICONS.iter().find(|(l, _)| *l == label) {
        return Some(icon.1);
    }
    if label.starts_with("Address ") {
        return Some(Icon::Port);
    }
    if label.starts_with("Disc ") {
        return Some(Icon::Disc);
    }
    None
}

/// The labels of the table of [`fixture_row_icon`], for the drift test of
/// the app.
pub fn fixture_row_labels() -> impl Iterator<Item = &'static str> {
    LABEL_ICONS.iter().map(|(label, _)| *label)
}

/// A page of a scene, with the icon of each row as the app gives it. The
/// BIOS files page and the slot pages get no icon.
pub(super) fn scene_page(page: PageId, title: &str, rows: Vec<MenuItem>) -> SettingsPage {
    let mut page = SettingsPage::new(page, title, rows);
    fill_icons(&mut page);
    page
}

/// Gives each row of `page` with no icon the icon that the app gives it:
/// for a row that a scene adds to a page after [`scene_page`].
pub(super) fn fill_icons(page: &mut SettingsPage) {
    let Some(id) = page.page.filter(|p| *p != BIOS_FILES_PAGE) else {
        return;
    };
    for row in &mut page.rows {
        row.icon = row.icon.or_else(|| icon_of(id, &row.label));
    }
}

/// The icon of the row `label` on `page`, or `None` for a data row: a slot,
/// a button of a controller.
fn icon_of(page: PageId, label: &str) -> Option<Icon> {
    if let Some(icon) = fixture_row_icon(label) {
        return Some(icon);
    }
    match page {
        SYSTEMS_PAGE if label != "None yet" => Some(Icon::System),
        NEO_GEO_PAGE | PLAYSTATION_PAGE | GAME_OPTIONS_PAGE => Some(Icon::Options),
        _ => None,
    }
}

const LABEL_ICONS: &[(&str, Icon)] = &[
    ("Video output", Icon::VideoOutput),
    ("Interlace", Icon::Interlace),
    ("Screen type", Icon::ScreenType),
    ("TV standard", Icon::TvStandard),
    ("60 Hz games", Icon::RefreshRate),
    ("Orientation", Icon::Orientation),
    ("Picture shape", Icon::PictureShape),
    ("Picture style", Icon::PictureStyle),
    ("Refresh rate", Icon::RefreshRate),
    ("Scanlines", Icon::Scanlines),
    ("Scanline strength", Icon::ScanlineStrength),
    ("Flicker filter", Icon::FlickerFilter),
    ("Screensaver", Icon::Screensaver),
    ("Screensaver after", Icon::Timer),
    ("Grid pattern", Icon::Grid),
    ("Picture position", Icon::Position),
    ("Keep this picture", Icon::Ok),
    ("Try my settings again", Icon::Restart),
    ("Screen buffer", Icon::Buffer),
    ("Volume", Icon::Volume),
    ("Audio output", Icon::Headphones),
    ("Player 1", Icon::Input),
    ("Player 2", Icon::Input),
    ("Player 3", Icon::Input),
    ("Player 4", Icon::Input),
    ("Extra controller", Icon::ExtraPad),
    ("Keyboard", Icon::Keyboard),
    ("Hold Start for menu", Icon::Timer),
    ("Test controller", Icon::Joystick),
    ("Map buttons", Icon::MapButtons),
    ("Kind", Icon::Layout),
    ("Controls", Icon::MapButtons),
    ("Layout", Icon::Layout),
    ("Reset layout", Icon::Undo),
    ("Controller type", Icon::Joystick),
    ("Internal resolution", Icon::Resolution),
    ("BIOS", Icon::File),
    ("Rescan games", Icon::Scan),
    ("Address", Icon::Port),
    ("Machine name", Icon::Name),
    ("Name at next start", Icon::Name),
    ("Name in use", Icon::Name),
    ("Local name", Icon::Name),
    ("Warning", Icon::Warning),
    ("Share", Icon::Share),
    ("Windows", Icon::Computer),
    ("macOS, Linux", Icon::Computer),
    ("Share user", Icon::User),
    ("Share password", Icon::Key),
    ("BIOS files", Icon::File),
    ("Restart", Icon::Restart),
    ("Shut down", Icon::Power),
    ("Format share", Icon::Format),
    ("Advanced", Icon::Advanced),
    ("Resume", Icon::Resume),
    ("Quit game", Icon::Quit),
    ("Game options", Icon::Options),
    ("Picture", Icon::PictureStyle),
    ("Disc", Icon::Disc),
    ("Save state", Icon::Save),
    ("Load state", Icon::Load),
    ("Undo load", Icon::Undo),
    ("Continue next time", Icon::Bookmark),
    ("Settings", Icon::Settings),
    ("Game rotation", Icon::Rotation),
    ("This game", Icon::Game),
    ("This system", Icon::System),
];
