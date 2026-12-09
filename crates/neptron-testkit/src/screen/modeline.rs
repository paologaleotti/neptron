//! `screen modeline CASE...`: the mode on the wire of stored cases, one
//! JSON line each, for a check that compares it with a real display.

use neptron_types::Modeline;

use super::cli::GoldenCase;
use super::gate::gate_cases;
use super::json::{Json, object};
use super::run::{RunError, Tables, pattern_of, wire_of};

/// The stored case `name` with its display and the mode its display read
/// back, as one JSON object: `case`, `display` and `mode`, `null` when the
/// case shows no picture. The keys of `mode` are the fields of
/// [`Modeline`].
///
/// # Errors
///
/// [`ModelineError`] for a name that is not a stored case, or a case that
/// does not run.
pub fn stored_modeline(tables: &Tables, name: &str) -> Result<Json, ModelineError> {
    let (case_name, display, gpu, source, sets) = stored_case(name)?;
    let case = tables.named_case_on(display, gpu, source, sets)?;
    let wire = wire_of(&case, &pattern_of(&case.source))?;
    let mode = wire
        .shown
        .map_or(Json::Null, |shown| mode_json(&shown.mode));
    Ok(object([
        ("case", Json::Str(case_name.to_owned())),
        ("display", Json::Str(display.to_owned())),
        ("mode", mode),
    ]))
}

/// Why `screen modeline` gives no line.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ModelineError {
    /// The name is not a stored case.
    #[error("{0:?} is not a stored case of the screen simulator (screen gate lists them)")]
    Unknown(String),
    /// The case does not run.
    #[error(transparent)]
    Run(#[from] RunError),
}

fn stored_case(name: &str) -> Result<GoldenCase, ModelineError> {
    gate_cases()
        .into_iter()
        .find(|case| case.0 == name)
        .ok_or_else(|| ModelineError::Unknown(name.to_owned()))
}

fn mode_json(m: &Modeline) -> Json {
    let int = |v: u32| Json::Int(i128::from(v));
    let short = |v: u16| Json::Int(i128::from(v));
    object([
        ("pclock_hz", int(m.pclock_hz)),
        ("hactive", short(m.hactive)),
        ("hsync_start", short(m.hsync_start)),
        ("hsync_end", short(m.hsync_end)),
        ("htotal", short(m.htotal)),
        ("vactive", short(m.vactive)),
        ("vsync_start", short(m.vsync_start)),
        ("vsync_end", short(m.vsync_end)),
        ("vtotal", short(m.vtotal)),
        ("interlace", Json::Bool(m.interlace)),
        ("doublescan", Json::Bool(m.doublescan)),
        ("hsync_positive", Json::Bool(m.hsync_positive)),
        ("vsync_positive", Json::Bool(m.vsync_positive)),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::workspace_root;

    #[test]
    fn a_stored_case_gives_its_display_and_every_field_of_its_mode() {
        let tables = Tables::load(&workspace_root()).unwrap();
        let line = stored_modeline(&tables, "neogeo-generic_15").unwrap();
        assert_eq!(
            line.get("case"),
            Some(&Json::Str("neogeo-generic_15".into()))
        );
        assert_eq!(line.get("display"), Some(&Json::Str("generic_15".into())));
        let mode = line.get("mode").unwrap();
        let Json::Object(fields) = mode else {
            panic!("no mode: {line:?}");
        };
        let keys: Vec<&str> = fields.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            keys,
            [
                "pclock_hz",
                "hactive",
                "hsync_start",
                "hsync_end",
                "htotal",
                "vactive",
                "vsync_start",
                "vsync_end",
                "vtotal",
                "interlace",
                "doublescan",
                "hsync_positive",
                "vsync_positive",
            ]
        );
        // The values of the run by hand of OP-122: 30.393 MHz, 1520 of
        // 1938, 224 of 265.
        assert_eq!(mode.get("pclock_hz"), Some(&Json::Int(30_393_000)));
        assert_eq!(mode.get("htotal"), Some(&Json::Int(1_938)));
        assert_eq!(mode.get("vtotal"), Some(&Json::Int(265)));
    }

    #[test]
    fn the_mode_is_the_mode_of_the_wire_of_the_case() {
        let tables = Tables::load(&workspace_root()).unwrap();
        let case = tables.named_case("generic_15", "ddonpach", &[]).unwrap();
        let wire = wire_of(&case, &pattern_of(&case.source)).unwrap();
        let line = stored_modeline(&tables, "ddonpach-generic_15-auto").unwrap();
        assert_eq!(
            line.get("mode"),
            Some(&mode_json(&wire.shown.unwrap().mode))
        );
    }

    #[test]
    fn an_unknown_name_is_refused() {
        let tables = Tables::load(&workspace_root()).unwrap();
        let err = stored_modeline(&tables, "mslugx-generic_15").unwrap_err();
        assert!(matches!(err, ModelineError::Unknown(_)), "{err}");
        assert!(err.to_string().contains("mslugx-generic_15"), "{err}");
    }
}
