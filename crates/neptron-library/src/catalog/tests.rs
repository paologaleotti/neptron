use super::*;
use neptron_types::InPlacePattern;

const NES: &str = r#"
format = 1
folder = "nes"
aliases = []
name = "NES"
extensions = ["nes"]
"#;

const MD: &str = r#"
format = 1
folder = "megadrive"
aliases = ["genesis"]
name = "Mega Drive"
extensions = ["md", "bin"]
"#;

const CORE_NES: &str = r#"
format = 1
id = "nescore"
name = "Nes Core"
library = "nescore_libretro.so"
systems = ["nes"]
licence = "MIT"
"#;

const CORE_MD: &str = r#"
format = 1
id = "mdcore"
name = "MD Core"
library = "mdcore_libretro.so"
systems = ["megadrive"]
licence = "MIT"
"#;

fn src<'a>(name: &'a str, text: &'a str) -> Source<'a> {
    Source { name, text }
}

fn catalog(systems: &[Source<'_>], cores: &[Source<'_>]) -> Result<Catalog, CatalogError> {
    Catalog::from_sources(systems, cores)
}

fn ok_systems() -> [Source<'static>; 2] {
    [src("nes", NES), src("megadrive", MD)]
}

fn ok_cores() -> [Source<'static>; 2] {
    [src("nescore", CORE_NES), src("mdcore", CORE_MD)]
}

#[test]
fn builtin_catalog_has_the_mvp_systems() {
    let catalog = Catalog::builtin().expect("the built-in definitions are valid");
    let folders: Vec<&str> = catalog
        .systems()
        .iter()
        .map(|s| s.folder.as_str())
        .collect();
    assert_eq!(
        folders,
        [
            "nes",
            "snes",
            "megadrive",
            "arcade",
            "neogeo",
            "psx",
            "dreamcast",
            "naomi",
            "atomiswave"
        ]
    );
    assert_eq!(catalog.system_for_folder("genesis"), Some(2));
    assert_eq!(
        catalog.core_for("nes").map(|c| c.id.as_str()),
        Some("fceumm")
    );
    assert_eq!(
        catalog.core_for("snes").map(|c| c.id.as_str()),
        Some("snes9x")
    );
    assert_eq!(
        catalog.core_for("megadrive").map(|c| c.library.as_str()),
        Some("genesis_plus_gx_libretro.so")
    );
    assert!(catalog.cores().iter().all(|c| !c.licence.is_empty()));
}

#[test]
fn builtin_arcade_systems_run_fbneo_from_zip_sets() {
    let catalog = Catalog::builtin().expect("the built-in definitions are valid");
    for folder in ["arcade", "fbneo", "fba", "FBA", "neogeo"] {
        let system = catalog
            .system_for_folder(folder)
            .and_then(|i| catalog.systems().get(i))
            .unwrap_or_else(|| panic!("{folder} is a system folder"));
        assert_eq!(system.extensions, ["zip"], "{folder}");
        assert!(system.always_progressive, "{folder}");
        let core = catalog.core_for(&system.folder).expect("the core");
        assert_eq!(core.id, "fbneo");
        assert_eq!(core.library, "fbneo_libretro.so");
    }
    assert_eq!(
        catalog.system_for_folder("fbneo"),
        catalog.system_for_folder("arcade")
    );
    assert_ne!(
        catalog.system_for_folder("neogeo"),
        catalog.system_for_folder("arcade")
    );
    for folder in ["mame", "mame2003", "mame2003-plus", "mame-libretro"] {
        assert_eq!(catalog.system_for_folder(folder), None, "{folder}");
    }
    for console in ["nes", "snes", "megadrive"] {
        assert!(!catalog.system(console).unwrap().always_progressive);
    }
    assert!(catalog.is_bios_set("arcade", "neogeo"));
    assert!(catalog.is_bios_set("neogeo", "neogeo"));
    assert!(!catalog.is_bios_set("nes", "neogeo"));
}

#[test]
fn builtin_cartridge_systems_accept_zip_and_none_7z() {
    let catalog = Catalog::builtin().expect("the built-in definitions are valid");
    for system in catalog.systems() {
        // A disc image is opened by its path, never from an archive.
        let zip = !system.has_discs();
        assert_eq!(system.accepts_extension("zip"), zip, "{}", system.folder);
        assert!(!system.accepts_extension("7z"), "{}", system.folder);
    }
}

#[test]
fn folder_and_extension_match_ignore_ascii_case() {
    let c = catalog(&ok_systems(), &ok_cores()).unwrap();
    assert_eq!(c.system_for_folder("NES"), Some(0));
    assert_eq!(c.system_for_folder("Genesis"), Some(1));
    assert_eq!(c.system_for_folder("snes"), None);
    let md = c.system("megadrive").unwrap();
    assert!(md.accepts_extension("MD"));
    assert!(md.accepts_extension("bin"));
    assert!(!md.accepts_extension("smd"));
    assert!(!md.accepts_extension(""));
}

#[test]
fn always_progressive_defaults_to_false() {
    let c = catalog(&ok_systems(), &ok_cores()).unwrap();
    assert!(!c.system("nes").unwrap().always_progressive);
    let text = format!("{NES}always_progressive = true\n");
    let c = catalog(&[src("nes", &text)], &[src("nescore", CORE_NES)]).unwrap();
    assert!(c.system("nes").unwrap().always_progressive);
    let text = format!("{NES}always_progressive = false\n");
    let c = catalog(&[src("nes", &text)], &[src("nescore", CORE_NES)]).unwrap();
    assert!(!c.system("nes").unwrap().always_progressive);
}

#[test]
fn widths_default_to_none_and_keep_their_order() {
    let c = catalog(&ok_systems(), &ok_cores()).unwrap();
    assert!(c.system("nes").unwrap().widths.is_empty());
    let text = format!("{MD}widths = [320, 256]\n");
    let c = catalog(&[src("megadrive", &text)], &[src("mdcore", CORE_MD)]).unwrap();
    assert_eq!(c.system("megadrive").unwrap().widths, [320, 256]);
}

#[test]
fn a_bad_widths_list_is_refused() {
    for list in [
        "[256]",
        "[256, 0]",
        "[256, 5000]",
        "[256, 256]",
        "[1, 2, 3, 4, 5, 6, 7, 8, 9]",
    ] {
        let text = format!("{MD}widths = {list}\n");
        let err = catalog(&[src("megadrive", &text)], &[src("mdcore", CORE_MD)]).unwrap_err();
        assert!(
            matches!(err, CatalogError::Widths { .. }),
            "{list}: {err:?}"
        );
    }
}

#[test]
fn the_systems_that_change_their_width_in_play_name_their_widths() {
    let catalog = Catalog::builtin().unwrap();
    let widths = |id: &str| catalog.system(id).unwrap().widths.clone();
    assert_eq!(widths("snes"), [256, 512]);
    assert_eq!(widths("megadrive"), [320, 256]);
    assert_eq!(widths("psx"), [320, 256, 640, 512, 368]);
    for fixed in ["nes", "arcade", "neogeo"] {
        assert!(widths(fixed).is_empty(), "{fixed}");
    }
}

