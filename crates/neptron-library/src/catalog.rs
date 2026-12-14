//! System and core definitions, parsed from `data/systems` and `data/cores`.

use std::collections::BTreeMap;

use neptron_types::InPlacePattern;
use serde::Deserialize;

use crate::bios::{BIOS_MAX_BYTES, BiosFile};
use crate::disc::{DiscFormat, Region};

mod core_options;

pub use core_options::{
    Apply, IgnoreReason, IgnoredValue, MACHINE_CLASSES, MachineClass, MachineTables,
    OPTION_HELP_MAX_CHARS, OPTION_LABEL_MAX_CHARS, Offers, OptionClass, OptionRule, OptionSpec,
    ResolvedOptions, ShownOption, ShownValue, UserLevel, UserValues, VALUE_LABEL_MAX_CHARS,
};
use core_options::{OptionFile, parse_machines, parse_specs};

/// The format version of a system or core file that this crate reads.
pub const DEFINITION_FORMAT: u32 = 1;

/// The most widths that the `widths` key of a system holds: the bound of
/// the video policy (`GAME_WIDTHS_MAX` of `neptron-modeline`).
pub const SYSTEM_WIDTHS_MAX: usize = 8;

/// The widest value of the `widths` key, in pixels.
pub const SYSTEM_WIDTH_MAX_PX: u16 = 4_096;

/// One system: its folder under `share/roms/`, its aliases and its game files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemDef {
    /// Folder name under `share/roms/`. It is also the system id.
    pub folder: String,
    /// Other folder names that hold games of this system.
    pub aliases: Vec<String>,
    /// Display name.
    pub name: String,
    /// File extensions of games, lower case, with no dot.
    pub extensions: Vec<String>,
    /// Every frame of the system is progressive, so the line count of a
    /// frame does not make it interlaced. False when the file has no
    /// `always_progressive` key.
    pub always_progressive: bool,
    /// The disc formats of the system. Empty for a system with no discs.
    pub discs: Vec<DiscFormat>,
    /// The BIOS files that the core of the system needs, in file order.
    pub bios: Vec<BiosFile>,
    /// The widths in pixels that the games of the system draw in play at
    /// one line timing, the most used first. Empty when the file has no
    /// `widths` key: the system draws one width, or its widths are not
    /// known.
    pub widths: Vec<u16>,
    /// What decides the scan of a frame of 289 lines or more.
    pub tall_frame_scan: TallFrameScan,
    /// The games of the system are arcade sets: the scan looks each one up
    /// in the arcade index of the core, and the video policy takes the
    /// arcade rules. False when the file has no `arcade_sets` key: a
    /// console of the same core (the Dreamcast of Flycast) has no sets.
    pub arcade_sets: bool,
}

/// What decides the scan of a tall frame of a system: `tall_frame_scan` of
/// the system file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TallFrameScan {
    /// The line count: a tall frame is interlaced (`"lines"`, the default).
    #[default]
    Lines,
    /// The signal of the cable: a tall frame is interlaced on an
    /// interlaced cable and progressive on VGA (`"cable"`). The core draws
    /// the same full frame for 480i and 480p, so the frame cannot tell.
    Cable,
}

/// One libretro core and the systems that it runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreDef {
    /// Core id, equal to the file name of its definition.
    pub id: String,
    /// Display name.
    pub name: String,
    /// File name of the core's shared library.
    pub library: String,
    /// Ids of the systems that the core runs.
    pub systems: Vec<String>,
    /// SPDX licence expression of the core.
    pub licence: String,
    /// Default core options (key, value), sorted by key. The app passes
    /// them to the core at launch. Empty when the file has no `options`
    /// table.
    pub options: Vec<(String, String)>,
    /// The core option that sets the internal resolution of a GL core.
    /// `None` when the file has no `internal_resolution` table.
    pub internal_resolution: Option<InternalResolution>,
    /// The analog pad of the core, which the setting `input.pad_type`
    /// chooses. `None` when the file has no `pad_device` table: every port
    /// gets the joypad.
    pub pad_device: Option<PadDevice>,
    /// The pad of the consoles of the core has an analog stick. With none,
    /// the left stick of a player also moves the D-pad in its games. False
    /// when the file has no `stick` key.
    pub stick: bool,
    /// The pad of the consoles of the core has analog triggers: on a pad
    /// with no L2 and no R2, L and R also press them. False when the file
    /// has no `shoulder_triggers` key.
    pub shoulder_triggers: bool,
    /// The defaults of each machine class (`[machine.<class>]`), by class.
    /// Each wins over [`CoreDef::options`] on its machine. Empty when the
    /// file has none.
    pub machine_options: MachineTables,
    /// The owned and shown options (`[[option]]`), in file order. A key of
    /// [`CoreDef::options`] with no entry is a default of the file.
    pub option_specs: Vec<OptionSpec>,
    /// The machine classes where the core runs, in the order of
    /// [`MACHINE_CLASSES`]. Every class when the file has no `machines`
    /// key.
    pub machines: Vec<MachineClass>,
    /// The file name that the core opens for the BIOS of a game of each
    /// region, whatever its content (the `bios_names` table), in the order
    /// `ntsc-j`, `ntsc-u`, `pal`. Empty when the file has none: the core
    /// finds a BIOS in its system folder by its content.
    pub bios_names: Vec<(Region, String)>,
    /// The folder below the system folder where the core opens its BIOS
    /// files (the `bios_subfolder` key): NEPTRON puts each copy and each
    /// name of [`CoreDef::bios_names`] there. `None` when the file has
    /// none: the copies go in the system folder itself.
    pub bios_subfolder: Option<String>,
    /// Every system of the core gets a system folder of its own under the
    /// state area, with or without BIOS entries (the `own_system_folder`
    /// key): the core writes into its system folder. False when the file
    /// has no key: a system with no BIOS entries keeps `share/bios`.
    pub own_system_folder: bool,
    /// The files that the core writes in place in its save and system
    /// folders (the `in_place_files` table). Before each launch NEPTRON
    /// keeps a `.bak` of each one whose content differs from its copy.
    /// Empty when the file has no table.
    pub in_place_files: InPlaceFiles,
}

