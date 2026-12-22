//! The settings of one run: the three layers of the context, read at
//! start, and changed in memory as the frame loop writes them.

mod letters;
pub use letters::LetterChanges;

use std::collections::BTreeMap;

use neptron_platform::TimingFile;
use neptron_settings::{
    AUDIO_OUTPUT, AUDIO_VOLUME, DISPLAY_FLICKER_FILTER, DISPLAY_INTERNAL_RESOLUTION,
    DISPLAY_MONITOR, DISPLAY_ORIENTATION, DISPLAY_OUTPUT, DISPLAY_PANEL_SCALE, DISPLAY_PICTURE_H,
    DISPLAY_PICTURE_V, DISPLAY_PICTURE_WIDTH, DISPLAY_REFRESH_POLICY, DISPLAY_ROTATION,
    DISPLAY_SCANLINE_STRENGTH, DISPLAY_SCANLINES, DISPLAY_SCREENSAVER, DISPLAY_SCREENSAVER_MINUTES,
    DISPLAY_STYLE, DISPLAY_TV, DISPLAY_TV_60HZ_GAMES, DISPLAY_TV_WIDTH, DISPLAY_VERTICAL,
    GAME_RESUME_ON_START, INPUT_MENU_HOLD_START_SECONDS, INPUT_PAD_TYPE, Layer, Layers, Level,
    PICTURE_MODE_COVERS, Resolved, Schema, SetError, Storage, Target, Value,
    internal_resolution_scale, resolve_key,
};
use neptron_types::{ConsoleTiming, Orientation, Rotation};
use neptron_video::{
    PictureAdjust, PolicySettings, ScanlineSettings, SettingsError, SixtyHzGames, flicker_filter,
    policy_settings, scanline_settings, tv_60hz_games, wide_strategy, with_display_choices,
};

use crate::outbox::FileTarget;

/// Nanoseconds in one minute.
const NANOS_PER_MINUTE: u64 = 60_000_000_000;

/// The game a run is for: the system and the game key (the ROM path below
/// the system folder without its extension, see
/// [`GameFiles::key`](crate::game_files::GameFiles::key)).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameContext {
    /// The system id.
    pub system: String,
    /// The game key, which names the game's settings file.
    pub game: String,
    /// The game is an arcade board
    /// ([`runs_arcade_boards`](crate::library::runs_arcade_boards)): the
    /// policy of the game takes the arcade rules.
    pub arcade: bool,
    /// The widths that the games of the system draw in play (the system
    /// data key `widths`): the policy of the game takes one wide mode for
    /// them on a CRT. Empty for a system with no key.
    pub widths: Vec<u16>,
    /// The active time of the picture of the game's console or board
    /// ([`console_timing`](crate::library::console_timing)): the policy of
    /// the game gives a 15 kHz CRT mode this time.
    pub console: Option<&'static ConsoleTiming>,
    /// The active time of the picture of the console's 31 kHz output, for
    /// a console that has one: the policy of the game gives a CRT mode at
    /// the VGA line this time.
    pub console_31khz: Option<&'static ConsoleTiming>,
}

impl GameContext {
    /// The context of a game at launch, with the rows of each output of its
    /// timing file: the 15 kHz rows in `console`, the 31 kHz rows of a
    /// console with a VGA output in `console_31khz`.
    pub fn at_launch(
        system: String,
        game: String,
        arcade: bool,
        widths: Vec<u16>,
        timing: Option<&'static TimingFile>,
    ) -> Self {
        Self {
            system,
            game,
            arcade,
            widths,
            console: timing.map(|f| &f.timing),
            console_31khz: timing.and_then(|f| f.timing_31khz.as_ref()),
        }
    }
}

/// One key that a write changed, with its value before and after, for the
/// write to the file and for a revert.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyChange {
    /// The key.
    pub key: &'static str,
    /// The value before, `None` when unset.
    pub old: Option<Value>,
    /// The value now, `None` when removed.
    pub new: Option<Value>,
}

/// The two picture rows as the app stores them: a picture mode and a
/// refresh choice, always written together at one level.
#[derive(Debug, Clone, PartialEq)]
pub struct PicturePair {
    /// The value of `display.style`.
    pub style: Value,
    /// The value of `display.refresh_policy`.
    pub refresh: Value,
}

/// What a write of the picture pair does with the expert keys that the
/// picture mode covers (`PICTURE_MODE_COVERS`) at its level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpertKeys {
    /// The player picked the picture mode: the keys go, so the mode the
    /// player picks is what the player gets.
    Remove,
    /// A pick of the refresh rate (also one that sets the mode to Auto
    /// too), a keep, or a removal of the pair: the keys stay, as the menu
    /// judged the pair with them.
    Keep,
}

/// The schema and the layers of the context.
#[derive(Debug, Clone)]
pub struct Config {
    schema: Schema,
    global: Layer,
    system: Layer,
    game: Layer,
    context: Option<GameContext>,
    /// The file of each monitor profile (`monitors/<id>.toml`), read at
    /// start, so a change of the profile needs no read.
    monitors: BTreeMap<String, Layer>,
    /// The id of the monitor profile in use: its file is the global level
    /// of the picture position.
    monitor_id: String,
    /// The values of one level that the picture position screen shows
    /// before they are stored: they replace the values of that level.
    picture_preview: Option<(Level, PictureAdjust)>,
    /// The files of the systems that the page of a system shows, other than
    /// the system of the game context ([`Config::load_systems`]).
    other_systems: BTreeMap<String, Layer>,
}

/// One problem found while the settings were read. The setting falls back
/// to the level below; the frontend shows the problem as a notice.
pub type ConfigIssue = String;

