use super::*;
use crate::metrics::Form;
use crate::theme::Theme;

fn snap_with(values: Option<PicturePosition>) -> Snapshot {
    Snapshot {
        picture: values,
        ..Snapshot::default()
    }
}

fn values(scope: PictureScope, width: Option<i16>, limit: bool) -> PicturePosition {
    PicturePosition {
        scope,
        h: 3,
        v: -1,
        width,
        limit,
    }
}

fn labels(frame: &UiFrame) -> Vec<String> {
    frame.tree.rows().map(|r| r.label.to_string()).collect()
}

#[test]
fn the_values_have_a_sign_and_a_tv_has_no_width() {
    let mut out = String::new();
    write_values(&mut out, &values(PictureScope::Monitor, Some(2), false));
    assert_eq!(out, "H +3  V -1  Width +2");
    write_values(&mut out, &values(PictureScope::Game, None, false));
    assert_eq!(out, "H +3  V -1");
    let zero = PicturePosition {
        h: 0,
        v: 0,
        width: Some(0),
        ..values(PictureScope::Game, None, false)
    };
    write_values(&mut out, &zero);
    assert_eq!(out, "H 0  V 0  Width 0");
}

#[test]
fn each_button_sends_its_step_and_accept_and_back_close() {
    let position = Position::new(PictureScope::Game);
    let snap = snap_with(Some(values(PictureScope::Game, Some(0), false)));
    let step = |axis, delta| Intent::Picture(PictureIntent::Step { axis, delta });
    let cases = [
        (UiAction::Left, Some(step(PictureStep::H, -1))),
        (UiAction::Right, Some(step(PictureStep::H, 1))),
        (UiAction::Up, Some(step(PictureStep::V, -1))),
        (UiAction::Down, Some(step(PictureStep::V, 1))),
        (UiAction::Narrower, Some(step(PictureStep::Width, -1))),
        (UiAction::Wider, Some(step(PictureStep::Width, 1))),
        (UiAction::Menu, Some(Intent::Picture(PictureIntent::Reset))),
    ];
    for (action, want) in cases {
        let mut out = Vec::new();
        assert!(matches!(
            position.handle(action, &snap, &mut out),
            Nav::Stay
        ));
        assert_eq!(out.first().copied(), want, "{action:?}");
    }
    let mut out = Vec::new();
    assert!(matches!(
        position.handle(UiAction::Accept, &snap, &mut out),
        Nav::Back
    ));
    assert_eq!(out, [Intent::Picture(PictureIntent::Store)]);
    let mut out = Vec::new();
    assert!(matches!(
        position.handle(UiAction::Back, &snap, &mut out),
        Nav::Back
    ));
    assert_eq!(out, [Intent::Picture(PictureIntent::Restore)]);
}

#[test]
fn a_tv_ignores_the_shoulder_buttons() {
    let position = Position::new(PictureScope::System);
    let snap = snap_with(Some(values(PictureScope::System, None, false)));
    for action in [UiAction::Narrower, UiAction::Wider] {
        let mut out = Vec::new();
        position.handle(action, &snap, &mut out);
        assert_eq!(out, []);
    }
}

#[test]
fn the_screen_asks_for_its_level_until_the_app_opens_it() {
    let position = Position::new(PictureScope::System);
    let open = Some(Intent::Picture(PictureIntent::Open(PictureScope::System)));
    assert_eq!(position.request(&snap_with(None)), open);
    let other = snap_with(Some(values(PictureScope::Game, None, false)));
    assert_eq!(position.request(&other), open);
    let opened = snap_with(Some(values(PictureScope::System, None, false)));
    assert_eq!(position.request(&opened), None);
    // Before the values arrive, only Back does something.
    let mut out = Vec::new();
    assert!(matches!(
        position.handle(UiAction::Right, &snap_with(None), &mut out),
        Nav::Stay
    ));
    assert!(matches!(
        position.handle(UiAction::Back, &snap_with(None), &mut out),
        Nav::Back
    ));
    assert_eq!(out, []);
}

#[test]
fn the_caption_shows_the_title_the_values_and_the_limit() {
    let theme = Theme::default();
    for form in [Form::Landscape, Form::Portrait] {
        let metrics = Metrics::of(form, &theme);
        let mut frame = UiFrame::default();
        let snap = snap_with(Some(values(PictureScope::Game, Some(2), true)));
        Position::new(PictureScope::Game).draw(&snap, &metrics, &mut frame);
        assert_eq!(
            labels(&frame),
            [
                "Picture position: this game",
                "H +3  V -1  Width +2",
                "Limit of this screen",
                "A: store  B: back  X: reset",
            ]
        );
        assert!(frame.tree.rows().all(|r| !r.clipped), "{form:?}");
        // Over a game the band is the caption box, inside the safe area.
        let (top, rows) = Position::new(PictureScope::Game).band(&metrics).unwrap();
        let bottom = i64::from(top + rows);
        assert_eq!(bottom, metrics.safe.bottom() - 16);
        assert!(i64::from(top) >= i64::from(metrics.safe.y));
        assert_eq!(Position::new(PictureScope::Monitor).band(&metrics), None);
    }
}

#[test]
fn the_monitor_screen_shows_the_plate_of_the_pattern_clear_of_its_box() {
    for form in [Form::Landscape, Form::Portrait] {
        let metrics = Metrics::of(form, &Theme::default());
        let mut snap = snap_with(Some(values(PictureScope::Monitor, Some(2), false)));
        snap.display = Some(
            crate::snapshot::DisplayInfo::new("DPI-1", "320x240p 60.00 Hz").line_rate("15.73 kHz"),
        );
        let mut frame = UiFrame::new();
        Position::new(PictureScope::Monitor).draw(&snap, &metrics, &mut frame);
        assert_eq!(
            labels(&frame),
            [
                "NEPTRON",
                "320x240p 60.00 Hz",
                "15.73 kHz",
                "Picture position: this screen",
                "H +3  V -1  Width +2",
                "D-pad: move  L/R: width",
                "A: store  B: back  X: reset",
            ],
            "{form:?}"
        );
        let report = crate::fit::check(&frame, &metrics);
        assert!(report.faults.is_empty(), "{form:?}: {:?}", report.faults);
    }
}