/// The patterns of the files that a core writes in place, relative to its
/// save folder and to its system folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InPlaceFiles {
    /// The patterns under the save folder.
    pub save: Vec<InPlacePattern>,
    /// The patterns under the system folder.
    pub system: Vec<InPlacePattern>,
}

/// The analog pad of a core: a device that the core announces in
/// `SET_CONTROLLER_INFO` (ADR 0024).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PadDevice {
    /// The device id, as the core announces it: not 0 (no device) and not
    /// 1 (the joypad, which every port gets without this table).
    pub id: u32,
    /// The name of the pad in the menus, at most [`PAD_NAME_MAX_CHARS`]
    /// characters.
    pub name: String,
}

/// The longest name of a pad device, in characters: an option of a menu
/// row.
pub const PAD_NAME_MAX_CHARS: usize = 16;

/// `RETRO_DEVICE_JOYPAD` of libretro.h, which a `pad_device` cannot name.
const JOYPAD_DEVICE: u32 = 1;

/// The core option of a GL core that draws its picture at a whole multiple
/// `k` of its native size (`docs/spec/internal-resolution.md`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InternalResolution {
    /// The key of the core option.
    pub option: String,
    /// The lines of the native picture of the core's systems, for the
    /// rule that picks `k` before the game loads, and for the lines that
    /// the row of each value names.
    pub native_lines: u16,
    /// The value of the option for each `k` that the core offers, sorted
    /// by `k`. It always holds `k = 1`.
    pub values: Vec<(u8, String)>,
    /// The largest `k` on each machine class that has a limit (the
    /// `machine_max` table), in the order of [`MACHINE_CLASSES`]. A class
    /// with no entry has no limit of its own.
    pub machine_max: Vec<(MachineClass, u8)>,
    /// When a new value reaches the core: at once, or at the next start of
    /// the game. `live` when the file has no `apply` key.
    pub apply: Apply,
}

impl InternalResolution {
    /// The largest `k` that the core may draw at on `machine`, or `None`
    /// when the class has no limit.
    pub fn machine_limit(&self, machine: MachineClass) -> Option<u8> {
        self.machine_max
            .iter()
            .find(|(class, _)| *class == machine)
            .map(|(_, k)| *k)
    }
}

/// The largest internal resolution that a definition can name.
pub const INTERNAL_SCALE_MAX: u8 = 16;
/// The most native lines that a definition can name.
pub const NATIVE_LINES_MAX: u16 = 1_024;

/// The checked set of system and core definitions.
///
/// Every folder name and alias is unique with no regard to ASCII case.
/// Every system has at most one core on each machine class and a core on
/// at least one; [`Catalog::for_machine`] keeps exactly one for each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalog {
    systems: Vec<SystemDef>,
    cores: Vec<CoreDef>,
}

/// One definition file: its name with no extension, and its text.
#[derive(Debug, Clone, Copy)]
pub struct Source<'a> {
    /// File name with no extension. It must equal the system folder or the core id.
    pub name: &'a str,
    /// TOML text of the file.
    pub text: &'a str,
}

