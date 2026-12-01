use std::fmt::Write as _;

use neptron_modeline::policy::{
    PictureStyle, Proposal, REFRESH_MATCH_MHZ, RefreshKind, Rung, TV_SPEED_SILENT_PPM, speed_alert,
    speed_beyond,
};
use neptron_types::{Filter, Modeline, SourceGeometry, TvStandard};

use crate::Current;

/// The video status of the running game as text, for the video block of the
/// quick menu and the display panel. The UI draws the strings as they are
/// and parses nothing.
///
/// Make one at launch and pass it to [`write_video_status`] again: it
/// clears and rewrites the strings, so it allocates only until they reach
/// their longest text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VideoStatusText {
    /// What the core asks for: the size padded to 10 characters, 10 spaces,
    /// then the field rate with 3 decimals: `256x224             60.099 Hz`.
    pub game: String,
    /// The mode on screen as the driver read it back: the size with its
    /// scan suffix padded to 10, the line rate padded to 10, the field
    /// rate, two spaces and the rung: `768x448p  30.05 kHz 60.099 Hz  2x`.
    ///
    /// On a TV the standard comes first, in place of the width, which is
    /// always the 720 samples of the encoder, as on the Display panel:
    /// `NTSC 240p 15.73 kHz 60.054 Hz`. The rung is left out, so the
    /// longest standard name fits the 37 characters of the line
    /// (`NTSC 4.43 480i 15.73 kHz 59.940 Hz`, 34): on a TV the rung is
    /// always `native` or the fit, and the result names the fit as
    /// `filtered`. Only a TV names a standard.
    pub mode: String,
    /// The result in words, joined with `, `, in the order `exact`,
    /// `sharp`, `double refresh`, `cropped N lines`, `small picture N%`,
    /// `filtered`, `speed (X to Y Hz)`. An alert result starts with
    /// [`ALERT_MARK`].
    ///
    /// On a flat panel the result is `exact` when both axes scale by a
    /// whole factor and `sharp` when one does not (sharp bilinear, or
    /// nearest with uneven pixels at a scale from 1 to 2): the panel's way
    /// to keep the game's aspect, never blurry and never an alert. `filtered` is a CRT word only.
    /// A panel shows `speed` only when the rates differ by more than
    /// [`PANEL_SPEED_SILENT_PPM`], a TV only beyond [`TV_SPEED_SILENT_PPM`].
    pub result: String,
    /// The player must notice the result: `filtered` or `speed`. A flat
    /// panel never gives `filtered`, and gives `speed` only beyond
    /// [`PANEL_SPEED_SILENT_PPM`].
    pub alert: bool,
}

/// What the status is made from: the source of the core, the mode on
/// screen and the winner that gave it.
///
/// [`StatusInputs::of`] takes the read back of the mode on screen. Inputs
/// built by hand from a proposal show a requested mode: that is for the
/// preview of the Display panel only, and the app must never put such a
/// status in the running game's status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusInputs<'a> {
    /// The source the core asks for.
    pub source: &'a SourceGeometry,
    /// The mode on screen: the read back of the driver. A preview passes
    /// the proposal's mode.
    pub mode: &'a Modeline,
    /// The rung of the winner.
    pub rung: Rung,
    /// The winner's proposal.
    pub proposal: &'a Proposal,
    /// The TV standard of the mode on screen; `None` on every output but a
    /// TV.
    pub tv_standard: Option<TvStandard>,
    /// The picture mode of the settings when neither it nor Auto has a
    /// picture, so the picture is the Fit picture (the notice of the
    /// winner says so too). `None` otherwise.
    pub fill_fallback: Option<PictureStyle>,
}

/// The width of the size column and of the line rate column, in
/// characters.
pub const STATUS_COLUMN_CHARS: usize = 10;

/// The largest speed change that a flat panel shows with no `speed` word,
/// in parts per million of the mode's rate: the bound of the audio rate
/// control (`neptron_audio::MAX_RATE_DEVIATION_PPM`, which a test of
/// `neptron-session` holds equal). A panel offers few rates, so a game
/// a little off them (60.099 Hz on 60 Hz) is the panel's normal way and
/// no alert. A larger change, such as a 50 Hz game on a panel with no
/// 50 Hz mode, makes the game run fast, and the player must know.
pub const PANEL_SPEED_SILENT_PPM: u32 = 5_000;

/// The start of an alert result. It marks the alert also on a screen or a
/// skin where its colour is hard to tell apart.
pub const ALERT_MARK: &str = "[!] ";

impl<'a> StatusInputs<'a> {
    /// The inputs of the mode on screen.
    pub fn of(current: &'a Current) -> Self {
        Self {
            source: &current.source,
            mode: &current.read_back,
            rung: current.chosen.rung,
            proposal: &current.chosen.proposal,
            tv_standard: current.chosen.token.tv_standard(),
            fill_fallback: current.chosen.notice.and_then(|n| n.fill_fallback),
        }
    }
}

