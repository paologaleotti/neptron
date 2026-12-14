use super::super::{Catalog, CatalogError, Source};
use super::*;

const SYSTEMS: [(&str, &str); 2] = [
    (
        "arcade",
        "format = 1\nfolder = \"arcade\"\naliases = []\nname = \"Arcade\"\nextensions = [\"zip\"]\n",
    ),
    (
        "neogeo",
        "format = 1\nfolder = \"neogeo\"\naliases = []\nname = \"Neo Geo\"\nextensions = [\"zip\"]\n",
    ),
];

const HEAD: &str = "format = 1\nid = \"c\"\nname = \"C\"\nlibrary = \"c.so\"\nsystems = [\"arcade\", \"neogeo\"]\nlicence = \"MIT\"\n";

const FULL: &str = r#"
[options]
c-vertical = "disabled"
c-frameskip = "0"
c-bios = "set"
c-dither = "on"

[machine.pi3]
c-frameskip = "2"

[machine.pi4]
c-frameskip = "1"
c-dither = "off"

[[option]]
key = "c-vertical"
class = "owned"
rule = "fixed"

[[option]]
key = "c-bios"
class = "shown"
label = "BIOS"
help = "The BIOS of the console."
apply = "restart"
systems = ["neogeo"]
some_games = true
values = [
  { value = "set", label = "Set" },
  { value = "aes", label = "Home (AES)", help = "The home console." },
]

[[option]]
key = "c-dither"
class = "shown"
label = "Dithering"
help = "The dot pattern."
apply = "live"
values = [
  { value = "on", label = "On" },
  { value = "off", label = "Off" },
]
"#;