/// A definition file that does not parse or does not pass the checks.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CatalogError {
    /// The TOML text does not parse into a definition.
    #[error("{source_name}: {message}")]
    Parse {
        /// File name of the definition.
        source_name: String,
        /// Parser message.
        message: String,
    },
    /// The `format` value is not one that this crate reads.
    #[error("{source_name}: format {found} is not supported, expected {expected}")]
    Format {
        /// File name of the definition.
        source_name: String,
        /// The `format` value in the file.
        found: u32,
        /// The format that this crate reads.
        expected: u32,
    },
    /// The folder or id does not equal the file name.
    #[error("{source_name}: the id `{id}` does not equal the file name")]
    NameMismatch {
        /// File name of the definition.
        source_name: String,
        /// The folder or id in the file.
        id: String,
    },
    /// A text field is empty.
    #[error("{source_name}: the field `{field}` is empty")]
    Empty {
        /// File name of the definition.
        source_name: String,
        /// Name of the empty field.
        field: &'static str,
    },
    /// A folder name, alias, extension or id has a character that is not allowed.
    #[error("{source_name}: `{value}` is not a valid {what}")]
    BadName {
        /// File name of the definition.
        source_name: String,
        /// The value that is not valid.
        value: String,
        /// What the value is: folder, extension or id.
        what: &'static str,
    },
    /// Two systems use the same folder name or alias.
    #[error("the folder name `{folder}` is used by more than one system")]
    DuplicateFolder {
        /// The folder name, as written in the later definition.
        folder: String,
    },
    /// Two cores use the same id.
    #[error("the core id `{id}` is used more than once")]
    DuplicateCore {
        /// The core id.
        id: String,
    },
    /// A core names a system that has no definition.
    #[error("the core `{core}` names the unknown system `{system}`")]
    UnknownSystem {
        /// The core id.
        core: String,
        /// The unknown system id.
        system: String,
    },
    /// The `widths` key is not a list of two to [`SYSTEM_WIDTHS_MAX`]
    /// different widths from 1 to [`SYSTEM_WIDTH_MAX_PX`] pixels.
    #[error("{source_name}: widths {widths:?}: {reason}")]
    Widths {
        /// File name of the definition.
        source_name: String,
        /// The list in the file.
        widths: Vec<u16>,
        /// What is wrong with it.
        reason: &'static str,
    },
    /// A core names files in its system folder but has no system folder of
    /// its own: the folder is the shared `bios` folder, and NEPTRON never
    /// writes there.
    #[error(
        "{source_name}: the in place file pattern `{pattern}` is in the system folder, but the core has no system folder of its own (own_system_folder)"
    )]
    SharedSystemFolder {
        /// File name of the definition.
        source_name: String,
        /// The first pattern under the system folder.
        pattern: String,
    },
    /// A system has no core, or more than one.
    #[error("the system `{system}` has {cores} cores, expected exactly 1")]
    CoreCount {
        /// The system id.
        system: String,
        /// The number of cores that name the system.
        cores: usize,
    },
    /// A system has more than one core on one machine class.
    #[error(
        "the system `{system}` has {cores} cores on the machine class `{machine}`, expected at most 1"
    )]
    MachineCoreCount {
        /// The system id.
        system: String,
        /// The name of the machine class.
        machine: &'static str,
        /// The number of cores that name the system on that class.
        cores: usize,
    },
}

/// The BIOS sets of each core, by core id. The scan hides them, so a BIOS
/// file in a game folder does not show as a game that cannot start.
/// FinalBurn Neo looks for a BIOS set in the folder of the game first, so
/// users put it there.
const BIOS_SETS: &[(&str, &[&str])] = &[
    (
        "fbneo",
        // Every set with `isbios="yes"` in the arcade DAT of the commit that
        // `os/package/libretro-fbneo` pins. A new pin can change the list.
        &[
            "atarisy1", "bubsys", "cchip", "decocass", "isgsm", "midssio", "namcoc69", "namcoc70",
            "namcoc75", "neogeo", "nmk004", "pgm", "skns", "ym2608",
        ],
    ),
    (
        "flycast",
        // The names of `const BIOS_t BIOS[]` in `core/hw/naomi/naomi_roms.cpp`
        // of the tag that `os/package/libretro-flycast` pins. The core looks
        // for them in the folder of the game.
        &[
            "airlbios", "awbios", "f355bios", "f355dlx", "hod2bios", "naomi", "naomi2", "naomidev",
            "naomigd", "segasp",
        ],
    ),
];

const BUILTIN_SYSTEMS: &[Source<'static>] = &[
    Source {
        name: "nes",
        text: include_str!("../../../data/systems/nes.toml"),
    },
    Source {
        name: "snes",
        text: include_str!("../../../data/systems/snes.toml"),
    },
    Source {
        name: "megadrive",
        text: include_str!("../../../data/systems/megadrive.toml"),
    },
    Source {
        name: "arcade",
        text: include_str!("../../../data/systems/arcade.toml"),
    },
    Source {
        name: "neogeo",
        text: include_str!("../../../data/systems/neogeo.toml"),
    },
    Source {
        name: "psx",
        text: include_str!("../../../data/systems/psx.toml"),
    },
    Source {
        name: "dreamcast",
        text: include_str!("../../../data/systems/dreamcast.toml"),
    },
    Source {
        name: "naomi",
        text: include_str!("../../../data/systems/naomi.toml"),
    },
    Source {
        name: "atomiswave",
        text: include_str!("../../../data/systems/atomiswave.toml"),
    },
];