/// Writes the video status into `out` and returns it, or returns `None`
/// with `out` unchanged when `inputs` is `None`: before the driver reads a
/// mode back there is no status, and the UI shows no block. The run and the
/// preview both come here. For the running game, pass inputs from
/// [`StatusInputs::of`] (or call `Odren::video_status`): inputs from a
/// proposal show a requested mode and are for the preview only.
pub fn write_video_status<'o>(
    inputs: Option<&StatusInputs<'_>>,
    out: &'o mut VideoStatusText,
) -> Option<&'o VideoStatusText> {
    let inputs = inputs?;
    write_game(inputs.source, &mut out.game);
    match inputs.tv_standard {
        Some(standard) => write_tv_mode(inputs.mode, standard, &mut out.mode),
        None => write_mode(inputs.mode, inputs.rung, &mut out.mode),
    }
    out.alert = write_result(inputs, &mut out.result);
    Some(out)
}

fn write_game(source: &SourceGeometry, out: &mut String) {
    out.clear();
    column(out, |s| write!(s, "{}x{}", source.width, source.height));
    column(out, |_| Ok(()));
    hz(out, u64::from(source.refresh_mhz));
}

fn write_mode(mode: &Modeline, rung: Rung, out: &mut String) {
    out.clear();
    column(out, |s| {
        let scan = if mode.interlace { 'i' } else { 'p' };
        write!(s, "{}x{}{scan}", mode.hactive, mode.vactive)
    });
    column(out, |s| khz(s, mode.line_rate_mhz()));
    hz(out, mode.field_rate_mhz());
    out.push_str("  ");
    // Writing into a String cannot fail.
    let _ = write_rung(out, rung);
}

fn write_tv_mode(mode: &Modeline, standard: TvStandard, out: &mut String) {
    out.clear();
    let scan = if mode.interlace { 'i' } else { 'p' };
    // Writing into a String cannot fail.
    let _ = write!(
        out,
        "{} {}{scan} ",
        tv_standard_name(standard),
        mode.vactive
    )
    .and_then(|()| khz(out, mode.line_rate_mhz()));
    out.push(' ');
    hz(out, mode.field_rate_mhz());
}

/// The name of a TV standard with no rate, as the status and the Display
/// panel show it: `NTSC`, `PAL 60`, `Mono`. The line system tells the two
/// monochrome standards apart.
pub fn tv_standard_name(standard: TvStandard) -> &'static str {
    match standard {
        TvStandard::Ntsc => "NTSC",
        TvStandard::NtscJ => "NTSC-J",
        TvStandard::Ntsc443 => "NTSC 4.43",
        TvStandard::Pal60 => "PAL 60",
        TvStandard::PalM => "PAL-M",
        TvStandard::Pal => "PAL",
        TvStandard::PalN => "PAL-N",
        TvStandard::Secam => "SECAM",
        TvStandard::Mono60 | TvStandard::Mono50 => "Mono",
    }
}

/// Writes the result words and returns the alert flag.
fn write_result(inputs: &StatusInputs<'_>, out: &mut String) -> bool {
    out.clear();
    let proposal = inputs.proposal;
    let timing = &proposal.timing;
    let repeat = u64::from(timing.repeat().max(1));
    let panel = timing.target.kind == RefreshKind::Panel;
    let fitted = inputs.rung == Rung::Fitted && !panel;
    let scale = proposal.placement.scale;
    let sharp = panel
        && (proposal.placement.filter != Filter::Nearest || scale.x.is_none() || scale.y.is_none());
    let cropped = proposal.overscan_crop.map_or(0, |crop| crop.lines());
    let small = proposal.padding.map(|pad| pad.fill_permille());
    let game_mhz = u64::from(timing.game_mhz);
    let shown_mhz = inputs.mode.field_rate_mhz() / repeat;
    let speed_changed = match silent_ppm(timing.target.kind) {
        Some(ppm) => speed_beyond(game_mhz, shown_mhz, ppm),
        None => shown_mhz.abs_diff(game_mhz) >= REFRESH_MATCH_MHZ,
    };
    let exact = !fitted && !sharp && cropped == 0 && small.is_none() && !speed_changed;
    // A CRT shows the two rates from REFRESH_MATCH_MHZ, but the alert
    // follows the one threshold of every display class.
    let alert = fitted || (speed_changed && speed_alert(game_mhz, shown_mhz));
    if alert {
        out.push_str(ALERT_MARK);
    }

    if exact {
        push_word(out, |s| s.write_str("exact"));
    }
    if sharp {
        push_word(out, |s| s.write_str("sharp"));
    }
    if repeat >= 2 {
        push_word(out, |s| s.write_str("double refresh"));
    }
    if cropped > 0 {
        push_word(out, |s| write!(s, "cropped {cropped} lines"));
    }
    if let Some(permille) = small {
        push_word(out, |s| write!(s, "small picture {}%", (permille + 5) / 10));
    }
    if fitted {
        push_word(out, |s| s.write_str("filtered"));
    }
    if let Some(asked) = inputs.fill_fallback {
        push_word(out, |s| match asked {
            PictureStyle::Auto => s.write_str("fit: auto has no picture"),
            other => write!(s, "fit: {} and auto have no picture", other.key()),
        });
    }
    if speed_changed {
        push_word(out, |s| {
            s.write_str("speed (")?;
            hz_number(s, game_mhz)?;
            s.write_str(" to ")?;
            hz_number(s, shown_mhz)?;
            s.write_str(" Hz)")
        });
    }
    alert
}