fn parse(body: &str) -> Result<CoreDef, CatalogError> {
    let text = format!("{HEAD}{body}");
    let systems: Vec<Source<'_>> = SYSTEMS
        .iter()
        .map(|(name, text)| Source { name, text })
        .collect();
    let cores = [Source {
        name: "c",
        text: &text,
    }];
    Catalog::from_sources(&systems, &cores).map(|c| c.cores()[0].clone())
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

#[test]
fn the_classes_and_the_machine_tables_are_read() {
    let core = parse(FULL).expect("a valid file");
    assert!(core.owns("c-vertical"));
    assert!(!core.owns("c-dither"));
    let keys: Vec<_> = core.shown_options("neogeo").map(|(k, _)| k).collect();
    assert_eq!(keys, ["c-bios", "c-dither"]);
    let keys: Vec<_> = core.shown_options("arcade").map(|(k, _)| k).collect();
    assert_eq!(keys, ["c-dither"], "the BIOS shows on neogeo only");
    let (_, bios) = core.shown_options("neogeo").next().expect("the BIOS");
    assert_eq!(bios.apply, Apply::Restart);
    assert!(bios.some_games);
    let (_, dither) = core.shown_options("neogeo").nth(1).expect("the dither");
    assert!(!dither.some_games, "the default is false");
    assert_eq!(
        bios.value("aes").map(|v| v.help.as_str()),
        Some("The home console.")
    );
    assert_eq!(
        core.default_option("c-frameskip", MachineClass::Pc),
        Some("0")
    );
    assert_eq!(
        core.default_option("c-frameskip", MachineClass::Pi3),
        Some("2")
    );
    assert_eq!(
        core.default_option("c-dither", MachineClass::Pi4),
        Some("off")
    );
    assert_eq!(
        core.default_option("c-dither", MachineClass::Pi5),
        Some("on")
    );
    assert_eq!(core.default_option("c-other", MachineClass::Pc), None);
}

#[test]
fn a_file_with_no_new_keys_has_no_classes() {
    let core = parse("").expect("a valid file");
    assert!(core.option_specs.is_empty());
    assert!(core.machine_options.is_empty());
}

#[test]
fn each_step_of_the_resolution_wins_over_the_next() {
    let core = parse(FULL).expect("a valid file");
    let resolved = core.resolve_options("neogeo", MachineClass::Pi4, &[], &[], &Offers::default());
    assert!(resolved.ignored.is_empty());
    assert_eq!(
        resolved.values,
        pairs(&[
            ("c-bios", "set"),
            ("c-dither", "off"),
            ("c-frameskip", "1"),
            ("c-vertical", "disabled"),
        ]),
        "the defaults of the Pi 4 over the defaults of every machine"
    );
    let system = pairs(&[("c-dither", "on"), ("c-bios", "aes")]);
    let resolved = core.resolve_options(
        "neogeo",
        MachineClass::Pi4,
        &[],
        &system,
        &Offers::default(),
    );
    assert_eq!(resolved.values[0], ("c-bios".to_owned(), "aes".to_owned()));
    assert_eq!(resolved.values[1], ("c-dither".to_owned(), "on".to_owned()));
    let game = pairs(&[("c-dither", "off")]);
    let resolved = core.resolve_options(
        "neogeo",
        MachineClass::Pc,
        &game,
        &system,
        &Offers::default(),
    );
    assert_eq!(
        resolved.values[1],
        ("c-dither".to_owned(), "off".to_owned()),
        "the game wins over the system"
    );
}

#[test]
fn user_values_that_do_not_fit_are_ignored_with_their_reason() {
    let core = parse(FULL).expect("a valid file");
    let game = pairs(&[
        ("c-vertical", "enabled"),
        ("c-frameskip", "3"),
        ("c-dither", "sometimes"),
    ]);
    let system = pairs(&[("c-bios", "aes")]);
    let resolved = core.resolve_options(
        "arcade",
        MachineClass::Pc,
        &game,
        &system,
        &Offers::default(),
    );
    let reasons: Vec<_> = resolved
        .ignored
        .iter()
        .map(|i| (i.key.as_str(), i.level, i.reason))
        .collect();
    assert_eq!(
        reasons,
        [
            ("c-vertical", UserLevel::Game, IgnoreReason::Owned),
            ("c-frameskip", UserLevel::Game, IgnoreReason::NotShown),
            ("c-dither", UserLevel::Game, IgnoreReason::UnknownValue),
            ("c-bios", UserLevel::System, IgnoreReason::NotShown),
        ]
    );
    assert_eq!(
        resolved.values,
        pairs(&[
            ("c-bios", "set"),
            ("c-dither", "on"),
            ("c-frameskip", "0"),
            ("c-vertical", "disabled"),
        ]),
        "the owned value wins and the defaults hold"
    );
    assert_eq!(
        resolved.ignored[0].to_string(),
        "core option c-vertical = enabled at the game level is ignored: NEPTRON sets this option"
    );
}

#[test]
fn every_refused_form_names_its_fault() {
    let shown = |extra: &str| {
        format!(
            "[options]\nk = \"a\"\n[[option]]\nkey = \"k\"\nclass = \"shown\"\nlabel = \"Label\"\nhelp = \"Help.\"\napply = \"live\"\nvalues = [{{ value = \"a\", label = \"A\" }}, {{ value = \"b\", label = \"B\" }}]\n{extra}"
        )
    };
    let cases = [
        ("[machine.pc2]\nk = \"a\"\n", "machine class"),
        ("[machine.pc]\n\"k k\" = \"a\"\n", "core option key"),
        ("[machine.pc]\nk = \"a|b\"\n", "core option value"),
        (
            "[options]\nk = \"a\"\n[machine.pc]\nk = \"b\"\n[[option]]\nkey = \"k\"\nclass = \"owned\"\nrule = \"fixed\"\n",
            "machine default",
        ),
        (
            "[[option]]\nkey = \"k\"\nclass = \"owned\"\nrule = \"fixed\"\n",
            "owned option",
        ),
        (
            "[options]\nk = \"a\"\n[[option]]\nkey = \"k\"\nclass = \"owned\"\n",
            "owned option rule",
        ),
        (
            "[options]\nk = \"a\"\n[[option]]\nkey = \"k\"\nclass = \"owned\"\nrule = \"fixed\"\nlabel = \"L\"\n",
            "owned option",
        ),
        (
            "[options]\nk = \"a\"\n[[option]]\nkey = \"k\"\nclass = \"owned\"\nrule = \"fixed\"\nsome_games = true\n",
            "owned option",
        ),
        (
            "[options]\nk = \"a\"\n[[option]]\nkey = \"k\"\nclass = \"other\"\n",
            "option class",
        ),
        (&shown("systems = [\"nes\"]\n"), "option system"),
        (&shown("rule = \"fixed\"\n"), "shown option"),
        (
            &shown("[[option]]\nkey = \"k\"\nclass = \"owned\"\nrule = \"fixed\"\n"),
            "option entry",
        ),
        (
            &shown("").replace(
                "label = \"Label\"",
                "label = \"A label that is far too long\"",
            ),
            "option label",
        ),
        (
            &shown("").replace("help = \"Help.\"", "help = \"\""),
            "option help",
        ),
        (
            &shown("").replace("apply = \"live\"", "apply = \"now\""),
            "option apply",
        ),
        (
            &shown("").replace("label = \"B\"", "label = \"A value too long\""),
            "option value label",
        ),
        (
            &shown("").replace("value = \"b\"", "value = \"a\""),
            "option value",
        ),
        (
            &shown("").replace(", { value = \"b\", label = \"B\" }", ""),
            "shown option",
        ),
        (
            &shown("").replace("k = \"a\"\n[[", "k = \"z\"\n[["),
            "shown option",
        ),
    ];
    for (body, what) in cases {
        match parse(body) {
            Err(CatalogError::BadName { what: found, .. }) => {
                assert!(found.starts_with(what), "{body}: {found}");
            }
            other => panic!("{body}: {other:?}"),
        }
    }
    assert!(matches!(
        parse(&shown("").replace("help = \"Help.\"\n", "")),
        Err(CatalogError::Empty {
            field: "option.help",
            ..
        })
    ));
    parse(&shown("")).expect("the base case is valid");
}

#[test]
fn the_limits_of_the_texts_hold_for_the_layout() {
    assert_eq!(OPTION_LABEL_MAX_CHARS, 21);
    assert_eq!(VALUE_LABEL_MAX_CHARS, 14);
    assert_eq!(OPTION_HELP_MAX_CHARS, 88);
    assert_eq!(MachineClass::from_name("pi4"), Some(MachineClass::Pi4));
    assert_eq!(MachineClass::from_name("PC"), None);
    for class in MACHINE_CLASSES {
        assert_eq!(MachineClass::from_name(class.name()), Some(class));
    }
}

const RULES: &str = r#"
[options]
c-dither = "on"

[[option]]
key = "c-cable"
class = "owned"
rule = "cable"
values = { vga = "VGA", interlaced = "TV (RGB)" }

[[option]]
key = "c-broadcast"
class = "owned"
rule = "region"
values = { pal = "PAL", other = "NTSC" }
"#;

#[test]
fn the_rules_cable_and_region_are_read_with_their_values() {
    let core = parse(RULES).expect("valid");
    let rules: Vec<(&str, &OptionRule)> = core.option_rules().collect();
    assert_eq!(
        rules,
        [
            (
                "c-cable",
                &OptionRule::Cable {
                    vga: "VGA".to_owned(),
                    interlaced: "TV (RGB)".to_owned(),
                }
            ),
            (
                "c-broadcast",
                &OptionRule::Region {
                    pal: "PAL".to_owned(),
                    other: "NTSC".to_owned(),
                }
            ),
        ]
    );
    assert!(core.owns("c-cable") && core.owns("c-broadcast"));
    assert_eq!(rules[0].1.values(), ["VGA", "TV (RGB)"]);
    assert_eq!(core.shown_options("arcade").count(), 0);
}

/// The launch sets a rule option, so the resolution gives it no value and
/// ignores a user value for it.
#[test]
fn a_rule_option_gets_no_value_from_the_resolution() {
    let core = parse(RULES).expect("valid");
    let game = pairs(&[("c-cable", "VGA")]);
    let resolved = core.resolve_options("arcade", MachineClass::Pc, &game, &[], &Offers::default());
    assert_eq!(resolved.values, pairs(&[("c-dither", "on")]));
    assert_eq!(resolved.ignored.len(), 1);
    assert_eq!(resolved.ignored[0].reason, IgnoreReason::Owned);
}

#[test]
fn every_refused_rule_form_names_its_fault() {
    let cable = RULES
        .split("\n[[option]]\nkey = \"c-broadcast\"")
        .next()
        .unwrap_or_default();
    let cases = [
        (
            cable.replace("rule = \"cable\"", "rule = \"monitor\""),
            "owned option rule",
        ),
        (
            cable.replace(", interlaced = \"TV (RGB)\"", ""),
            "rule option",
        ),
        (cable.replace(" }", ", svideo = \"S\" }"), "rule value name"),
        (cable.replace("\"VGA\"", "\"V|GA\""), "core option value"),
        (
            cable.replace("c-dither = \"on\"", "c-cable = \"VGA\""),
            "rule option",
        ),
        (
            cable.replace(
                "values = { vga = \"VGA\", interlaced = \"TV (RGB)\" }",
                "values = [{ value = \"VGA\", label = \"VGA\" }]",
            ),
            "rule option",
        ),
        (
            format!("{cable}[machine.pc]\nc-cable = \"VGA\"\n"),
            "machine default",
        ),
        (
            cable.replace("rule = \"cable\"", "rule = \"cable\"\nlabel = \"Cable\""),
            "owned option",
        ),
        (
            RULES.replace("[options]\n", "[options]\nc-x = \"1\"\n")
                + "\n[[option]]\nkey = \"c-x\"\nclass = \"owned\"\nrule = \"fixed\"\nvalues = { vga = \"a\", interlaced = \"b\" }\n",
            "fixed option",
        ),
    ];
    for (body, what) in cases {
        match parse(&body) {
            Err(CatalogError::BadName { what: found, .. }) => {
                assert!(found.starts_with(what), "{body}: {found}");
            }
            other => panic!("{body}: {other:?}"),
        }
    }
    parse(cable).expect("the base case is valid");
}

/// The files of the player offer only some values: the page lists those,
/// and a user value that they do not offer is ignored, so the default of
/// the core file runs. Another system keeps every value.
#[test]
fn a_value_that_the_files_do_not_offer_is_ignored_and_the_default_runs() {
    let core = parse(FULL).expect("valid");
    let mut offers = Offers::default();
    offers.limit("neogeo", "c-bios", vec!["set".to_owned()]);
    let (_, bios) = core.shown_options("neogeo").next().expect("the BIOS");
    let listed: Vec<&str> = bios
        .offered("neogeo", "c-bios", &offers)
        .map(|v| v.value.as_str())
        .collect();
    assert_eq!(listed, ["set"]);
    assert_eq!(bios.offered("arcade", "c-bios", &offers).count(), 2);
    assert!(offers.allows("neogeo", "c-dither", "off"), "no limit");
    let game = pairs(&[("c-bios", "aes")]);
    let resolved = core.resolve_options("neogeo", MachineClass::Pc, &game, &[], &offers);
    assert_eq!(resolved.values[0], ("c-bios".to_owned(), "set".to_owned()));
    assert_eq!(resolved.ignored.len(), 1);
    assert_eq!(resolved.ignored[0].reason, IgnoreReason::NotOffered);
    assert_eq!(
        resolved.ignored[0].to_string(),
        "core option c-bios = aes at the game level is ignored: \
         the files of the player do not offer this value, so the default runs"
    );
    offers.limit("neogeo", "c-bios", vec!["set".to_owned(), "aes".to_owned()]);
    let resolved = core.resolve_options("neogeo", MachineClass::Pc, &game, &[], &offers);
    assert_eq!(resolved.values[0], ("c-bios".to_owned(), "aes".to_owned()));
    assert!(
        resolved.ignored.is_empty(),
        "a new limit replaces the old one"
    );
}
