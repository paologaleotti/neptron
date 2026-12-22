//! The page of a controller in the shell: its rows and its head from the
//! input source, the live drawing of the head, and the kind of a pad.

use neptron_backend::{AudioSink, Clock, Display, InputSource};
use neptron_input::{
    ControllerKind, JoystickCounts, KindSource, MAX_PORTS, PadFacts, PadInfo, PadKey, PadLayout,
    PadMap, PadRoster, PadTest as Model, PlayerMap, Roster, Watch, kind_of,
};
use neptron_ui::screens::PAGE_SCREEN;
use neptron_ui::snapshot::{PageId, SettingsPage};

use super::{Shell, Stage};
use crate::pad_page::{PageOf, pad_page_head, pad_page_rows, port_of_page};
use crate::pad_test_view::live_drawing;
use crate::pages;

/// The pad of the head of the page in the snapshot.
#[derive(Debug)]
pub(super) struct HeadPad {
    key: PadKey,
    kind: ControllerKind,
    /// The map that the page shows.
    map: PadMap,
    /// The live inputs, while the page is on screen and its pad is
    /// watched.
    live: Option<Box<Model>>,
}

impl<D: Display, S: AudioSink, I: InputSource + PadRoster, C: Clock + Clone> Shell<D, S, I, C> {
    /// The page of the controller on `port`. Its head goes in the
    /// snapshot.
    pub(super) fn pad_page(&mut self, page: PageId, port: u8) -> SettingsPage {
        let roster = self.roster();
        let entry = roster.get(port).filter(|e| e.present);
        let pad = entry.map(|entry| {
            let key = entry.pad.key();
            PageOf {
                entry,
                map: self.pad_map_of(key).unwrap_or_default(),
                kind: self.kind_of_pad(&entry.pad).0,
                facts: self.pad_facts_of(key).unwrap_or_default(),
            }
        });
        let label = pages::port_label(port);
        let writable = self.pad_maps.locked().is_none();
        let rows = pad_page_rows(page, &label, pad.as_ref(), (self.in_game(), writable));
        self.snap.pad_page = pad.as_ref().map(|pad| pad_page_head(page, pad));
        // The same pad stays watched over a new load of its page.
        let live = self.head_pad.take().and_then(|head| {
            let same = pad.as_ref().is_some_and(|p| p.entry.pad.key() == head.key);
            head.live.filter(|_| same)
        });
        if live.is_none() {
            self.stop_head_watch();
        }
        self.head_pad = pad.map(|pad| HeadPad {
            key: pad.entry.pad.key(),
            kind: pad.kind,
            map: pad.map,
            live,
        });
        rows
    }

    /// Lights the drawing of the page of a controller while the page is on
    /// screen. The source watches one pad: a mapping and a test take the
    /// watch. A frame allocates only when the page opens.
    pub(super) fn poll_pad_page(&mut self, now_ns: u64) {
        let page = self.snap.settings.page.and_then(port_of_page).is_some();
        let on_screen = page && self.ui.tree.screen() == PAGE_SCREEN;
        // The source takes a new map at its next poll, after the page was
        // made.
        let shown = self.head_pad.as_ref().filter(|_| page);
        if shown.is_some_and(|head| self.pad_map_of(head.key).is_some_and(|map| map != head.map)) {
            self.reload_page();
        }
        let taken = self.watch_is_taken();
        let Some(head) = &mut self.head_pad else {
            return;
        };
        if taken {
            head.live = None;
            return;
        }
        if !on_screen {
            if head.live.take().is_some() {
                self.stop_head_watch();
            }
            return;
        }
        let Some(model) = &mut head.live else {
            head.live = Some(Box::new(Model::new(now_ns)));
            let key = head.key;
            self.watch_pad(Some(key));
            return;
        };
        let watched = match &self.stage {
            Stage::List(list) => list.input.watched(),
            Stage::Game(game) => game.session.watched(),
            Stage::Ended => Watch::Gone,
        };
        // A pad that went away changes the roster, which loads the page
        // again.
        if let Watch::Pad(pad) = watched {
            // The page has no end by a rule of the test.
            let _ = model.update(&pad, now_ns);
            if let Some(view) = &mut self.snap.pad_page {
                view.drawing = live_drawing(model, head.kind, now_ns);
            }
        }
    }

    /// Ends the watch of the head, unless something else has it.
    fn stop_head_watch(&mut self) {
        if !self.watch_is_taken() {
            self.watch_pad(None);
        }
    }

    /// True while a mapping, a test or the change of a button of a game
    /// has the one watch of the source.
    fn watch_is_taken(&self) -> bool {
        self.mapping.is_some() || self.pad_test.is_some() || self.button_choice.is_some()
    }

    /// The kind of `pad` and its source.
    pub(super) fn kind_of_pad(&self, pad: &PadInfo) -> (ControllerKind, KindSource) {
        let facts = self.pad_facts_of(pad.key()).unwrap_or_default();
        // A source without the facts gets the kind of a common pad.
        let layout = facts
            .layout
            .unwrap_or(PadLayout::Gamepad(JoystickCounts::default()));
        let chosen = self.pad_maps.kind(pad.identity);
        kind_of(chosen, &self.controllers, facts.usb, layout, &pad.name)
    }

    /// The label of the kind of each present pad whose kind the player or
    /// the list gave, for the rows of the Input panel.
    pub(super) fn known_kinds(
        &self,
        roster: &Roster,
    ) -> [Option<&'static str>; MAX_PORTS as usize] {
        let mut labels = [None; MAX_PORTS as usize];
        for (label, entry) in labels.iter_mut().zip(roster.ports()) {
            let Some(entry) = entry.as_ref().filter(|e| e.present) else {
                continue;
            };
            let (kind, source) = self.kind_of_pad(&entry.pad);
            *label = (source != KindSource::Proposed).then(|| kind.label());
        }
        labels
    }

    /// The stored map of the model of the pad `key`, with only the inputs
    /// that the pad has.
    pub(super) fn fitted_map(&self, key: PadKey) -> Option<PlayerMap> {
        let stored = self.pad_maps.maps().get(key.identity)?;
        let counts = self.pad_facts_of(key)?.layout?.counts();
        Some(stored.fitted(counts).0)
    }

    pub(super) fn pad_facts_of(&self, key: PadKey) -> Option<PadFacts> {
        match &self.stage {
            Stage::List(list) => list.input.pad_facts(key),
            Stage::Game(game) => game.session.input().pad_facts(key),
            Stage::Ended => None,
        }
    }

    pub(super) fn pad_map_of(&self, key: PadKey) -> Option<PadMap> {
        match &self.stage {
            Stage::List(list) => list.input.pad_map(key),
            Stage::Game(game) => game.session.input().pad_map(key),
            Stage::Ended => None,
        }
    }
}