/// The largest speed change that shows no `speed` word on an output whose
/// rate the user cannot choose, in parts per million of the shown rate:
/// a flat panel and a TV. `None` for a CRT, where the policy matches the
/// game's rate and any difference is worth the word.
fn silent_ppm(kind: RefreshKind) -> Option<u32> {
    match kind {
        RefreshKind::Panel => Some(PANEL_SPEED_SILENT_PPM),
        RefreshKind::Tv => Some(TV_SPEED_SILENT_PPM),
        RefreshKind::Exact
        | RefreshKind::Double
        | RefreshKind::NativeDouble
        | RefreshKind::Forced50
        | RefreshKind::Forced60
        | RefreshKind::Nearest
        | RefreshKind::Unmatched => None,
    }
}

/// Appends one result word, after `, ` when a word is there already. The
/// alert mark is not a word.
fn push_word(out: &mut String, write: impl FnOnce(&mut String) -> std::fmt::Result) {
    if !out.is_empty() && out != ALERT_MARK {
        out.push_str(", ");
    }
    // Writing into a String cannot fail.
    let _ = write(out);
}

/// The short name of a rung on the mode line. Interlaced 1:1 shows the
/// game's own lines, so it is `native`; the `i` of the mode says the scan.
/// A multiple is `{n}x`, at most `255x`, so no label is longer than
/// `native`.
fn write_rung(out: &mut String, rung: Rung) -> std::fmt::Result {
    match rung {
        Rung::Native | Rung::Interlaced => out.write_str("native"),
        Rung::Multiple(n) => write!(out, "{n}x"),
        Rung::Fitted => out.write_str("fit"),
        Rung::Panel => out.write_str("panel"),
    }
}

/// Writes one column and pads it with spaces to [`STATUS_COLUMN_CHARS`].
/// A text that fills the column gets one space, so a panel size such as
/// `1920x1080p` stays apart from the next column. Every character the
/// formatter writes is ASCII, so bytes count characters.
fn column(out: &mut String, write: impl FnOnce(&mut String) -> std::fmt::Result) {
    let start = out.len();
    // Writing into a String cannot fail.
    let _ = write(out);
    while out.len() - start < STATUS_COLUMN_CHARS {
        out.push(' ');
    }
    if out.len() - start == STATUS_COLUMN_CHARS && !out.ends_with(' ') {
        out.push(' ');
    }
}

/// `60.099 Hz` from millihertz.
fn hz(out: &mut String, mhz: u64) {
    // Writing into a String cannot fail.
    let _ = hz_number(out, mhz).and_then(|()| out.write_str(" Hz"));
}

fn hz_number(out: &mut String, mhz: u64) -> std::fmt::Result {
    write!(out, "{}.{:03}", mhz / 1_000, mhz % 1_000)
}

/// `15.73 kHz` from millihertz, rounded to 10 Hz, a half up. From
/// 100 kHz up, one decimal (`133.3 kHz`, rounded to 100 Hz), so the
/// column stays 9 characters and a 2160p panel mode line fits 37.
fn khz(out: &mut String, mhz: u64) -> std::fmt::Result {
    let centi_khz = (mhz + 5_000) / 10_000;
    if centi_khz >= CENTI_KHZ_ONE_DECIMAL {
        let deci_khz = (mhz + 50_000) / 100_000;
        return write!(out, "{}.{} kHz", deci_khz / 10, deci_khz % 10);
    }
    write!(out, "{}.{:02} kHz", centi_khz / 100, centi_khz % 100)
}

/// 100 kHz in units of 10 Hz: from here the line rate has one decimal.
const CENTI_KHZ_ONE_DECIMAL: u64 = 10_000;

#[cfg(test)]
mod tests {
    use neptron_modeline::policy::{
        OverscanCrop, Padding, PolicySettings, RefreshTarget, choose, decide,
    };
    use neptron_safety::validate;
    use neptron_testkit::preset::{CAPS_LOW_CLOCK, monitor_preset};
    use neptron_types::{Rotation, TvStandard};

    use super::*;

    const SNES: SourceGeometry = SourceGeometry {
        width: 256,
        height: 224,
        refresh_mhz: 60_099,
        aspect_milli: 1_333,
        interlaced: false,
        rotation: Rotation::R0,
    };

    /// A real winner: SNES on generic_15, with its mode as the read back.
    fn winner() -> (Proposal, Rung) {
        let profile = monitor_preset("generic_15").unwrap();
        let plan = decide(&SNES, &PolicySettings::default(), &profile, &CAPS_LOW_CLOCK).unwrap();
        let choice = choose(&plan, |m| validate(m, &profile, &CAPS_LOW_CLOCK));
        let w = choice.winner.unwrap();
        (*w.proposal, w.considered.rung)
    }