impl Config {
    /// Reads the global layer and, for a game, its system and game layers.
    /// A file that cannot be read or parsed gives an empty layer and an
    /// issue: bad input never stops the boot.
    pub fn load(storage: &Storage, context: Option<GameContext>) -> (Self, Vec<ConfigIssue>) {
        let schema = Schema::builtin();
        let mut issues = Vec::new();
        let mut read = |target: Target<'_>| -> Layer {
            match storage.load(&schema, target) {
                Ok(loaded) => {
                    for issue in &loaded.parsed.issues {
                        issues.push(format!("{}: {issue:?}", loaded.path.display()));
                    }
                    loaded.parsed.layer
                }
                Err(e) => {
                    issues.push(e.to_string());
                    Layer::new(target.level())
                }
            }
        };
        let global = read(Target::Global);
        let mut monitors = BTreeMap::new();
        for id in monitor_files(storage) {
            let layer = read(Target::Monitor { profile: &id });
            monitors.insert(id, layer);
        }
        let (system, game) = match &context {
            Some(c) => (
                read(Target::System { system: &c.system }),
                read(Target::Game {
                    system: &c.system,
                    game: &c.game,
                }),
            ),
            None => (Layer::new(Level::System), Layer::new(Level::Game)),
        };
        (
            Self {
                schema,
                global,
                system,
                game,
                context,
                monitors,
                monitor_id: String::new(),
                picture_preview: None,
                other_systems: BTreeMap::new(),
            },
            issues,
        )
    }

    /// The schema.
    pub fn schema(&self) -> &Schema {
        &self.schema
    }

    /// The game of the run, if any.
    pub fn context(&self) -> Option<&GameContext> {
        self.context.as_ref()
    }

    /// `key` resolved for the context: game, system, global, default.
    pub fn resolved(&self, key: &str) -> Option<Resolved<'_>> {
        resolve_key(&self.schema, &self.layers(), key)
    }

    /// `key` resolved at the global level only: the value every game
    /// inherits.
    pub fn resolved_global(&self, key: &str) -> Option<Resolved<'_>> {
        self.resolved_up_to(Level::Global, key)
    }

    /// `key` resolved from the defaults up to `level`: the value that a
    /// write at `level` acts with, with no layer above it. The system level
    /// needs a game context; without one it is the global level.
    pub fn resolved_up_to(&self, level: Level, key: &str) -> Option<Resolved<'_>> {
        let layers = match (level, &self.context) {
            (Level::Game, Some(_)) => return self.resolved(key),
            (Level::System, Some(_)) => {
                Layers::try_new(Some(&self.global), Some(&self.system), None)
            }
            (Level::Global, _) | (Level::System | Level::Game, None) => {
                Layers::try_new(Some(&self.global), None, None)
            }
        };
        // Each layer was made for its own level.
        resolve_key(&self.schema, &layers.unwrap_or_default(), key)
    }

    /// The value of `key` at `level`, if that layer sets it.
    pub fn get(&self, level: Level, key: &str) -> Option<&Value> {
        self.layer(level).get(key)
    }

    /// Sets `key` at `level` in memory and returns the value it replaces.
    ///
    /// # Errors
    ///
    /// [`SetError`] for an unknown key, a level the key does not allow, or
    /// a value outside the schema. Nothing changes.
    pub fn set(
        &mut self,
        level: Level,
        key: &str,
        value: Value,
    ) -> Result<Option<Value>, SetError> {
        let schema = &self.schema;
        match level {
            Level::Global => self.global.set(schema, key, value),
            Level::System => self.system.set(schema, key, value),
            Level::Game => self.game.set(schema, key, value),
        }
    }

    /// Writes the picture pair at `level` in memory: both keys set
    /// (`Some`), or both removed (`None`), so a level that the app writes
    /// holds both keys or neither. A set with [`ExpertKeys::Remove`] also
    /// removes, at the same level, the expert keys that the picture mode
    /// covers (`PICTURE_MODE_COVERS`). Returns every key that changed,
    /// with its old and new value, for the same write and for a revert.
    ///
    /// # Errors
    ///
    /// [`SetError`] when the layer refuses a value. Nothing changed.
    pub fn write_pair(
        &mut self,
        level: Level,
        pair: Option<PicturePair>,
        expert: ExpertKeys,
    ) -> Result<Vec<KeyChange>, SetError> {
        let before = |c: &Self, key| c.get(level, key).cloned();
        let old_style = before(self, DISPLAY_STYLE);
        let old_refresh = before(self, DISPLAY_REFRESH_POLICY);
        let mut changes = Vec::new();
        match pair {
            Some(pair) => {
                self.set(level, DISPLAY_STYLE, pair.style.clone())?;
                if let Err(e) = self.set(level, DISPLAY_REFRESH_POLICY, pair.refresh.clone()) {
                    self.restore(level, DISPLAY_STYLE, old_style);
                    return Err(e);
                }
                changes.push(KeyChange {
                    key: DISPLAY_STYLE,
                    old: old_style,
                    new: Some(pair.style),
                });
                changes.push(KeyChange {
                    key: DISPLAY_REFRESH_POLICY,
                    old: old_refresh,
                    new: Some(pair.refresh),
                });
                if expert == ExpertKeys::Keep {
                    return Ok(changes);
                }
                changes.extend(PICTURE_MODE_COVERS.into_iter().filter_map(|covered| {
                    Some(KeyChange {
                        key: covered,
                        old: Some(self.unset(level, covered)?),
                        new: None,
                    })
                }));
            }
            None => {
                for (key, old) in [
                    (DISPLAY_STYLE, old_style),
                    (DISPLAY_REFRESH_POLICY, old_refresh),
                ] {
                    if old.is_some() {
                        self.unset(level, key);
                        changes.push(KeyChange {
                            key,
                            old,
                            new: None,
                        });
                    }
                }
            }
        }
        Ok(changes)
    }

    /// Whether `level` holds a key of the picture pair: a value of the
    /// picture mode or of the refresh choice.
    pub fn holds_picture(&self, level: Level) -> bool {
        self.get(level, DISPLAY_STYLE).is_some()
            || self.get(level, DISPLAY_REFRESH_POLICY).is_some()
    }

    /// Whether `level` holds exactly `pair`.
    pub fn holds_pair(&self, level: Level, pair: &PicturePair) -> bool {
        self.get(level, DISPLAY_STYLE) == Some(&pair.style)
            && self.get(level, DISPLAY_REFRESH_POLICY) == Some(&pair.refresh)
    }

    /// The picture pair that the context resolves to: the pair that the
    /// running game shows.
    pub fn resolved_pair(&self) -> Option<PicturePair> {
        Some(PicturePair {
            style: self.resolved(DISPLAY_STYLE)?.value,
            refresh: self.resolved(DISPLAY_REFRESH_POLICY)?.value,
        })
    }

    /// Removes `key` at `level` in memory and returns the old value.
    pub fn unset(&mut self, level: Level, key: &str) -> Option<Value> {
        self.layer_mut(level).remove(key)
    }

    /// Puts `old` back for `key` at `level`, as before a change.
    pub fn restore(&mut self, level: Level, key: &str, old: Option<Value>) {
        match old {
            // The value was in the layer before, so it passes the checks.
            Some(value) => {
                let _ = self.set(level, key, value);
            }
            None => {
                let _ = self.unset(level, key);
            }
        }
    }

    /// Sets the monitor profile in use: its file holds the global level
    /// of the picture position.
    pub fn set_monitor_profile(&mut self, id: &str) {
        if self.monitor_id != id {
            id.clone_into(&mut self.monitor_id);
        }
    }

    /// The id of the monitor profile in use.
    pub fn monitor_profile(&self) -> &str {
        &self.monitor_id
    }

    /// The picture position of `level`: the global level is the file of
    /// the monitor profile in use. A preview of that level replaces it.
    pub fn picture_at(&self, level: Level) -> PictureAdjust {
        if let Some((at, values)) = self.picture_preview
            && at == level
        {
            return values;
        }
        let layer = match level {
            Level::Global => match self.monitors.get(&self.monitor_id) {
                Some(layer) => layer,
                None => return PictureAdjust::ZERO,
            },
            Level::System | Level::Game if self.context.is_none() => {
                return PictureAdjust::ZERO;
            }
            Level::System => &self.system,
            Level::Game => &self.game,
        };
        let step = |key| match layer.get(key) {
            Some(Value::Int(v)) => i16::try_from(*v).unwrap_or(0),
            _ => 0,
        };
        PictureAdjust {
            h: step(DISPLAY_PICTURE_H),
            v: step(DISPLAY_PICTURE_V),
            width: step(DISPLAY_PICTURE_WIDTH),
        }
    }

    /// The sum of the picture position from the global level up to
    /// `level` (OP-123: the levels add).
    pub fn picture_up_to(&self, level: Level) -> PictureAdjust {
        let levels: Vec<PictureAdjust> = Level::ORDER
            .into_iter()
            .filter(|l| *l >= level)
            .map(|l| self.picture_at(l))
            .collect();
        PictureAdjust::sum(&levels)
    }

    /// Shows `values` at `level` in place of the stored values, or the
    /// stored values again with `None`.
    pub fn set_picture_preview(&mut self, preview: Option<(Level, PictureAdjust)>) {
        self.picture_preview = preview;
    }

    /// Stores `values` at `level` in memory, ends the preview, and returns
    /// the keys to write, `None` for a value of 0, which the file does not
    /// keep.
    pub fn store_picture(
        &mut self,
        level: Level,
        values: PictureAdjust,
    ) -> Vec<(&'static str, Option<Value>)> {
        self.picture_preview = None;
        let changes: Vec<(&'static str, Option<Value>)> = [
            (DISPLAY_PICTURE_H, values.h),
            (DISPLAY_PICTURE_V, values.v),
            (DISPLAY_PICTURE_WIDTH, values.width),
        ]
        .into_iter()
        .map(|(key, v)| (key, (v != 0).then_some(Value::Int(i64::from(v)))))
        .collect();
        let schema = &self.schema;
        let layer = match level {
            Level::Global => self
                .monitors
                .entry(self.monitor_id.clone())
                .or_insert_with(|| Layer::new(Level::Global)),
            Level::System => &mut self.system,
            Level::Game => &mut self.game,
        };
        for (key, value) in &changes {
            match value {
                // A value of the screen is inside the steps of the schema;
                // a refused one keeps the value of the layer.
                Some(value) => {
                    let _ = layer.set(schema, key, value.clone());
                }
                None => {
                    layer.remove(key);
                }
            }
        }
        changes
    }

    /// The file of the picture position of `level`: the file of the
    /// monitor profile for the global level.
    pub fn picture_file(&self, level: Level) -> Option<FileTarget> {
        match level {
            Level::Global if !self.monitor_id.is_empty() => {
                Some(FileTarget::Monitor(self.monitor_id.clone()))
            }
            Level::Global => None,
            Level::System | Level::Game => self.file(level),
        }
    }

    /// The settings file of `level` in the context. `None` for a system or
    /// game level with no game.
    pub fn file(&self, level: Level) -> Option<FileTarget> {
        match (level, &self.context) {
            (Level::Global, _) => Some(FileTarget::Global),
            (Level::System, Some(c)) => Some(FileTarget::System(c.system.clone())),
            (Level::Game, Some(c)) => Some(FileTarget::Game {
                system: c.system.clone(),
                game: c.game.clone(),
            }),
            _ => None,
        }
    }

    /// The picture mode, the refresh rate, the TV width, the vertical
    /// games and the panel scale of the context, with the arcade rules for
    /// an arcade board.
    ///
    /// # Errors
    ///
    /// [`SettingsError`] when the schema and the policy disagree.
    pub fn policy(&self) -> Result<PolicySettings, SettingsError> {
        let settings = policy_settings(
            &self.text(DISPLAY_STYLE),
            &self.text(DISPLAY_REFRESH_POLICY),
            self.system_horizontal(Level::Game),
            &self.text(DISPLAY_TV_WIDTH),
        )?;
        let settings = with_display_choices(
            settings,
            &self.text(DISPLAY_VERTICAL),
            &self.text(DISPLAY_PANEL_SCALE),
        )?;
        Ok(PolicySettings {
            arcade: self.context.as_ref().is_some_and(|c| c.arcade),
            console: self.context.as_ref().and_then(|c| c.console),
            console_31khz: self.context.as_ref().and_then(|c| c.console_31khz),
            picture: self.picture_up_to(Level::Game),
            ..settings
        })
    }

    /// The horizontal strategy that the system of the game names with its
    /// widths, at the system and game levels; the global level has no
    /// system.
    fn system_horizontal(&self, level: Level) -> Option<neptron_video::HorizontalStrategy> {
        let context = self.context.as_ref().filter(|_| level != Level::Global)?;
        wide_strategy(&context.widths)
    }

    /// The picture mode, the refresh choice and the TV width of the global
    /// level, which the guard starts from. It has no game, so no arcade
    /// rules.
    ///
    /// # Errors
    ///
    /// [`SettingsError`] when the schema and the policy disagree.
    pub fn global_policy(&self) -> Result<PolicySettings, SettingsError> {
        self.policy_up_to(Level::Global)
    }

    /// The policy settings resolved from the defaults up to `level`
    /// ([`Self::resolved_up_to`]): the values that a write at `level` acts
    /// with. The system and game levels of an arcade board keep its arcade
    /// rules.
    ///
    /// # Errors
    ///
    /// [`SettingsError`] when the schema and the policy disagree.
    pub fn policy_up_to(&self, level: Level) -> Result<PolicySettings, SettingsError> {
        let text = |key| {
            self.resolved_up_to(level, key)
                .map(|r| r.value.to_string())
                .unwrap_or_default()
        };
        let settings = policy_settings(
            &text(DISPLAY_STYLE),
            &text(DISPLAY_REFRESH_POLICY),
            self.system_horizontal(level),
            &text(DISPLAY_TV_WIDTH),
        )?;
        let settings = with_display_choices(
            settings,
            &text(DISPLAY_VERTICAL),
            &text(DISPLAY_PANEL_SCALE),
        )?;
        let game = self.context.as_ref().filter(|_| level != Level::Global);
        Ok(PolicySettings {
            arcade: game.is_some_and(|c| c.arcade),
            console: game.and_then(|c| c.console),
            console_31khz: game.and_then(|c| c.console_31khz),
            picture: self.picture_up_to(level),
            ..settings
        })
    }

    /// The scanline settings of the global level, which the Settings panel
    /// writes.
    ///
    /// # Errors
    ///
    /// [`SettingsError`] when the schema and the policy disagree.
    pub fn global_scanlines(&self) -> Result<ScanlineSettings, SettingsError> {
        self.scanlines_up_to(Level::Global)
    }

    /// The scanline settings resolved from the defaults up to `level`.
    ///
    /// # Errors
    ///
    /// [`SettingsError`] when the schema and the policy disagree.
    pub fn scanlines_up_to(&self, level: Level) -> Result<ScanlineSettings, SettingsError> {
        let mode = self
            .resolved_up_to(level, DISPLAY_SCANLINES)
            .map(|r| r.value.to_string())
            .unwrap_or_default();
        let strength = match self
            .resolved_up_to(level, DISPLAY_SCANLINE_STRENGTH)
            .map(|r| r.value)
        {
            Some(Value::Int(v)) => v,
            _ => 0,
        };
        scanline_settings(&mode, strength)
    }

    /// The scanline settings of the context.
    ///
    /// # Errors
    ///
    /// [`SettingsError`] when the schema and the policy disagree.
    pub fn scanlines(&self) -> Result<ScanlineSettings, SettingsError> {
        scanline_settings(
            &self.text(DISPLAY_SCANLINES),
            self.int(DISPLAY_SCANLINE_STRENGTH),
        )
    }

    /// The flicker filter of the context: true for `on`.
    ///
    /// # Errors
    ///
    /// [`SettingsError`] when the schema and the video settings disagree.
    pub fn flicker_filter(&self) -> Result<bool, SettingsError> {
        flicker_filter(&self.text(DISPLAY_FLICKER_FILTER))
    }

    /// True when the game plays on the analog pad of its core
    /// (`input.pad_type` is `analog`), false for the plain pad.
    pub fn analog_pad(&self) -> bool {
        self.text(INPUT_PAD_TYPE) != "digital"
    }

    /// The internal resolution that the player asks for in the context
    /// (`display.internal_resolution`): 1 for native, 2 to 4 for `2x` to
    /// `4x`.
    pub fn internal_resolution(&self) -> u8 {
        wanted_scale(&self.text(DISPLAY_INTERNAL_RESOLUTION))
    }

    /// True when "Continue next time" is on for the game of the context
    /// (`game.resume_on_start`).
    pub fn resume_on_start(&self) -> bool {
        self.resolved(GAME_RESUME_ON_START).map(|r| r.value) == Some(Value::Bool(true))
    }

    /// The Start hold of the quick menu, in nanoseconds; 0 is off.
    pub fn start_hold_ns(&self) -> u64 {
        u64::try_from(self.int(INPUT_MENU_HOLD_START_SECONDS))
            .unwrap_or(0)
            .saturating_mul(1_000_000_000)
    }

    /// The time with no input before the screensaver starts, in
    /// nanoseconds; `None` with the screensaver off.
    pub fn screensaver_timeout_ns(&self) -> Option<u64> {
        let on = self.resolved(DISPLAY_SCREENSAVER).map(|r| r.value);
        if on != Some(Value::Bool(true)) {
            return None;
        }
        let minutes: u64 = self.text(DISPLAY_SCREENSAVER_MINUTES).parse().ok()?;
        Some(minutes.saturating_mul(NANOS_PER_MINUTE))
    }

    /// The volume of the game, in percent: 100 is the core's own level.
    pub fn volume_percent(&self) -> u32 {
        u32::try_from(self.int(AUDIO_VOLUME)).unwrap_or(0)
    }

    /// The audio output setting: `auto` or a device name as the audio
    /// backend lists it.
    pub fn audio_output(&self) -> String {
        self.text(AUDIO_OUTPUT)
    }

    /// The monitor setting: `auto` or a profile id.
    pub fn monitor(&self) -> String {
        self.text(DISPLAY_MONITOR)
    }

    /// The TV standard setting: `auto` (NTSC) or the key of a standard.
    pub fn tv(&self) -> String {
        self.text(DISPLAY_TV)
    }

    /// The answer of the TV to the 60 Hz picture: the value of
    /// `display.tv_60hz_games` in the global file. `None` when the file
    /// holds none: the TV has not answered, and the default does not
    /// count as an answer.
    pub fn tv_60hz_answer(&self) -> Option<SixtyHzGames> {
        match self.get(Level::Global, DISPLAY_TV_60HZ_GAMES)? {
            Value::Text(text) => tv_60hz_games(text).ok(),
            _ => None,
        }
    }

    /// The output setting: `auto` or a connector name.
    pub fn output(&self) -> String {
        self.text(DISPLAY_OUTPUT)
    }

    /// The orientation of the context: the screen orientation of the
    /// global level, and the game orientation of the game, `None` for
    /// Auto. The one place where the settings become an [`Orientation`].
    ///
    /// The layers hold only values of the choices of the schema, and each
    /// choice names a turn in degrees, so every value maps: the test
    /// `every_orientation_choice_is_a_turn` proves it. A value with no turn
    /// would give the screen at 0 and the game at Auto, the orientation of
    /// a display with no setting.
    pub fn orientation(&self) -> Orientation {
        let screen = turn_of(&self.text(DISPLAY_ORIENTATION)).unwrap_or(Rotation::R0);
        Orientation {
            screen,
            game_override: turn_of(&self.text(DISPLAY_ROTATION)),
        }
    }

    /// The text of `key` in the context.
    pub fn text(&self, key: &str) -> String {
        self.resolved(key)
            .map(|r| r.value.to_string())
            .unwrap_or_default()
    }

    fn int(&self, key: &str) -> i64 {
        match self.resolved(key).map(|r| r.value) {
            Some(Value::Int(v)) => v,
            _ => 0,
        }
    }

    fn layers(&self) -> Layers<'_> {
        let (system, game) = match self.context {
            Some(_) => (Some(&self.system), Some(&self.game)),
            None => (None, None),
        };
        // Each layer was made for its own level.
        Layers::try_new(Some(&self.global), system, game).unwrap_or_default()
    }

    /// Reads the files of the systems `ids` that the page of a system can
    /// show, so a page needs no read. The system of the game context is
    /// read already. A file that cannot be read or parsed gives an empty
    /// layer and an issue.
    pub fn load_systems(&mut self, storage: &Storage, ids: &[String]) -> Vec<ConfigIssue> {
        let mut issues = Vec::new();
        for id in ids {
            if self.context.as_ref().is_some_and(|c| c.system == *id) {
                continue;
            }
            let layer = match storage.load(&self.schema, Target::System { system: id }) {
                Ok(loaded) => {
                    for issue in &loaded.parsed.issues {
                        issues.push(format!("{}: {issue:?}", loaded.path.display()));
                    }
                    loaded.parsed.layer
                }
                Err(e) => {
                    issues.push(e.to_string());
                    Layer::new(Level::System)
                }
            };
            self.other_systems.insert(id.clone(), layer);
        }
        issues
    }

    /// The file of the system `system`: the one of the game context, or one
    /// that [`Config::load_systems`] read. `None` for a system it did not
    /// read.
    pub fn system_layer(&self, system: &str) -> Option<&Layer> {
        match &self.context {
            Some(c) if c.system == system => Some(&self.system),
            _ => self.other_systems.get(system),
        }
    }

    fn system_layer_mut(&mut self, system: &str) -> Option<&mut Layer> {
        match &self.context {
            Some(c) if c.system == system => Some(&mut self.system),
            _ => self.other_systems.get_mut(system),
        }
    }

    /// The user values of the core options of `core` at `level` of the game
    /// context, by key. Empty at the global level and with no context.
    pub fn core_values(&self, level: Level, core: &str) -> Vec<(String, String)> {
        match (level, &self.context) {
            (Level::Game | Level::System, Some(_)) => self.layer(level).core_values(core),
            _ => Vec::new(),
        }
    }

    /// Sets (`Some`) or removes (`None`) the user value of the core option
    /// `key` of `core` in the file of `system`, and returns the value it
    /// replaces. The system of the game context changes its layer of the
    /// context.
    ///
    /// # Errors
    ///
    /// [`SetError`] for a form that a settings file cannot hold, or a system
    /// whose file was not read. Nothing changes.
    pub fn set_system_core(
        &mut self,
        system: &str,
        core: &str,
        key: &str,
        value: Option<&str>,
    ) -> Result<Option<String>, SetError> {
        let layer = self
            .system_layer_mut(system)
            .ok_or_else(|| SetError::UnknownKey {
                key: format!("systems/{system}"),
            })?;
        match value {
            Some(value) => layer.set_core(core, key, value),
            None => Ok(layer.remove_core(core, key)),
        }
    }

    /// Sets (`Some`) or removes (`None`) the user value of the core option
    /// `key` of `core` at `level` of the game context, and returns the value
    /// it replaces.
    ///
    /// # Errors
    ///
    /// [`SetError`] at the global level, with no context, or for a form
    /// that a settings file cannot hold. Nothing changes.
    pub fn set_core(
        &mut self,
        level: Level,
        core: &str,
        key: &str,
        value: Option<&str>,
    ) -> Result<Option<String>, SetError> {
        if level == Level::Global || self.context.is_none() {
            return Err(SetError::CoreLevelNotAllowed { level });
        }
        let layer = self.layer_mut(level);
        match value {
            Some(value) => layer.set_core(core, key, value),
            None => Ok(layer.remove_core(core, key)),
        }
    }

    /// Sets (`Some`) or removes (`None`) the schema `key` in the file of
    /// `system`, and returns the value it replaces.
    ///
    /// # Errors
    ///
    /// [`SetError`] for a key, level or value that the schema refuses, or a
    /// system whose file was not read. Nothing changes.
    pub fn set_system(
        &mut self,
        system: &str,
        key: &str,
        value: Option<Value>,
    ) -> Result<Option<Value>, SetError> {
        let layer = match &self.context {
            Some(c) if c.system == system => Some(&mut self.system),
            _ => self.other_systems.get_mut(system),
        }
        .ok_or_else(|| SetError::UnknownKey {
            key: format!("systems/{system}"),
        })?;
        match value {
            Some(value) => layer.set(&self.schema, key, value),
            None => Ok(layer.remove(key)),
        }
    }

    /// `key` resolved for the system `system` alone: its file, then the
    /// global file, then the default.
    pub fn resolved_for_system(&self, system: &str, key: &str) -> Option<Resolved<'_>> {
        let layers = Layers::try_new(Some(&self.global), self.system_layer(system), None);
        // Each layer was made for its own level.
        resolve_key(&self.schema, &layers.unwrap_or_default(), key)
    }

    fn layer(&self, level: Level) -> &Layer {
        match level {
            Level::Global => &self.global,
            Level::System => &self.system,
            Level::Game => &self.game,
        }
    }

    fn layer_mut(&mut self, level: Level) -> &mut Layer {
        match level {
            Level::Global => &mut self.global,
            Level::System => &mut self.system,
            Level::Game => &mut self.game,
        }
    }
}

