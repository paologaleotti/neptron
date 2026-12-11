//! The layout of the scanout buffers that the setting `display.scanout`
//! asks for. The app reads it once, when it opens the display.

use std::path::Path;

use neptron_kms::ScanoutLayout;
use neptron_settings::{DISPLAY_SCANOUT, Schema, Storage, Target, Value};

/// The layout that the global file in the settings folder `config` asks
/// for. A folder or a file that cannot be read gives the default.
pub fn scanout_setting(config: &Path) -> ScanoutLayout {
    let schema = Schema::builtin();
    let global = Storage::new(config).load(&schema, Target::Global).ok();
    scanout_layout(
        global
            .as_ref()
            .and_then(|l| l.parsed.layer.get(DISPLAY_SCANOUT)),
    )
}

/// The layout of a value of `display.scanout`: `linear` asks for linear
/// buffers; no value, `auto` and any other value give the rule of the
/// plane.
pub fn scanout_layout(value: Option<&Value>) -> ScanoutLayout {
    match value {
        Some(Value::Text(text)) if text == "linear" => ScanoutLayout::Linear,
        _ => ScanoutLayout::Auto,
    }
}

/// The log line of the scanout buffers at open (`neptron_kms::scanout_line`)
/// and, when the setting asked for linear buffers, the key that asked.
pub fn scanout_open_line(asked: &[u64], modifier: Option<u64>, layout: ScanoutLayout) -> String {
    let line = neptron_kms::scanout_line(asked, modifier);
    match layout {
        ScanoutLayout::Linear => format!("{line} by the setting {DISPLAY_SCANOUT}"),
        ScanoutLayout::Auto => line,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_asks_for_linear_buffers() {
        assert_eq!(
            scanout_layout(Some(&Value::Text("linear".to_owned()))),
            ScanoutLayout::Linear
        );
    }

    #[test]
    fn no_value_auto_and_any_other_value_give_the_rule_of_the_plane() {
        assert_eq!(scanout_layout(None), ScanoutLayout::Auto);
        for value in [
            Value::Text("auto".to_owned()),
            Value::Text("Linear".to_owned()),
            Value::Text("tiled".to_owned()),
            Value::Bool(true),
            Value::Int(1),
        ] {
            assert_eq!(
                scanout_layout(Some(&value)),
                ScanoutLayout::Auto,
                "{value:?}"
            );
        }
    }

    #[test]
    fn the_open_line_names_the_setting_only_when_it_asked_for_linear() {
        let asked = [neptron_kms::MOD_LINEAR];
        let modifier = Some(neptron_kms::MOD_LINEAR);
        assert_eq!(
            scanout_open_line(&asked, modifier, ScanoutLayout::Linear),
            "scanout buffers linear (0x0), asked for [linear] by the setting display.scanout"
        );
        assert_eq!(
            scanout_open_line(&asked, modifier, ScanoutLayout::Auto),
            "scanout buffers linear (0x0), asked for [linear]"
        );
    }

    #[test]
    fn the_global_file_gives_the_layout_and_a_missing_one_the_default() {
        let dir = std::env::temp_dir().join(format!("neptron-scanout-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(dir.join("global.toml"), "[display]\nscanout = \"linear\"\n")
            .expect("write");
        assert_eq!(scanout_setting(&dir), ScanoutLayout::Linear);
        std::fs::write(dir.join("global.toml"), "[display]\nscanout = \"auto\"\n").expect("write");
        assert_eq!(scanout_setting(&dir), ScanoutLayout::Auto);
        std::fs::remove_dir_all(&dir).expect("remove");
        assert_eq!(scanout_setting(&dir), ScanoutLayout::Auto);
    }
}