    /// The mode with its field rate moved to about `field_mhz`, through
    /// its total lines.
    fn at_rate(mode: Modeline, field_mhz: u64) -> Modeline {
        let vtotal = (mode.line_rate_mhz() + field_mhz / 2) / field_mhz;
        Modeline {
            vtotal: u16::try_from(vtotal).unwrap(),
            ..mode
        }
    }

    fn result(proposal: &Proposal, rung: Rung, mode: &Modeline) -> (String, bool) {
        let inputs = StatusInputs {
            source: &SNES,
            mode,
            rung,
            proposal,
            tv_standard: None,
            fill_fallback: None,
        };
        let mut out = VideoStatusText::default();
        write_video_status(Some(&inputs), &mut out).unwrap();
        (out.result, out.alert)
    }

    /// The game rate of a proposal set to the rate its mode shows, so that
    /// the speed does not change.
    fn same_speed(mut p: Proposal) -> Proposal {
        p.timing.game_mhz =
            u32::try_from(p.mode.field_rate_mhz() / u64::from(p.timing.repeat())).unwrap();
        p
    }

    fn crop(lines_per_edge: u16) -> OverscanCrop {
        OverscanCrop {
            lines_per_edge,
            asked_lines: 480,
            capacity_lines: 478,
        }
    }

    fn padding(game_lines: u32, picture_lines: u32) -> Padding {
        Padding {
            game_lines,
            picture_lines,
            line_rate_min_mhz: 30_000_000,
            field_rate_mhz: 60_099,
        }
    }

    fn double(mut p: Proposal) -> Proposal {
        p.timing.target = RefreshTarget {
            repeat: 2,
            ..p.timing.target
        };
        p
    }

    #[test]
    fn each_result_word_alone() {
        let (base, rung) = winner();
        let base = same_speed(base);
        let mode = base.mode;
        let mut cropped = base;
        cropped.overscan_crop = Some(crop(8));
        let mut small = base;
        small.padding = Some(padding(224, 480));
        let mut fast = base;
        fast.timing.game_mhz = 59_940;
        let doubled = same_speed(double(base));
        let table: [(&str, Proposal, Rung, &str, bool); 6] = [
            ("exact", base, rung, "exact", false),
            ("double", doubled, rung, "exact, double refresh", false),
            ("cropped", cropped, rung, "cropped 16 lines", false),
            ("small", small, rung, "small picture 47%", false),
            ("filtered", base, Rung::Fitted, "[!] filtered", true),
            // 59.940 Hz shown at 60.099 Hz is 0.26 %, below the alert.
            ("speed", fast, rung, "", false),
        ];
        for (name, proposal, rung, words, alert) in table {
            let (text, flag) = result(&proposal, rung, &mode);
            if name == "speed" {
                let shown = mode.field_rate_mhz();
                let expected = format!(
                    "speed (59.940 to {}.{:03} Hz)",
                    shown / 1_000,
                    shown % 1_000
                );
                assert_eq!(text, expected, "{name}");
            } else {
                assert_eq!(text, words, "{name}");
            }
            assert_eq!(flag, alert, "{name}");
        }
    }

    #[test]
    fn combined_words_keep_their_order() {
        let (base, rung) = winner();
        let mode = at_rate(base.mode, 59_940);
        let mut p = base;
        p.timing.game_mhz = 60_099;
        p.overscan_crop = Some(crop(1));
        let (text, alert) = result(&p, rung, &mode);
        let shown = mode.field_rate_mhz();
        assert_eq!(
            text,
            format!(
                "cropped 2 lines, speed (60.099 to {}.{:03} Hz)",
                shown / 1_000,
                shown % 1_000
            )
        );
        assert!(!alert, "0.26 % is below the alert, and a crop sets none");
        let mut p = same_speed(double(base));
        p.padding = Some(padding(224, 300));
        assert_eq!(
            result(&p, rung, &p.mode).0,
            "double refresh, small picture 75%"
        );
        let (text, alert) = result(&p, Rung::Fitted, &p.mode);
        assert_eq!(text, "[!] double refresh, small picture 75%, filtered");
        assert!(alert);
    }

    #[test]
    fn the_speed_changes_at_the_match_bound_on_a_crt() {
        let (base, rung) = winner();
        let shown = base.mode.field_rate_mhz();
        let mut p = base;
        p.timing.game_mhz = u32::try_from(shown - (REFRESH_MATCH_MHZ - 1)).unwrap();
        assert_eq!(result(&p, rung, &base.mode).0, "exact");
        p.timing.game_mhz = u32::try_from(shown - REFRESH_MATCH_MHZ).unwrap();
        assert_eq!(
            result(&p, rung, &base.mode),
            (
                format!(
                    "speed ({}.{:03} to {}.{:03} Hz)",
                    (shown - REFRESH_MATCH_MHZ) / 1_000,
                    (shown - REFRESH_MATCH_MHZ) % 1_000,
                    shown / 1_000,
                    shown % 1_000
                ),
                false
            ),
            "the two rates show, with no alert"
        );
        p.timing.target.kind = RefreshKind::Panel;
        assert_eq!(
            result(&p, Rung::Panel, &base.mode),
            ("exact".to_owned(), false)
        );
    }

