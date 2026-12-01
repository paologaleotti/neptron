//! The name of the machine on the network: the automatic name from a hash
//! of a hardware value, the check of a name that the user sets, and the
//! decision of the name in use. `docs/spec/machine-name.md` is the spec.
//!
//! Everything here is pure. `neptronctl machine-name` reads the inputs and
//! writes the files at boot; the frontend reads the run file.

mod files;

use thiserror::Error;

pub use files::{
    MACHINE_NAME_FILE_VERSION, NameFileError, NameRecord, StoredName, parse_name_record,
    parse_stored_name,
};

/// The longest name, in characters. A NetBIOS name holds 15, and the
/// Network panel fits `smb://<name>.local/share` for 14.
pub const MACHINE_NAME_MAX_CHARS: usize = 14;

/// The first part of every automatic name.
pub const AUTOMATIC_PREFIX: &str = "neptron-";

/// The hex digits of the suffix of an automatic name: 65 536 names.
pub const SUFFIX_HEX_DIGITS: usize = 4;

/// The value of the setting that gives the automatic name.
pub const AUTO_SETTING: &str = "auto";

/// The values of the pick list of the `Name` row after [`AUTO_SETTING`], in
/// menu order. Each one passes [`check_name`].
pub const PICK_LIST: [&str; 9] = [
    "neptron",
    "neptron-living",
    "neptron-den",
    "neptron-office",
    "neptron-study",
    "neptron-kids",
    "neptron-games",
    "neptron-attic",
    "neptron-garage",
];

/// The placeholder product UUID that many PC boards ship with.
pub const PLACEHOLDER_BOARD_UUID: &str = "03000200-0400-0500-0006-000700080009";

/// The DMI strings that a board gives in place of a real value, in lower
/// case.
pub const PLACEHOLDER_BOARD_TEXTS: [&str; 6] = [
    "not settable",
    "not specified",
    "to be filled by o.e.m.",
    "default string",
    "none",
    "n/a",
];

/// A name that passed [`check_name`]: 1 to [`MACHINE_NAME_MAX_CHARS`] of
/// `a-z`, `0-9` and `-`, with no `-` first or last.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MachineName(String);

impl MachineName {
    /// The name, in lower case.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The name for NetBIOS and the Windows discovery: upper case.
    pub fn upper(&self) -> String {
        self.0.to_ascii_uppercase()
    }

    /// The mDNS name, `<name>.local`.
    pub fn mdns(&self) -> String {
        format!("{}.local", self.0)
    }
}

impl std::fmt::Display for MachineName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Why a name is not valid.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum NameError {
    /// The name is empty.
    #[error("the name is empty")]
    Empty,
    /// The name is longer than [`MACHINE_NAME_MAX_CHARS`].
    #[error("the name {name:?} has {chars} characters; the limit is {MACHINE_NAME_MAX_CHARS}")]
    TooLong {
        /// The name.
        name: String,
        /// Its length in characters.
        chars: usize,
    },
    /// The name holds a character other than `a-z`, `0-9` and `-`.
    #[error("the name {name:?} holds {found:?}; a name has only a to z, 0 to 9 and -")]
    Character {
        /// The name.
        name: String,
        /// The first character that is not allowed.
        found: char,
    },
    /// The name starts or ends with `-`.
    #[error("the name {name:?} starts or ends with -")]
    HyphenAtEdge {
        /// The name.
        name: String,
    },
}

/// Checks a name: 1 to [`MACHINE_NAME_MAX_CHARS`] characters of `a-z`,
/// `0-9` and `-`, with no `-` first or last. An upper-case letter is
/// refused, not changed.
///
/// # Errors
///
/// The first rule that the name breaks.
pub fn check_name(text: &str) -> Result<MachineName, NameError> {
    if text.is_empty() {
        return Err(NameError::Empty);
    }
    let chars = text.chars().count();
    if chars > MACHINE_NAME_MAX_CHARS {
        return Err(NameError::TooLong {
            name: text.to_owned(),
            chars,
        });
    }
    if let Some(found) = text
        .chars()
        .find(|c| !(c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '-'))
    {
        return Err(NameError::Character {
            name: text.to_owned(),
            found,
        });
    }
    if text.starts_with('-') || text.ends_with('-') {
        return Err(NameError::HyphenAtEdge {
            name: text.to_owned(),
        });
    }
    Ok(MachineName(text.to_owned()))
}