/// The scale of a value of `display.internal_resolution`: 1 to 4, and 1
/// for a text that the schema does not list.
pub fn wanted_scale(value: &str) -> u8 {
    internal_resolution_scale(value).unwrap_or(1)
}

/// The profile ids of the files in `monitors/`, from their names. A
/// folder that cannot be read gives none: every profile then has no
/// picture position, and the boot goes on.
fn monitor_files(storage: &Storage) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(storage.root().join("monitors")) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            name.strip_suffix(".toml").map(str::to_owned)
        })
        .collect()
}

/// The turn of a choice of the orientation keys, in degrees; `None` for
/// `auto` and for a text that names no quarter turn.
fn turn_of(choice: &str) -> Option<Rotation> {
    choice.parse().ok().and_then(Rotation::from_degrees)
}

#[cfg(test)]
mod tests {
    use neptron_settings::Source;

    use super::*;

    #[test]
    fn each_internal_resolution_value_gives_its_scale() {
        for (value, k) in [
            ("native", 1),
            ("2x", 2),
            ("3x", 3),
            ("4x", 4),
            ("8x", 1),
            ("", 1),
        ] {
            assert_eq!(wanted_scale(value), k, "{value}");
        }
    }

    fn text(v: &str) -> Value {
        Value::Text(v.to_owned())
    }