#[test]
fn always_progressive_must_be_a_boolean() {
    let text = format!("{NES}always_progressive = \"yes\"\n");
    let err = catalog(&[src("nes", &text)], &[src("nescore", CORE_NES)]).unwrap_err();
    assert!(matches!(err, CatalogError::Parse { .. }), "{err:?}");
}

#[test]
fn bad_toml_is_a_parse_error() {
    let err = catalog(&[src("nes", "format = ")], &[]).unwrap_err();
    assert!(matches!(err, CatalogError::Parse { ref source_name, .. } if source_name == "nes"));
}

#[test]
fn unknown_key_is_rejected() {
    let text = format!("{NES}\nbios_folder = []\n");
    let err = catalog(&[src("nes", &text)], &[]).unwrap_err();
    assert!(matches!(err, CatalogError::Parse { .. }), "{err:?}");
}

#[test]
fn missing_key_is_rejected() {
    let text = NES.replace("aliases = []", "");
    let err = catalog(&[src("nes", &text)], &[]).unwrap_err();
    assert!(matches!(err, CatalogError::Parse { .. }), "{err:?}");
}

#[test]
fn other_format_is_rejected() {
    let text = NES.replace("format = 1", "format = 2");
    let err = catalog(&[src("nes", &text)], &[]).unwrap_err();
    assert_eq!(
        err,
        CatalogError::Format {
            source_name: "nes".into(),
            found: 2,
            expected: 1
        }
    );
}

#[test]
fn folder_must_equal_file_name() {
    let err = catalog(&[src("famicom", NES)], &[]).unwrap_err();
    assert!(matches!(err, CatalogError::NameMismatch { ref id, .. } if id == "nes"));
}

#[test]
fn bad_names_are_rejected() {
    for (field, value) in [
        ("folder = \"nes\"", "folder = \"NES\""),
        ("folder = \"nes\"", "folder = \".nes\""),
        ("folder = \"nes\"", "folder = \"a/b\""),
        ("aliases = []", "aliases = [\"\"]"),
        ("extensions = [\"nes\"]", "extensions = [\".nes\"]"),
        ("extensions = [\"nes\"]", "extensions = [\"NES\"]"),
        ("extensions = [\"nes\"]", "extensions = [\"\"]"),
    ] {
        let text = NES.replace(field, value);
        let name = if value.starts_with("folder") {
            "x"
        } else {
            "nes"
        };
        let err = catalog(&[src(name, &text)], &[]).unwrap_err();
        assert!(
            matches!(err, CatalogError::BadName { .. }),
            "{value}: {err:?}"
        );
    }
}

#[test]
fn empty_fields_are_rejected() {
    let text = NES.replace("name = \"NES\"", "name = \" \"");
    let err = catalog(&[src("nes", &text)], &[]).unwrap_err();
    assert!(matches!(err, CatalogError::Empty { field: "name", .. }));
    let text = NES.replace("extensions = [\"nes\"]", "extensions = []");
    let err = catalog(&[src("nes", &text)], &[]).unwrap_err();
    assert!(matches!(
        err,
        CatalogError::Empty {
            field: "extensions",
            ..
        }
    ));
    let text = CORE_NES.replace("systems = [\"nes\"]", "systems = []");
    let err = catalog(&[src("nes", NES)], &[src("nescore", &text)]).unwrap_err();
    assert!(matches!(
        err,
        CatalogError::Empty {
            field: "systems",
            ..
        }
    ));
    let text = CORE_NES.replace("licence = \"MIT\"", "licence = \"\"");
    let err = catalog(&[src("nes", NES)], &[src("nescore", &text)]).unwrap_err();
    assert!(matches!(
        err,
        CatalogError::Empty {
            field: "licence",
            ..
        }
    ));
}

#[test]
fn library_must_be_a_file_name() {
    let text = CORE_NES.replace("nescore_libretro.so", "../x.so");
    let err = catalog(&[src("nes", NES)], &[src("nescore", &text)]).unwrap_err();
    assert!(matches!(err, CatalogError::BadName { .. }), "{err:?}");
}

#[test]
fn alias_that_equals_another_folder_is_rejected() {
    let md = MD.replace("\"genesis\"", "\"nes\"");
    let err = catalog(&[src("nes", NES), src("megadrive", &md)], &ok_cores()).unwrap_err();
    assert_eq!(
        err,
        CatalogError::DuplicateFolder {
            folder: "nes".into()
        }
    );
}

#[test]
fn duplicate_core_is_rejected() {
    let err = catalog(
        &ok_systems(),
        &[src("nescore", CORE_NES), src("nescore", CORE_NES)],
    )
    .unwrap_err();
    assert_eq!(
        err,
        CatalogError::DuplicateCore {
            id: "nescore".into()
        }
    );
}

#[test]
fn core_with_unknown_system_is_rejected() {
    let text = CORE_NES.replace("systems = [\"nes\"]", "systems = [\"psx\"]");
    let err = catalog(&ok_systems(), &[src("nescore", &text)]).unwrap_err();
    assert_eq!(
        err,
        CatalogError::UnknownSystem {
            core: "nescore".into(),
            system: "psx".into()
        }
    );
}

#[test]
fn every_system_needs_exactly_one_core() {
    let err = catalog(&ok_systems(), &[src("nescore", CORE_NES)]).unwrap_err();
    assert_eq!(
        err,
        CatalogError::CoreCount {
            system: "megadrive".into(),
            cores: 0
        }
    );
    let both = CORE_MD.replace(
        "systems = [\"megadrive\"]",
        "systems = [\"megadrive\", \"nes\"]",
    );
    let err = catalog(
        &ok_systems(),
        &[src("nescore", CORE_NES), src("mdcore", &both)],
    )
    .unwrap_err();
    assert_eq!(
        err,
        CatalogError::MachineCoreCount {
            system: "nes".into(),
            machine: "pc",
            cores: 2
        }
    );
}

/// A core for the PC and another for the Pis, as PlayStation has.
fn split_cores(pc: &str, pi: &str) -> [String; 2] {
    let other = CORE_NES
        .replace("id = \"nescore\"", "id = \"nespi\"")
        .replace("nescore_libretro.so", "nespi_libretro.so");
    [
        format!("{CORE_NES}machines = {pc}\n"),
        format!("{other}machines = {pi}\n"),
    ]
}