/// Where the suffix of the automatic name comes from, in the order of use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameSource {
    /// The serial number of a Raspberry Pi.
    PiSerial,
    /// The MAC address of the first wired port.
    WiredPort,
    /// The DMI product UUID of a PC.
    BoardId,
    /// Random bits.
    Random,
}

impl NameSource {
    /// Every source, in the order of use.
    pub const ALL: [Self; 4] = [Self::PiSerial, Self::WiredPort, Self::BoardId, Self::Random];

    /// The key in the files and in the hashed text.
    pub fn key(self) -> &'static str {
        match self {
            Self::PiSerial => "pi-serial",
            Self::WiredPort => "wired-port",
            Self::BoardId => "board-id",
            Self::Random => "random",
        }
    }

    /// The source of a key.
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }
}

/// The raw values that the boot read, before any check.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NameInputs {
    /// The text of `/proc/device-tree/serial-number`, when there is one.
    pub pi_serial: Option<String>,
    /// The `address` of each wired Ethernet port, in the order of the port
    /// names.
    pub wired_ports: Vec<String>,
    /// The text of `/sys/class/dmi/id/product_uuid`, when there is one.
    pub board_uuid: Option<String>,
    /// 16 random bytes, the last resort.
    pub random: [u8; 16],
}

/// The automatic name and what it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Automatic {
    /// The name, `neptron-` and 4 hex digits.
    pub name: MachineName,
    /// The input that gave it.
    pub source: NameSource,
    /// 32 hex digits for `/etc/machine-id`, from the same input.
    pub machine_id: String,
}

/// The serial of a Pi in lower case: 8 to 16 hex digits after the final
/// NUL and white space are removed, and not all zero. `None` when it is not
/// usable.
pub fn usable_pi_serial(text: &str) -> Option<String> {
    let serial = text.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    let usable = (8..=16).contains(&serial.len())
        && serial.bytes().all(|b| b.is_ascii_hexdigit())
        && serial.bytes().any(|b| b != b'0');
    usable.then(|| serial.to_ascii_lowercase())
}

/// A MAC address in lower case: six groups of two hex digits, not all zero,
/// not the broadcast address, and with the multicast bit off. `None` when
/// it is not usable.
pub fn usable_mac(text: &str) -> Option<String> {
    let mac = text.trim().to_ascii_lowercase();
    let groups: Vec<&str> = mac.split(':').collect();
    if groups.len() != 6 {
        return None;
    }
    let mut bytes = [0u8; 6];
    for (byte, group) in bytes.iter_mut().zip(&groups) {
        if group.len() != 2 {
            return None;
        }
        *byte = u8::from_str_radix(group, 16).ok()?;
    }
    let multicast = bytes[0] & 1 == 1;
    let zero = bytes.iter().all(|b| *b == 0);
    (!multicast && !zero).then_some(mac)
}

/// A DMI product UUID in lower case, or `None` for an empty value, a
/// placeholder text, one hex digit repeated, or
/// [`PLACEHOLDER_BOARD_UUID`].
pub fn usable_board_uuid(text: &str) -> Option<String> {
    let uuid = text.trim().to_ascii_lowercase();
    if PLACEHOLDER_BOARD_TEXTS.contains(&uuid.as_str()) || uuid == PLACEHOLDER_BOARD_UUID {
        return None;
    }
    let digits: Vec<u8> = uuid.bytes().filter(|b| *b != b'-').collect();
    let form = digits.len() == 32
        && digits.iter().all(u8::is_ascii_hexdigit)
        && uuid.bytes().filter(|b| *b == b'-').count() == 4;
    let repeated = digits.iter().all(|d| Some(d) == digits.first());
    (form && !repeated).then_some(uuid)
}

