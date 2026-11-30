use std::collections::BTreeMap;

use crate::schema::{Invalid, Level, Schema, Value};

/// The top-level table of a settings file that holds the user values of
/// the core options: `[core.<core id>]`, at the game and system levels
/// (ADR 0025).
pub const CORE_TABLE: &str = "core";

/// The longest key of a core option, in bytes.
pub const CORE_KEY_MAX_LEN: usize = 128;

/// The longest value of a core option, in bytes.
pub const CORE_VALUE_MAX_LEN: usize = 255;

/// The valid values of one settings file. Every value in a layer passed the schema check for
/// its key and its level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    level: Level,
    values: BTreeMap<&'static str, Value>,
    /// The user values of the core options: core id, then key, then value.
    core: BTreeMap<String, BTreeMap<String, String>>,
}

/// Why a value cannot go into a layer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SetError {
    /// The schema has no such key.
    #[error("unknown key \"{key}\"")]
    UnknownKey {
        /// The key.
        key: String,
    },
    /// The key may not be set at this level.
    #[error("key \"{key}\" cannot be set at the {level} level")]
    LevelNotAllowed {
        /// The key.
        key: &'static str,
        /// The level of the layer.
        level: Level,
    },
    /// The value has the wrong type or is out of range.
    #[error("key \"{key}\": {reason}")]
    Invalid {
        /// The key.
        key: &'static str,
        /// Why the value is invalid.
        reason: Invalid,
    },
    /// A core option value at a level that holds none: the global level.
    #[error("core options cannot be set at the {level} level")]
    CoreLevelNotAllowed {
        /// The level of the layer.
        level: Level,
    },
    /// The core id, the key or the value of a core option has a form that
    /// a settings file cannot hold.
    #[error("core option {core}.{key}: {reason}")]
    CoreInvalid {
        /// The core id.
        core: String,
        /// The key.
        key: String,
        /// What is wrong.
        reason: Invalid,
    },
}

impl Layer {
    /// An empty layer for `level`.
    pub fn new(level: Level) -> Self {
        Layer {
            level,
            values: BTreeMap::new(),
            core: BTreeMap::new(),
        }
    }

    /// The level of this layer.
    pub fn level(&self) -> Level {
        self.level
    }

    /// The value of `key`, when this layer sets it.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.values.get(key)
    }

    /// Sets `key` after a check against `schema`, and returns the value it replaces.
    pub fn set(
        &mut self,
        schema: &Schema,
        key: &str,
        value: Value,
    ) -> Result<Option<Value>, SetError> {
        let entry = schema.get(key).ok_or_else(|| SetError::UnknownKey {
            key: key.to_owned(),
        })?;
        if !entry.levels.allows(self.level) {
            return Err(SetError::LevelNotAllowed {
                key: entry.key,
                level: self.level,
            });
        }
        entry
            .kind
            .check(&value)
            .map_err(|reason| SetError::Invalid {
                key: entry.key,
                reason,
            })?;
        Ok(self.values.insert(entry.key, value))
    }

    /// Removes `key`, so the value is inherited from the level below. Returns the old value.
    pub fn remove(&mut self, key: &str) -> Option<Value> {
        self.values.remove(key)
    }

    /// Every key and value, in key order.
    pub fn iter(&self) -> impl Iterator<Item = (&'static str, &Value)> {
        self.values.iter().map(|(k, v)| (*k, v))
    }

    /// The user value of the core option `key` of `core`, when this layer
    /// sets it.
    pub fn core_value(&self, core: &str, key: &str) -> Option<&str> {
        self.core.get(core)?.get(key).map(String::as_str)
    }

    /// Every user value of `core` in this layer, `(key, value)` by key.
    pub fn core_values(&self, core: &str) -> Vec<(String, String)> {
        self.core.get(core).map_or_else(Vec::new, |values| {
            values.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
        })
    }

    /// Sets the core option `key` of `core` after a check of its form and
    /// of the level, and returns the value it replaces. The layer does not
    /// know the options of a core; the app checks the value against the
    /// core file when it uses it.
    pub fn set_core(
        &mut self,
        core: &str,
        key: &str,
        value: &str,
    ) -> Result<Option<String>, SetError> {
        check_core(self.level, core, key, value)?;
        Ok(self
            .core
            .entry(core.to_owned())
            .or_default()
            .insert(key.to_owned(), value.to_owned()))
    }

    /// Removes the core option `key` of `core`. Returns the old value.
    pub fn remove_core(&mut self, core: &str, key: &str) -> Option<String> {
        let values = self.core.get_mut(core)?;
        let old = values.remove(key);
        if values.is_empty() {
            self.core.remove(core);
        }
        old
    }

    /// The number of keys set.
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// True when the layer sets no key.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