#[test]
fn a_system_has_one_core_on_each_machine_class() {
    let [pc, pi] = split_cores("[\"pc\"]", "[\"pi5\", \"pi3\", \"pi4\"]");
    let c = catalog(
        &ok_systems(),
        &[
            src("nescore", &pc),
            src("nespi", &pi),
            src("mdcore", CORE_MD),
        ],
    )
    .expect("one core on each class");
    assert_eq!(c.cores()[0].machines, [MachineClass::Pc]);
    assert_eq!(
        c.cores()[1].machines,
        [MachineClass::Pi3, MachineClass::Pi4, MachineClass::Pi5],
        "the order of the classes"
    );
    assert_eq!(
        c.cores()[2].machines,
        MACHINE_CLASSES,
        "no key: every class"
    );
    for (machine, core) in [
        (MachineClass::Pc, "nescore"),
        (MachineClass::Pi3, "nespi"),
        (MachineClass::Pi4, "nespi"),
        (MachineClass::Pi5, "nespi"),
    ] {
        let m = c.for_machine(machine);
        assert_eq!(m.core_for("nes").map(|c| c.id.as_str()), Some(core));
        assert_eq!(
            m.core_for("megadrive").map(|c| c.id.as_str()),
            Some("mdcore")
        );
        assert_eq!(m.cores().len(), 2, "{machine:?}");
        assert_eq!(m.systems(), c.systems());
    }

    let [pc, pi] = split_cores("[\"pc\", \"pi4\"]", "[\"pi4\"]");
    let err = catalog(
        &ok_systems(),
        &[
            src("nescore", &pc),
            src("nespi", &pi),
            src("mdcore", CORE_MD),
        ],
    )
    .unwrap_err();
    assert_eq!(
        err,
        CatalogError::MachineCoreCount {
            system: "nes".into(),
            machine: "pi4",
            cores: 2
        }
    );
}

/// A system with no core on a machine class is left out of the catalog of
/// that class, so it is hidden there; the other systems keep their order.
#[test]
fn a_system_with_no_core_on_the_machine_is_left_out() {
    let pi_only = format!("{CORE_NES}machines = [\"pi3\"]\n");
    let c = catalog(
        &ok_systems(),
        &[src("nescore", &pi_only), src("mdcore", CORE_MD)],
    )
    .unwrap();
    let pc = c.for_machine(MachineClass::Pc);
    let folders: Vec<&str> = pc.systems().iter().map(|s| s.folder.as_str()).collect();
    assert_eq!(folders, ["megadrive"]);
    assert_eq!(pc.system_for_folder("nes"), None);
    assert_eq!(pc.core_for("nes"), None);
    let pi3 = c.for_machine(MachineClass::Pi3);
    assert_eq!(pi3.systems(), c.systems());
}

#[test]
fn the_machine_list_of_a_core_is_checked() {
    for (list, what) in [
        ("[]", "machines"),
        ("[\"pc\", \"pc\"]", "listed twice"),
        ("[\"pi2\"]", "machine class"),
        ("[\"PC\"]", "machine class"),
    ] {
        let core = format!("{CORE_NES}machines = {list}\n");
        let err = catalog(
            &ok_systems(),
            &[src("nescore", &core), src("mdcore", CORE_MD)],
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains(what), "{list}: {err}");
    }
}

#[test]
fn core_options_are_read_sorted_by_key() {
    let text = format!("{CORE_NES}\n[options]\nzeta = \"1\"\nalpha = \"top/bottom\"\n");
    let catalog = catalog(
        &ok_systems(),
        &[src("nescore", &text), src("mdcore", CORE_MD)],
    )
    .expect("valid options");
    let core = catalog.core_for("nes").expect("the core");
    assert_eq!(
        core.options,
        [
            ("alpha".to_owned(), "top/bottom".to_owned()),
            ("zeta".to_owned(), "1".to_owned())
        ]
    );
    let md = catalog.core_for("megadrive").expect("the core");
    assert!(md.options.is_empty(), "no table gives no options");
}

#[test]
fn core_option_keys_may_hold_a_hyphen() {
    let text = format!("{CORE_NES}\n[options]\nnes-diagnostic-input = \"Start + L + R\"\n");
    let catalog = catalog(
        &ok_systems(),
        &[src("nescore", &text), src("mdcore", CORE_MD)],
    )
    .expect("a key with `-` is valid");
    let core = catalog.core_for("nes").expect("the core");
    assert_eq!(
        core.options,
        [(
            "nes-diagnostic-input".to_owned(),
            "Start + L + R".to_owned()
        )]
    );
}

#[test]
fn the_internal_resolution_of_a_core_is_read_sorted_by_scale() {
    let table = "[internal_resolution]\noption = \"gl_res\"\nnative_lines = 240\nvalues = { 4 = \"4x\", 1 = \"1x\", 2 = \"2x\" }\n";
    let text = format!("{CORE_NES}\n{table}");
    let catalog = catalog(
        &ok_systems(),
        &[src("nescore", &text), src("mdcore", CORE_MD)],
    )
    .expect("a valid internal resolution");
    let core = catalog.core_for("nes").expect("the core");
    assert_eq!(
        core.internal_resolution,
        Some(InternalResolution {
            option: "gl_res".to_owned(),
            native_lines: 240,
            values: vec![
                (1, "1x".to_owned()),
                (2, "2x".to_owned()),
                (4, "4x".to_owned())
            ],
            machine_max: Vec::new(),
            apply: Apply::Live,
        })
    );
    let md = catalog.core_for("megadrive").expect("the core");
    assert_eq!(md.internal_resolution, None, "no table gives none");
}

#[test]
fn the_machine_limits_and_the_apply_of_an_internal_resolution_are_read() {
    let table = "[internal_resolution]\noption = \"gl_res\"\nnative_lines = 480\nvalues = { 1 = \"1x\", 2 = \"2x\" }\nmachine_max = { pi5 = 2, pc = 16, pi4 = 1 }\napply = \"restart\"\n";
    let text = format!("{CORE_NES}\n{table}");
    let limited = catalog(
        &ok_systems(),
        &[src("nescore", &text), src("mdcore", CORE_MD)],
    )
    .expect("valid machine limits");
    let scale = limited
        .core_for("nes")
        .and_then(|c| c.internal_resolution.clone())
        .expect("the table");
    assert_eq!(
        scale.machine_max,
        [
            (MachineClass::Pc, 16),
            (MachineClass::Pi4, 1),
            (MachineClass::Pi5, 2)
        ],
        "in the order of the classes"
    );
    assert_eq!(scale.apply, Apply::Restart);
    assert_eq!(scale.machine_limit(MachineClass::Pi4), Some(1));
    assert_eq!(scale.machine_limit(MachineClass::Pi3), None, "no entry");
    let live = "[internal_resolution]\noption = \"gl_res\"\nnative_lines = 480\nvalues = { 1 = \"1x\" }\napply = \"live\"\n";
    let text = format!("{CORE_NES}\n{live}");
    let catalog = catalog(
        &ok_systems(),
        &[src("nescore", &text), src("mdcore", CORE_MD)],
    )
    .expect("apply live");
    let scale = catalog
        .core_for("nes")
        .and_then(|c| c.internal_resolution.clone());
    assert_eq!(scale.map(|s| s.apply), Some(Apply::Live));
}

