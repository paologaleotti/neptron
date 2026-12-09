//! `cargo xtask naomi-index`: the arcade index of the Naomi and Atomiswave
//! sets of Flycast, made from `core/hw/naomi/naomi_roms.cpp` of the core
//! source at image build time.
//!
//! The table is C++ source under the GPL with MAME data under the LGPL, so
//! the repository holds no excerpt of it: the index is made in the image
//! build from the source of the package, and the tests use invented sets.
//! The index is written with the encoder that the frontend reads with.

use std::fs;
use std::path::{Path, PathBuf};

use neptron_library::arcade::{
    self, ArcadeIndex, DiskRecord, IndexError, IndexSource, Orientation, RomRecord, SetRecord,
};

/// The core whose table the command reads.
pub const CORE: &str = "flycast";

/// The file name of the table in the core source.
pub const TABLE_NAME: &str = "naomi_roms.cpp";

/// The licence line of the index. The image keeps the licence texts of each
/// package under `/usr/share/licenses`.
pub const LICENCE: &str = "GPL-2.0-or-later (naomi_roms.cpp of Flycast), MAME data under LGPL-2.1-or-later, see the libretro-flycast folder of /usr/share/licenses";

/// The board of a set with no BIOS in the table: the core takes the Naomi
/// BIOS for it.
const DEFAULT_BOARD: &str = "naomi";

/// The macros that the libretro build of the core defines, as far as the
/// table reads them: `core/build.h` defines `NAOMI_MULTIBOARD` only when
/// `LIBRETRO` is not defined, so the sets of the linked cabinets are not
/// in the core.
const DEFINED: [&str; 1] = ["LIBRETRO"];

const USAGE: &str =
    "usage: cargo xtask naomi-index --commit <40-hex commit> <naomi_roms.cpp> <out>";

/// An error of `naomi-index`.
#[derive(Debug, thiserror::Error)]
pub enum NaomiError {
    /// The arguments do not follow the usage.
    #[error("{0}\n{USAGE}")]
    Usage(String),
    /// A file could not be read or written.
    #[error("{path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// The error from the file system.
        source: std::io::Error,
    },
    /// A preprocessor line that the command does not read: a condition
    /// other than `#ifdef`, `#ifndef`, `#else` and `#endif` of one name,
    /// or an unbalanced one.
    #[error("line {line}: cannot read `{text}`")]
    Directive {
        /// The line, from 1.
        line: usize,
        /// The line as written.
        text: String,
    },
    /// The source does not have the shape of the table.
    #[error("the table has no {0}")]
    Shape(&'static str),
    /// An entry has a value that the index cannot take.
    #[error("entry {entry} of `{table}`: bad {field}: `{value}`")]
    Value {
        /// `Games` or `BIOS`.
        table: &'static str,
        /// The number of the entry, from 0.
        entry: usize,
        /// The field.
        field: &'static str,
        /// The value found.
        value: String,
    },
    /// The index cannot hold the table.
    #[error(transparent)]
    Index(#[from] IndexError),
}

/// Runs `naomi-index` with its arguments.
pub fn run(args: &[&str]) -> Result<(), NaomiError> {
    let (commit, table, out) = parse_args(args)?;
    let text = fs::read_to_string(&table).map_err(|source| NaomiError::Io {
        path: table.clone(),
        source,
    })?;
    let index = index_of_table(&text, &commit)?;
    let encoded = arcade::encode(&index)?;
    write(&out, &encoded)?;
    let vertical = index.sets().iter().filter(|s| s.flags.vertical).count();
    eprintln!(
        "xtask: wrote {} ({} sets, {} BIOS, {vertical} vertical, {} bytes)",
        out.display(),
        index.sets().len(),
        index.bios_count(),
        encoded.len()
    );
    Ok(())
}

/// The index of the text of `naomi_roms.cpp` at `commit`.
pub fn index_of_table(text: &str, commit: &str) -> Result<ArcadeIndex, NaomiError> {
    let tokens = tokens(&compiled_lines(text)?);
    let bios = table(&tokens, "BIOS").ok_or(NaomiError::Shape("`BIOS[] = { ... }`"))?;
    let games = table(&tokens, "Games").ok_or(NaomiError::Shape("`Games[] = { ... }`"))?;
    let mut sets = Vec::new();
    let bios = entries(bios);
    for (entry, node) in bios.iter().enumerate() {
        if let Some(set) = bios_set(entry, node, entry + 1 == bios.len())? {
            sets.push(set);
        }
    }
    let bios_sets = sets.len();
    let games = entries(games);
    for (entry, node) in games.iter().enumerate() {
        // The core takes the first entry of a name (`naomi_cart.cpp`,
        // `FindGame`), so a later entry of the same name never runs.
        if let Some(set) = game_set(entry, node, entry + 1 == games.len())?
            && !sets.iter().any(|s: &SetRecord| s.name == set.name)
        {
            sets.push(set);
        }
    }
    if sets.len() == bios_sets {
        return Err(NaomiError::Shape("game entry"));
    }
    let source = IndexSource {
        core: CORE.to_owned(),
        commit: commit.to_owned(),
        dat_name: TABLE_NAME.to_owned(),
        dat_version: commit.get(..12).unwrap_or(commit).to_owned(),
        licence: LICENCE.to_owned(),
    };
    Ok(ArcadeIndex::from_sets(source, sets)?)
}

fn parse_args(args: &[&str]) -> Result<(String, PathBuf, PathBuf), NaomiError> {
    let mut commit = None;
    let mut paths = Vec::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match *arg {
            "--commit" => {
                let value = rest
                    .next()
                    .ok_or_else(|| NaomiError::Usage("--commit needs a value".to_owned()))?;
                commit = Some(*value);
            }
            other if other.starts_with("--") => {
                return Err(NaomiError::Usage(format!("unknown option {other}")));
            }
            path => paths.push(PathBuf::from(path)),
        }
    }
    let commit = commit.ok_or_else(|| NaomiError::Usage("--commit is missing".to_owned()))?;
    if commit.len() != 40 || !commit.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(NaomiError::Usage(format!(
            "the commit `{commit}` is not 40 hex digits"
        )));
    }
    let [table, out]: [PathBuf; 2] = paths
        .try_into()
        .map_err(|_| NaomiError::Usage("give the table and the output path".to_owned()))?;
    Ok((commit.to_ascii_lowercase(), table, out))
}