const BUILTIN_CORES: &[Source<'static>] = &[
    Source {
        name: "fceumm",
        text: include_str!("../../../data/cores/fceumm.toml"),
    },
    Source {
        name: "snes9x",
        text: include_str!("../../../data/cores/snes9x.toml"),
    },
    Source {
        name: "genesis_plus_gx",
        text: include_str!("../../../data/cores/genesis_plus_gx.toml"),
    },
    Source {
        name: "fbneo",
        text: include_str!("../../../data/cores/fbneo.toml"),
    },
    Source {
        name: "pcsx_rearmed",
        text: include_str!("../../../data/cores/pcsx_rearmed.toml"),
    },
    Source {
        name: "beetle_psx_hw",
        text: include_str!("../../../data/cores/beetle_psx_hw.toml"),
    },
    Source {
        name: "flycast",
        text: include_str!("../../../data/cores/flycast.toml"),
    },
];

impl Catalog {
    /// The definitions that are built into the binary from `data/systems` and `data/cores`.
    pub fn builtin() -> Result<Self, CatalogError> {
        Self::from_sources(BUILTIN_SYSTEMS, BUILTIN_CORES)
    }

    /// Parses and checks system and core definitions. Systems keep the order of `systems`.
    pub fn from_sources(
        systems: &[Source<'_>],
        cores: &[Source<'_>],
    ) -> Result<Self, CatalogError> {
        let systems = systems
            .iter()
            .map(parse_system)
            .collect::<Result<Vec<_>, _>>()?;
        let cores = cores
            .iter()
            .map(parse_core)
            .collect::<Result<Vec<_>, _>>()?;
        check_folders(&systems)?;
        check_cores(&systems, &cores)?;
        Ok(Self { systems, cores })
    }

    /// The catalog of one machine class: the cores that run on it, and
    /// the systems that have one of them, in catalog order. Each system
    /// then has exactly one core. A system with no core on the machine is
    /// left out, so no folder of it holds games there.
    pub fn for_machine(&self, machine: MachineClass) -> Self {
        let cores: Vec<CoreDef> = self
            .cores
            .iter()
            .filter(|c| c.machines.contains(&machine))
            .cloned()
            .collect();
        let systems = self
            .systems
            .iter()
            .filter(|s| cores.iter().any(|c| c.systems.contains(&s.folder)))
            .cloned()
            .collect();
        Self { systems, cores }
    }

    /// Every system, in catalog order.
    pub fn systems(&self) -> &[SystemDef] {
        &self.systems
    }

    /// Every core.
    pub fn cores(&self) -> &[CoreDef] {
        &self.cores
    }

    /// The system with this id.
    pub fn system(&self, id: &str) -> Option<&SystemDef> {
        self.systems.iter().find(|s| s.folder == id)
    }

    /// The position in [`Catalog::systems`] of the system that owns this
    /// folder name or alias. The match ignores ASCII case, as exFAT does.
    pub fn system_for_folder(&self, folder: &str) -> Option<usize> {
        self.systems
            .iter()
            .position(|s| s.folder_names().any(|f| f.eq_ignore_ascii_case(folder)))
    }

    /// The core that runs this system.
    pub fn core_for(&self, system: &str) -> Option<&CoreDef> {
        self.cores
            .iter()
            .find(|c| c.systems.iter().any(|s| s == system))
    }

    /// True when `stem`, a file name with no extension, names a BIOS set
    /// of the core of `system`: a file that the core reads for other
    /// games and that is not a game itself. The match ignores ASCII case,
    /// as exFAT does.
    pub fn is_bios_set(&self, system: &str, stem: &str) -> bool {
        self.bios_sets(system)
            .iter()
            .any(|set| set.eq_ignore_ascii_case(stem))
    }

    /// The names of the BIOS sets of the core of `system`, in lower case,
    /// as `is_bios_set` matches them. A folder of boards of Flycast
    /// (`naomi`, `atomiswave`) gives the BIOS sets of Flycast. Empty for
    /// a system with no core or a core with no BIOS set.
    pub fn bios_sets(&self, system: &str) -> &'static [&'static str] {
        let Some(core) = self.core_for(system) else {
            return &[];
        };
        BIOS_SETS
            .iter()
            .find(|(id, _)| *id == core.id)
            .map_or(&[], |(_, sets)| *sets)
    }
}

impl SystemDef {
    /// True when a file with this extension (no dot) is a game of the
    /// system. The match ignores ASCII case.
    pub fn accepts_extension(&self, extension: &str) -> bool {
        self.extensions
            .iter()
            .any(|e| e.eq_ignore_ascii_case(extension))
    }

    /// True when the system has disc formats.
    pub fn has_discs(&self) -> bool {
        !self.discs.is_empty()
    }

