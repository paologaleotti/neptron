//! The layouts that NEPTRON has for the games of each system, and the one
//! that a controller gets: plain data that the app reads from its file,
//! and the pure rules over it.

use crate::control_table::ControlTable;
use crate::kind::{ControllerKind, KINDS};

/// The stored id of "no layout": every controller keeps its own letters.
pub const NO_LAYOUT: &str = "none";

/// The stored value of "no choice": each controller gets the default of
/// its kind.
pub const AUTO_LAYOUT: &str = "auto";

/// One layout of a system: what the letters of a controller become for its
/// games.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameLayout {
    /// The id, which the settings keep.
    pub id: String,
    /// The name on screen.
    pub name: String,
    /// The name for a narrow column, or `None` to cut the name.
    pub short: Option<String>,
    /// A fact of the layout waits for a check on the core: it is a choice
    /// and never a default.
    pub needs_check: bool,
    /// The table of each kind, in the order of [`KINDS`]. `None`: the
    /// layout is not offered for the kind.
    pub tables: [Option<ControlTable>; KINDS.len()],
}

/// The layouts of the games of one system with one core, in the order of
/// the list on screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemLayouts {
    /// The system.
    pub system: String,
    /// The core whose letters the tables name.
    pub core: String,
    /// The layouts.
    pub layouts: Vec<GameLayout>,
}

/// A layout that a controller gets, with its table for the kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Offered<'a> {
    /// The layout.
    pub layout: &'a GameLayout,
    /// Its table for the kind.
    pub table: ControlTable,
}

impl GameLayout {
    /// The table for `kind`, or `None` when the layout is not offered for
    /// it.
    pub fn table(&self, kind: ControllerKind) -> Option<ControlTable> {
        let place = KINDS.iter().position(|k| *k == kind)?;
        self.tables.get(place).copied().flatten()
    }
}

impl SystemLayouts {
    /// The layouts for a controller of `kind`, in order.
    pub fn offered(&self, kind: ControllerKind) -> impl Iterator<Item = Offered<'_>> {
        self.layouts
            .iter()
            .filter_map(move |layout| layout.table(kind).map(|table| Offered { layout, table }))
    }

    /// The default for `kind`: the first layout for it that waits for no
    /// check. `None`: a controller of the kind keeps its letters.
    pub fn default_for(&self, kind: ControllerKind) -> Option<Offered<'_>> {
        self.offered(kind).find(|o| !o.layout.needs_check)
    }

    /// The layout that a controller of `kind` gets with the stored id
    /// `chosen`: none for [`NO_LAYOUT`], the layout of the id when it has a
    /// table for the kind, else the default of the kind. So a layout that
    /// the player chose for his stick does not take the default of the pad
    /// of another player away.
    pub fn resolve(&self, kind: ControllerKind, chosen: &str) -> Option<Offered<'_>> {
        if chosen == NO_LAYOUT {
            return None;
        }
        self.offered(kind)
            .find(|o| o.layout.id == chosen)
            .or_else(|| self.default_for(kind))
    }
}

#[cfg(test)]
mod tests {
    use neptron_types::Control::{L, R, X, Y};

    use super::*;

    fn layout(id: &str, needs_check: bool, kinds: &[ControllerKind]) -> GameLayout {
        let table = ControlTable::one_to_one(&[(L, R), (R, L)]).unwrap();
        GameLayout {
            id: id.to_owned(),
            name: id.to_owned(),
            short: None,
            needs_check,
            tables: KINDS.map(|kind| kinds.contains(&kind).then_some(table)),
        }
    }

    fn system() -> SystemLayouts {
        use ControllerKind::{Pad6, Stick6, Stick8};
        let mut rows = layout("rows", false, &[Stick6, Pad6]);
        rows.tables[1] = Some(ControlTable::one_to_one(&[(X, Y), (Y, X)]).unwrap());
        SystemLayouts {
            system: "neogeo".to_owned(),
            core: "fbneo".to_owned(),
            layouts: vec![
                layout("panel", true, &[Stick8, Stick6]),
                layout("row", false, &[Stick8]),
                rows,
                layout("box", false, &[Stick8, Stick6]),
            ],
        }
    }

    fn id(offered: Option<Offered<'_>>) -> &str {
        offered.map_or(NO_LAYOUT, |o| o.layout.id.as_str())
    }

    #[test]
    fn the_default_of_a_kind_is_its_first_layout_that_waits_for_no_check() {
        let system = system();
        assert_eq!(id(system.default_for(ControllerKind::Stick8)), "row");
        assert_eq!(id(system.default_for(ControllerKind::Stick6)), "rows");
        for kind in [ControllerKind::Gamepad, ControllerKind::Other] {
            assert_eq!(id(system.default_for(kind)), NO_LAYOUT, "{kind:?}");
        }
        let only_checked = SystemLayouts {
            layouts: vec![layout("panel", true, &[ControllerKind::Stick8])],
            ..system
        };
        assert_eq!(
            id(only_checked.default_for(ControllerKind::Stick8)),
            NO_LAYOUT
        );
        assert_eq!(
            id(only_checked.resolve(ControllerKind::Stick8, "panel")),
            "panel",
            "the player can choose it"
        );
    }

    #[test]
    fn a_layout_is_offered_only_for_a_kind_with_a_table() {
        let system = system();
        let ids =
            |kind| -> Vec<&str> { system.offered(kind).map(|o| o.layout.id.as_str()).collect() };
        assert_eq!(ids(ControllerKind::Stick8), ["panel", "row", "box"]);
        assert_eq!(ids(ControllerKind::Pad6), ["rows"]);
        assert!(ids(ControllerKind::Gamepad).is_empty());
    }

    #[test]
    fn a_choice_with_no_table_for_the_kind_gives_the_default_of_the_kind() {
        let system = system();
        let got = |kind, chosen| id(system.resolve(kind, chosen)).to_owned();
        assert_eq!(got(ControllerKind::Stick8, "box"), "box");
        assert_eq!(got(ControllerKind::Pad6, "box"), "rows");
        assert_eq!(got(ControllerKind::Gamepad, "box"), NO_LAYOUT);
        assert_eq!(got(ControllerKind::Stick8, "gone"), "row");
        assert_eq!(got(ControllerKind::Stick8, AUTO_LAYOUT), "row");
        for kind in KINDS {
            assert_eq!(got(kind, NO_LAYOUT), NO_LAYOUT, "{kind:?}");
        }
    }

    #[test]
    fn each_kind_has_its_own_table_of_a_layout() {
        let system = system();
        let table = |kind| system.resolve(kind, "rows").unwrap().table;
        assert_eq!(table(ControllerKind::Pad6).source(X), Some(Y));
        assert_eq!(table(ControllerKind::Stick6).source(L), Some(R));
    }
}
