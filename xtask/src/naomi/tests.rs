//! The table text here is written for the tests: invented sets, files,
//! sizes and CRCs in the shape of `naomi_roms.cpp`.

use super::*;

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

const TABLE: &str = r#"
#include "naomi_roms.h"

const BIOS_t BIOS[] =
{
	{
		"zbios",
		{
			// Export
			{ 2, "zb-export.ic27", 0x000000, 0x200000, 0x0000aaaa },
			//{ 1, "zb-usa-old.ic27", 0x000000, 0x200000, 0x0000bbbb },
			{ 1, "zb-usa.ic27", 0x000000, 0x200000, 0x0000cccc },
		}
	},
	{
		"zwave",
		{
			{ 0, "zw.ic23", 0x000000, 0x020000, 0x0000dddd },
		}
	},
	{
		nullptr
	}
};

const Game Games[] =
{
    /* A cart of the first kind */
    {
        "starpat",
        nullptr,
        "Star Patrol \"Turbo\" (Export, Rev A)",
        0x0b000000,
        0x7f805c3f,
        "zbios",
        M1,
        ROT0,
        {
            { "sp-1.ic11",  0x0000000, 0x0400000, 0x1234abcd },
            { "sp-2.ic17s", 0x1000000, 0x0800000, 0x00ff00ff, InterleavedWord },
            { "sp-2.ic17s", 0x1800000, 0x0800000, 0x00ff00ff, InterleavedWord },
            { "copy",       0x400000, 0xc00000,  0x0000000, Copy, 0x1000000 },
            { "sp-key.ic15", 0, 0x800, 0x0, Key },
        },
		nullptr,
		&starpat_inputs,
    },
    {
        "StarPatJ",
        "starpat",
        "Star Patrol (Japan)",
        0x0b000000,
        0x7f805c3f,
        "zbios",
        M1,
        ROT270,
        {
            { "spj-1.ic11", 0x0000000, 0x0400000, 0x0badf00d },
        },
    },
    {
        "wavegame",
        nullptr,
        "Wave Game",
        0x08000000,
        0,
        "zwave",
        AW,
        ROT0,
        {
            { "wg.u1", 0x0000000, 0x0800000, 0x11112222 },
        },
    },
    {
        "discgame",
        nullptr,
        "Disc Game",
        0x08000000,
        0,
        nullptr,
        GD,
        ROT0,
        {
            { "317-xxxx.pic", 0, 0x4000, 0x33334444 },
        },
        "gds-0000",
    },
    {
        nullptr
    }
};
"#;

fn index() -> ArcadeIndex {
    index_of_table(TABLE, COMMIT).expect("the table reads")
}

#[test]
fn every_bios_and_game_entry_is_a_set() {
    let index = index();
    let names: Vec<&str> = index.sets().iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "discgame", "starpat", "starpatj", "wavegame", "zbios", "zwave"
        ]
    );
    assert_eq!(index.bios_count(), 2);
    assert_eq!(index.source.core, "flycast");
    assert_eq!(index.source.commit, COMMIT);
    assert_eq!(index.source.dat_name, "naomi_roms.cpp");
}

#[test]
fn a_game_gets_its_title_parent_bios_and_board() {
    let index = index();
    let game = index.find("starpat").expect("starpat");
    assert_eq!(game.title, "Star Patrol \"Turbo\"");
    assert_eq!(game.details, "Export, Rev A");
    assert_eq!(game.parent, None);
    assert_eq!(game.romof.as_deref(), Some("zbios"));
    assert_eq!(game.board, "zbios");
    assert_eq!(index.bios_of(game).map(|b| b.name.as_str()), Some("zbios"));
    let clone = index.find("starpatj").expect("a clone, in lower case");
    assert_eq!(clone.parent.as_deref(), Some("starpat"));
    assert_eq!(clone.romof.as_deref(), Some("starpat"));
    assert_eq!(index.bios_of(clone).map(|b| b.name.as_str()), Some("zbios"));
    assert_eq!(index.find("wavegame").expect("wave").board, "zwave");
    assert_eq!(index.find("discgame").expect("disc").board, "naomi");
}