    fn pair(style: &str, refresh: &str) -> Option<PicturePair> {
        Some(PicturePair {
            style: text(style),
            refresh: text(refresh),
        })
    }

    #[test]
    fn every_orientation_choice_is_a_turn() {
        let screen: Vec<_> = neptron_settings::SCREEN_ORIENTATIONS
            .iter()
            .map(|c| turn_of(c))
            .collect();
        assert_eq!(screen, Rotation::ALL.map(Some));
        let game: Vec<_> = neptron_settings::GAME_ORIENTATIONS
            .iter()
            .map(|c| turn_of(c))
            .collect();
        assert_eq!(game[0], None, "auto");
        assert_eq!(game[1..], Rotation::ALL.map(Some));
    }

    #[test]
    fn the_orientation_reads_the_screen_and_the_game_override() {
        let context = GameContext {
            system: "snes".into(),
            game: "astro".into(),
            arcade: false,
            widths: Vec::new(),
            console: None,
            console_31khz: None,
        };
        let mut c = Config::load(&Storage::new("/nonexistent/config"), Some(context)).0;
        assert_eq!(c.orientation(), Orientation::NORMAL);
        c.set(Level::Global, DISPLAY_ORIENTATION, text("270"))
            .unwrap();
        c.set(Level::Game, DISPLAY_ROTATION, text("90")).unwrap();
        assert_eq!(
            c.orientation(),
            Orientation {
                screen: Rotation::R270,
                game_override: Some(Rotation::R90),
            }
        );
        c.set(Level::Game, DISPLAY_ROTATION, text("auto")).unwrap();
        assert_eq!(c.orientation().game_override, None);
    }