#[test]
fn a_bad_internal_resolution_is_rejected() {
    for table in [
        "option = \"a b\"\nnative_lines = 240\nvalues = { 1 = \"1x\" }",
        "option = \"res\"\nnative_lines = 0\nvalues = { 1 = \"1x\" }",
        "option = \"res\"\nnative_lines = 1025\nvalues = { 1 = \"1x\" }",
        "option = \"res\"\nnative_lines = 240\nvalues = { 2 = \"2x\" }",
        "option = \"res\"\nnative_lines = 240\nvalues = {}",
        "option = \"res\"\nnative_lines = 240\nvalues = { 0 = \"0x\", 1 = \"1x\" }",
        "option = \"res\"\nnative_lines = 240\nvalues = { 17 = \"17x\", 1 = \"1x\" }",
        "option = \"res\"\nnative_lines = 240\nvalues = { x = \"2x\", 1 = \"1x\" }",
        "option = \"res\"\nnative_lines = 240\nvalues = { 1 = \"a|b\" }",
        "option = \"res\"\nnative_lines = 240\nvalues = { 1 = \"1x\" }\nextra = 1",
        "option = \"res\"\nvalues = { 1 = \"1x\" }",
        "option = \"res\"\nnative_lines = 240\nvalues = { 1 = \"1x\" }\nmachine_max = { pi6 = 1 }",
        "option = \"res\"\nnative_lines = 240\nvalues = { 1 = \"1x\" }\nmachine_max = { pi4 = 0 }",
        "option = \"res\"\nnative_lines = 240\nvalues = { 1 = \"1x\" }\nmachine_max = { pi4 = 17 }",
        "option = \"res\"\nnative_lines = 240\nvalues = { 1 = \"1x\" }\nmachine_max = { pi4 = -1 }",
        "option = \"res\"\nnative_lines = 240\nvalues = { 1 = \"1x\" }\nmachine_max = { pi4 = \"1\" }",
        "option = \"res\"\nnative_lines = 240\nvalues = { 1 = \"1x\" }\napply = \"later\"",
        "option = \"res\"\nnative_lines = 240\nvalues = { 1 = \"1x\" }\napply = \"Live\"",
    ] {
        let text = format!("{CORE_NES}\n[internal_resolution]\n{table}\n");
        let result = catalog(
            &ok_systems(),
            &[src("nescore", &text), src("mdcore", CORE_MD)],
        );
        assert!(result.is_err(), "{table} must be refused");
    }
}

#[test]
fn bad_core_options_are_rejected() {
    for table in [
        "\"bad key\" = \"1\"",
        "\"a=b\" = \"1\"",
        "\"a;b\" = \"1\"",
        "\"a.b\" = \"1\"",
        "\"\" = \"1\"",
        "key = \"\"",
        "key = \"a|b\"",
        "key = \"a;b\"",
        "key = 1",
    ] {
        let text = format!("{CORE_NES}\n[options]\n{table}\n");
        let result = catalog(
            &ok_systems(),
            &[src("nescore", &text), src("mdcore", CORE_MD)],
        );
        assert!(
            matches!(
                result,
                Err(CatalogError::BadName { .. } | CatalogError::Parse { .. })
            ),
            "{table}: {result:?}"
        );
    }
}

/// The `option` lines of a core trace: each key with the values the core
/// announces.
fn announced(trace: &str) -> Vec<(String, Vec<String>)> {
    trace
        .lines()
        .filter_map(|line| line.strip_prefix("option "))
        .filter_map(|rest| {
            let (key, rest) = rest.split_once(" = ")?;
            let values = rest.split_once('[')?.1.split_once(']')?.0;
            Some((
                key.to_owned(),
                values.split('|').map(str::to_owned).collect(),
            ))
        })
        .collect()
}

/// The `name` of the `system` line of a core trace: the core's
/// `library_name`.
fn library_name(trace: &str) -> Option<&str> {
    trace
        .lines()
        .find_map(|line| line.strip_prefix("system name=\""))
        .and_then(|rest| rest.split_once('"'))
        .map(|(name, _)| name)
}

#[test]
fn builtin_core_options_are_announced_by_the_cores() {
    let traces = [
        (
            "fceumm",
            include_str!("../../../../tests/traces/fceumm.trace"),
        ),
        (
            "snes9x",
            include_str!("../../../../tests/traces/snes9x.trace"),
        ),
        (
            "genesis_plus_gx",
            include_str!("../../../../tests/traces/genesis_plus_gx.trace"),
        ),
        (
            "fbneo",
            include_str!("../../../../tests/traces/fbneo.trace"),
        ),
        (
            "pcsx_rearmed",
            include_str!("../../../../tests/traces/pcsx_rearmed.trace"),
        ),
        (
            "beetle_psx_hw",
            include_str!("../../../../tests/traces/beetle_psx_hw.trace"),
        ),
        (
            "flycast",
            include_str!("../../../../tests/traces/flycast.trace"),
        ),
    ];
    let catalog = Catalog::builtin().expect("the built-in definitions are valid");
    for core in catalog.cores() {
        assert!(
            traces.iter().any(|(id, _)| *id == core.id),
            "{} has no core trace to check its options against",
            core.id
        );
    }
    for (id, trace) in traces {
        let core = catalog
            .cores()
            .iter()
            .find(|c| c.id == id)
            .expect("the core");
        assert!(!core.options.is_empty(), "{id} has default options");
        assert_eq!(library_name(trace), Some(core.name.as_str()), "{id}");
        let mut announced = announced(trace);
        // FinalBurn Neo declares the BIOS of a Neo Geo set only for such a
        // set, so its values come from the options file of a run of an
        // owner's set (`cargo xtask core-trace --sets DIR`).
        if id == "fbneo" {
            announced.extend(self::announced(include_str!(
                "../../../../tests/traces/fbneo-neogeo.options"
            )));
        }
        let machine_values = core.machine_options.iter().flat_map(|(_, list)| list);
        let shown_values = core.option_specs.iter().flat_map(|spec| match &spec.class {
            OptionClass::Shown(shown) => shown
                .values
                .iter()
                .map(|v| (spec.key.clone(), v.value.clone()))
                .collect(),
            OptionClass::Rule(rule) => rule
                .values()
                .iter()
                .map(|v| (spec.key.clone(), (*v).to_owned()))
                .collect(),
            OptionClass::Owned => Vec::new(),
        });
        let shown_values: Vec<(String, String)> = shown_values.collect();
        for (key, value) in core
            .options
            .iter()
            .chain(machine_values)
            .chain(&shown_values)
        {
            let values = announced
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v)
                .unwrap_or_else(|| panic!("{id} does not announce {key}"));
            assert!(values.contains(value), "{id}: {key} has no value {value}");
        }
    }
}