    #[test]
    fn a_panel_shows_a_speed_change_beyond_the_audio_rate_control() {
        let (base, _) = winner();
        let mut p = same_speed(base);
        p.timing.target.kind = RefreshKind::Panel;
        p.placement.filter = Filter::Nearest;
        let at_60 = at_rate(p.mode, 60_000);
        let shown = at_60.field_rate_mhz();
        let at_50 = at_rate(p.mode, 50_000);

        p.timing.game_mhz = 50_000;
        let (text, alert) = result(&p, Rung::Panel, &at_60);
        assert_eq!(
            text,
            format!(
                "[!] speed (50.000 to {}.{:03} Hz)",
                shown / 1_000,
                shown % 1_000
            )
        );
        assert!(alert);

        p.timing.game_mhz = u32::try_from(shown + 99).unwrap();
        assert_eq!(
            result(&p, Rung::Panel, &at_60),
            ("exact".to_owned(), false),
            "60.099 on 60: the audio rate control absorbs it"
        );

        p.timing.game_mhz = u32::try_from(at_50.field_rate_mhz()).unwrap();
        assert_eq!(result(&p, Rung::Panel, &at_50), ("exact".to_owned(), false));

        let bound = shown * u64::from(PANEL_SPEED_SILENT_PPM) / 1_000_000;
        p.timing.game_mhz = u32::try_from(shown - bound).unwrap();
        assert_eq!(result(&p, Rung::Panel, &at_60).0, "exact", "at the bound");
        p.timing.game_mhz = u32::try_from(shown - bound - 2).unwrap();
        assert!(
            !result(&p, Rung::Panel, &at_60).1,
            "the word shows below the alert threshold, with no alert"
        );
        assert!(result(&p, Rung::Panel, &at_60).0.starts_with("speed ("));
    }

    /// The winner of `source` on a TV of `standard`, with its mode as the
    /// read back.
    fn tv_winner(source: &SourceGeometry, standard: TvStandard) -> (Proposal, Rung) {
        let profile = standard.profile();
        let plan = decide(
            source,
            &PolicySettings::default(),
            &profile,
            &CAPS_LOW_CLOCK,
        )
        .unwrap();
        let choice = choose(&plan, |m| validate(m, &profile, &CAPS_LOW_CLOCK));
        let w = choice.winner.unwrap();
        (*w.proposal, w.considered.rung)
    }

    fn tv_result(source: &SourceGeometry, standard: TvStandard) -> (String, bool) {
        let (p, rung) = tv_winner(source, standard);
        let inputs = StatusInputs {
            source,
            mode: &p.mode,
            rung,
            proposal: &p,
            tv_standard: Some(standard),
            fill_fallback: None,
        };
        let mut out = VideoStatusText::default();
        write_video_status(Some(&inputs), &mut out).unwrap();
        (out.result, out.alert)
    }

    #[test]
    fn a_tv_shows_a_speed_change_only_beyond_the_alert_threshold() {
        let (p, rung) = tv_winner(&SNES, TvStandard::Ntsc);
        assert_eq!(p.timing.target.kind, RefreshKind::Tv);
        assert_eq!(p.mode.field_rate_mhz(), 60_054);
        assert_eq!(
            tv_result(&SNES, TvStandard::Ntsc),
            ("exact".to_owned(), false),
            "60.099 Hz on 60.054 Hz is 749 ppm"
        );
        let pal_game = SourceGeometry {
            refresh_mhz: 50_007,
            ..SNES
        };
        assert_eq!(
            tv_result(&pal_game, TvStandard::Pal),
            ("exact".to_owned(), false),
            "50.007 Hz on 50.080 Hz is 1458 ppm"
        );
        let (text, alert) = tv_result(&pal_game, TvStandard::Ntsc);
        assert_eq!(text, "[!] speed (50.007 to 60.054 Hz)");
        assert!(alert);

        let shown = p.mode.field_rate_mhz();
        let bound = shown * u64::from(TV_SPEED_SILENT_PPM) / 1_000_000;
        let mut at = p;
        at.timing.game_mhz = u32::try_from(shown - bound).unwrap();
        assert_eq!(result(&at, rung, &p.mode).0, "exact", "at the bound");
        at.timing.game_mhz = u32::try_from(shown - bound - 2).unwrap();
        assert!(result(&at, rung, &p.mode).0.starts_with("[!] speed ("));
        at.timing.target.kind = RefreshKind::Exact;
        at.timing.game_mhz = u32::try_from(shown - REFRESH_MATCH_MHZ).unwrap();
        let (text, alert) = result(&at, rung, &p.mode);
        assert!(
            text.starts_with("speed (") && !alert,
            "a CRT shows the rates from the match bound, with no alert: {text}"
        );
    }