    #[test]
    fn a_pair_write_sets_both_keys_and_removes_the_covered_keys_only_when_it_succeeds() {
        let mut c = Config::load(&Storage::new("/nonexistent/config"), None).0;
        c.set(Level::Global, DISPLAY_VERTICAL, text("fit")).unwrap();
        c.set(Level::Global, DISPLAY_PANEL_SCALE, text("integer"))
            .unwrap();
        c.set(Level::Global, DISPLAY_REFRESH_POLICY, text("force_50"))
            .unwrap();
        // A value the layer refuses changes nothing: no key of the pair and
        // no expert key.
        assert!(
            c.write_pair(Level::Global, pair("speed", "never"), ExpertKeys::Remove)
                .is_err()
        );
        assert!(
            c.write_pair(Level::Global, pair("nine", "exact"), ExpertKeys::Remove)
                .is_err()
        );
        assert_eq!(c.get(Level::Global, DISPLAY_STYLE), None);
        assert_eq!(
            c.get(Level::Global, DISPLAY_REFRESH_POLICY),
            Some(&text("force_50"))
        );
        assert!(c.get(Level::Global, DISPLAY_VERTICAL).is_some());
        let changes = c
            .write_pair(Level::Global, pair("sharp", "exact"), ExpertKeys::Remove)
            .unwrap();
        let keys: Vec<&str> = changes.iter().map(|c| c.key).collect();
        assert_eq!(
            keys,
            [
                DISPLAY_STYLE,
                DISPLAY_REFRESH_POLICY,
                DISPLAY_VERTICAL,
                DISPLAY_PANEL_SCALE
            ]
        );
        assert_eq!(
            changes[1],
            KeyChange {
                key: DISPLAY_REFRESH_POLICY,
                old: Some(text("force_50")),
                new: Some(text("exact")),
            }
        );
        assert!(c.holds_pair(Level::Global, &pair("sharp", "exact").unwrap()));
        assert_eq!(c.get(Level::Global, DISPLAY_VERTICAL), None);
        assert_eq!(c.get(Level::Global, DISPLAY_PANEL_SCALE), None);
    }