/// Checks a core option value for a layer of `level`: not at the global
/// level, a core id that is a key segment, a key of ASCII letters, digits,
/// `_` and `-`, and a value of 1 to [`CORE_VALUE_MAX_LEN`] bytes with no
/// `|`, `;` or control character (the forms that libretro declares).
pub(crate) fn check_core(level: Level, core: &str, key: &str, value: &str) -> Result<(), SetError> {
    if level == Level::Global {
        return Err(SetError::CoreLevelNotAllowed { level });
    }
    let invalid = |reason| SetError::CoreInvalid {
        core: core.to_owned(),
        key: key.to_owned(),
        reason,
    };
    if !crate::schema::is_segment(core) {
        return Err(invalid(Invalid::BadName {
            value: core.to_owned(),
            max_len: CORE_KEY_MAX_LEN,
        }));
    }
    let key_ok = !key.is_empty()
        && key.len() <= CORE_KEY_MAX_LEN
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if !key_ok {
        return Err(invalid(Invalid::BadName {
            value: key.to_owned(),
            max_len: CORE_KEY_MAX_LEN,
        }));
    }
    let value_ok = !value.is_empty()
        && value.len() <= CORE_VALUE_MAX_LEN
        && !value.contains(['|', ';'])
        && !value.chars().any(char::is_control);
    if !value_ok {
        return Err(invalid(Invalid::BadCoreValue {
            value: value.to_owned(),
            max_len: CORE_VALUE_MAX_LEN,
        }));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DISPLAY_OUTPUT, DISPLAY_STYLE};

    fn text(v: &str) -> Value {
        Value::Text(v.to_owned())
    }

    #[test]
    fn set_get_and_remove_round_trip() {
        let schema = Schema::builtin();
        let mut layer = Layer::new(Level::Game);
        assert!(layer.is_empty());
        assert_eq!(layer.set(&schema, DISPLAY_STYLE, text("2x")), Ok(None));
        assert_eq!(
            layer.set(&schema, DISPLAY_STYLE, text("3x")),
            Ok(Some(text("2x")))
        );
        assert_eq!(layer.get(DISPLAY_STYLE), Some(&text("3x")));
        assert_eq!(layer.len(), 1);
        assert_eq!(
            layer.iter().collect::<Vec<_>>(),
            [(DISPLAY_STYLE, &text("3x"))]
        );
        assert_eq!(layer.remove(DISPLAY_STYLE), Some(text("3x")));
        assert_eq!(layer.remove(DISPLAY_STYLE), None);
        assert!(layer.get(DISPLAY_STYLE).is_none());
    }

    #[test]
    fn set_rejects_unknown_keys_wrong_levels_and_bad_values() {
        let schema = Schema::builtin();
        let mut layer = Layer::new(Level::Game);
        assert_eq!(
            layer.set(&schema, "display.nope", text("x")),
            Err(SetError::UnknownKey {
                key: "display.nope".into()
            })
        );
        assert_eq!(
            layer.set(&schema, DISPLAY_OUTPUT, text("VGA-1")),
            Err(SetError::LevelNotAllowed {
                key: DISPLAY_OUTPUT,
                level: Level::Game
            })
        );
        assert!(matches!(
            layer.set(&schema, DISPLAY_STYLE, text("5x")),
            Err(SetError::Invalid {
                reason: Invalid::NotAChoice { .. },
                ..
            })
        ));
        assert!(matches!(
            layer.set(&schema, DISPLAY_STYLE, Value::Int(2)),
            Err(SetError::Invalid {
                reason: Invalid::WrongType { .. },
                ..
            })
        ));
        assert!(layer.is_empty());

        let mut global = Layer::new(Level::Global);
        assert_eq!(global.set(&schema, DISPLAY_OUTPUT, text("VGA-1")), Ok(None));
    }
}