fn write(path: &Path, text: &str) -> Result<(), NaomiError> {
    let io = |source| NaomiError::Io {
        path: path.to_owned(),
        source,
    };
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(io)?;
    }
    fs::write(path, text).map_err(io)
}

/// The text with each line that the libretro build of the core does not
/// compile made empty, and each preprocessor line made empty, so the line
/// numbers stay.
fn compiled_lines(text: &str) -> Result<String, NaomiError> {
    let mut open: Vec<bool> = Vec::new();
    let mut out = String::with_capacity(text.len());
    for (number, line) in text.lines().enumerate() {
        let bad = || NaomiError::Directive {
            line: number + 1,
            text: line.trim().to_owned(),
        };
        let trimmed = line.trim_start();
        if let Some(directive) = trimmed.strip_prefix('#') {
            let words: Vec<&str> = directive.split_whitespace().collect();
            match words.as_slice() {
                ["include", ..] => {}
                ["ifdef", name] => open.push(DEFINED.contains(name)),
                ["ifndef", name] => open.push(!DEFINED.contains(name)),
                ["else"] => {
                    let last = open.last_mut().ok_or_else(bad)?;
                    *last = !*last;
                }
                ["endif"] => {
                    open.pop().ok_or_else(bad)?;
                }
                _ => return Err(bad()),
            }
            out.push('\n');
            continue;
        }
        if open.iter().all(|kept| *kept) {
            out.push_str(line);
        }
        out.push('\n');
    }
    if open.is_empty() {
        Ok(out)
    } else {
        Err(NaomiError::Directive {
            line: text.lines().count(),
            text: "an #ifdef with no #endif".to_owned(),
        })
    }
}

/// One token of the C++ source, with the comments left out.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    /// A string literal, with its escapes read.
    Str(String),
    /// A name, a keyword or a number, as written.
    Word(String),
    /// Any other character: braces, commas, brackets, `=`, `&`.
    Punct(char),
}

/// A value of a brace list: a nested list, or the tokens of one item.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Node {
    List(Vec<Node>),
    Item(Vec<Token>),
}

