//! The user values of the core options in the settings files
//! (`[core.<core id>]`, ADR 0025): parse, edit and resolution.

#![forbid(unsafe_code)]

use neptron_settings::{
    CORE_VALUE_MAX_LEN, Change, EditError, Invalid, IssueKind, Layer, Layers, Level, Schema,
    SetError, Source, edit, parse_layer,
};

const FILE: &str = "[display]\nstyle = \"2x\"\n\n[core.fbneo]\nfbneo-neogeo-mode = \"AES_EUR\"\nfbneo-dipswitch-robby-Free_Play = \"On\"\n";

#[test]
fn a_game_or_a_system_file_holds_core_values() {
    let schema = Schema::builtin();
    for level in [Level::Game, Level::System] {
        let parsed = parse_layer(&schema, level, FILE);
        assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
        assert_eq!(
            parsed.layer.core_value("fbneo", "fbneo-neogeo-mode"),
            Some("AES_EUR")
        );
        assert_eq!(
            parsed.layer.core_values("fbneo"),
            [
                (
                    "fbneo-dipswitch-robby-Free_Play".to_owned(),
                    "On".to_owned()
                ),
                ("fbneo-neogeo-mode".to_owned(), "AES_EUR".to_owned()),
            ]
        );
        assert!(parsed.layer.core_values("snes9x").is_empty());
        assert_eq!(parsed.layer.len(), 1, "the schema value");
    }
}

#[test]
fn the_global_file_holds_no_core_value() {
    let parsed = parse_layer(&Schema::builtin(), Level::Global, FILE);
    assert_eq!(parsed.issues.len(), 2);
    assert!(parsed.issues.iter().all(|i| i.kind
        == IssueKind::LevelNotAllowed {
            level: Level::Global
        }));
    assert_eq!(
        parsed.issues[0].key.as_deref(),
        Some("core.fbneo.fbneo-neogeo-mode")
    );
    assert_eq!(parsed.layer.core_value("fbneo", "fbneo-neogeo-mode"), None);
}

#[test]
fn a_core_value_of_a_wrong_form_is_an_issue_and_the_rest_stays() {
    let text = "[core.fbneo]\nnumber = 3\n\"bad key\" = \"x\"\npipe = \"a|b\"\ngood = \"yes\"\n[core]\nflat = \"x\"\n[core.\"Bad-Core\"]\nk = \"v\"\n";
    let parsed = parse_layer(&Schema::builtin(), Level::Game, text);
    let kinds: Vec<_> = parsed
        .issues
        .iter()
        .map(|i| (i.key.clone().unwrap_or_default(), i.line))
        .collect();
    assert_eq!(
        kinds,
        [
            ("core.fbneo.number".to_owned(), Some(2)),
            ("core.fbneo.bad key".to_owned(), Some(3)),
            ("core.fbneo.pipe".to_owned(), Some(4)),
            ("core.flat".to_owned(), Some(7)),
            ("core.Bad-Core.k".to_owned(), Some(9)),
        ]
    );
    assert!(matches!(
        parsed.issues[0].kind,
        IssueKind::Invalid {
            reason: Invalid::WrongType { .. }
        }
    ));
    assert!(matches!(
        parsed.issues[2].kind,
        IssueKind::Invalid {
            reason: Invalid::BadCoreValue { .. }
        }
    ));
    assert_eq!(parsed.issues[3].kind, IssueKind::UnknownKey);
    assert_eq!(parsed.layer.core_value("fbneo", "good"), Some("yes"));
}

#[test]
fn set_core_checks_the_level_and_the_form() {
    let mut layer = Layer::new(Level::System);
    assert_eq!(layer.set_core("fbneo", "k-1", "On"), Ok(None));
    assert_eq!(
        layer.set_core("fbneo", "k-1", "Off"),
        Ok(Some("On".to_owned()))
    );
    for (core, key, value) in [
        ("Fbneo", "k", "v"),
        ("fbneo", "", "v"),
        ("fbneo", "a.b", "v"),
        ("fbneo", "k", ""),
        ("fbneo", "k", "a;b"),
        ("fbneo", "k", "line\nbreak"),
    ] {
        assert!(
            matches!(
                layer.set_core(core, key, value),
                Err(SetError::CoreInvalid { .. })
            ),
            "{core} {key} {value:?}"
        );
    }
    let long = "x".repeat(CORE_VALUE_MAX_LEN + 1);
    assert!(layer.set_core("fbneo", "k", &long).is_err());
    assert_eq!(
        Layer::new(Level::Global).set_core("fbneo", "k", "v"),
        Err(SetError::CoreLevelNotAllowed {
            level: Level::Global
        })
    );
    assert_eq!(layer.remove_core("fbneo", "k-1"), Some("Off".to_owned()));
    assert_eq!(layer.remove_core("fbneo", "k-1"), None);
    assert!(layer.core_values("fbneo").is_empty());
}

#[test]
fn the_game_value_wins_over_the_system_value() {
    let mut game = Layer::new(Level::Game);
    let mut system = Layer::new(Level::System);
    system.set_core("c", "a", "1").unwrap();
    system.set_core("c", "b", "2").unwrap();
    game.set_core("c", "a", "3").unwrap();
    let layers = Layers::try_new(None, Some(&system), Some(&game)).unwrap();
    assert_eq!(layers.core_value("c", "a"), Some(("3", Source::Game)));
    assert_eq!(layers.core_value("c", "b"), Some(("2", Source::System)));
    assert_eq!(layers.core_value("c", "z"), None);
}

#[test]
fn an_edit_writes_and_removes_core_values_and_keeps_the_rest() {
    let schema = Schema::builtin();
    let text = "# my file\n[display]\nstyle = \"2x\"\n";
    let new = edit(
        &schema,
        Level::Game,
        text,
        &[Change::SetCore {
            core: "fbneo",
            key: "fbneo-neogeo-mode",
            value: "AES_EUR",
        }],
    )
    .unwrap();
    assert!(new.contains("# my file\n"), "{new}");
    let parsed = parse_layer(&schema, Level::Game, &new);
    assert!(parsed.issues.is_empty(), "{new}");
    assert_eq!(
        parsed.layer.core_value("fbneo", "fbneo-neogeo-mode"),
        Some("AES_EUR")
    );
    let removed = edit(
        &schema,
        Level::Game,
        &new,
        &[Change::UnsetCore {
            core: "fbneo",
            key: "fbneo-neogeo-mode",
        }],
    )
    .unwrap();
    assert!(!removed.contains("core"), "no empty table stays: {removed}");
    assert!(removed.contains("style = \"2x\""));
}

#[test]
fn an_edit_refuses_a_core_value_at_the_global_level_or_of_a_wrong_form() {
    let schema = Schema::builtin();
    let set = |level, value| {
        edit(
            &schema,
            level,
            "",
            &[Change::SetCore {
                core: "fbneo",
                key: "k",
                value,
            }],
        )
    };
    assert!(matches!(
        set(Level::Global, "v"),
        Err(EditError::Rejected(SetError::CoreLevelNotAllowed { .. }))
    ));
    assert!(matches!(
        set(Level::System, "a|b"),
        Err(EditError::Rejected(SetError::CoreInvalid { .. }))
    ));
}