#[test]
fn a_rot270_set_is_vertical() {
    let index = index();
    let clone = index.find("starpatj").expect("clone");
    assert!(clone.flags.vertical);
    assert_eq!(clone.orientation, Orientation::Vertical);
    assert!(!index.find("starpat").expect("parent").flags.vertical);
}

#[test]
fn the_roms_skip_the_copies_and_the_second_load_of_a_file() {
    let index = index();
    let game = index.find("starpat").expect("starpat");
    let roms: Vec<(&str, u64, Option<u32>)> = game
        .roms
        .iter()
        .map(|r| (r.name.as_str(), r.size, r.crc))
        .collect();
    assert_eq!(
        roms,
        [
            ("sp-1.ic11", 0x40_0000, Some(0x1234_abcd)),
            ("sp-2.ic17s", 0x80_0000, Some(0x00ff_00ff)),
            ("sp-key.ic15", 0x800, None),
        ]
    );
    let bios = index.find("zbios").expect("bios");
    let files: Vec<&str> = bios.roms.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(
        files,
        ["zb-export.ic27", "zb-usa.ic27"],
        "no commented line"
    );
}

#[test]
fn a_gd_rom_set_names_its_disc() {
    let index = index();
    let disc = index.find("discgame").expect("disc");
    assert_eq!(
        disc.disks,
        [DiskRecord {
            name: "gds-0000".to_owned(),
            sha1: None
        }]
    );
}

#[test]
fn the_index_text_reads_back_the_same() {
    let index = index();
    let text = arcade::encode(&index).expect("encode");
    assert_eq!(arcade::decode(&text).expect("decode"), index);
}

#[test]
fn a_table_of_another_shape_is_refused() {
    let no_games = TABLE.replace("Games[]", "Other[]");
    assert!(matches!(
        index_of_table(&no_games, COMMIT),
        Err(NaomiError::Shape(_))
    ));
    let bad_rotation = TABLE.replace("ROT270", "ROT90");
    assert!(matches!(
        index_of_table(&bad_rotation, COMMIT),
        Err(NaomiError::Value {
            field: "rotation",
            ..
        })
    ));
    let bad_length = TABLE.replace("0x0400000, 0x0badf00d", "size, 0x0badf00d");
    assert!(matches!(
        index_of_table(&bad_length, COMMIT),
        Err(NaomiError::Value {
            field: "ROM length",
            ..
        })
    ));
    for directive in ["#if 0", "#elif X", "#define X 1", "#ifdef A B"] {
        let text = TABLE.replace(
            "const Game Games[] =",
            &format!("{directive}\nconst Game Games[] ="),
        );
        assert!(
            matches!(
                index_of_table(&text, COMMIT),
                Err(NaomiError::Directive { .. })
            ),
            "{directive}"
        );
    }
    let open = TABLE.replace("const Game Games[] =", "#ifdef X\nconst Game Games[] =");
    assert!(matches!(
        index_of_table(&open, COMMIT),
        Err(NaomiError::Directive { .. })
    ));
    assert!(matches!(
        index_of_table(&format!("#endif\n{TABLE}"), COMMIT),
        Err(NaomiError::Directive { .. })
    ));
}

/// The core stops at the first entry with no name, so a null entry in
/// the middle would hide every entry after it.
#[test]
fn a_null_entry_is_refused_unless_it_ends_the_table() {
    let middle = TABLE.replacen(
        "    {\n        \"wavegame\"",
        "    {\n        nullptr\n    },\n    {\n        \"wavegame\"",
        1,
    );
    let result = index_of_table(&middle, COMMIT);
    assert!(
        matches!(
            result,
            Err(NaomiError::Value {
                table: "Games",
                entry: 2,
                field: "name",
                ..
            })
        ),
        "{result:?}"
    );
}

#[test]
fn an_entry_that_is_not_a_list_is_refused() {
    let loose = TABLE.replacen(
        "    {\n        \"wavegame\"",
        "    \"loose\",\n    {\n        \"wavegame\"",
        1,
    );
    let result = index_of_table(&loose, COMMIT);
    assert!(
        matches!(
            result,
            Err(NaomiError::Value {
                table: "Games",
                entry: 2,
                field: "entry",
                ..
            })
        ),
        "{result:?}"
    );
}

