//! The BIOS kinds of a Neo Geo set that FinalBurn Neo can run, from the
//! entries of the player's archives. Pure code: the caller lists the
//! entries.
//!
//! The values, the file names and the CRCs follow the pinned core:
//! `src/burner/libretro/retro_common.cpp`, the option
//! `var_fbneo_neogeo_mode` and the table `neogeo_bioses`. The core marks
//! a BIOS as there when an archive of the set holds an entry with its CRC
//! (`set_neogeo_bios_availability`); the name of the entry does not count.

/// The core option of the BIOS of a Neo Geo set.
pub const NEO_GEO_BIOS_OPTION: &str = "fbneo-neogeo-mode";

/// The value that runs the BIOS that the BIOS switch of the set selects:
/// the default of the core. It needs no file of its own, so every set
/// offers it.
pub const NEO_GEO_GAME_DEFAULT: &str = "DIPSWITCH";

/// The archive that holds the BIOS files.
pub const NEO_GEO_BIOS_ARCHIVE: &str = "neogeo.zip";

/// One BIOS file of the table of the core: its name and its CRC-32.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BiosFile {
    /// The file name in the table of the core.
    pub name: &'static str,
    /// The CRC-32 that the core looks for.
    pub crc32: u32,
}

const fn file(name: &'static str, crc32: u32) -> BiosFile {
    BiosFile { name, crc32 }
}

/// Each value of [`NEO_GEO_BIOS_OPTION`] with a file of its own, in the
/// order of the core, with the files that give it.
pub const NEO_GEO_BIOS_FILES: [(&str, &[BiosFile]); 6] = [
    (
        "MVS_EUR",
        &[
            file("sp-s3.sp1", 0x91b6_4be3),
            file("sp-s2.sp1", 0x9036_d879),
            file("sp-s.sp1", 0xc7f2_fa45),
            file("sp-45.sp1", 0x03cc_9f6a),
        ],
    ),
    (
        "MVS_USA",
        &[
            file("sp-u2.sp1", 0xe729_43de),
            file("sp1-u2", 0x62f0_21f4),
            file("sp-e.sp1", 0x2723_a5b5),
            file("sp1-u4.bin", 0x1179_a30f),
            file("sp1-u3.bin", 0x2025_b7a2),
        ],
    ),
    (
        "MVS_JAP",
        &[
            file("vs-bios.rom", 0xf0e8_f27d),
            file("sp-j2.sp1", 0xaced_e59c),
            file("sp1.jipan.1024", 0x9fb0_abe4),
            file("sp-j3.sp1", 0x486c_b450),
            file("japan-j3.bin", 0xdff6_d41f),
            file("sp1-j3.bin", 0xfbc6_d469),
        ],
    ),
    ("AES_EUR", &[file("neo-epo.bin", 0xd27a_71f1)]),
    ("AES_JAP", &[file("neo-po.bin", 0x16d0_c132)]),
    (
        "UNIBIOS",
        &[
            file("uni-bios_4_0.rom", 0xa7aa_b458),
            file("uni-bios_3_3.rom", 0x2485_8466),
            file("uni-bios_3_2.rom", 0xa4e8_b9b3),
            file("uni-bios_3_1.rom", 0x0c58_093f),
            file("uni-bios_3_0.rom", 0xa97c_89a9),
            file("uni-bios_2_3.rom", 0x2766_4eb5),
            file("uni-bios_2_3o.rom", 0x6017_20ae),
            file("uni-bios_2_2.rom", 0x2d50_996a),
            file("uni-bios_2_1.rom", 0x8dab_f76b),
            file("uni-bios_2_0.rom", 0x0c12_c2ad),
            file("uni-bios_1_3.rom", 0xb24b_44a0),
            file("uni-bios_1_2.rom", 0x4fa6_98e9),
            file("uni-bios_1_2o.rom", 0xe19d_3ce9),
            file("uni-bios_1_1.rom", 0x5dda_0d84),
            file("uni-bios_1_0.rom", 0x0ce4_53a0),
        ],
    ),
];