/// PlayStation (`docs/spec/playstation.md`): Beetle PSX HW on the PC and
/// PCSX ReARMed on every Pi, the three BIOS files by region, the folder
/// names, the DualShock, the internal resolution of the GL core, and the
/// shown options of OP-126 and OP-127.
#[test]
fn playstation_runs_one_core_on_each_machine() {
    let catalog = Catalog::builtin().expect("the built-in definitions are valid");
    for folder in ["psx", "ps1", "playstation", "PSX"] {
        let i = catalog.system_for_folder(folder).expect(folder);
        assert_eq!(catalog.systems()[i].folder, "psx", "{folder}");
    }
    let psx = catalog.system("psx").expect("psx");
    assert_eq!(psx.name, "PlayStation");
    assert_eq!(psx.extensions, ["chd", "cue", "m3u"]);
    assert_eq!(
        psx.discs,
        [DiscFormat::Chd, DiscFormat::Cue, DiscFormat::M3u]
    );
    assert!(
        psx.bios
            .iter()
            .all(|b| b.size == 524_288 && b.crc32.len() == 1)
    );
    let first = |region: Region| {
        psx.bios
            .iter()
            .find(|b| b.region == Some(region))
            .map(|b| (b.file.as_str(), b.crc32[0]))
    };
    assert_eq!(first(Region::NtscJ), Some(("scph5500.bin", 0xff3e_eb8c)));
    assert_eq!(first(Region::NtscU), Some(("scph5501.bin", 0x8d8c_b7e4)));
    assert_eq!(first(Region::Pal), Some(("scph5502.bin", 0xd786_f0b9)));
    let count = |region: Region| psx.bios.iter().filter(|b| b.region == Some(region)).count();
    assert_eq!(
        (
            count(Region::NtscJ),
            count(Region::NtscU),
            count(Region::Pal)
        ),
        (6, 4, 5)
    );
    let usa_1001 = psx.bios.iter().find(|b| b.file == "scph1001.bin").unwrap();
    assert_eq!(
        (usa_1001.region, usa_1001.crc32[0]),
        (Some(Region::NtscU), 0x3715_7331)
    );
    let mut sums: Vec<u32> = psx.bios.iter().map(|b| b.crc32[0]).collect();
    sums.sort_unstable();
    sums.dedup();
    assert_eq!(sums.len(), psx.bios.len(), "one entry for each content");
    for (machine, core) in [
        (MachineClass::Pc, "beetle_psx_hw"),
        (MachineClass::Pi3, "pcsx_rearmed"),
        (MachineClass::Pi4, "pcsx_rearmed"),
        (MachineClass::Pi5, "pcsx_rearmed"),
    ] {
        let run = catalog.for_machine(machine);
        let def = run.core_for("psx").expect("a core on every machine");
        assert_eq!(def.id, core, "{machine:?}");
        assert_eq!(
            def.pad_device,
            Some(PadDevice {
                id: 517,
                name: "DualShock".to_owned()
            })
        );
        assert!(def.stick && !def.shoulder_triggers, "{core}");
        let flycast = ["dreamcast", "naomi", "atomiswave"];
        let missing: Vec<&str> = catalog
            .systems()
            .iter()
            .map(|s| s.folder.as_str())
            .filter(|f| run.system(f).is_none())
            .collect();
        let expected: &[&str] = if machine == MachineClass::Pi3 {
            &flycast
        } else {
            &[]
        };
        assert_eq!(missing, expected, "{machine:?}");
        let mut labels: Vec<&str> = def
            .shown_options("psx")
            .map(|(_, shown)| shown.label.as_str())
            .collect();
        labels.sort_unstable();
        let mut wanted = vec!["Console logo at start", "Dithering", "Fast disc loading"];
        if core == "beetle_psx_hw" {
            wanted.push("Steady 3D");
            wanted.sort_unstable();
        }
        assert_eq!(labels, wanted, "{core}");
        assert!(def.machine_options.is_empty(), "no frame skip (OP-127)");
    }
    let beetle = catalog.for_machine(MachineClass::Pc);
    let gl = beetle.core_for("psx").unwrap().internal_resolution.clone();
    let gl = gl.expect("the GL core sets its internal resolution");
    assert_eq!(gl.option, "beetle_psx_hw_internal_resolution");
    assert_eq!(gl.native_lines, 240);
    assert_eq!(gl.values[0], (1, "1x(native)".to_owned()));
    assert!(
        gl.machine_max.is_empty(),
        "Beetle PSX HW runs on the PC only"
    );
    assert_eq!(gl.apply, Apply::Live);
    let pcsx = catalog.for_machine(MachineClass::Pi3);
    assert_eq!(pcsx.core_for("psx").unwrap().internal_resolution, None);
    assert!(
        pcsx.core_for("psx").unwrap().bios_names.is_empty(),
        "PCSX ReARMed finds its BIOS by content"
    );
    assert_eq!(
        beetle.core_for("psx").unwrap().bios_names,
        [
            (Region::NtscJ, "scph5500.bin".to_owned()),
            (Region::NtscU, "scph5501.bin".to_owned()),
            (Region::Pal, "scph5502.bin".to_owned()),
        ]
    );
}

#[test]
fn bios_sets_belong_to_the_core_of_the_system() {
    let arcade = "format = 1\nfolder = \"arcade\"\naliases = []\nname = \"Arcade\"\n\
                  extensions = [\"zip\"]\n";
    let fbneo = "format = 1\nid = \"fbneo\"\nname = \"FB\"\nlibrary = \"fbneo_libretro.so\"\n\
                 systems = [\"arcade\"]\nlicence = \"MIT\"\n";
    let c = catalog(
        &[src("nes", NES), src("arcade", arcade)],
        &[src("nescore", CORE_NES), src("fbneo", fbneo)],
    )
    .unwrap();
    assert!(c.is_bios_set("arcade", "neogeo"));
    assert!(c.is_bios_set("arcade", "NEOGEO"));
    assert!(c.is_bios_set("arcade", "pgm"));
    assert!(!c.is_bios_set("arcade", "mslug"));
    assert!(!c.is_bios_set("arcade", "neogeo2"));
    assert!(!c.is_bios_set("nes", "neogeo"), "another core");
    assert!(!c.is_bios_set("psx", "neogeo"), "an unknown system");
}

const DISC_SYSTEM: &str = r#"
format = 1
folder = "nes"
aliases = []
name = "Disc"
extensions = ["chd", "cue", "m3u", "nes"]
discs = ["cue", "chd", "m3u"]

[[bios]]
file = "fw-1.bin"
size = 4
crc32 = ["0a0b0c0d"]

[[bios]]
file = "eu_2.BIN"
region = "pal"
size = 16777216
crc32 = ["ffffffff", "00000001"]
"#;

fn disc_catalog(text: &str) -> Result<Catalog, CatalogError> {
    catalog(&[src("nes", text)], &[src("nescore", CORE_NES)])
}

#[test]
fn a_system_declares_disc_formats_and_bios_files() {
    let catalog = disc_catalog(DISC_SYSTEM).expect("valid");
    let system = &catalog.systems()[0];
    assert_eq!(
        system.discs,
        [DiscFormat::Cue, DiscFormat::Chd, DiscFormat::M3u]
    );
    assert!(system.has_discs());
    assert_eq!(system.disc_format("CUE"), Some(DiscFormat::Cue));
    assert_eq!(system.disc_format("nes"), None);
    assert_eq!(
        system.bios,
        [
            BiosFile {
                file: "fw-1.bin".to_owned(),
                region: None,
                size: 4,
                crc32: vec![0x0a0b_0c0d],
            },
            BiosFile {
                file: "eu_2.BIN".to_owned(),
                region: Some(Region::Pal),
                size: 16 * 1024 * 1024,
                crc32: vec![0xffff_ffff, 1],
            },
        ]
    );
    let plain = catalog_of_nes();
    assert!(!plain.systems()[0].has_discs());
    assert!(plain.systems()[0].bios.is_empty());
}