/// The automatic name of the first usable input, in the order of
/// [`NameSource::ALL`].
pub fn automatic_name(inputs: &NameInputs) -> Automatic {
    let hardware = inputs
        .pi_serial
        .as_deref()
        .and_then(usable_pi_serial)
        .map(|v| (NameSource::PiSerial, v))
        .or_else(|| {
            inputs
                .wired_ports
                .iter()
                .find_map(|m| usable_mac(m))
                .map(|v| (NameSource::WiredPort, v))
        })
        .or_else(|| {
            inputs
                .board_uuid
                .as_deref()
                .and_then(usable_board_uuid)
                .map(|v| (NameSource::BoardId, v))
        });
    let (source, suffix, machine_id) = match hardware {
        Some((source, value)) => {
            let text = format!("{}:{value}", source.key());
            let id = format!(
                "{:016x}{:016x}",
                fnv1a_64(format!("machine-id-1:{text}").as_bytes()),
                fnv1a_64(format!("machine-id-2:{text}").as_bytes())
            );
            (source, fold_16(fnv1a_64(text.as_bytes())), id)
        }
        None => {
            let r = &inputs.random;
            let id = r.iter().map(|b| format!("{b:02x}")).collect();
            (NameSource::Random, u16::from_be_bytes([r[0], r[1]]), id)
        }
    };
    Automatic {
        name: MachineName(format!("{AUTOMATIC_PREFIX}{suffix:04x}")),
        source,
        machine_id,
    }
}

/// The FNV-1a hash of `bytes`, 64 bits.
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    bytes
        .iter()
        .fold(OFFSET, |hash, b| (hash ^ u64::from(*b)).wrapping_mul(PRIME))
}

/// The name of a setting value: [`AUTO_SETTING`] or a custom name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameSetting {
    /// No value, or [`AUTO_SETTING`].
    Automatic,
    /// A name that passed the check.
    Custom(MachineName),
    /// A value that failed the check.
    Refused {
        /// The value as the file has it.
        value: String,
        /// Why.
        error: NameError,
    },
}

/// Reads a value of the setting `network.name`.
pub fn name_setting(value: Option<&str>) -> NameSetting {
    match value {
        None | Some(AUTO_SETTING) => NameSetting::Automatic,
        Some(text) => match check_name(text) {
            Ok(name) => NameSetting::Custom(name),
            Err(error) => NameSetting::Refused {
                value: text.to_owned(),
                error,
            },
        },
    }
}

/// The name in use: the custom name of the setting when it passes the
/// check, else the automatic name.
pub fn name_in_use(setting: &NameSetting, automatic: &MachineName) -> MachineName {
    match setting {
        NameSetting::Custom(name) => name.clone(),
        NameSetting::Automatic | NameSetting::Refused { .. } => automatic.clone(),
    }
}

/// The value of `network.name` in the text of the global settings file:
/// the string at the key `name` of the table `network`, with dotted keys
/// read the same way. `None` when the text does not parse or the key is
/// not a string: the boot then uses the automatic name, as the settings
/// crate does for a value it cannot read.
pub fn setting_from_global(text: &str) -> Option<String> {
    let table: toml::Table = toml::from_str(text).ok()?;
    table
        .get("network")?
        .as_table()?
        .get("name")?
        .as_str()
        .map(str::to_owned)
}

/// True when a state partition holds what an older frontend made (the
/// folder `config` or `cache`) and no stored name: the machine had the old
/// fixed name.
pub fn had_old_name(state_entries: &[&str], stored: bool) -> bool {
    !stored
        && state_entries
            .iter()
            .any(|e| *e == "config" || *e == "cache")
}

