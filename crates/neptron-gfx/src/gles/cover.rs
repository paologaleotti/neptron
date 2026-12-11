//! The parts of the game quad that the opaque UI does not cover, and the
//! parts of the screen that no quad covers.

/// A rectangle of output pixels from the top left, with no zero side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Area {
    pub(super) x: u32,
    pub(super) y: u32,
    pub(super) w: u32,
    pub(super) h: u32,
}

impl Area {
    /// The area of the output pixels `[x, y, w, h]` of a quad, or `None`
    /// for a zero side. The quad holds whole numbers below 2^24, which a
    /// float holds exactly.
    pub(super) fn of(visible: [f32; 4]) -> Option<Self> {
        let [x, y, w, h] = visible.map(|v| v as u32);
        (w > 0 && h > 0).then_some(Self { x, y, w, h })
    }

    /// The output pixels that the quad `[x, y, w, h]` covers whole, or
    /// `None` when it covers none. An edge off a whole pixel rounds
    /// inward: a pixel only part under the quad is not covered.
    pub(super) fn within(visible: [f32; 4]) -> Option<Self> {
        let [x, y, w, h] = visible;
        let start = |v: f32| v.max(0.0).ceil() as u32;
        let end = |v: f32| v.max(0.0).floor() as u32;
        Self::new(start(x), start(y), end(x + w), end(y + h))
    }

    pub(super) fn right(self) -> u32 {
        self.x + self.w
    }

    pub(super) fn bottom(self) -> u32 {
        self.y + self.h
    }

    /// The area from `(x, y)` to `(right, bottom)`, or `None` for a zero
    /// side.
    pub(super) fn new(x: u32, y: u32, right: u32, bottom: u32) -> Option<Self> {
        (right > x && bottom > y).then_some(Self {
            x,
            y,
            w: right - x,
            h: bottom - y,
        })
    }
}

/// The parts of `area` outside `cover`: the rows above and below `cover`,
/// then the columns left and right of it in its rows. They do not overlap,
/// and with `cover` they hold every pixel of `area`.
///
/// The UI canvas is opaque and is drawn after the game, so a game pixel
/// under it never shows. On a TV the canvas covers 640 of 720 columns, so
/// a game drawn only outside it costs the GPU a fraction of a full quad.
pub(super) fn outside(area: Area, cover: Area) -> [Option<Area>; 4] {
    let top = cover.y.clamp(area.y, area.bottom());
    let bottom = cover.bottom().clamp(area.y, area.bottom());
    let left = cover.x.clamp(area.x, area.right());
    let right = cover.right().clamp(area.x, area.right());
    if top >= bottom || left >= right {
        return [Some(area), None, None, None];
    }
    [
        Area::new(area.x, area.y, area.right(), top),
        Area::new(area.x, bottom, area.right(), area.bottom()),
        Area::new(area.x, top, left, bottom),
        Area::new(right, top, area.right(), bottom),
    ]
}

/// Places in the answer of [`uncovered`]. Two rectangles cut a screen into
/// at most 5 bands of rows, with at most 9 runs of columns before a run
/// joins the same run of the band above, so 9 places never drop a part.
/// After the join at most 8 are used: the test of every placement on a
/// 5 by 5 screen, which holds every order of the edges of two rectangles,
/// finds 8 for a cross, and the case of 5 bands uses 7.
pub(super) const UNCOVERED_MAX: usize = 9;