fn catalog_of_nes() -> Catalog {
    catalog(&[src("nes", NES)], &[src("nescore", CORE_NES)]).expect("valid")
}

#[test]
fn only_the_disc_systems_have_discs_and_bios_files() {
    let catalog = Catalog::builtin().expect("valid");
    for system in catalog.systems() {
        let disc = ["psx", "dreamcast"].contains(&system.folder.as_str());
        assert_eq!(system.has_discs(), disc, "{}", system.folder);
        assert_eq!(!system.bios.is_empty(), disc, "{}", system.folder);
    }
}

#[test]
fn bad_disc_and_bios_keys_are_refused() {
    let cases = [
        ("discs = [\"cue\", \"chd\", \"m3u\"]", "discs = [\"iso\"]"),
        ("discs = [\"cue\", \"chd\", \"m3u\"]", "discs = [\"CUE\"]"),
        (
            "discs = [\"cue\", \"chd\", \"m3u\"]",
            "discs = [\"cue\", \"cue\"]",
        ),
        (
            "extensions = [\"chd\", \"cue\", \"m3u\", \"nes\"]",
            "extensions = [\"chd\", \"m3u\", \"nes\"]",
        ),
        ("file = \"fw-1.bin\"", "file = \"../fw.bin\""),
        ("file = \"fw-1.bin\"", "file = \".fw\""),
        ("file = \"fw-1.bin\"", "file = \"\""),
        ("file = \"fw-1.bin\"", "file = \"EU_2.bin\""),
        ("region = \"pal\"", "region = \"europe\""),
        ("size = 4", "size = 0"),
        ("size = 16777216", "size = 16777217"),
        ("crc32 = [\"0a0b0c0d\"]", "crc32 = []"),
        ("crc32 = [\"0a0b0c0d\"]", "crc32 = [\"0A0B0C0D\"]"),
        ("crc32 = [\"0a0b0c0d\"]", "crc32 = [\"a0b0c0d\"]"),
        ("crc32 = [\"0a0b0c0d\"]", "crc32 = [\"0a0b0c0g\"]"),
        ("size = 4", "size = 4\nname = \"x\""),
    ];
    for (from, to) in cases {
        assert!(DISC_SYSTEM.contains(from), "{from}");
        let text = DISC_SYSTEM.replacen(from, to, 1);
        assert!(disc_catalog(&text).is_err(), "{to} must be refused");
    }
}

#[test]
fn the_pad_keys_of_a_core_default_to_false() {
    let c = catalog(&ok_systems(), &ok_cores()).unwrap();
    let core = c.core_for("nes").unwrap();
    assert!(!core.stick && !core.shoulder_triggers);
    let text = format!("{CORE_NES}stick = true\nshoulder_triggers = true\n");
    let c = catalog(&[src("nes", NES)], &[src("nescore", &text)]).unwrap();
    let core = c.core_for("nes").unwrap();
    assert!(core.stick && core.shoulder_triggers);
    let text = format!("{CORE_NES}stick = 1\n");
    assert!(matches!(
        catalog(&[src("nes", NES)], &[src("nescore", &text)]),
        Err(CatalogError::Parse { .. })
    ));
}

#[test]
fn a_core_names_its_analog_pad() {
    let c = catalog(&ok_systems(), &ok_cores()).unwrap();
    assert_eq!(c.core_for("nes").unwrap().pad_device, None);
    let text = format!("{CORE_NES}pad_device = {{ id = 261, name = \"DualShock\" }}\n");
    let c = catalog(&[src("nes", NES)], &[src("nescore", &text)]).unwrap();
    assert_eq!(
        c.core_for("nes").unwrap().pad_device,
        Some(PadDevice {
            id: 261,
            name: "DualShock".to_owned()
        })
    );
}

#[test]
fn a_bad_pad_device_is_refused() {
    for (table, field) in [
        ("{ id = 0, name = \"Pad\" }", "id"),
        ("{ id = 1, name = \"Pad\" }", "id"),
        ("{ id = 261, name = \" \" }", "empty"),
        ("{ id = 261, name = \"A name far too long\" }", "long"),
        ("{ id = 261, name = \"Pad\\u0007\" }", "control"),
    ] {
        let text = format!("{CORE_NES}pad_device = {table}\n");
        let result = catalog(&[src("nes", NES)], &[src("nescore", &text)]);
        assert!(
            matches!(
                result,
                Err(CatalogError::BadName { .. } | CatalogError::Empty { .. })
            ),
            "{field}: {result:?}"
        );
    }
    let text = format!("{CORE_NES}pad_device = {{ id = 261 }}\n");
    assert!(matches!(
        catalog(&[src("nes", NES)], &[src("nescore", &text)]),
        Err(CatalogError::Parse { .. })
    ));
}

#[test]
fn the_picture_options_of_the_cores_of_today_are_owned() {
    let catalog = Catalog::builtin().expect("the built-in definitions are valid");
    for (core, key) in [
        ("fceumm", "fceumm_overscan_v_top"),
        ("fceumm", "fceumm_overscan_v_bottom"),
        ("snes9x", "snes9x_overscan"),
        ("genesis_plus_gx", "genesis_plus_gx_overscan"),
        ("fbneo", "fbneo-vertical-mode"),
        ("fbneo", "fbneo-force-60hz"),
        ("pcsx_rearmed", "pcsx_rearmed_show_overscan"),
        ("pcsx_rearmed", "pcsx_rearmed_neon_enhancement_enable"),
        ("beetle_psx_hw", "beetle_psx_hw_crop_overscan"),
        ("beetle_psx_hw", "beetle_psx_hw_widescreen_hack"),
        ("beetle_psx_hw", "beetle_psx_hw_pal_video_timing_override"),
    ] {
        let def = catalog
            .cores()
            .iter()
            .find(|c| c.id == core)
            .expect("the core");
        assert!(def.owns(key), "{core} owns {key}");
        let resolved = def.resolve_options(
            &def.systems[0],
            MachineClass::Pc,
            &[(key.to_owned(), "other".to_owned())],
            &[],
            &Offers::default(),
        );
        assert_eq!(resolved.ignored.len(), 1, "{core}: a user value is ignored");
    }
}