    /// A write that is no pick of the picture mode keeps the expert keys
    /// of its level: the menu judged the pair with them.
    #[test]
    fn a_pair_write_that_keeps_the_expert_keys_changes_only_the_pair() {
        let mut c = Config::load(&Storage::new("/nonexistent/config"), None).0;
        c.set(Level::Global, DISPLAY_VERTICAL, text("fit")).unwrap();
        c.set(Level::Global, DISPLAY_PANEL_SCALE, text("integer"))
            .unwrap();
        let changes = c
            .write_pair(Level::Global, pair("auto", "force_60"), ExpertKeys::Keep)
            .unwrap();
        let keys: Vec<&str> = changes.iter().map(|c| c.key).collect();
        assert_eq!(keys, [DISPLAY_STYLE, DISPLAY_REFRESH_POLICY]);
        assert_eq!(c.get(Level::Global, DISPLAY_VERTICAL), Some(&text("fit")));
        assert_eq!(
            c.get(Level::Global, DISPLAY_PANEL_SCALE),
            Some(&text("integer"))
        );
    }

    /// A removal takes both keys and only them: an expert key of the level
    /// stays, and a level with one key (an old or hand-edited file) loses
    /// that key.
    #[test]
    fn a_pair_removal_takes_both_keys_and_nothing_else() {
        let mut c = Config::load(&Storage::new("/nonexistent/config"), None).0;
        c.set(Level::Global, DISPLAY_VERTICAL, text("fit")).unwrap();
        c.write_pair(Level::Global, pair("2x", "force_60"), ExpertKeys::Remove)
            .unwrap();
        c.set(Level::Global, DISPLAY_VERTICAL, text("fit")).unwrap();
        let changes = c
            .write_pair(Level::Global, None, ExpertKeys::Remove)
            .unwrap();
        assert_eq!(changes.len(), 2, "{changes:?}");
        assert!(!c.holds_picture(Level::Global));
        assert_eq!(c.get(Level::Global, DISPLAY_VERTICAL), Some(&text("fit")));
        c.set(Level::Global, DISPLAY_REFRESH_POLICY, text("force_50"))
            .unwrap();
        assert!(c.holds_picture(Level::Global));
        let changes = c
            .write_pair(Level::Global, None, ExpertKeys::Remove)
            .unwrap();
        assert_eq!(
            changes,
            vec![KeyChange {
                key: DISPLAY_REFRESH_POLICY,
                old: Some(text("force_50")),
                new: None,
            }]
        );
        assert!(
            c.write_pair(Level::Global, None, ExpertKeys::Remove)
                .unwrap()
                .is_empty()
        );
    }

    /// Old files and hand-edited files can hold one key of the pair at a
    /// level: the keys resolve one by one, each from the nearest level
    /// that holds it.
    #[test]
    fn a_level_with_one_key_of_the_pair_resolves_each_key_alone() {
        let c = config(
            "[display]\nrefresh_policy = \"force_60\"\n",
            "[display]\nstyle = \"2x\"\n",
            "[display]\nrefresh_policy = \"force_50\"\n",
        );
        assert_eq!(c.resolved_pair(), pair("2x", "force_50"));
        let up_to = |level, key| {
            c.resolved_up_to(level, key)
                .map(|r| r.value.to_string())
                .unwrap_or_default()
        };
        assert_eq!(up_to(Level::System, DISPLAY_STYLE), "2x");
        assert_eq!(up_to(Level::System, DISPLAY_REFRESH_POLICY), "force_60");
        assert_eq!(up_to(Level::Global, DISPLAY_STYLE), "auto");
    }