/// The parts of `screen` that no rectangle of `covers` covers, in bands of
/// rows from the top, each band in runs of columns from the left. A run
/// with the columns of a run of the band above joins it. The parts do not
/// overlap, and with the covers they hold every pixel of `screen`.
///
/// The frame clears only these parts: a quad draws every pixel of its
/// area opaque, so a pixel under a quad needs no clear.
pub(super) fn uncovered(screen: Area, covers: [Option<Area>; 2]) -> [Option<Area>; UNCOVERED_MAX] {
    let covers = covers.map(|c| c.and_then(|c| clip(c, screen)));
    let mut edges = [screen.y, screen.bottom(), 0, 0, 0, 0];
    let mut count = 2;
    for c in covers.iter().flatten() {
        edges[count] = c.y;
        edges[count + 1] = c.bottom();
        count += 2;
    }
    let edges = &mut edges[..count];
    edges.sort_unstable();
    let mut out = [None; UNCOVERED_MAX];
    let mut used = 0;
    for pair in edges.windows(2) {
        let (top, bottom) = (pair[0], pair[1]);
        if top == bottom {
            continue;
        }
        for (left, right) in runs(screen, covers, top) {
            let joined = out[..used]
                .iter_mut()
                .flatten()
                .find(|p: &&mut Area| p.bottom() == top && p.x == left && p.right() == right);
            if let Some(part) = joined {
                part.h += bottom - top;
            } else if let Some(place) = out.get_mut(used) {
                *place = Area::new(left, top, right, bottom);
                used += 1;
            }
        }
    }
    out
}

/// `cover` cut to `screen`, or `None` when they do not meet.
fn clip(cover: Area, screen: Area) -> Option<Area> {
    Area::new(
        cover.x.max(screen.x),
        cover.y.max(screen.y),
        cover.right().min(screen.right()),
        cover.bottom().min(screen.bottom()),
    )
}