#[test]
fn an_entry_with_no_name_is_refused() {
    for nameless in ["{ }", "{ 0x10, \"x\" }"] {
        let text = TABLE.replacen(
            "\t{\n\t\t\"zwave\"",
            &format!("\t{nameless},\n\t{{\n\t\t\"zwave\""),
            1,
        );
        assert_ne!(text, TABLE);
        let result = index_of_table(&text, COMMIT);
        assert!(
            matches!(
                result,
                Err(NaomiError::Value {
                    table: "BIOS",
                    entry: 1,
                    field: "name",
                    ..
                })
            ),
            "{nameless}: {result:?}"
        );
    }
}

/// The core takes the first entry of a name, so the index does too.
#[test]
fn a_second_entry_of_a_name_is_left_out() {
    let duplicate = TABLE.replace("\"wavegame\"", "\"starpat\"");
    let index = index_of_table(&duplicate, COMMIT).expect("the table reads");
    assert_eq!(
        index.find("starpat").expect("starpat").title,
        "Star Patrol \"Turbo\""
    );
    assert!(index.find("wavegame").is_none());
}

/// The libretro build defines `LIBRETRO` and not `NAOMI_MULTIBOARD`, so
/// the sets of the linked cabinets are not in the core.
#[test]
fn only_the_sets_that_the_libretro_build_compiles_are_read() {
    let text = TABLE
        .replace(
            "    {\n        \"wavegame\",",
            "#ifdef NAOMI_MULTIBOARD\n    {\n        \"wavegame\",",
        )
        .replace(
            "    {\n        \"discgame\",",
            "#else\n#endif\n#ifndef LIBRETRO\n#else\n    {\n        \"discgame\",",
        )
        .replace(
            "        \"gds-0000\",\n    },\n",
            "        \"gds-0000\",\n    },\n#endif\n",
        );
    let index = index_of_table(&text, COMMIT).expect("the table reads");
    assert!(index.find("wavegame").is_none(), "multiboard only");
    assert!(index.find("discgame").is_some(), "libretro");
    assert!(index.find("starpatj").is_some());
}

#[test]
fn the_arguments_need_a_commit_and_two_paths() {
    assert!(parse_args(&["--commit", COMMIT, "a.cpp", "b.idx"]).is_ok());
    for args in [
        &["a.cpp", "b.idx"][..],
        &["--commit", "abc", "a.cpp", "b.idx"],
        &["--commit", COMMIT, "a.cpp"],
        &["--commit", COMMIT, "--x", "a.cpp", "b.idx"],
    ] {
        assert!(
            matches!(parse_args(args), Err(NaomiError::Usage(_))),
            "{args:?}"
        );
    }
}

/// The image build makes the index from the table of the pinned core
/// source, at the path that the licence notes of the images name.
#[test]
fn the_image_build_makes_the_index_from_the_core_source() {
    let mk = include_str!("../../../os/package/neptron/neptron.mk");
    for needle in [
        "naomi-index",
        "--commit $(LIBRETRO_FLYCAST_VERSION)",
        "$(LIBRETRO_FLYCAST_DIR)/core/hw/naomi/naomi_roms.cpp",
        "$(TARGET_DIR)/usr/share/neptron/arcade/flycast.idx",
        "NEPTRON_DEPENDENCIES += libretro-flycast",
        "\t$(NEPTRON_INSTALL_NAOMI_INDEX)",
    ] {
        assert!(mk.contains(needle), "neptron.mk lacks {needle}");
    }
    for board in ["pc", "rpi"] {
        let notes = std::fs::read_to_string(format!(
            "{}/../os/board/{board}/LICENCES.txt",
            env!("CARGO_MANIFEST_DIR")
        ))
        .expect("the licence notes");
        assert!(
            notes.contains("/usr/share/neptron/arcade/flycast.idx"),
            "{board}"
        );
    }
}