    /// The alert of a speed change starts above `SPEED_ALERT_MIN_PPM` of
    /// the shown rate on every display class: just below, at and just
    /// above the threshold.
    #[test]
    fn the_speed_alert_has_one_threshold_on_every_display_class() {
        use neptron_modeline::policy::SPEED_ALERT_MIN_PPM;
        assert_eq!(SPEED_ALERT_MIN_PPM, 10_000);
        assert_eq!(TV_SPEED_SILENT_PPM, SPEED_ALERT_MIN_PPM);
        const { assert!(PANEL_SPEED_SILENT_PPM < SPEED_ALERT_MIN_PPM) };
        let (base, rung) = winner();
        let shown = base.mode.field_rate_mhz();
        let bound = shown * u64::from(SPEED_ALERT_MIN_PPM) / 1_000_000;
        for kind in [RefreshKind::Exact, RefreshKind::Panel, RefreshKind::Tv] {
            let mut p = same_speed(base);
            p.timing.target.kind = kind;
            p.placement.filter = Filter::Nearest;
            let rung = if kind == RefreshKind::Panel {
                Rung::Panel
            } else {
                rung
            };
            for (game_mhz, alert) in [
                (shown - bound + 1, false),
                (shown - bound, false),
                (shown - bound - 2, true),
            ] {
                p.timing.game_mhz = u32::try_from(game_mhz).unwrap();
                let (text, flag) = result(&p, rung, &base.mode);
                assert_eq!(flag, alert, "{kind:?} at {game_mhz}: {text}");
                assert_eq!(text.starts_with("[!] speed ("), alert, "{kind:?}: {text}");
            }
        }
    }

    /// A PAL PlayStation game on a PAL TV runs 0.64 % fast and is not
    /// told; a difference above 1 % still shows with the alert.
    #[test]
    fn a_tv_tells_no_speed_change_below_one_percent() {
        let ps1 = SourceGeometry {
            width: 320,
            height: 288,
            refresh_mhz: 49_761,
            ..SNES
        };
        assert_eq!(
            tv_result(&ps1, TvStandard::Pal),
            ("exact".to_owned(), false),
            "49.761 Hz on 50.080 Hz is 6370 ppm"
        );
        let slow = SourceGeometry {
            refresh_mhz: 49_570,
            ..ps1
        };
        let (text, alert) = tv_result(&slow, TvStandard::Pal);
        assert_eq!(text, "[!] speed (49.570 to 50.080 Hz)", "10184 ppm");
        assert!(alert);
    }

    #[test]
    fn a_tv_names_its_standard_first_on_the_mode_line() {
        let (p, rung) = tv_winner(&SNES, TvStandard::Ntsc);
        let mut inputs = StatusInputs {
            source: &SNES,
            mode: &p.mode,
            rung,
            proposal: &p,
            tv_standard: Some(TvStandard::Ntsc),
            fill_fallback: None,
        };
        let mut out = VideoStatusText::default();
        write_video_status(Some(&inputs), &mut out).unwrap();
        assert_eq!(out.mode, "NTSC 240p 15.73 kHz 60.054 Hz");
        inputs.tv_standard = None;
        write_video_status(Some(&inputs), &mut out).unwrap();
        assert_eq!(
            out.mode, "720x240p  15.73 kHz 60.054 Hz  native",
            "no TV, no standard"
        );
        for standard in TvStandard::ALL {
            for mode in standard.modes() {
                let inputs = StatusInputs {
                    mode: &mode,
                    tv_standard: Some(standard),
                    fill_fallback: None,
                    ..inputs
                };
                write_video_status(Some(&inputs), &mut out).unwrap();
                assert!(
                    out.mode.starts_with(tv_standard_name(standard)),
                    "{}",
                    out.mode
                );
                assert!(out.mode.len() <= 37, "{}", out.mode);
            }
        }
        let worst = StatusInputs {
            mode: &neptron_types::TV_525_480I,
            tv_standard: Some(TvStandard::Ntsc443),
            fill_fallback: None,
            ..inputs
        };
        write_video_status(Some(&worst), &mut out).unwrap();
        assert_eq!(out.mode, "NTSC 4.43 480i 15.73 kHz 59.940 Hz");
    }

    #[test]
    fn a_tv_picture_that_is_cropped_keeps_its_word_with_no_speed_word() {
        let board = SourceGeometry {
            width: 384,
            height: 256,
            refresh_mhz: 59_900,
            ..SNES
        };
        let (text, alert) = tv_result(&board, TvStandard::Ntsc);
        assert_eq!(text, "cropped 16 lines");
        assert!(!alert);
    }

    #[test]
    fn a_panel_is_exact_or_sharp_and_never_an_alert() {
        let (base, _) = winner();
        let mut p = same_speed(base);
        p.timing.target.kind = RefreshKind::Panel;
        p.placement.filter = Filter::Nearest;
        assert_eq!(
            result(&p, Rung::Panel, &p.mode),
            ("exact".to_owned(), false)
        );
        let mut uneven = p;
        uneven.placement.scale.x = None;
        assert_eq!(
            result(&uneven, Rung::Panel, &uneven.mode),
            ("sharp".to_owned(), false),
            "nearest at a scale from 1 to 2 is not whole"
        );
        p.placement.filter = Filter::SharpBilinear;
        assert_eq!(
            result(&p, Rung::Panel, &p.mode),
            ("sharp".to_owned(), false)
        );
        assert_eq!(
            result(&p, Rung::Fitted, &p.mode),
            ("sharp".to_owned(), false),
            "a game larger than the panel"
        );
        p.timing.target.kind = RefreshKind::Exact;
        let (text, alert) = result(&p, Rung::Fitted, &p.mode);
        assert_eq!(text, "[!] filtered", "a CRT keeps its alert");
        assert!(alert);
    }