/// The 64-bit hash folded to 16 bits by XOR of its four parts.
fn fold_16(hash: u64) -> u16 {
    let parts = hash ^ (hash >> 16) ^ (hash >> 32) ^ (hash >> 48);
    // The mask keeps the low 16 bits, so the conversion cannot fail.
    u16::try_from(parts & 0xffff).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs() -> NameInputs {
        NameInputs {
            pi_serial: Some("00000000a1b2c3d4\0".to_owned()),
            wired_ports: vec!["b8:27:eb:12:34:56".to_owned()],
            board_uuid: Some("4c4c4544-0042-3510-8051-b4c04f4e3732".to_owned()),
            random: [0x7f, 0x3a, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14],
        }
    }

    #[test]
    fn fnv1a_gives_the_published_values() {
        assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a_64(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a_64(b"foobar"), 0x8594_4171_f739_67e8);
    }

    #[test]
    fn the_name_of_fixed_inputs_never_changes() {
        let pi = automatic_name(&inputs());
        assert_eq!(pi.source, NameSource::PiSerial);
        assert_eq!(pi.name.as_str(), "neptron-fd6b");
        assert_eq!(pi.machine_id, "65effd0bd9d72030aceff911127f24cb");
        let pc = automatic_name(&NameInputs {
            pi_serial: None,
            ..inputs()
        });
        assert_eq!(pc.source, NameSource::WiredPort);
        assert_eq!(pc.name.as_str(), "neptron-5ae3");
        let board = automatic_name(&NameInputs {
            pi_serial: None,
            wired_ports: Vec::new(),
            ..inputs()
        });
        assert_eq!(board.source, NameSource::BoardId);
        assert_eq!(board.name.as_str(), "neptron-d4cf");
        for a in [&pi, &pc, &board] {
            assert_eq!(a.machine_id.len(), 32);
            assert!(check_name(a.name.as_str()).is_ok());
        }
    }

    #[test]
    fn the_inputs_count_in_their_order() {
        let none = NameInputs {
            pi_serial: None,
            wired_ports: Vec::new(),
            board_uuid: None,
            ..inputs()
        };
        let random = automatic_name(&none);
        assert_eq!(random.source, NameSource::Random);
        assert_eq!(random.name.as_str(), "neptron-7f3a");
        assert_eq!(random.machine_id, "7f3a0102030405060708090a0b0c0d0e");
        let unusable = NameInputs {
            pi_serial: Some("00000000".to_owned()),
            wired_ports: vec![
                "00:00:00:00:00:00".to_owned(),
                "01:00:5e:00:00:01".to_owned(),
            ],
            board_uuid: Some(PLACEHOLDER_BOARD_UUID.to_owned()),
            ..inputs()
        };
        assert_eq!(automatic_name(&unusable), random);
        let second_port = NameInputs {
            pi_serial: None,
            wired_ports: vec![
                "00:00:00:00:00:00".to_owned(),
                "b8:27:eb:12:34:56".to_owned(),
            ],
            ..inputs()
        };
        assert_eq!(
            automatic_name(&second_port).name,
            automatic_name(&NameInputs {
                pi_serial: None,
                ..inputs()
            })
            .name
        );
    }

    #[test]
    fn two_serials_give_two_names_and_one_value_from_two_sources_too() {
        let a = automatic_name(&NameInputs {
            pi_serial: Some("10000000a1b2c3d4".to_owned()),
            ..inputs()
        });
        let b = automatic_name(&NameInputs {
            pi_serial: Some("10000000a1b2c3d5".to_owned()),
            ..inputs()
        });
        assert_ne!(a.name, b.name);
        assert_ne!(a.machine_id, b.machine_id);
        let text = "pi-serial:abcdef0123456789";
        let other = "board-id:abcdef0123456789";
        assert_ne!(fnv1a_64(text.as_bytes()), fnv1a_64(other.as_bytes()));
    }

    #[test]
    fn a_serial_is_taken_in_lower_case_without_its_nul() {
        assert_eq!(
            usable_pi_serial("00000000A1B2C3D4\0\n").as_deref(),
            Some("00000000a1b2c3d4")
        );
        for bad in [
            "",
            "1234567",
            "12345678901234567",
            "0000000000000000",
            "a1b2c3dz",
        ] {
            assert_eq!(usable_pi_serial(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_mac_that_names_no_single_port_is_refused() {
        assert_eq!(
            usable_mac("B8:27:EB:12:34:56\n").as_deref(),
            Some("b8:27:eb:12:34:56")
        );
        assert!(usable_mac("52:54:00:12:34:56").is_some(), "a QEMU port");
        for bad in [
            "",
            "00:00:00:00:00:00",
            "ff:ff:ff:ff:ff:ff",
            "01:00:5e:00:00:01",
            "b8:27:eb:12:34",
            "b8:27:eb:12:34:5g",
            "b8-27-eb-12-34-56",
        ] {
            assert_eq!(usable_mac(bad), None, "{bad}");
        }
    }

    #[test]
    fn an_empty_or_placeholder_board_value_is_refused() {
        assert_eq!(
            usable_board_uuid("4C4C4544-0042-3510-8051-B4C04F4E3732\n").as_deref(),
            Some("4c4c4544-0042-3510-8051-b4c04f4e3732")
        );
        for bad in [
            "",
            "\n",
            PLACEHOLDER_BOARD_UUID,
            "00000000-0000-0000-0000-000000000000",
            "FFFFFFFF-FFFF-FFFF-FFFF-FFFFFFFFFFFF",
            "To be filled by O.E.M.",
            "Default string",
            "Not Specified",
            "Not Settable",
            "None",
            "4c4c4544004235108051b4c04f4e3732",
            "4c4c4544-0042-3510-8051-b4c04f4e373",
        ] {
            assert_eq!(usable_board_uuid(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_check_takes_lower_case_letters_digits_and_inner_hyphens() {
        for good in ["a", "neptron-7f3a", "abcdefghij1234", "1-2"] {
            assert_eq!(check_name(good).map(|n| n.0), Ok(good.to_owned()));
        }
        for entry in PICK_LIST {
            assert!(check_name(entry).is_ok(), "{entry}");
        }
        assert_eq!(check_name(""), Err(NameError::Empty));
        assert!(matches!(
            check_name("abcdefghij12345"),
            Err(NameError::TooLong { chars: 15, .. })
        ));
        for (bad, found) in [
            ("Arcade", 'A'),
            ("my_box", '_'),
            ("my box", ' '),
            ("a.b", '.'),
            ("café", 'é'),
        ] {
            assert_eq!(
                check_name(bad),
                Err(NameError::Character {
                    name: bad.to_owned(),
                    found
                })
            );
        }
        for bad in ["-a", "a-", "-"] {
            assert!(
                matches!(check_name(bad), Err(NameError::HyphenAtEdge { .. })),
                "{bad}"
            );
        }
    }

    #[test]
    fn the_name_in_use_is_the_valid_setting_or_the_automatic_name() {
        let automatic = check_name("neptron-7f3a").unwrap();
        assert_eq!(name_setting(None), NameSetting::Automatic);
        assert_eq!(name_setting(Some("auto")), NameSetting::Automatic);
        let office = name_setting(Some("neptron-office"));
        assert_eq!(name_in_use(&office, &automatic).as_str(), "neptron-office");
        let bad = name_setting(Some("Living Room"));
        assert!(matches!(&bad, NameSetting::Refused { value, .. } if value == "Living Room"));
        assert_eq!(name_in_use(&bad, &automatic), automatic);
        assert_eq!(name_in_use(&NameSetting::Automatic, &automatic), automatic);
    }

    #[test]
    fn the_setting_is_read_from_the_global_file_in_both_forms() {
        assert_eq!(
            setting_from_global("[network]\nname = \"neptron-den\"\n").as_deref(),
            Some("neptron-den")
        );
        assert_eq!(
            setting_from_global("network.name = \"neptron-den\"\n").as_deref(),
            Some("neptron-den")
        );
        for none in [
            "",
            "[network]\nname = 3\n",
            "not toml [",
            "[display]\nstyle = \"auto\"\n",
        ] {
            assert_eq!(setting_from_global(none), None, "{none}");
        }
    }

    #[test]
    fn only_a_used_state_with_no_stored_name_had_the_old_name() {
        assert!(had_old_name(&["log", "config"], false));
        assert!(had_old_name(&["cache"], false));
        assert!(!had_old_name(&["config"], true));
        assert!(!had_old_name(&["log", "lost+found"], false));
    }

    #[test]
    fn the_name_has_its_forms_for_windows_and_mdns() {
        let name = check_name("neptron-7f3a").unwrap();
        assert_eq!(name.upper(), "NEPTRON-7F3A");
        assert_eq!(name.mdns(), "neptron-7f3a.local");
        assert_eq!(name.to_string(), "neptron-7f3a");
    }

    #[test]
    fn each_source_goes_through_its_key() {
        for source in NameSource::ALL {
            assert_eq!(NameSource::from_key(source.key()), Some(source));
        }
        assert_eq!(NameSource::from_key("mac"), None);
    }
}
