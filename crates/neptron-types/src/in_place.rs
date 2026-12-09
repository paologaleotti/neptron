//! The pattern of the files that a core writes in place itself: the
//! memory cards of a disc core, the NVRAM of an arcade board, the flash of
//! a console. The catalog reads it and the session matches with it.

use std::fmt;

/// A pattern of the files that a core writes in place, relative to a
/// folder of the core: at most one folder name, then a file name. In the
/// file name, `*` matches any run of characters, `[AB]` one of the listed
/// characters, `[A-D]` one character of the range, and every other
/// character matches itself.
///
/// A value always has the checked form, so it can never name a file
/// outside the folder of the core.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InPlacePattern {
    text: String,
    /// The end of the folder name in `text`, when the pattern has one.
    slash: Option<usize>,
}

/// A text that is not an [`InPlacePattern`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InPlacePatternError {
    /// The text as written.
    pub pattern: String,
}

impl InPlacePattern {
    /// The pattern of `text`.
    ///
    /// # Errors
    ///
    /// [`InPlacePatternError`] when the text is empty or absolute, has more
    /// than one folder name, a folder name with `*`, `[`, `]` or `\`, a `.`
    /// or `..` part, a `\` or a `/` in the file name, or a `[...]` class
    /// that is empty, open or nested.
    pub fn parse(text: &str) -> Result<Self, InPlacePatternError> {
        let slash = text.find('/');
        let (folder, name) = match slash {
            Some(at) => (Some(&text[..at]), &text[at + 1..]),
            None => (None, text),
        };
        if folder.is_none_or(plain_folder) && plain_name(name) {
            Ok(Self {
                text: text.to_owned(),
                slash,
            })
        } else {
            Err(InPlacePatternError {
                pattern: text.to_owned(),
            })
        }
    }

    /// The pattern as written.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// The folder name, when the pattern has one.
    pub fn folder(&self) -> Option<&str> {
        self.slash.map(|at| &self.text[..at])
    }

    /// The file name part.
    pub fn name(&self) -> &str {
        self.slash.map_or(&self.text, |at| &self.text[at + 1..])
    }
}

impl fmt::Display for InPlacePatternError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` is not a valid in place file pattern", self.pattern)
    }
}

impl std::error::Error for InPlacePatternError {}

fn plain_folder(part: &str) -> bool {
    !part.is_empty() && part != "." && part != ".." && !part.contains(['*', '[', ']', '\\'])
}

fn plain_name(name: &str) -> bool {
    let mut open = false;
    let mut class_len = 0;
    for c in name.chars() {
        match (c, open) {
            ('[', false) => {
                open = true;
                class_len = 0;
            }
            (']', true) if class_len > 0 => open = false,
            ('[' | ']' | '/' | '\\', _) => return false,
            _ => class_len += 1,
        }
    }
    !name.is_empty() && name != "." && name != ".." && !open
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pattern_has_one_folder_at_most() {
        let card = InPlacePattern::parse("*.[A-D][12].bin").expect("valid");
        assert_eq!((card.folder(), card.name()), (None, "*.[A-D][12].bin"));
        let nvram = InPlacePattern::parse("reicast/*").expect("valid");
        assert_eq!((nvram.folder(), nvram.name()), (Some("reicast"), "*"));
        assert_eq!(nvram.as_str(), "reicast/*");
        assert!(InPlacePattern::parse("dc/dc_nvmem.bin").is_ok());
        assert!(InPlacePattern::parse("x[-a]").is_ok());
    }

    /// Each of these names a file outside the folder, or a name that the
    /// matcher cannot read. `/x.A1.bin` and `x]` would match a real file
    /// if the check let them through.
    #[test]
    fn a_pattern_that_could_leave_the_folder_is_refused() {
        for bad in [
            "",
            "/abs",
            "/x.A1.bin",
            "a/b/c",
            "../x",
            "./x",
            "a/..",
            "a/.",
            "..",
            "*/x",
            "x[ab",
            "x]",
            "x[]",
            "rei\\cast",
            "[a[b]]",
        ] {
            assert_eq!(
                InPlacePattern::parse(bad),
                Err(InPlacePatternError {
                    pattern: bad.to_owned()
                }),
                "{bad}"
            );
        }
    }
}