    /// The Fit picture of the fallback says in the status what the notice
    /// says: which modes have no picture here.
    #[test]
    fn the_fill_fallback_names_the_modes_with_no_picture() {
        let (mut p, _) = winner();
        p.timing.target.kind = RefreshKind::Exact;
        for (asked, words) in [
            (PictureStyle::Auto, "fit: auto has no picture"),
            (PictureStyle::Sharp, "fit: sharp and auto have no picture"),
        ] {
            let inputs = StatusInputs {
                source: &SNES,
                mode: &p.mode,
                rung: Rung::Fitted,
                proposal: &p,
                tv_standard: None,
                fill_fallback: Some(asked),
            };
            let mut out = VideoStatusText::default();
            write_video_status(Some(&inputs), &mut out).unwrap();
            assert_eq!(out.result, format!("[!] filtered, {words}"), "{asked:?}");
        }
    }

    #[test]
    fn a_1080p_panel_mode_line_keeps_its_columns_apart() {
        let (p, _) = winner();
        // 148.5 MHz over 2200 clocks is 67.50 kHz; over 1125 lines, 60 Hz.
        let shown = mode(1920, 1080, 148_500_000, 2_200, 1_125);
        let inputs = StatusInputs {
            source: &SNES,
            mode: &shown,
            rung: Rung::Panel,
            proposal: &p,
            tv_standard: None,
            fill_fallback: None,
        };
        let mut out = VideoStatusText::default();
        write_video_status(Some(&inputs), &mut out).unwrap();
        assert_eq!(out.mode, "1920x1080p 67.50 kHz 60.000 Hz  panel");
    }

    #[test]
    fn a_2160p_mode_line_fits_37_characters() {
        let (p, _) = winner();
        // 533.25 MHz over 4000 clocks is 133.3125 kHz: one decimal from
        // 100 kHz up keeps the column at 9 characters.
        let shown = mode(3840, 2160, 533_250_000, 4_000, 2_222);
        let inputs = StatusInputs {
            source: &SNES,
            mode: &shown,
            rung: Rung::Panel,
            proposal: &p,
            tv_standard: None,
            fill_fallback: None,
        };
        let mut out = VideoStatusText::default();
        write_video_status(Some(&inputs), &mut out).unwrap();
        assert_eq!(out.mode, "3840x2160p 133.3 kHz 59.997 Hz  panel");
        assert_eq!(out.mode.len(), 37);
        let mut text = String::new();
        khz(&mut text, 99_995_000).unwrap();
        assert_eq!(
            text, "100.0 kHz",
            "99.995 kHz rounds up to the one-decimal form"
        );
    }

    #[test]
    fn the_speed_compares_the_read_back_rate() {
        let (base, rung) = winner();
        let p = same_speed(base);
        let drifted = at_rate(p.mode, 59_000);
        assert!(result(&p, rung, &drifted).0.starts_with("[!] speed ("));
    }

    fn mode(hactive: u16, vactive: u16, pclock_hz: u32, htotal: u16, vtotal: u16) -> Modeline {
        Modeline {
            pclock_hz,
            hactive,
            hsync_start: hactive + 1,
            hsync_end: hactive + 2,
            htotal,
            vactive,
            vsync_start: vactive + 1,
            vsync_end: vactive + 2,
            vtotal,
            interlace: false,
            doublescan: false,
            hsync_positive: false,
            vsync_positive: false,
        }
    }

    #[test]
    fn the_game_and_mode_lines_have_fixed_columns() {
        let (p, _) = winner();
        // 30.05 MHz over 1000 clocks is 30.05 kHz; over 500 lines, 60.100 Hz.
        let shown = mode(768, 448, 30_050_000, 1_000, 500);
        let inputs = StatusInputs {
            source: &SNES,
            mode: &shown,
            rung: Rung::Multiple(2),
            proposal: &p,
            tv_standard: None,
            fill_fallback: None,
        };
        let mut out = VideoStatusText::default();
        write_video_status(Some(&inputs), &mut out).unwrap();
        assert_eq!(out.game, "256x224             60.099 Hz");
        assert_eq!(out.mode, "768x448p  30.05 kHz 60.100 Hz  2x");
        assert_eq!(out.game.find("60."), out.mode.find("60."), "rates align");
        let interlaced = Modeline {
            interlace: true,
            ..mode(640, 480, 13_400_000, 852, 525)
        };
        let inputs = StatusInputs {
            mode: &interlaced,
            rung: Rung::Interlaced,
            ..inputs
        };
        write_video_status(Some(&inputs), &mut out).unwrap();
        assert!(out.mode.starts_with("640x480i  15.73 kHz "), "{}", out.mode);
        assert!(out.mode.ends_with("  native"));
    }