    /// The disc format of a file with this extension (no dot), when it is
    /// one of the system. The match ignores ASCII case.
    pub fn disc_format(&self, extension: &str) -> Option<DiscFormat> {
        DiscFormat::of_extension(extension).filter(|f| self.discs.contains(f))
    }

    /// The folder name and every alias.
    pub fn folder_names(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.folder.as_str()).chain(self.aliases.iter().map(String::as_str))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SystemFile {
    format: u32,
    folder: String,
    aliases: Vec<String>,
    name: String,
    extensions: Vec<String>,
    #[serde(default)]
    always_progressive: bool,
    #[serde(default)]
    discs: Vec<String>,
    #[serde(default)]
    bios: Vec<BiosTable>,
    #[serde(default)]
    widths: Vec<u16>,
    #[serde(default)]
    tall_frame_scan: Option<String>,
    #[serde(default)]
    arcade_sets: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BiosTable {
    file: String,
    region: Option<String>,
    size: u64,
    crc32: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CoreFile {
    format: u32,
    id: String,
    name: String,
    library: String,
    systems: Vec<String>,
    licence: String,
    #[serde(default)]
    options: BTreeMap<String, String>,
    #[serde(default)]
    internal_resolution: Option<InternalResolutionFile>,
    #[serde(default)]
    pad_device: Option<PadDeviceFile>,
    #[serde(default)]
    stick: bool,
    #[serde(default)]
    shoulder_triggers: bool,
    #[serde(default)]
    machine: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    option: Vec<OptionFile>,
    #[serde(default)]
    machines: Option<Vec<String>>,
    #[serde(default)]
    bios_names: BTreeMap<String, String>,
    #[serde(default)]
    bios_subfolder: Option<String>,
    #[serde(default)]
    own_system_folder: bool,
    #[serde(default)]
    in_place_files: InPlaceFilesFile,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct InPlaceFilesFile {
    #[serde(default)]
    save: Vec<String>,
    #[serde(default)]
    system: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PadDeviceFile {
    id: u32,
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InternalResolutionFile {
    option: String,
    native_lines: u16,
    values: BTreeMap<String, String>,
    #[serde(default)]
    machine_max: BTreeMap<String, i64>,
    #[serde(default)]
    apply: Option<String>,
}

fn parse_system(source: &Source<'_>) -> Result<SystemDef, CatalogError> {
    let file: SystemFile = parse_toml(source)?;
    check_format(source, file.format)?;
    check_id(source, &file.folder)?;
    check_not_empty(source, "name", &file.name)?;
    for alias in &file.aliases {
        check_token(source, alias, "folder")?;
    }
    if file.extensions.is_empty() {
        return Err(empty(source, "extensions"));
    }
    for ext in &file.extensions {
        if ext.is_empty()
            || !ext
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        {
            return Err(bad_name(source, ext, "extension"));
        }
    }
    let discs = parse_discs(source, &file.discs, &file.extensions)?;
    let bios = parse_bios(source, &file.bios)?;
    check_widths(source, &file.widths)?;
    let tall_frame_scan = match file.tall_frame_scan.as_deref() {
        None | Some("lines") => TallFrameScan::Lines,
        Some("cable") => TallFrameScan::Cable,
        Some(other) => {
            return Err(bad_name(source, other, "tall frame scan (lines or cable)"));
        }
    };
    Ok(SystemDef {
        folder: file.folder,
        aliases: file.aliases,
        name: file.name,
        extensions: file.extensions,
        always_progressive: file.always_progressive,
        discs,
        bios,
        widths: file.widths,
        tall_frame_scan,
        arcade_sets: file.arcade_sets,
    })
}

/// The `widths` key: absent, or two to [`SYSTEM_WIDTHS_MAX`] different
/// widths from 1 to [`SYSTEM_WIDTH_MAX_PX`].
fn check_widths(source: &Source<'_>, widths: &[u16]) -> Result<(), CatalogError> {
    let reason = if widths.len() == 1 {
        Some("one width shares no mode; leave the key out")
    } else if widths.len() > SYSTEM_WIDTHS_MAX {
        Some("more widths than the policy takes")
    } else if widths.iter().any(|&w| w == 0 || w > SYSTEM_WIDTH_MAX_PX) {
        Some("a width is outside 1 to 4096")
    } else if widths
        .iter()
        .enumerate()
        .any(|(i, w)| widths[..i].contains(w))
    {
        Some("a width is in the list twice")
    } else {
        None
    };
    reason.map_or(Ok(()), |reason| {
        Err(CatalogError::Widths {
            source_name: source.name.to_owned(),
            widths: widths.to_vec(),
            reason,
        })
    })
}

/// The disc formats: known names, each one also an extension of the
/// system, each once.
fn parse_discs(
    source: &Source<'_>,
    names: &[String],
    extensions: &[String],
) -> Result<Vec<DiscFormat>, CatalogError> {
    let mut discs = Vec::with_capacity(names.len());
    for name in names {
        let format = DiscFormat::of_extension(name)
            .filter(|_| {
                name.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            })
            .filter(|_| extensions.contains(name))
            .ok_or_else(|| {
                bad_name(
                    source,
                    name,
                    "disc format (chd, cue, m3u, gdi or cdi, also in extensions)",
                )
            })?;
        if discs.contains(&format) {
            return Err(bad_name(source, name, "disc format (listed twice)"));
        }
        discs.push(format);
    }
    Ok(discs)
}

fn parse_bios(source: &Source<'_>, tables: &[BiosTable]) -> Result<Vec<BiosFile>, CatalogError> {
    let mut files: Vec<BiosFile> = Vec::with_capacity(tables.len());
    for table in tables {
        if !bios_name_ok(&table.file) {
            return Err(bad_name(source, &table.file, "BIOS file name"));
        }
        if files
            .iter()
            .any(|f| f.file.eq_ignore_ascii_case(&table.file))
        {
            return Err(bad_name(
                source,
                &table.file,
                "BIOS file name (listed twice)",
            ));
        }
        let region = table
            .region
            .as_deref()
            .map(|r| {
                Region::of_token(r)
                    .ok_or_else(|| bad_name(source, r, "region (ntsc-j, ntsc-u or pal)"))
            })
            .transpose()?;
        if table.size == 0 || table.size > BIOS_MAX_BYTES {
            return Err(bad_name(
                source,
                &table.size.to_string(),
                "BIOS size (1 byte to 16 MiB)",
            ));
        }
        if table.crc32.is_empty() {
            return Err(empty(source, "bios.crc32"));
        }
        let crc32 = table
            .crc32
            .iter()
            .map(|text| {
                parse_crc(text)
                    .ok_or_else(|| bad_name(source, text, "CRC-32 (8 lower-case hex digits)"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        files.push(BiosFile {
            file: table.file.clone(),
            region,
            size: table.size,
            crc32,
        });
    }
    Ok(files)
}

/// A BIOS file name: ASCII letters, digits, `.`, `-` and `_`, not
/// starting with `.`, so it is safe as a file name in the system folder
/// of the core.
fn bios_name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

fn parse_crc(text: &str) -> Option<u32> {
    let ok = text.len() == 8
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    ok.then(|| u32::from_str_radix(text, 16).ok()).flatten()
}

fn parse_core(source: &Source<'_>) -> Result<CoreDef, CatalogError> {
    let file: CoreFile = parse_toml(source)?;
    check_format(source, file.format)?;
    check_id(source, &file.id)?;
    check_not_empty(source, "name", &file.name)?;
    check_not_empty(source, "library", &file.library)?;
    check_not_empty(source, "licence", &file.licence)?;
    if file.library.contains('/') {
        return Err(bad_name(source, &file.library, "library file name"));
    }
    if file.systems.is_empty() {
        return Err(empty(source, "systems"));
    }
    for (key, value) in &file.options {
        check_option_key(source, key)?;
        check_option_value(source, value)?;
    }
    let internal_resolution = file
        .internal_resolution
        .map(|table| parse_internal_resolution(source, table))
        .transpose()?;
    let pad_device = file
        .pad_device
        .map(|table| parse_pad_device(source, table))
        .transpose()?;
    let option_specs = parse_specs(source, file.option, &file.options, &file.systems)?;
    let machine_options = parse_machines(source, file.machine, &option_specs)?;
    let machines = parse_machine_list(source, file.machines)?;
    let bios_names = parse_bios_names(source, file.bios_names)?;
    if let Some(folder) = &file.bios_subfolder {
        check_token(source, folder, "BIOS subfolder")?;
    }
    let in_place_files = InPlaceFiles {
        save: parse_patterns(source, &file.in_place_files.save)?,
        system: parse_patterns(source, &file.in_place_files.system)?,
    };
    if let (false, Some(pattern)) = (file.own_system_folder, in_place_files.system.first()) {
        return Err(CatalogError::SharedSystemFolder {
            source_name: source.name.to_owned(),
            pattern: pattern.as_str().to_owned(),
        });
    }
    Ok(CoreDef {
        id: file.id,
        name: file.name,
        library: file.library,
        systems: file.systems,
        licence: file.licence,
        options: file.options.into_iter().collect(),
        internal_resolution,
        pad_device,
        stick: file.stick,
        shoulder_triggers: file.shoulder_triggers,
        machine_options,
        option_specs,
        machines,
        bios_names,
        bios_subfolder: file.bios_subfolder,
        own_system_folder: file.own_system_folder,
        in_place_files,
    })
}

/// The patterns of one list of the `in_place_files` table.
fn parse_patterns(
    source: &Source<'_>,
    patterns: &[String],
) -> Result<Vec<InPlacePattern>, CatalogError> {
    patterns
        .iter()
        .map(|p| {
            InPlacePattern::parse(p)
                .map_err(|e| bad_name(source, &e.pattern, "in place file pattern"))
        })
        .collect()
}

/// The `bios_names` table: each key a region (`ntsc-j`, `ntsc-u`, `pal`),
/// each value a safe file name, each name once.
fn parse_bios_names(
    source: &Source<'_>,
    table: BTreeMap<String, String>,
) -> Result<Vec<(Region, String)>, CatalogError> {
    let mut names: Vec<(Region, String)> = Vec::with_capacity(table.len());
    for (region, name) in table {
        let region = Region::of_token(&region)
            .ok_or_else(|| bad_name(source, &region, "region (ntsc-j, ntsc-u or pal)"))?;
        if !bios_name_ok(&name) {
            return Err(bad_name(source, &name, "BIOS file name"));
        }
        if names.iter().any(|(_, n)| n.eq_ignore_ascii_case(&name)) {
            return Err(bad_name(source, &name, "BIOS file name (listed twice)"));
        }
        names.push((region, name));
    }
    const ORDER: [Region; 3] = [Region::NtscJ, Region::NtscU, Region::Pal];
    names.sort_by_key(|(region, _)| ORDER.iter().position(|r| r == region));
    Ok(names)
}

/// The `machines` key: absent for every class, else a list of one to four
/// class names, each once, kept in the order of [`MACHINE_CLASSES`].
fn parse_machine_list(
    source: &Source<'_>,
    names: Option<Vec<String>>,
) -> Result<Vec<MachineClass>, CatalogError> {
    let Some(names) = names else {
        return Ok(MACHINE_CLASSES.to_vec());
    };
    if names.is_empty() {
        return Err(empty(source, "machines"));
    }
    let mut classes = Vec::with_capacity(names.len());
    for name in &names {
        let class = MachineClass::from_name(name)
            .ok_or_else(|| bad_name(source, name, "machine class (pc, pi3, pi4 or pi5)"))?;
        if classes.contains(&class) {
            return Err(bad_name(source, name, "machine class (listed twice)"));
        }
        classes.push(class);
    }
    classes.sort();
    Ok(classes)
}

fn parse_pad_device(source: &Source<'_>, table: PadDeviceFile) -> Result<PadDevice, CatalogError> {
    if table.id == 0 || table.id == JOYPAD_DEVICE {
        return Err(bad_name(
            source,
            &table.id.to_string(),
            "pad device id (not 0, not the joypad 1)",
        ));
    }
    check_not_empty(source, "pad_device.name", &table.name)?;
    let printable = table.name.chars().all(|c| c.is_ascii_graphic() || c == ' ');
    if !printable || table.name.chars().count() > PAD_NAME_MAX_CHARS {
        return Err(bad_name(
            source,
            &table.name,
            "pad device name (ASCII, at most 16 characters)",
        ));
    }
    Ok(PadDevice {
        id: table.id,
        name: table.name,
    })
}

fn parse_internal_resolution(
    source: &Source<'_>,
    table: InternalResolutionFile,
) -> Result<InternalResolution, CatalogError> {
    check_option_key(source, &table.option)?;
    if table.native_lines == 0 || table.native_lines > NATIVE_LINES_MAX {
        return Err(bad_name(
            source,
            &table.native_lines.to_string(),
            "number of native lines (1 to 1024)",
        ));
    }
    let mut values = Vec::with_capacity(table.values.len());
    for (k, value) in table.values {
        let scale = k
            .parse::<u8>()
            .ok()
            .filter(|k| (1..=INTERNAL_SCALE_MAX).contains(k))
            .ok_or_else(|| bad_name(source, &k, "internal resolution (1 to 16)"))?;
        check_option_value(source, &value)?;
        values.push((scale, value));
    }
    values.sort_by_key(|(k, _)| *k);
    if values.first().is_none_or(|(k, _)| *k != 1) {
        return Err(CatalogError::Empty {
            source_name: source.name.to_owned(),
            field: "internal_resolution.values.1",
        });
    }
    let mut machine_max = Vec::with_capacity(table.machine_max.len());
    for (name, k) in table.machine_max {
        let class = MachineClass::from_name(&name).ok_or_else(|| {
            bad_name(
                source,
                &name,
                "internal resolution machine class (pc, pi3, pi4 or pi5)",
            )
        })?;
        let k = u8::try_from(k)
            .ok()
            .filter(|k| (1..=INTERNAL_SCALE_MAX).contains(k))
            .ok_or_else(|| {
                bad_name(
                    source,
                    &k.to_string(),
                    "internal resolution machine limit (1 to 16)",
                )
            })?;
        machine_max.push((class, k));
    }
    machine_max.sort_by_key(|(class, _)| *class);
    let apply = match table.apply.as_deref() {
        None | Some("live") => Apply::Live,
        Some("restart") => Apply::Restart,
        Some(other) => {
            return Err(bad_name(
                source,
                other,
                "internal resolution apply (live or restart)",
            ));
        }
    };
    Ok(InternalResolution {
        option: table.option,
        native_lines: table.native_lines,
        values,
        machine_max,
        apply,
    })
}

/// A core option value: not empty, and no `|`, `;` or NUL, which libretro
/// uses to join values.
fn check_option_value(source: &Source<'_>, value: &str) -> Result<(), CatalogError> {
    if value.is_empty() || value.contains(['|', ';', '\0']) {
        return Err(bad_name(source, value, "core option value"));
    }
    Ok(())
}

fn parse_toml<T: serde::de::DeserializeOwned>(source: &Source<'_>) -> Result<T, CatalogError> {
    toml::from_str(source.text).map_err(|e| CatalogError::Parse {
        source_name: source.name.to_owned(),
        message: e.to_string(),
    })
}

fn check_format(source: &Source<'_>, found: u32) -> Result<(), CatalogError> {
    if found == DEFINITION_FORMAT {
        Ok(())
    } else {
        Err(CatalogError::Format {
            source_name: source.name.to_owned(),
            found,
            expected: DEFINITION_FORMAT,
        })
    }
}

fn check_id(source: &Source<'_>, id: &str) -> Result<(), CatalogError> {
    check_token(source, id, "id")?;
    if id == source.name {
        Ok(())
    } else {
        Err(CatalogError::NameMismatch {
            source_name: source.name.to_owned(),
            id: id.to_owned(),
        })
    }
}

/// A folder name or id: lower-case ASCII letters, digits, `-` and `_`,
/// starting with a letter or digit. This keeps ids safe in paths and in
/// the cache, and keeps folder names apart from hidden folders.
fn check_token(source: &Source<'_>, value: &str, what: &'static str) -> Result<(), CatalogError> {
    let mut bytes = value.bytes();
    let first_ok = bytes
        .next()
        .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    let rest_ok =
        bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_');
    if first_ok && rest_ok {
        Ok(())
    } else {
        Err(bad_name(source, value, what))
    }
}

/// A core option key: ASCII letters, digits, `_` and `-`, as libretro
/// cores name them (FinalBurn Neo uses `-`). libretro joins a key and its
/// value with `=` and `;`, so neither may appear.
fn check_option_key(source: &Source<'_>, key: &str) -> Result<(), CatalogError> {
    let ok = !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if ok {
        Ok(())
    } else {
        Err(bad_name(source, key, "core option key"))
    }
}

fn check_not_empty(
    source: &Source<'_>,
    field: &'static str,
    value: &str,
) -> Result<(), CatalogError> {
    if value.trim().is_empty() {
        Err(empty(source, field))
    } else {
        Ok(())
    }
}

fn empty(source: &Source<'_>, field: &'static str) -> CatalogError {
    CatalogError::Empty {
        source_name: source.name.to_owned(),
        field,
    }
}

fn bad_name(source: &Source<'_>, value: &str, what: &'static str) -> CatalogError {
    CatalogError::BadName {
        source_name: source.name.to_owned(),
        value: value.to_owned(),
        what,
    }
}

fn check_folders(systems: &[SystemDef]) -> Result<(), CatalogError> {
    let mut seen: Vec<&str> = Vec::new();
    for folder in systems.iter().flat_map(SystemDef::folder_names) {
        if seen.iter().any(|s| s.eq_ignore_ascii_case(folder)) {
            return Err(CatalogError::DuplicateFolder {
                folder: folder.to_owned(),
            });
        }
        seen.push(folder);
    }
    Ok(())
}

fn check_cores(systems: &[SystemDef], cores: &[CoreDef]) -> Result<(), CatalogError> {
    for (i, core) in cores.iter().enumerate() {
        if cores[..i].iter().any(|c| c.id == core.id) {
            return Err(CatalogError::DuplicateCore {
                id: core.id.clone(),
            });
        }
        if let Some(system) = core
            .systems
            .iter()
            .find(|s| !systems.iter().any(|d| &d.folder == *s))
        {
            return Err(CatalogError::UnknownSystem {
                core: core.id.clone(),
                system: system.clone(),
            });
        }
    }
    for system in systems {
        let count = cores
            .iter()
            .filter(|c| c.systems.contains(&system.folder))
            .count();
        if count == 0 {
            return Err(CatalogError::CoreCount {
                system: system.folder.clone(),
                cores: 0,
            });
        }
        for machine in MACHINE_CLASSES {
            let count = cores
                .iter()
                .filter(|c| c.systems.contains(&system.folder) && c.machines.contains(&machine))
                .count();
            if count > 1 {
                return Err(CatalogError::MachineCoreCount {
                    system: system.folder.clone(),
                    machine: machine.name(),
                    cores: count,
                });
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