fn tokens(text: &str) -> Vec<Token> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        let next = chars.get(i + 1).copied();
        if c.is_whitespace() {
            i += 1;
        } else if c == '/' && next == Some('/') {
            while chars.get(i).is_some_and(|&c| c != '\n') {
                i += 1;
            }
        } else if c == '/' && next == Some('*') {
            i += 2;
            while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                i += 1;
            }
            i += 2;
        } else if c == '"' || c == '\'' {
            let mut value = String::new();
            i += 1;
            while let Some(&c2) = chars.get(i) {
                i += 1;
                match c2 {
                    '\\' => {
                        if let Some(&escaped) = chars.get(i) {
                            value.push(escaped);
                            i += 1;
                        }
                    }
                    _ if c2 == c => break,
                    _ => value.push(c2),
                }
            }
            if c == '"' {
                out.push(Token::Str(value));
            }
        } else if c.is_ascii_alphanumeric() || c == '_' {
            let start = i;
            while chars
                .get(i)
                .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_')
            {
                i += 1;
            }
            out.push(Token::Word(chars[start..i].iter().collect()));
        } else {
            out.push(Token::Punct(c));
            i += 1;
        }
    }
    out
}

/// The brace list after `<name> [ ] =`.
fn table(tokens: &[Token], name: &str) -> Option<Node> {
    let start = tokens.windows(5).position(|w| {
        w[0] == Token::Word(name.to_owned())
            && w[1] == Token::Punct('[')
            && w[2] == Token::Punct(']')
            && w[3] == Token::Punct('=')
            && w[4] == Token::Punct('{')
    })?;
    let mut at = start + 5;
    list(tokens, &mut at)
}

/// The list whose `{` is just before `at`; `at` ends after its `}`.
fn list(tokens: &[Token], at: &mut usize) -> Option<Node> {
    let mut items = Vec::new();
    let mut current: Vec<Token> = Vec::new();
    let mut nested: Option<Node> = None;
    loop {
        let token = tokens.get(*at)?.clone();
        *at += 1;
        match token {
            Token::Punct('{') => nested = Some(list(tokens, at)?),
            Token::Punct(',') | Token::Punct('}') => {
                if let Some(node) = nested.take() {
                    items.push(node);
                } else if !current.is_empty() {
                    items.push(Node::Item(std::mem::take(&mut current)));
                }
                current.clear();
                if token == Token::Punct('}') {
                    return Some(Node::List(items));
                }
            }
            other => current.push(other),
        }
    }
}

fn entries(table: Node) -> Vec<Node> {
    match table {
        Node::List(items) => items,
        Node::Item(_) => Vec::new(),
    }
}

impl Node {
    fn items(&self) -> &[Node] {
        match self {
            Self::List(items) => items,
            Self::Item(_) => &[],
        }
    }

    /// The string of a one-token item; `None` for `nullptr` and for any
    /// other form.
    fn text(&self) -> Option<&str> {
        match self {
            Self::Item(tokens) => match tokens.as_slice() {
                [Token::Str(s)] => Some(s),
                _ => None,
            },
            Self::List(_) => None,
        }
    }

    fn word(&self) -> Option<&str> {
        match self {
            Self::Item(tokens) => match tokens.as_slice() {
                [Token::Word(w)] => Some(w),
                _ => None,
            },
            Self::List(_) => None,
        }
    }

    fn is_null(&self) -> bool {
        self.word() == Some("nullptr")
    }

    fn number(&self) -> Option<u64> {
        let word = self.word()?;
        match word.strip_prefix("0x").or_else(|| word.strip_prefix("0X")) {
            Some(hex) => u64::from_str_radix(hex, 16).ok(),
            None => word.parse().ok(),
        }
    }
}

struct Entry<'a> {
    table: &'static str,
    entry: usize,
    items: &'a [Node],
}

impl<'a> Entry<'a> {
    /// The entry `entry` of `table`, which must be a brace list.
    fn of(table: &'static str, entry: usize, node: &'a Node) -> Result<Self, NaomiError> {
        match node {
            Node::List(items) => Ok(Self {
                table,
                entry,
                items,
            }),
            Node::Item(_) => Err(NaomiError::Value {
                table,
                entry,
                field: "entry",
                value: format!("{node:?}"),
            }),
        }
    }

    /// An entry with no name. The core stops at the first one
    /// (`naomi_cart.cpp`), so only the last entry may have none: one in
    /// the middle would hide the entries after it.
    fn nameless(&self, last: bool) -> Result<Option<SetRecord>, NaomiError> {
        if last {
            Ok(None)
        } else {
            Err(self.bad("name", self.items.first()))
        }
    }

    fn bad(&self, field: &'static str, node: Option<&Node>) -> NaomiError {
        NaomiError::Value {
            table: self.table,
            entry: self.entry,
            field,
            value: format!("{node:?}"),
        }
    }

    /// The string at `at`, or `None` for `nullptr` or a missing item.
    fn optional_text(&self, at: usize, field: &'static str) -> Result<Option<String>, NaomiError> {
        match self.items.get(at) {
            None => Ok(None),
            Some(node) if node.is_null() => Ok(None),
            Some(node) => node
                .text()
                .map(|s| Some(s.to_owned()))
                .ok_or_else(|| self.bad(field, Some(node))),
        }
    }