/// A core that opens a fixed BIOS name for each region names them in
/// `bios_names`; the table is checked.
#[test]
fn a_core_names_the_bios_file_it_opens_for_each_region() {
    let text = format!(
        "{CORE_NES}[bios_names]\npal = \"eu.bin\"\nntsc-j = \"jp.bin\"\nntsc-u = \"us.bin\"\n"
    );
    let c = catalog(
        &ok_systems(),
        &[src("nescore", &text), src("mdcore", CORE_MD)],
    )
    .unwrap();
    assert_eq!(
        c.cores()[0].bios_names,
        [
            (Region::NtscJ, "jp.bin".to_owned()),
            (Region::NtscU, "us.bin".to_owned()),
            (Region::Pal, "eu.bin".to_owned()),
        ]
    );
    assert!(c.cores()[1].bios_names.is_empty(), "no table");
    for (table, what) in [
        ("asia = \"a.bin\"", "region"),
        ("pal = \"../a.bin\"", "BIOS file name"),
        ("pal = \"a.bin\"\nntsc-u = \"A.BIN\"", "listed twice"),
    ] {
        let text = format!("{CORE_NES}[bios_names]\n{table}\n");
        let err = catalog(
            &ok_systems(),
            &[src("nescore", &text), src("mdcore", CORE_MD)],
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains(what), "{table}: {err}");
    }
}

#[test]
fn a_core_file_has_no_table_for_the_frames_after_a_load() {
    let [_, core] = ok_cores();
    let systems = ok_systems();
    let text = format!("{}\n[states_after_load]\npicture_frames = 1\n", core.text);
    assert!(
        catalog(&systems, &[ok_cores()[0], src(core.name, &text)]).is_err(),
        "the rule after a load is the one of neptron-session"
    );
}

#[test]
fn flycast_runs_the_dreamcast_naomi_and_atomiswave_on_the_pc_and_the_pi_4_and_5() {
    let catalog = Catalog::builtin().expect("the built-in definitions are valid");
    for (folder, system) in [
        ("dreamcast", "dreamcast"),
        ("dc", "dreamcast"),
        ("naomi", "naomi"),
        ("naomi2", "naomi"),
        ("NAOMIGD", "naomi"),
        ("atomiswave", "atomiswave"),
        ("aw", "atomiswave"),
    ] {
        let i = catalog.system_for_folder(folder).expect(folder);
        assert_eq!(catalog.systems()[i].folder, system, "{folder}");
        assert_eq!(
            catalog.core_for(system).map(|c| c.id.as_str()),
            Some("flycast")
        );
    }
    let dc = catalog.system("dreamcast").unwrap();
    assert_eq!(dc.name, "Dreamcast");
    assert_eq!(dc.extensions, ["chd", "cdi", "gdi", "cue", "m3u"]);
    assert_eq!(
        dc.discs,
        [
            DiscFormat::Chd,
            DiscFormat::Cdi,
            DiscFormat::Gdi,
            DiscFormat::Cue,
            DiscFormat::M3u
        ]
    );
    assert_eq!(
        dc.bios,
        [BiosFile {
            file: "dc_boot.bin".to_owned(),
            region: None,
            size: 2 * 1024 * 1024,
            crc32: vec![0x89f2_b1a1],
        }]
    );
    for arcade in ["naomi", "atomiswave"] {
        let system = catalog.system(arcade).unwrap();
        assert_eq!(system.extensions, ["zip"], "{arcade}");
        assert!(system.bios.is_empty() && !system.has_discs(), "{arcade}");
        assert!(!system.always_progressive, "{arcade}: 480i on 15 kHz");
    }
    let core = catalog.core_for("naomi").unwrap();
    assert_eq!(
        (
            core.name.as_str(),
            core.library.as_str(),
            core.licence.as_str()
        ),
        ("Flycast", "flycast_libretro.so", "GPL-3.0-only")
    );
    assert_eq!(
        core.machines,
        [MachineClass::Pc, MachineClass::Pi4, MachineClass::Pi5]
    );
    assert!(core.stick && core.shoulder_triggers && core.pad_device.is_none());
    assert_eq!(core.bios_subfolder.as_deref(), Some("dc"));
    assert!(core.own_system_folder);
    let scale = core.internal_resolution.as_ref().unwrap();
    assert_eq!(
        (scale.option.as_str(), scale.native_lines),
        ("reicast_internal_resolution", 480)
    );
    assert_eq!(
        scale.values,
        [
            (1, "640x480".to_owned()),
            (2, "1280x960".to_owned()),
            (3, "1920x1440".to_owned()),
            (4, "2560x1920".to_owned()),
        ]
    );
    assert_eq!(
        scale.machine_max,
        [(MachineClass::Pi4, 1), (MachineClass::Pi5, 1)],
        "native on a Pi until the bench measures 2x"
    );
    assert_eq!(scale.machine_limit(MachineClass::Pc), None);
    assert_eq!(scale.apply, Apply::Live);
    let pi3 = catalog.for_machine(MachineClass::Pi3);
    for system in ["dreamcast", "naomi", "atomiswave"] {
        assert!(pi3.system(system).is_none(), "{system} on a Pi 3");
        for machine in [MachineClass::Pc, MachineClass::Pi4, MachineClass::Pi5] {
            assert!(catalog.for_machine(machine).system(system).is_some());
        }
    }
}

#[test]
fn the_network_features_of_flycast_are_owned_off() {
    let catalog = Catalog::builtin().expect("the built-in definitions are valid");
    let core = catalog.core_for("dreamcast").unwrap();
    for key in [
        "reicast_upnp",
        "reicast_dcnet",
        "reicast_emulate_bba",
        "reicast_network_output",
        "reicast_linked_vmu_storage",
    ] {
        assert!(core.owns(key), "{key}");
        assert_eq!(core.default_option(key, MachineClass::Pc), Some("disabled"));
    }
    assert_eq!(
        core.default_option("reicast_hle_bios", MachineClass::Pi5),
        Some("disabled"),
        "the BIOS is required"
    );
    assert!(core.owns("reicast_per_content_vmus"));
    let shown: Vec<&str> = core.shown_options("naomi").map(|(k, _)| k).collect();
    assert_eq!(shown, ["reicast_language"]);
}

#[test]
fn the_bios_sets_of_a_core_are_listed() {
    let catalog = Catalog::builtin().expect("the built-in definitions are valid");
    let flycast = [
        "airlbios", "awbios", "f355bios", "f355dlx", "hod2bios", "naomi", "naomi2", "naomidev",
        "naomigd", "segasp",
    ];
    assert_eq!(catalog.bios_sets("naomi"), flycast);
    assert_eq!(catalog.bios_sets("atomiswave"), flycast);
    assert!(catalog.bios_sets("neogeo").contains(&"neogeo"));
    assert!(catalog.bios_sets("snes").is_empty());
    assert!(catalog.bios_sets("no-such-system").is_empty());
    for set in catalog.bios_sets("naomi") {
        assert_eq!(set.to_ascii_lowercase(), *set);
        assert!(catalog.is_bios_set("naomi", set));
    }
}

#[test]
fn the_naomi_and_atomiswave_bios_sets_are_hidden() {
    let catalog = Catalog::builtin().expect("the built-in definitions are valid");
    for set in [
        "naomi", "naomi2", "naomigd", "naomidev", "segasp", "hod2bios", "f355bios", "f355dlx",
        "airlbios", "awbios",
    ] {
        assert!(catalog.is_bios_set("naomi", set), "{set}");
        assert!(catalog.is_bios_set("atomiswave", set), "{set}");
        assert!(!catalog.is_bios_set("arcade", set), "{set}");
    }
    assert!(catalog.is_bios_set("naomi", "AWBIOS"));
    assert!(!catalog.is_bios_set("naomi", "tallship"));
}