/// The values of [`NEO_GEO_BIOS_OPTION`] that the CRC-32 of the entries
/// `crcs` of the player's archives offer, in the order of the core:
/// always [`NEO_GEO_GAME_DEFAULT`], then each kind with an entry of one of
/// its CRCs. No entries (no archive, or one that cannot be read) offer the
/// default alone.
pub fn neo_geo_bios_values(crcs: &[u32]) -> Vec<String> {
    std::iter::once(NEO_GEO_GAME_DEFAULT)
        .chain(
            NEO_GEO_BIOS_FILES
                .iter()
                .filter(|(_, files)| files.iter().any(|f| crcs.contains(&f.crc32)))
                .map(|(value, _)| *value),
        )
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crc_of(name: &str) -> u32 {
        NEO_GEO_BIOS_FILES
            .iter()
            .flat_map(|(_, files)| files.iter())
            .find(|f| f.name == name)
            .map(|f| f.crc32)
            .unwrap()
    }

    #[test]
    fn no_entries_offer_the_game_default_alone() {
        assert_eq!(neo_geo_bios_values(&[]), ["DIPSWITCH"]);
        assert_eq!(neo_geo_bios_values(&[0, 1, 0xffff_ffff]), ["DIPSWITCH"]);
    }

    #[test]
    fn each_kind_with_a_file_is_offered_in_the_order_of_the_core() {
        let all = [
            crc_of("uni-bios_4_0.rom"),
            crc_of("neo-po.bin"),
            crc_of("neo-epo.bin"),
            crc_of("sp1-j3.bin"),
            crc_of("sp-e.sp1"),
            crc_of("sp-s2.sp1"),
        ];
        assert_eq!(
            neo_geo_bios_values(&all),
            [
                "DIPSWITCH",
                "MVS_EUR",
                "MVS_USA",
                "MVS_JAP",
                "AES_EUR",
                "AES_JAP",
                "UNIBIOS"
            ]
        );
    }

    /// The caller passes the CRC of each entry, whatever its name: a right
    /// CRC under another name is offered, and a right name with a wrong
    /// CRC gives no CRC of the table.
    #[test]
    fn the_crc_decides_and_the_name_does_not() {
        let renamed = [("my-unibios.bin", crc_of("uni-bios_3_3.rom"))];
        let crcs: Vec<u32> = renamed.iter().map(|(_, crc)| *crc).collect();
        assert_eq!(neo_geo_bios_values(&crcs), ["DIPSWITCH", "UNIBIOS"]);
        let wrong = [("neo-epo.bin", crc_of("neo-epo.bin") ^ 1)];
        let crcs: Vec<u32> = wrong.iter().map(|(_, crc)| *crc).collect();
        assert_eq!(neo_geo_bios_values(&crcs), ["DIPSWITCH"]);
    }

    #[test]
    fn every_kind_is_a_value_of_the_core_once_and_every_crc_once() {
        let values: Vec<&str> = NEO_GEO_BIOS_FILES.iter().map(|(v, _)| *v).collect();
        assert_eq!(
            values,
            [
                "MVS_EUR", "MVS_USA", "MVS_JAP", "AES_EUR", "AES_JAP", "UNIBIOS"
            ]
        );
        assert!(!values.contains(&NEO_GEO_GAME_DEFAULT));
        let crcs: Vec<u32> = NEO_GEO_BIOS_FILES
            .iter()
            .flat_map(|(_, files)| files.iter().map(|f| f.crc32))
            .collect();
        assert_eq!(crcs.len(), 32, "the 32 entries of the table of the core");
        for (i, crc) in crcs.iter().enumerate() {
            assert!(!crcs[i + 1..].contains(crc), "{crc:08x}");
        }
    }
}