    #[test]
    fn the_worst_mode_line_fits_37_characters() {
        let (p, _) = winner();
        // 1920x238p at 15.73 kHz and about 59.9 Hz.
        let worst = mode(1_920, 238, 31_460_000, 2_000, 262);
        let inputs = StatusInputs {
            source: &SNES,
            mode: &worst,
            rung: Rung::Native,
            proposal: &p,
            tv_standard: None,
            fill_fallback: None,
        };
        let mut out = VideoStatusText::default();
        write_video_status(Some(&inputs), &mut out).unwrap();
        assert!(
            out.mode.starts_with("1920x238p 15.73 kHz 60.0"),
            "{}",
            out.mode
        );
        assert_eq!(out.mode.len(), 37, "{}", out.mode);
    }

    #[test]
    fn every_rung_label_is_at_most_as_long_as_native() {
        let label = |rung| {
            let mut out = String::new();
            write_rung(&mut out, rung).unwrap();
            out
        };
        assert_eq!(label(Rung::Multiple(2)), "2x");
        assert_eq!(label(Rung::Multiple(5)), "5x");
        assert_eq!(label(Rung::Interlaced), "native");
        assert_eq!(label(Rung::Fitted), "fit");
        assert_eq!(label(Rung::Panel), "panel");
        let rungs = [
            Rung::Native,
            Rung::Interlaced,
            Rung::Multiple(u8::MAX),
            Rung::Fitted,
            Rung::Panel,
        ];
        assert!(rungs.into_iter().all(|r| label(r).len() <= "native".len()));
    }

    #[test]
    fn the_line_rate_rounds_to_10_hz_half_up() {
        let mut out = String::new();
        khz(&mut out, 15_734_999).unwrap();
        assert_eq!(out, "15.73 kHz");
        out.clear();
        khz(&mut out, 15_735_000).unwrap();
        assert_eq!(out, "15.74 kHz");
        out.clear();
        khz(&mut out, 100_000_000).unwrap();
        assert_eq!(out, "100.0 kHz", "one decimal from 100 kHz up");
    }

    #[test]
    fn no_status_before_a_read_back() {
        let mut out = VideoStatusText {
            game: "kept".to_owned(),
            ..VideoStatusText::default()
        };
        assert!(write_video_status(None, &mut out).is_none());
        assert_eq!(out.game, "kept");
    }

    #[test]
    fn a_second_write_reuses_the_strings() {
        let (p, rung) = winner();
        let inputs = StatusInputs {
            source: &SNES,
            mode: &p.mode,
            rung,
            proposal: &p,
            tv_standard: None,
            fill_fallback: None,
        };
        let mut out = VideoStatusText::default();
        write_video_status(Some(&inputs), &mut out).unwrap();
        let before = (out.game.as_ptr(), out.mode.as_ptr(), out.result.as_ptr());
        write_video_status(Some(&inputs), &mut out).unwrap();
        assert_eq!(
            before,
            (out.game.as_ptr(), out.mode.as_ptr(), out.result.as_ptr())
        );
    }

    /// Wraps at spaces into lines of `width`, as the UI does.
    fn wrap(text: &str, width: usize) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for word in text.split(' ') {
            match lines.last_mut() {
                Some(line) if line.len() + 1 + word.len() <= width => {
                    line.push(' ');
                    line.push_str(word);
                }
                _ => lines.push(word.to_owned()),
            }
        }
        lines
    }

    #[test]
    fn the_longest_real_results_fit_two_lines_of_37() {
        let (base, rung) = winner();
        let fast = at_rate(base.mode, 120_000);
        let mut cropped_double = double(base);
        cropped_double.timing.game_mhz = 100_000;
        cropped_double.overscan_crop = Some(crop(8));
        let mut small_double = double(base);
        small_double.timing.game_mhz = 57_500;
        small_double.padding = Some(padding(144, 480));
        // A fill of 995 per mille or more rounds to the widest percent.
        let mut full_double = small_double;
        full_double.padding = Some(padding(478, 480));
        let mut fitted_double = double(base);
        fitted_double.timing.game_mhz = 100_000;
        let cases = [
            (cropped_double, rung, fast),
            (small_double, rung, at_rate(base.mode, 100_000)),
            (full_double, rung, at_rate(base.mode, 100_000)),
            (fitted_double, Rung::Fitted, fast),
        ];
        let (full, _) = result(&full_double, rung, &at_rate(base.mode, 100_000));
        assert!(full.contains("small picture 100%,"), "{full}");
        for (proposal, rung, mode) in cases {
            let (text, alert) = result(&proposal, rung, &mode);
            assert!(alert && text.starts_with(ALERT_MARK), "{text}");
            assert!(text.len() <= 74, "{text}");
            let lines = wrap(&text, 37);
            assert!(lines.len() <= 2, "{lines:?}");
            assert!(lines.iter().all(|l| l.len() <= 37), "{lines:?}");
        }
    }
}