    fn text(&self, at: usize, field: &'static str) -> Result<String, NaomiError> {
        self.optional_text(at, field)?
            .ok_or_else(|| self.bad(field, self.items.get(at)))
    }

    fn set_name(&self, at: usize) -> Result<Option<String>, NaomiError> {
        Ok(self
            .optional_text(at, "name")?
            .map(|name| name.to_ascii_lowercase()))
    }
}

/// A `BIOS_t` entry: the name and its ROMs with region, file, offset,
/// length and CRC.
fn bios_set(entry: usize, node: &Node, last: bool) -> Result<Option<SetRecord>, NaomiError> {
    let at = Entry::of("BIOS", entry, node)?;
    let Some(name) = at.set_name(0)? else {
        return at.nameless(last);
    };
    let mut set = SetRecord::new(name.clone(), name.clone());
    set.flags.bios = true;
    set.board = name;
    let blobs = at.items.get(1).map(Node::items).unwrap_or_default();
    for blob in blobs {
        let items = blob.items();
        let rom = rom_of(&at, items.get(1), items.get(2), items.get(3), items.get(4))?;
        push_rom(&mut set, rom);
    }
    Ok(Some(set))
}

/// A `Game` entry: name, parent, description, size, key, BIOS, cart type,
/// rotation, ROMs, and the GD-ROM name.
fn game_set(entry: usize, node: &Node, last: bool) -> Result<Option<SetRecord>, NaomiError> {
    let at = Entry::of("Games", entry, node)?;
    let Some(name) = at.set_name(0)? else {
        return at.nameless(last);
    };
    let parent = at
        .optional_text(1, "parent")?
        .map(|p| p.to_ascii_lowercase());
    let description = at.text(2, "description")?;
    let bios = at.optional_text(5, "bios")?.map(|b| b.to_ascii_lowercase());
    let (title, details) = arcade::split_description(&description);
    let mut set = SetRecord::new(name, title.to_owned());
    set.details = details.to_owned();
    set.romof = parent.clone().or_else(|| bios.clone());
    set.parent = parent;
    set.board = bios.unwrap_or_else(|| DEFAULT_BOARD.to_owned());
    match at.items.get(7).and_then(Node::word) {
        Some("ROT0") => {}
        Some("ROT270") => {
            set.orientation = Orientation::Vertical;
            set.flags.vertical = true;
        }
        _ => return Err(at.bad("rotation", at.items.get(7))),
    }
    let blobs = at.items.get(8).map(Node::items).unwrap_or_default();
    for blob in blobs {
        let items = blob.items();
        if items.get(4).and_then(Node::word) == Some("Copy") {
            continue;
        }
        let rom = rom_of(&at, items.first(), items.get(1), items.get(2), items.get(3))?;
        push_rom(&mut set, rom);
    }
    if let Some(gdrom) = at.optional_text(9, "GD-ROM name")? {
        set.disks.push(DiskRecord {
            name: gdrom,
            sha1: None,
        });
    }
    Ok(Some(set))
}

/// A ROM of a blob: the file name, the offset (not kept), the length and
/// the CRC. A CRC of 0 or none is a ROM with no dump.
fn rom_of(
    at: &Entry<'_>,
    name: Option<&Node>,
    _offset: Option<&Node>,
    length: Option<&Node>,
    crc: Option<&Node>,
) -> Result<RomRecord, NaomiError> {
    let file = name
        .and_then(Node::text)
        .ok_or_else(|| at.bad("ROM file name", name))?;
    let size = length
        .and_then(Node::number)
        .ok_or_else(|| at.bad("ROM length", length))?;
    let crc = match crc {
        None => None,
        Some(node) => {
            let value = node.number().ok_or_else(|| at.bad("ROM CRC", Some(node)))?;
            let value = u32::try_from(value).map_err(|_| at.bad("ROM CRC", Some(node)))?;
            (value != 0).then_some(value)
        }
    };
    Ok(RomRecord {
        name: file.to_owned(),
        size,
        crc,
        merge: None,
    })
}

/// Adds a ROM once: the table loads one file at two offsets for some sets.
fn push_rom(set: &mut SetRecord, rom: RomRecord) {
    if !set.roms.iter().any(|r| r.name == rom.name) {
        set.roms.push(rom);
    }
}

#[cfg(test)]
mod tests;