/// The runs of columns of `screen` that no cover holds in the row `row`,
/// as `(left, right)`, from the left.
fn runs(screen: Area, covers: [Option<Area>; 2], row: u32) -> impl Iterator<Item = (u32, u32)> {
    let mut spans = covers.map(|c| {
        c.filter(|c| (c.y..c.bottom()).contains(&row))
            .map(|c| (c.x, c.right()))
    });
    spans.sort_unstable_by_key(|s| s.map_or(u32::MAX, |s| s.0));
    let mut runs = [None; 3];
    let mut left = screen.x;
    for (i, (start, end)) in spans.into_iter().flatten().enumerate() {
        if start > left {
            runs[i] = Some((left, start));
        }
        left = left.max(end);
    }
    if screen.right() > left {
        runs[2] = Some((left, screen.right()));
    }
    runs.into_iter().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: u32, y: u32, w: u32, h: u32) -> Area {
        Area { x, y, w, h }
    }

    /// Every pixel of `area` is in `cover` or in exactly one part.
    fn assert_partition(a: Area, cover: Area) {
        let parts = outside(a, cover);
        let inside = |r: Area, x: u32, y: u32| {
            (r.x..r.right()).contains(&x) && (r.y..r.bottom()).contains(&y)
        };
        for y in 0..40 {
            for x in 0..40 {
                let in_parts = parts.iter().flatten().filter(|p| inside(**p, x, y)).count();
                let expected = usize::from(inside(a, x, y) && !inside(cover, x, y));
                assert_eq!(
                    in_parts, expected,
                    "({x}, {y}) of {a:?} under {cover:?}: {parts:?}"
                );
            }
        }
    }

    #[test]
    fn a_cover_inside_leaves_four_bands() {
        let parts = outside(area(0, 0, 40, 30), area(10, 5, 20, 15));
        assert_eq!(
            parts,
            [
                Some(area(0, 0, 40, 5)),
                Some(area(0, 20, 40, 10)),
                Some(area(0, 5, 10, 15)),
                Some(area(30, 5, 10, 15)),
            ]
        );
    }

    /// A game at 704 columns from 8 under a canvas at 640 columns from 40,
    /// as on a 720x240 TV mode: two side strips of 32 columns.
    #[test]
    fn the_canvas_on_a_tv_leaves_two_side_strips() {
        let parts = outside(area(8, 8, 704, 224), area(40, 0, 640, 240));
        assert_eq!(
            parts,
            [
                None,
                None,
                Some(area(8, 8, 32, 224)),
                Some(area(680, 8, 32, 224))
            ]
        );
    }

    #[test]
    fn a_whole_cover_leaves_nothing() {
        assert_eq!(outside(area(4, 4, 8, 8), area(0, 0, 20, 20)), [None; 4]);
        assert_eq!(outside(area(4, 4, 8, 8), area(4, 4, 8, 8)), [None; 4]);
    }

    #[test]
    fn a_cover_beside_the_area_leaves_it_whole() {
        let a = area(10, 10, 5, 5);
        for cover in [
            area(0, 0, 10, 40),
            area(15, 0, 5, 40),
            area(0, 0, 40, 10),
            area(0, 15, 40, 3),
        ] {
            assert_eq!(outside(a, cover), [Some(a), None, None, None], "{cover:?}");
        }
    }

    #[test]
    fn every_overlap_is_a_partition() {
        let covers = [
            area(0, 0, 40, 40),
            area(5, 5, 10, 10),
            area(0, 8, 40, 4),
            area(8, 0, 4, 40),
            area(12, 12, 20, 20),
            area(0, 0, 13, 13),
            area(30, 30, 10, 10),
        ];
        for a in [area(3, 3, 20, 20), area(10, 0, 5, 40), area(0, 10, 40, 5)] {
            for cover in covers {
                assert_partition(a, cover);
            }
        }
    }

    #[test]
    fn a_quad_area_comes_from_its_whole_numbers() {
        assert_eq!(
            Area::of([8.0, 0.0, 704.0, 240.0]),
            Some(area(8, 0, 704, 240))
        );
        assert_eq!(Area::of([8.0, 0.0, 0.0, 240.0]), None);
    }

    /// Every rectangle of the 7 by 7 space, with no zero side.
    fn every_rect() -> Vec<Area> {
        let mut all = Vec::new();
        for x in 0..7 {
            for right in x + 1..=7 {
                for y in 0..7 {
                    for bottom in y + 1..=7 {
                        all.extend(Area::new(x, y, right, bottom));
                    }
                }
            }
        }
        all
    }

    /// For every placement of two rectangles, and of one, on a 5 by 5
    /// screen at (1, 1) of a 7 by 7 space: every pixel of the screen is in
    /// a cover or in exactly one part, no part leaves the screen, and at
    /// most 8 parts are used. The screen has room for the 6 different row
    /// edges of the 5-band case and the 6 column edges of any order, and
    /// the space for covers that pass its sides, so this is every order of
    /// the edges.
    #[test]
    fn uncovered_partitions_the_screen_for_every_placement() {
        let screen = area(1, 1, 5, 5);
        let mut most = 0;
        let rects = every_rect();
        let placements = rects.iter().map(|&a| [Some(a), None]).chain(
            rects
                .iter()
                .flat_map(|&a| rects.iter().map(move |&b| [Some(a), Some(b)])),
        );
        let inside = |r: Area, x: u32, y: u32| {
            (r.x..r.right()).contains(&x) && (r.y..r.bottom()).contains(&y)
        };
        for covers in placements {
            let parts = uncovered(screen, covers);
            let used = parts.iter().flatten().count();
            most = most.max(used);
            assert!(used <= 8, "{covers:?}: {parts:?}");
            assert!(parts[..used].iter().all(Option::is_some), "{parts:?}");
            for y in 0..7 {
                for x in 0..7 {
                    let in_parts = parts.iter().flatten().filter(|p| inside(**p, x, y)).count();
                    let covered = covers.iter().flatten().any(|c| inside(*c, x, y));
                    let expected = usize::from(inside(screen, x, y) && !covered);
                    assert_eq!(in_parts, expected, "({x}, {y}) under {covers:?}: {parts:?}");
                }
            }
        }
        assert_eq!(most, 8, "a cross uses 8 parts");
    }

    #[test]
    fn no_cover_leaves_the_whole_screen() {
        let screen = area(0, 0, 320, 240);
        let parts = uncovered(screen, [None, None]);
        assert_eq!(parts[0], Some(screen));
        assert_eq!(parts.iter().flatten().count(), 1);
    }

    #[test]
    fn a_full_picture_or_the_menu_leaves_nothing() {
        let screen = area(0, 0, 320, 240);
        assert_eq!(
            uncovered(screen, [Some(screen), None]),
            [None; UNCOVERED_MAX]
        );
        let menu = [Some(area(0, 0, 160, 240)), Some(screen)];
        assert_eq!(uncovered(screen, menu), [None; UNCOVERED_MAX]);
    }

    /// A turned picture on a landscape screen: the bars left and right.
    #[test]
    fn a_turned_picture_leaves_the_two_bars() {
        let screen = area(0, 0, 1920, 1080);
        let parts = uncovered(screen, [Some(area(656, 0, 608, 1080)), None]);
        assert_eq!(
            parts[..3],
            [
                Some(area(0, 0, 656, 1080)),
                Some(area(1264, 0, 656, 1080)),
                None
            ]
        );
    }

    /// Two covers that overlap in rows but not in each other's top and
    /// bottom give 5 bands; the runs at the sides join down the bands.
    #[test]
    fn five_bands_on_a_tall_screen() {
        let screen = area(0, 0, 6, 7);
        let parts = uncovered(screen, [Some(area(1, 1, 2, 3)), Some(area(4, 3, 1, 3))]);
        assert_eq!(
            parts,
            [
                Some(area(0, 0, 6, 1)),
                Some(area(0, 1, 1, 3)),
                Some(area(3, 1, 3, 2)),
                Some(area(3, 3, 1, 1)),
                Some(area(5, 3, 1, 3)),
                Some(area(0, 4, 4, 2)),
                Some(area(0, 6, 6, 1)),
                None,
                None,
            ]
        );
    }

    /// A cross gives the most parts: 8.
    #[test]
    fn a_cross_uses_eight_parts() {
        let screen = area(0, 0, 5, 5);
        let parts = uncovered(screen, [Some(area(1, 2, 3, 1)), Some(area(2, 1, 1, 3))]);
        assert_eq!(
            parts,
            [
                Some(area(0, 0, 5, 1)),
                Some(area(0, 1, 2, 1)),
                Some(area(3, 1, 2, 1)),
                Some(area(0, 2, 1, 1)),
                Some(area(4, 2, 1, 1)),
                Some(area(0, 3, 2, 1)),
                Some(area(3, 3, 2, 1)),
                Some(area(0, 4, 5, 1)),
                None,
            ]
        );
    }

    /// Two covers apart in both directions: the runs of the band where both
    /// lie join the runs above and below them.
    #[test]
    fn runs_join_the_band_above() {
        let screen = area(0, 0, 10, 10);
        let covers = [Some(area(1, 1, 3, 5)), Some(area(6, 3, 3, 5))];
        let parts = uncovered(screen, covers);
        assert_eq!(parts.iter().flatten().count(), 7, "{parts:?}");
        assert_eq!(
            parts[1],
            Some(area(0, 1, 1, 5)),
            "the left run spans two bands"
        );
    }

    #[test]
    fn a_whole_numbered_quad_keeps_its_pixels() {
        assert_eq!(
            Area::within([4.0, 3.0, 24.0, 18.0]),
            Some(area(4, 3, 24, 18))
        );
    }

    #[test]
    fn a_part_pixel_at_an_edge_is_not_covered() {
        assert_eq!(Area::within([4.5, 3.0, 4.0, 2.25]), Some(area(5, 3, 3, 2)));
        assert_eq!(Area::within([4.5, 0.0, 0.75, 2.0]), None);
        assert_eq!(Area::within([-1.5, 0.0, 3.0, 1.0]), Some(area(0, 0, 1, 1)));
    }
}