#[test]
fn the_bios_subfolder_and_the_own_system_folder_of_a_core_are_read() {
    let c = catalog(&ok_systems(), &ok_cores()).unwrap();
    let core = c.core_for("nes").unwrap();
    assert_eq!(core.bios_subfolder, None);
    assert!(!core.own_system_folder);
    let text = format!("{CORE_NES}bios_subfolder = \"dc\"\nown_system_folder = true\n");
    let c = catalog(&[src("nes", NES)], &[src("nescore", &text)]).unwrap();
    let core = c.core_for("nes").unwrap();
    assert_eq!(core.bios_subfolder.as_deref(), Some("dc"));
    assert!(core.own_system_folder);
    for value in ["\"\"", "\"../dc\"", "\"dc/x\"", "\".dc\"", "\"DC\"", "1"] {
        let text = format!("{CORE_NES}bios_subfolder = {value}\n");
        let result = catalog(&[src("nes", NES)], &[src("nescore", &text)]);
        assert!(
            matches!(
                result,
                Err(CatalogError::BadName { .. } | CatalogError::Parse { .. })
            ),
            "{value}: {result:?}"
        );
    }
    let text = format!("{CORE_NES}own_system_folder = \"yes\"\n");
    assert!(matches!(
        catalog(&[src("nes", NES)], &[src("nescore", &text)]),
        Err(CatalogError::Parse { .. })
    ));
}

#[test]
fn the_files_that_a_core_writes_in_place_are_read() {
    let c = catalog(&ok_systems(), &ok_cores()).unwrap();
    assert_eq!(
        c.core_for("nes").unwrap().in_place_files,
        InPlaceFiles::default()
    );
    let text = format!(
        "{CORE_NES}own_system_folder = true\n[in_place_files]\nsave = [\"*.[A-D][12].bin\", \"reicast/*\"]\nsystem = [\"dc/dc_nvmem.bin\"]\n"
    );
    let c = catalog(&[src("nes", NES)], &[src("nescore", &text)]).unwrap();
    let files = &c.core_for("nes").unwrap().in_place_files;
    let text = |list: &[InPlacePattern]| -> Vec<String> {
        list.iter().map(|p| p.as_str().to_owned()).collect()
    };
    assert_eq!(text(&files.save), ["*.[A-D][12].bin", "reicast/*"]);
    assert_eq!(text(&files.system), ["dc/dc_nvmem.bin"]);
}

/// Without a system folder of its own, the core shares `bios`, and
/// NEPTRON never writes there.
#[test]
fn a_system_pattern_needs_a_system_folder_of_the_core() {
    let text = format!("{CORE_NES}[in_place_files]\nsystem = [\"dc/dc_nvmem.bin\"]\n");
    let result = catalog(&[src("nes", NES)], &[src("nescore", &text)]);
    assert!(
        matches!(
            &result,
            Err(CatalogError::SharedSystemFolder { pattern, .. }) if pattern == "dc/dc_nvmem.bin"
        ),
        "{result:?}"
    );
    let text = format!("{CORE_NES}[in_place_files]\nsave = [\"x.bin\"]\n");
    assert!(catalog(&[src("nes", NES)], &[src("nescore", &text)]).is_ok());
}

/// The form of a pattern is checked by `InPlacePattern`; the catalog
/// names the pattern and the file.
#[test]
fn a_bad_pattern_is_refused_with_its_name() {
    for bad in ["../x", "x]"] {
        let text = format!("{CORE_NES}[in_place_files]\nsave = [\"{bad}\"]\n");
        let result = catalog(&[src("nes", NES)], &[src("nescore", &text)]);
        assert!(
            matches!(
                result,
                Err(CatalogError::BadName {
                    what: "in place file pattern",
                    ref value,
                    ..
                }) if value == bad
            ),
            "{bad}: {result:?}"
        );
    }
    let text = format!("{CORE_NES}[in_place_files]\nsave = []\nother = []\n");
    assert!(matches!(
        catalog(&[src("nes", NES)], &[src("nescore", &text)]),
        Err(CatalogError::Parse { .. })
    ));
}

#[test]
fn tall_frame_scan_defaults_to_the_line_count() {
    let c = catalog(&ok_systems(), &ok_cores()).unwrap();
    assert_eq!(
        c.system("nes").unwrap().tall_frame_scan,
        TallFrameScan::Lines
    );
    for (value, scan) in [
        ("lines", TallFrameScan::Lines),
        ("cable", TallFrameScan::Cable),
    ] {
        let text = format!("{NES}tall_frame_scan = \"{value}\"\n");
        let c = catalog(&[src("nes", &text)], &[src("nescore", CORE_NES)]).unwrap();
        assert_eq!(c.system("nes").unwrap().tall_frame_scan, scan, "{value}");
    }
    let text = format!("{NES}tall_frame_scan = \"frame\"\n");
    let err = catalog(&[src("nes", &text)], &[src("nescore", CORE_NES)]).unwrap_err();
    assert!(
        matches!(&err, CatalogError::BadName { what, .. } if what.starts_with("tall frame scan")),
        "{err:?}"
    );
}

#[test]
fn the_systems_of_arcade_sets_are_the_boards_of_fbneo_and_flycast() {
    let c = catalog(&ok_systems(), &ok_cores()).unwrap();
    assert!(!c.system("nes").unwrap().arcade_sets, "the default");
    let text = format!("{NES}arcade_sets = true\n");
    let c = catalog(&[src("nes", &text)], &[src("nescore", CORE_NES)]).unwrap();
    assert!(c.system("nes").unwrap().arcade_sets);

    let catalog = Catalog::builtin().unwrap();
    let mut sets: Vec<&str> = catalog
        .systems()
        .iter()
        .filter(|s| s.arcade_sets)
        .map(|s| s.folder.as_str())
        .collect();
    sets.sort_unstable();
    assert_eq!(sets, ["arcade", "atomiswave", "naomi", "neogeo"]);
}

#[test]
fn the_flycast_systems_take_the_scan_from_the_cable() {
    let catalog = Catalog::builtin().unwrap();
    for system in catalog.systems() {
        let cable = ["dreamcast", "naomi", "atomiswave"].contains(&system.folder.as_str());
        let want = if cable {
            TallFrameScan::Cable
        } else {
            TallFrameScan::Lines
        };
        assert_eq!(system.tall_frame_scan, want, "{}", system.folder);
    }
    let flycast = catalog.core_for("dreamcast").unwrap();
    let rules: Vec<(&str, &OptionRule)> = flycast.option_rules().collect();
    assert_eq!(
        rules,
        [
            (
                "reicast_cable_type",
                &OptionRule::Cable {
                    vga: "VGA".to_owned(),
                    interlaced: "TV (RGB)".to_owned(),
                }
            ),
            (
                "reicast_broadcast",
                &OptionRule::Region {
                    pal: "PAL".to_owned(),
                    other: "NTSC".to_owned(),
                }
            ),
        ]
    );
}