    fn config(global: &str, system: &str, game: &str) -> Config {
        let dir = std::env::temp_dir().join(format!(
            "neptron-config-{}-{}",
            std::process::id(),
            global.len() * 31 + system.len() * 7 + game.len()
        ));
        std::fs::create_dir_all(dir.join("systems")).expect("dir");
        std::fs::create_dir_all(dir.join("games").join("nes")).expect("dir");
        std::fs::write(dir.join("global.toml"), global).expect("write");
        std::fs::write(dir.join("systems").join("nes.toml"), system).expect("write");
        std::fs::write(dir.join("games").join("nes").join("Game.toml"), game).expect("write");
        let context = GameContext {
            system: "nes".to_owned(),
            game: "Game".to_owned(),
            arcade: false,
            widths: Vec::new(),
            console: None,
            console_31khz: None,
        };
        let (config, issues) = Config::load(&Storage::new(&dir), Some(context));
        assert!(issues.is_empty(), "{issues:?}");
        // The folder is the test's own; a failed removal leaves a temp folder.
        let _ = std::fs::remove_dir_all(&dir);
        config
    }

    /// The policy of a Dreamcast game holds both outputs of its console;
    /// the global level has no game and no timing.
    #[test]
    fn the_policy_of_a_game_holds_the_timing_of_both_outputs() {
        let dir =
            std::env::temp_dir().join(format!("neptron-config-timing-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let file = neptron_platform::Timings::shared()
            .expect("timing data")
            .for_system("dreamcast")
            .expect("dreamcast");
        let context = GameContext {
            system: "dreamcast".to_owned(),
            game: "Game".to_owned(),
            arcade: false,
            widths: Vec::new(),
            console: Some(&file.timing),
            console_31khz: file.timing_31khz.as_ref(),
        };
        let (c, _) = Config::load(&Storage::new(&dir), Some(context));
        // The folder is the test's own; a failed removal leaves a temp folder.
        let _ = std::fs::remove_dir_all(&dir);
        for policy in [
            c.policy().expect("policy"),
            c.policy_up_to(Level::Game).expect("policy"),
        ] {
            assert_eq!(policy.console, Some(&file.timing));
            assert!(policy.console_31khz.is_some());
            assert_eq!(policy.console_31khz, file.timing_31khz.as_ref());
        }
        let global = c.global_policy().expect("policy");
        assert_eq!((global.console, global.console_31khz), (None, None));
    }

    #[test]
    fn the_launch_context_takes_the_rows_of_each_output() {
        let timings = neptron_platform::Timings::shared().expect("timing data");
        let rows = |system: &str| {
            let file = timings.for_system(system);
            let c = GameContext::at_launch(
                system.to_owned(),
                "Game".to_owned(),
                false,
                Vec::new(),
                file,
            );
            (c.console, c.console_31khz)
        };
        let dc = timings.for_system("dreamcast").expect("dreamcast");
        assert!(dc.timing_31khz.is_some());
        assert_eq!(
            rows("dreamcast"),
            (Some(&dc.timing), dc.timing_31khz.as_ref())
        );
        let snes = timings.for_system("snes").expect("snes");
        assert_eq!(rows("snes"), (Some(&snes.timing), None));
        assert_eq!(rows("no-such-system"), (None, None));
    }

    #[test]
    fn the_picture_levels_add_and_the_global_level_is_the_monitor_file() {
        let dir =
            std::env::temp_dir().join(format!("neptron-config-picture-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("monitors")).expect("dir");
        std::fs::create_dir_all(dir.join("systems")).expect("dir");
        std::fs::create_dir_all(dir.join("games").join("nes")).expect("dir");
        let file = |h: i16, v: i16, w: i16| {
            format!(
                "schema_version = 1\n\n[display]\npicture_h = {h}\npicture_v = {v}\npicture_width = {w}\n"
            )
        };
        std::fs::write(dir.join("monitors/generic_15.toml"), file(1, 2, 3)).expect("write");
        std::fs::write(dir.join("monitors/pc_31_120.toml"), file(-5, 0, 0)).expect("write");
        // The global file does not hold the global level of these keys.
        std::fs::write(dir.join("global.toml"), file(9, 9, 9)).expect("write");
        std::fs::write(dir.join("systems/nes.toml"), file(1, 0, -1)).expect("write");
        std::fs::write(dir.join("games/nes/Game.toml"), file(0, -4, 0)).expect("write");
        let context = GameContext {
            system: "nes".to_owned(),
            game: "Game".to_owned(),
            arcade: false,
            widths: Vec::new(),
            console: None,
            console_31khz: None,
        };
        let (mut c, issues) = Config::load(&Storage::new(&dir), Some(context));
        // The folder is the test's own; a failed removal leaves a temp folder.
        let _ = std::fs::remove_dir_all(&dir);
        assert!(issues.is_empty(), "{issues:?}");
        let adjust = |h, v, width| PictureAdjust { h, v, width };
        assert_eq!(
            c.picture_at(Level::Global),
            PictureAdjust::ZERO,
            "no profile yet"
        );
        c.set_monitor_profile("generic_15");
        assert_eq!(c.picture_at(Level::Global), adjust(1, 2, 3));
        assert_eq!(c.picture_up_to(Level::Global), adjust(1, 2, 3));
        assert_eq!(c.picture_up_to(Level::System), adjust(2, 2, 2));
        assert_eq!(c.picture_up_to(Level::Game), adjust(2, -2, 2));
        assert_eq!(c.policy().expect("policy").picture, adjust(2, -2, 2));
        assert_eq!(c.global_policy().expect("policy").picture, adjust(1, 2, 3));
        c.set_monitor_profile("pc_31_120");
        assert_eq!(c.picture_up_to(Level::Game), adjust(-4, -4, -1));
        c.set_monitor_profile("tv_ntsc");
        assert_eq!(c.picture_at(Level::Global), PictureAdjust::ZERO);

        // A preview replaces its level until it is stored or dropped.
        c.set_monitor_profile("generic_15");
        c.set_picture_preview(Some((Level::System, adjust(0, 0, 0))));
        assert_eq!(c.picture_up_to(Level::Game), adjust(1, -2, 3));
        c.set_picture_preview(None);
        assert_eq!(c.picture_up_to(Level::Game), adjust(2, -2, 2));
        c.set_picture_preview(Some((Level::Game, adjust(0, 5, 0))));
        let changes = c.store_picture(Level::Game, adjust(0, 5, 0));
        assert_eq!(
            changes,
            [
                (DISPLAY_PICTURE_H, None),
                (DISPLAY_PICTURE_V, Some(Value::Int(5))),
                (DISPLAY_PICTURE_WIDTH, None),
            ]
        );
        assert_eq!(c.picture_at(Level::Game), adjust(0, 5, 0));
        c.store_picture(Level::Global, adjust(-1, 0, 0));
        assert_eq!(c.picture_at(Level::Global), adjust(-1, 0, 0));
        assert_eq!(
            c.picture_file(Level::Global),
            Some(FileTarget::Monitor("generic_15".to_owned()))
        );
    }

    #[test]
    fn an_arcade_board_takes_the_arcade_rules_and_the_global_level_does_not() {
        let mut c = config("", "", "");
        assert!(!c.policy().expect("policy").arcade, "a console game");
        if let Some(context) = c.context.as_mut() {
            context.arcade = true;
        }
        assert!(c.policy().expect("policy").arcade);
        assert!(!c.global_policy().expect("policy").arcade);
        let (list, _) = Config::load(&Storage::new(std::env::temp_dir().join("none")), None);
        assert!(!list.policy().expect("policy").arcade, "the game list");
    }

    #[test]
    fn a_game_with_a_console_timing_takes_it_and_the_global_level_does_not() {
        let mut c = config("", "", "");
        assert_eq!(c.policy().expect("policy").console, None, "no timing");
        let timing = neptron_platform::Timings::shared()
            .expect("timing data")
            .for_system("nes")
            .map(|f| &f.timing);
        if let Some(context) = c.context.as_mut() {
            context.console = timing;
        }
        assert_eq!(c.policy().expect("policy").console, timing);
        assert_eq!(
            c.policy_up_to(Level::System).expect("policy").console,
            timing
        );
        assert_eq!(c.global_policy().expect("policy").console, None);
    }

    #[test]
    fn a_system_with_widths_takes_the_wide_mode_and_the_global_level_does_not() {
        let mut c = config("", "", "");
        assert_eq!(c.policy().expect("policy").horizontal, None, "no widths");
        if let Some(context) = c.context.as_mut() {
            context.widths = vec![256, 512];
        }
        let wide = wide_strategy(&[256, 512]);
        assert!(wide.is_some());
        assert_eq!(c.policy().expect("policy").horizontal, wide);
        assert_eq!(
            c.policy_up_to(Level::System).expect("policy").horizontal,
            wide
        );
        assert_eq!(c.global_policy().expect("policy").horizontal, None);
    }

    #[test]
    fn the_game_level_wins_and_the_guard_starts_from_the_global_level() {
        let c = config(
            "[display]\nstyle = \"2x\"\n",
            "[display]\nstyle = \"3x\"\n",
            "[display]\nstyle = \"native\"\nscanline_strength = 40\n",
        );
        assert_eq!(c.policy().expect("policy").style.key(), "native");
        assert_eq!(c.global_policy().expect("policy").style.key(), "2x");
        assert_eq!(
            c.resolved(DISPLAY_SCANLINE_STRENGTH).expect("key").source,
            Source::Game
        );
    }

    #[test]
    fn a_change_in_memory_can_be_restored() {
        let mut c = config("", "", "");
        let old = c
            .set(Level::System, DISPLAY_STYLE, Value::Text("4x".to_owned()))
            .expect("set");
        assert_eq!(c.text(DISPLAY_STYLE), "4x");
        c.restore(Level::System, DISPLAY_STYLE, old);
        assert_eq!(c.text(DISPLAY_STYLE), "auto");
        assert!(
            c.set(Level::Game, DISPLAY_MONITOR, Value::Text("x".to_owned()))
                .is_err()
        );
    }

    #[test]
    fn the_tv_width_of_the_game_wins_and_the_standard_is_global() {
        let c = config(
            "[display]\ntv = \"pal\"\ntv_width = \"fill\"\n",
            "[display]\ntv_width = \"integer\"\n",
            "",
        );
        assert_eq!(c.policy().expect("policy").tv_width.key(), "integer");
        assert_eq!(c.global_policy().expect("policy").tv_width.key(), "fill");
        assert_eq!(c.tv(), "pal");
        let (none, _) = Config::load(&Storage::new("/nonexistent/config"), None);
        assert_eq!(none.tv(), "auto");
        assert_eq!(none.policy().expect("policy").tv_width.key(), "aspect");
    }

    #[test]
    fn only_a_value_in_the_global_file_answers_the_60_hz_prompt() {
        let (none, _) = Config::load(&Storage::new("/nonexistent/config"), None);
        assert_eq!(none.tv_60hz_answer(), None, "the default is no answer");
        assert_eq!(none.text(DISPLAY_TV_60HZ_GAMES), "60hz");
        let kept = config("[display]\ntv_60hz_games = \"60hz\"\n", "", "");
        assert_eq!(kept.tv_60hz_answer(), Some(SixtyHzGames::Sixty));
        let fifty = config("[display]\ntv_60hz_games = \"50hz\"\n", "", "");
        assert_eq!(fifty.tv_60hz_answer(), Some(SixtyHzGames::Fifty));
    }

    #[test]
    fn the_start_hold_is_in_nanoseconds() {
        let c = config("[input]\nmenu_hold_start_seconds = 2\n", "", "");
        assert_eq!(c.start_hold_ns(), 2_000_000_000);
    }

    #[test]
    fn the_screensaver_time_is_in_nanoseconds_and_off_is_none() {
        let (c, _) = Config::load(&Storage::new("/nonexistent/config"), None);
        assert_eq!(c.screensaver_timeout_ns(), Some(5 * 60_000_000_000));
        let c = config("[display]\nscreensaver_minutes = \"30\"\n", "", "");
        assert_eq!(c.screensaver_timeout_ns(), Some(30 * 60_000_000_000));
        let c = config(
            "[display]\nscreensaver = false\nscreensaver_minutes = \"1\"\n",
            "",
            "",
        );
        assert_eq!(c.screensaver_timeout_ns(), None);
    }

    #[test]
    fn a_run_with_no_game_reads_the_global_level_only() {
        let (c, _) = Config::load(&Storage::new("/nonexistent/config"), None);
        assert_eq!(c.file(Level::Game), None);
        assert_eq!(c.file(Level::Global), Some(FileTarget::Global));
        assert_eq!(c.monitor(), "auto");
    }
}
