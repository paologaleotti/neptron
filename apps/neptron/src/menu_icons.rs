//! The icon of each setting row, by the key of the setting
//! (`docs/spec/menu-icons.md`). A row that holds no setting gets its icon
//! where its page builds it.

use neptron_settings::{
    AUDIO_OUTPUT, AUDIO_VOLUME, CONTROLS_LAYOUT, DISPLAY_FLICKER_FILTER, DISPLAY_INTERLACE,
    DISPLAY_INTERNAL_RESOLUTION, DISPLAY_MONITOR, DISPLAY_ORIENTATION, DISPLAY_OUTPUT,
    DISPLAY_PANEL_SCALE, DISPLAY_PICTURE_H, DISPLAY_PICTURE_V, DISPLAY_PICTURE_WIDTH,
    DISPLAY_REFRESH_POLICY, DISPLAY_ROTATION, DISPLAY_SCANLINE_STRENGTH, DISPLAY_SCANLINES,
    DISPLAY_SCANOUT, DISPLAY_SCREENSAVER, DISPLAY_SCREENSAVER_MINUTES, DISPLAY_STYLE, DISPLAY_TV,
    DISPLAY_TV_60HZ_GAMES, DISPLAY_TV_WIDTH, DISPLAY_VERTICAL, GAME_RESUME_ON_START,
    INPUT_MENU_HOLD_START_SECONDS, INPUT_PAD_TYPE, NETWORK_NAME,
};
use neptron_ui::icons::Icon;

/// The icon of the row of the setting `key`, or `None` for a key with no
/// row in this table.
pub fn setting_icon(key: &str) -> Option<Icon> {
    SETTING_ICONS
        .iter()
        .find(|(known, _)| *known == key)
        .map(|(_, icon)| *icon)
}

/// The icon of each setting. A new setting with a row needs a line here: a
/// test fails for a setting that the menus show and that has no icon.
const SETTING_ICONS: &[(&str, Icon)] = &[
    (DISPLAY_OUTPUT, Icon::VideoOutput),
    (DISPLAY_INTERLACE, Icon::Interlace),
    (DISPLAY_MONITOR, Icon::ScreenType),
    (DISPLAY_TV, Icon::TvStandard),
    (DISPLAY_TV_60HZ_GAMES, Icon::RefreshRate),
    (DISPLAY_ORIENTATION, Icon::Orientation),
    (DISPLAY_TV_WIDTH, Icon::PictureShape),
    (DISPLAY_STYLE, Icon::PictureStyle),
    (DISPLAY_REFRESH_POLICY, Icon::RefreshRate),
    (DISPLAY_SCANLINES, Icon::Scanlines),
    (DISPLAY_SCANLINE_STRENGTH, Icon::ScanlineStrength),
    (DISPLAY_FLICKER_FILTER, Icon::FlickerFilter),
    (DISPLAY_SCREENSAVER, Icon::Screensaver),
    (DISPLAY_SCREENSAVER_MINUTES, Icon::Timer),
    (DISPLAY_ROTATION, Icon::Rotation),
    (DISPLAY_SCANOUT, Icon::Buffer),
    (DISPLAY_INTERNAL_RESOLUTION, Icon::Resolution),
    (DISPLAY_PANEL_SCALE, Icon::PanelScaling),
    (DISPLAY_VERTICAL, Icon::Orientation),
    (DISPLAY_PICTURE_H, Icon::Position),
    (DISPLAY_PICTURE_V, Icon::Position),
    (DISPLAY_PICTURE_WIDTH, Icon::PictureShape),
    (AUDIO_VOLUME, Icon::Volume),
    (AUDIO_OUTPUT, Icon::Headphones),
    (INPUT_MENU_HOLD_START_SECONDS, Icon::Timer),
    (INPUT_PAD_TYPE, Icon::Joystick),
    (CONTROLS_LAYOUT, Icon::Layout),
    (NETWORK_NAME, Icon::Name),
    (GAME_RESUME_ON_START, Icon::Bookmark),
];

#[cfg(test)]
mod tests {
    use neptron_settings::{DisplayClass, Schema};

    use super::*;

    #[test]
    fn every_setting_that_a_menu_shows_has_an_icon() {
        for entry in Schema::builtin().entries() {
            let shown = [DisplayClass::Crt, DisplayClass::FlatPanel, DisplayClass::Tv]
                .into_iter()
                .any(|class| entry.shown(class));
            if shown {
                assert!(
                    setting_icon(entry.key).is_some(),
                    "the setting {} ({}) has no icon",
                    entry.key,
                    entry.label
                );
            }
        }
    }

    #[test]
    fn every_line_of_the_table_is_a_setting_of_the_schema_once() {
        let schema = Schema::builtin();
        for (i, (key, _)) in SETTING_ICONS.iter().enumerate() {
            assert!(schema.get(key).is_some(), "{key} is not in the schema");
            assert!(
                SETTING_ICONS[..i].iter().all(|(k, _)| k != key),
                "{key} is there twice"
            );
        }
    }
}
