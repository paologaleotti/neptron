use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use neptron_platform::{Connector, ConnectorStatus};

use super::*;
use crate::boot_write::{INCLUDE_FILE, PI_MARKER};
use crate::video_output::{Board, Card, Hat, RGB_DUAL_2_NOTICE};
use crate::video_restart::{
    CounterRead, Hold, HoldCheck, PINS_OFF_SENTENCE, PRESTART_RESTARTS_MAX, RESTARTS_FILE,
    counter_value, include_step, no_effect_notice, read_counter,
};

/// A Pi boot partition in a temporary folder, with its marker.
fn boot(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("neptron-video-start-{}-{name}", std::process::id()));
    // A folder of an earlier run of the same test: a failed removal shows
    // in the asserts below.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("state")).expect("folder");
    fs::write(dir.join(PI_MARKER), "include neptron-output.txt\n").expect("config.txt");
    dir
}

/// A mount that finds the partition writable.
struct Writable;

impl Remount for Writable {
    fn read_only(&self, _: &Path) -> io::Result<bool> {
        Ok(false)
    }

    fn remount(&mut self, _: &Path, _: bool) -> io::Result<()> {
        Ok(())
    }
}

/// A hold check that sees no hold.
struct NoHold;

impl HoldCheck for NoHold {
    fn check(&mut self) -> Hold {
        Hold::NotSeen
    }
}

fn pi4_hdmi() -> MachineFacts {
    MachineFacts::new(
        Model::Pi4,
        vec![Card::new("card1", &["HDMI-A-1", "HDMI-A-2"])],
    )
}

fn connector(card: &str, name: &str) -> Connector {
    Connector {
        card: card.to_owned(),
        name: name.to_owned(),
        kind: name.rsplit_once('-').map_or(name, |(k, _)| k).to_owned(),
        status: ConnectorStatus::Connected,
        edid: None,
    }
}

fn platform(connectors: &[(&str, &str)]) -> Platform {
    Platform {
        gpus: Vec::new(),
        connectors: connectors.iter().map(|(c, n)| connector(c, n)).collect(),
    }
}

/// The include step of a Pi 4 in the HDMI state for `Composite-1`, carried
/// out on the files of `dir`, with `read_back` as the read after the write.
fn restart_for_composite(
    dir: &Path,
    read_back: fn(&Path) -> Result<Vec<String>, String>,
) -> (IncludeOutcome, Vec<String>) {
    let facts = pi4_hdmi();
    let applied =
        validate(&VideoChoice::parse("Composite-1").expect("parse"), &facts).expect("valid");
    let step = include_step(applied.include.as_ref(), "", 0, true, &mut NoHold);
    assert!(matches!(step, IncludeStep::Restart { counter: 1, .. }));
    let mut mount = Writable;
    let mut files = BootFiles::new(
        dir,
        PI_MARKER,
        dir.join("state").join(RESTARTS_FILE),
        dir.join("state"),
        &mut mount,
    );
    files.read_back = read_back;
    let mut log = Vec::new();
    let outcome = carry_out(
        step,
        applied,
        &facts,
        RuleOutput::Hdmi,
        &mut files,
        &mut log,
    );
    (outcome, log)
}

/// A `DPI-1` and a board name from `display.output` of `global.toml`
/// take the same check as a value of `[video]`: `auto` and the notice
/// of the refusal.
#[test]
fn an_old_place_value_is_validated_as_the_file_value() {
    let facts = pi4_hdmi();
    let file = FileRead::Missing;
    for (value, text) in [
        (
            "DPI-1",
            "neptron.toml: output = \"DPI-1\" is the connector of an RGB board. Name the board: vga666, pi2scart, rgb-pi or rgb-dual. The video output is auto.",
        ),
        (
            "vga666",
            "neptron.toml: output = \"vga666\" needs a monitor line. Allowed: 15khz, 15-31khz, 31khz. The video output is auto.",
        ),
    ] {
        let start = choice_of(&ThisStart::Value(value.to_owned()), &file, &facts);
        assert_eq!(start.applied, applied_auto(&facts), "{value}");
        assert_eq!(start.notices.len(), 1, "{value}");
        assert_eq!(start.notices[0].kind, NoticeKind::Warning);
        assert_eq!(start.notices[0].text, text);
        assert!(!start.notices[0].text.contains('\n'), "one line");
        let in_file = format!("[video]\noutput = \"{value}\"\n");
        let from_file = choose(&FileRead::Read(in_file.into_bytes()), &facts);
        assert_eq!(from_file.applied, start.applied, "the file gives the same");
    }
    let good = choice_of(&ThisStart::Value("HDMI-A-2".to_owned()), &file, &facts);
    assert_eq!(
        good.applied.open,
        Open::Named {
            card: Some("card1".to_owned()),
            connector: "HDMI-A-2".to_owned()
        }
    );
    assert!(good.notices.is_empty());
}

fn differs(_: &Path) -> Result<Vec<String>, String> {
    Ok(vec!["dtparam=something_else".to_owned()])
}

#[test]
fn an_include_that_reads_back_different_does_not_restart() {
    let dir = boot("read-back");
    let (outcome, log) = restart_for_composite(&dir, differs);
    let facts = pi4_hdmi();
    assert_eq!(
        outcome,
        IncludeOutcome::Run {
            applied: applied_auto(&facts),
            notice: Some("The video output did not change. This start uses HDMI.".to_owned()),
        }
    );
    assert_eq!(
        read_counter(&dir.join("state").join(RESTARTS_FILE)),
        CounterRead::Missing,
        "no counter is stored for a restart that does not happen"
    );
    assert!(log.iter().any(|l| l.contains("no restart")), "{log:?}");
    // The folder is the test's own; a failed removal leaves a temp folder.
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_failed_include_write_does_not_restart() {
    for case in ["no-marker", "leftover", "include-is-a-folder"] {
        let dir = boot(case);
        match case {
            "no-marker" => fs::remove_file(dir.join(PI_MARKER)).expect("remove"),
            "leftover" => {
                fs::write(dir.join(crate::boot_write::INCLUDE_TEMP), "x").expect("leftover")
            }
            _ => fs::create_dir(dir.join(INCLUDE_FILE)).expect("a folder in the way"),
        }
        let (outcome, _) = restart_for_composite(&dir, boot_write::read_lines);
        assert!(
            matches!(
                outcome,
                IncludeOutcome::Run {
                    notice: Some(_),
                    ..
                }
            ),
            "{case}: {outcome:?}"
        );
        assert_eq!(
            read_counter(&dir.join("state").join(RESTARTS_FILE)),
            CounterRead::Missing,
            "{case}"
        );
        // The folder is the test's own; a failed removal leaves a temp folder.
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn a_written_include_stores_the_counter_then_restarts() {
    let dir = boot("written");
    let (outcome, _) = restart_for_composite(&dir, boot_write::read_lines);
    assert_eq!(outcome, IncludeOutcome::Restart);
    assert_eq!(
        read_counter(&dir.join("state").join(RESTARTS_FILE)),
        CounterRead::Text("1\n".to_owned())
    );
    assert_eq!(
        crate::video_output::directive_lines(&crate::boot_write::read_include(&dir)),
        ["enable_tvout=1", "dtparam=composite"]
    );
    // The folder is the test's own; a failed removal leaves a temp folder.
    let _ = fs::remove_dir_all(&dir);
}

/// A counter that cannot be stored makes no restart, so the guard cannot
/// be lost.
#[test]
fn a_counter_that_cannot_be_stored_does_not_restart() {
    let dir = boot("counter");
    fs::remove_dir_all(dir.join("state")).expect("remove");
    fs::write(dir.join("state"), "a file in the way").expect("file");
    let (outcome, log) = restart_for_composite(&dir, boot_write::read_lines);
    assert!(matches!(outcome, IncludeOutcome::Run { .. }), "{outcome:?}");
    assert!(log.iter().any(|l| l.contains("counter")), "{log:?}");
    // The folder is the test's own; a failed removal leaves a temp folder.
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_counter_at_the_limit_takes_the_rule_with_its_notice() {
    let facts = pi4_hdmi();
    let applied =
        validate(&VideoChoice::parse("Composite-1").expect("parse"), &facts).expect("valid");
    let step = include_step(applied.include.as_ref(), "", 1, true, &mut NoHold);
    let mut io = Refuses;
    let mut log = Vec::new();
    let outcome = carry_out(step, applied, &facts, RuleOutput::Hdmi, &mut io, &mut log);
    assert_eq!(
        outcome,
        IncludeOutcome::Run {
            applied: applied_auto(&facts),
            notice: Some(
                "The video output did not take effect after a restart. This start uses HDMI. See the log."
                    .to_owned()
            ),
        }
    );
}

/// The recovery at the restart decision writes `auto`, and the `auto`
/// include with a machine restart only when the include changes. With the
/// include right already, the start goes on with `auto`.
#[test]
fn a_recovery_writes_auto_and_restarts_and_a_failed_one_runs_auto() {
    let mut composite = pi4_hdmi();
    composite.include = crate::pi_output::COMPOSITE_TEXT.to_owned();
    let applied =
        validate(&VideoChoice::parse("HDMI-A-1").expect("parse"), &composite).expect("valid");
    let mut log = Vec::new();
    let mut ok = Records::default();
    let outcome = carry_out(
        IncludeStep::Recover,
        applied,
        &composite,
        RuleOutput::Composite,
        &mut ok,
        &mut log,
    );
    assert_eq!(outcome, IncludeOutcome::Restart);
    let auto_text = applied_auto(&composite).include.expect("a Pi").text;
    assert_eq!(
        ok.calls,
        [
            "auto".to_owned(),
            "clear".to_owned(),
            format!("include {auto_text:?}")
        ]
    );
    assert!(
        crate::video_output::directive_lines(&auto_text).is_empty(),
        "auto on a Pi 4 is the HDMI form"
    );
    let facts = pi4_hdmi();
    let applied =
        validate(&VideoChoice::parse("Composite-1").expect("parse"), &facts).expect("valid");
    let mut ok = Records::default();
    let outcome = carry_out(
        IncludeStep::Recover,
        applied.clone(),
        &facts,
        RuleOutput::Hdmi,
        &mut ok,
        &mut log,
    );
    assert_eq!(
        outcome,
        IncludeOutcome::Recovered {
            applied: applied_auto(&facts)
        },
        "the include is empty already: no restart"
    );
    assert_eq!(ok.calls, ["auto", "clear"]);
    let outcome = carry_out(
        IncludeStep::Recover,
        applied,
        &facts,
        RuleOutput::Hdmi,
        &mut Refuses,
        &mut log,
    );
    assert!(matches!(outcome, IncludeOutcome::Run { .. }));
}

/// A recovery that finds the file, the old place and the include on
/// `auto` writes nothing more, restarts nothing, and says that nothing
/// changed.
#[test]
fn a_recovery_with_nothing_to_change_restarts_nothing() {
    let facts = pi4_hdmi();
    let applied = applied_auto(&facts);
    let mut io = Records {
        nothing_to_change: true,
        ..Records::default()
    };
    let mut log = Vec::new();
    let outcome = carry_out(
        IncludeStep::Recover,
        applied,
        &facts,
        RuleOutput::Hdmi,
        &mut io,
        &mut log,
    );
    assert_eq!(
        outcome,
        IncludeOutcome::Run {
            applied: applied_auto(&facts),
            notice: None
        }
    );
    assert_eq!(io.calls, ["auto", "clear"]);
}

/// Effects that all fail.
struct Refuses;

/// The error of a refused write.
fn refused() -> io::Error {
    io::Error::other("refused")
}

impl IncludeIo for Refuses {
    fn write_include(&mut self, _: &str) -> Result<(), IncludeError> {
        Err(BootWriteError::Write {
            path: PathBuf::from(INCLUDE_FILE),
            source: refused(),
        }
        .into())
    }

    fn write_counter(&mut self, _: u32) -> Result<(), IncludeError> {
        Err(IncludeError::Counter {
            path: PathBuf::from(RESTARTS_FILE),
            source: refused(),
        })
    }

    fn write_auto(&mut self) -> Result<FileChange, IncludeError> {
        Err(WriteError::Write {
            path: PathBuf::from(FILE_NAME),
            source: refused(),
        }
        .into())
    }

    fn clear_old_output(&mut self) -> Result<bool, IncludeError> {
        Err(IncludeError::Settings(StorageError::Read {
            path: PathBuf::from("global.toml"),
            source: refused(),
        }))
    }
}

/// Effects that succeed and are recorded.
#[derive(Default)]
struct Records {
    calls: Vec<String>,
    /// The file and the old place give `auto` already.
    nothing_to_change: bool,
}

impl IncludeIo for Records {
    fn write_include(&mut self, text: &str) -> Result<(), IncludeError> {
        self.calls.push(format!("include {text:?}"));
        Ok(())
    }

    fn write_counter(&mut self, value: u32) -> Result<(), IncludeError> {
        self.calls.push(format!("counter {value}"));
        Ok(())
    }

    fn write_auto(&mut self) -> Result<FileChange, IncludeError> {
        self.calls.push("auto".to_owned());
        Ok(if self.nothing_to_change {
            FileChange::Kept
        } else {
            FileChange::Written
        })
    }

    fn clear_old_output(&mut self) -> Result<bool, IncludeError> {
        self.calls.push("clear".to_owned());
        Ok(!self.nothing_to_change)
    }
}

/// The applied form of `value` with `open`, as `validate` gives it on a
/// machine whose cards this boot does not show any more.
fn applied_with(value: &str, open: Open) -> Applied {
    Applied {
        choice: VideoChoice::parse(value).expect("parse"),
        open,
        include: None,
        notices: Vec::new(),
        monitor: None,
        interlace: true,
    }
}

const HELD: &[String] = &[];

#[test]
fn a_missing_card_falls_back_to_the_rule_with_a_notice() {
    let open = applied_with(
        "card1/HDMI-A-1",
        Open::Named {
            card: Some("card1".to_owned()),
            connector: "HDMI-A-1".to_owned(),
        },
    );
    let other_card = platform(&[("card0", "HDMI-A-1"), ("card0", "VGA-1")]);
    assert_eq!(
        open_plan(&open, &other_card, Some(HELD), RuleOutput::Automatic),
        OpenPlan::Rule {
            notice: Some(
                "The video output card1/HDMI-A-1 is not on this machine. NEPTRON uses Auto."
                    .to_owned()
            )
        },
        "never the connector of the same name on another card"
    );
    let shown = platform(&[("card0", "HDMI-A-1"), ("card1", "HDMI-A-1")]);
    assert_eq!(
        open_plan(&open, &shown, Some(HELD), RuleOutput::Automatic),
        OpenPlan::Named {
            card: "card1".to_owned(),
            connector: "HDMI-A-1".to_owned()
        }
    );
    let no_card = applied_with(
        "Composite-1",
        Open::Named {
            card: None,
            connector: "Composite-1".to_owned(),
        },
    );
    assert_eq!(
        open_plan(&no_card, &shown, Some(HELD), RuleOutput::Hdmi),
        OpenPlan::Rule {
            notice: Some("The video output did not change. This start uses HDMI.".to_owned())
        }
    );
}

/// A Pi 4 in the composite state whose boot shows no HDMI connector, with
/// a DPI connector on the card: the name of the choice is on no card, and
/// the start opens the rule, whose connector choice never takes an analog
/// connector with no EDID.
#[test]
fn a_name_on_no_card_never_opens_a_dpi_connector() {
    let boot_cards = platform(&[("card1", "Composite-1"), ("card1", "DPI-1")]);
    let facts = MachineFacts::of_platform(Model::Pi4, &boot_cards, None, String::new());
    let applied = validate(&VideoChoice::parse("HDMI-A-1").expect("parse"), &facts).expect("valid");
    assert_eq!(
        applied.open,
        Open::Named {
            card: None,
            connector: "HDMI-A-1".to_owned()
        }
    );
    let plan = open_plan(
        &applied,
        &boot_cards,
        None,
        rule_output(Model::Pi4, &boot_cards),
    );
    assert_eq!(
        plan,
        OpenPlan::Rule {
            notice: Some("The video output did not change. This start uses composite.".to_owned())
        }
    );
    for value in ["DPI-1", "card1/DPI-1"] {
        let refused = VideoChoice::parse(value).and_then(|c| validate(&c, &facts));
        assert!(refused.is_err(), "{value}");
    }
    assert!(!matches!(plan, OpenPlan::Named { .. }));
}

#[test]
fn a_board_never_opens_its_dpi_connector_with_no_start_checks() {
    let boot_cards = platform(&[("card1", "HDMI-A-1"), ("card1", "DPI-1")]);
    for model in Model::PI {
        let facts = MachineFacts::of_platform(model, &boot_cards, None, String::new());
        let file = FileRead::Read(b"[video]\noutput = \"vga666\"\nmonitor = \"15khz\"\n".to_vec());
        let start = choose(&file, &facts);
        assert_eq!(start.applied.open, Open::Dpi, "{model:?}");
        let plan = open_plan(
            &start.applied,
            &boot_cards,
            None,
            rule_output(model, &boot_cards),
        );
        let auto = validate(&VideoChoice::Auto, &facts).expect("valid");
        let rule = open_plan(&auto, &boot_cards, None, rule_output(model, &boot_cards));
        assert_eq!(rule, OpenPlan::Rule { notice: None }, "{model:?}");
        let OpenPlan::Rule {
            notice: Some(notice),
        } = plan
        else {
            panic!("{model:?}: {plan:?}");
        };
        assert!(
            notice.starts_with("The video output did not change. This start uses "),
            "{model:?}: {notice}"
        );
    }
}

#[test]
fn a_file_that_does_not_parse_blocks_a_pick_with_its_line() {
    let bad = FileRead::Read(b"[video\noutput = \"auto\"\n".to_vec());
    assert_eq!(
        edit_block(&bad).as_deref(),
        Some("Fix neptron.toml first (line 1).")
    );
    let section = FileRead::Read(b"video = 1\n".to_vec());
    assert_eq!(
        edit_block(&section).as_deref(),
        Some("Fix neptron.toml first: video must be a section, written [video].")
    );
    assert_eq!(edit_block(&FileRead::Missing), None);
    assert_eq!(edit_block(&FileRead::Read(b"# ok\n".to_vec())), None);
}

/// With a held card list that has no names, the card that opens can be
/// another card: a choice with a card prefix takes the rule with a
/// notice, and never opens the name on another card.
#[test]
fn a_prefixed_choice_with_no_names_of_held_cards_takes_the_rule() {
    let shown = platform(&[("card0", "HDMI-A-1"), ("card1", "HDMI-A-1")]);
    let prefixed = applied_with(
        "card1/HDMI-A-1",
        Open::Named {
            card: Some("card1".to_owned()),
            connector: "HDMI-A-1".to_owned(),
        },
    );
    assert_eq!(
        open_plan(&prefixed, &shown, None, RuleOutput::Automatic),
        OpenPlan::Rule {
            notice: Some(gone_notice("card1", "HDMI-A-1"))
        }
    );
    let named = ["card0".to_owned(), "card1".to_owned()];
    assert!(matches!(
        open_plan(&prefixed, &shown, Some(&named), RuleOutput::Automatic),
        OpenPlan::Named { .. }
    ));
}

/// A relaunch after a start that took the safe rule: the include of the
/// boot is still the HDMI form, so the run opens the rule, not
/// `Composite-1`.
#[test]
fn a_relaunch_after_a_start_that_took_the_safe_rule_opens_the_rule() {
    let facts = pi4_hdmi();
    let composite =
        validate(&VideoChoice::parse("Composite-1").expect("parse"), &facts).expect("valid");
    assert_eq!(run_applied(composite, &facts), applied_auto(&facts));
    let hdmi = validate(&VideoChoice::parse("HDMI-A-2").expect("parse"), &facts).expect("valid");
    assert_eq!(
        run_applied(hdmi.clone(), &facts),
        hdmi,
        "the include brings it"
    );
    let pc = MachineFacts::new(Model::Pc, vec![Card::new("card0", &["DP-1"])]);
    let dp = validate(&VideoChoice::parse("DP-1").expect("parse"), &pc).expect("valid");
    assert_eq!(run_applied(dp.clone(), &pc), dp, "no include on a PC");
}

fn named(value: &str) -> VideoChoice {
    VideoChoice::parse(value).expect("parse")
}

/// The hold at power-on resets a named output on every machine. The
/// machine restarts only when the include changes.
#[test]
fn the_hold_at_power_on_resets_a_named_output_on_every_machine() {
    let pc = MachineFacts::new(Model::Pc, vec![Card::new("card0", &["DP-1", "VGA-1"])]);
    let pi3 = MachineFacts::new(Model::Pi3, vec![Card::new("card0", &["HDMI-A-1"])]);
    for (facts, value) in [(&pc, "DP-1"), (&pi3, "HDMI-A-1"), (&pi4_hdmi(), "HDMI-A-1")] {
        assert_eq!(
            power_on_hold(true, 0, &named(value), facts),
            PowerOnHold::Reset {
                include: None,
                restart: RestartKind::App
            },
            "{:?}",
            facts.model
        );
        assert_eq!(
            power_on_hold(true, 0, &VideoChoice::Auto, facts),
            PowerOnHold::Usual,
            "{:?}: auto is the usual recovery",
            facts.model
        );
    }
    let mut composite = pi4_hdmi();
    composite.include = crate::pi_output::COMPOSITE_TEXT.to_owned();
    assert_eq!(
        power_on_hold(true, 0, &VideoChoice::Auto, &composite),
        PowerOnHold::Reset {
            include: applied_auto(&composite).include.map(|f| f.text),
            restart: RestartKind::Machine
        },
        "auto with the composite include, also from a file with an error"
    );
    assert_eq!(
        power_on_hold(false, 0, &named("DP-1"), &pc),
        PowerOnHold::Usual,
        "a relaunch"
    );
    assert!(matches!(
        power_on_hold(true, POWER_ON_RECOVERY_WINDOW_NS, &named("DP-1"), &pc),
        PowerOnHold::Reset { .. }
    ));
    assert_eq!(
        power_on_hold(true, POWER_ON_RECOVERY_WINDOW_NS + 1, &named("DP-1"), &pc),
        PowerOnHold::Usual,
        "after the window"
    );
}

/// A PC with many connectors: the refusal lists them all, so the notice
/// is cut to one line that ends with "See the log.".
#[test]
fn a_long_refusal_notice_is_cut_and_the_log_has_it_whole() {
    let cards: Vec<Card> = (0..4)
        .map(|n| {
            Card::new(
                &format!("card{n}"),
                &["HDMI-A-1", "HDMI-A-2", "DP-1", "DP-2", "DP-3", "VGA-1"],
            )
        })
        .collect();
    let facts = MachineFacts::new(Model::Pc, cards);
    let start = choice_of(
        &ThisStart::Value("DP-9".to_owned()),
        &FileRead::Missing,
        &facts,
    );
    let whole = &start.notices[0].text;
    assert!(whole.chars().count() > NOTICE_MAX_CHARS, "{whole}");
    let notice = fit_notice(whole);
    assert!(notice.chars().count() <= NOTICE_MAX_CHARS, "{notice}");
    assert!(
        notice.ends_with("... The video output is auto. See the log."),
        "{notice}"
    );
    assert!(
        notice.starts_with("neptron.toml: output = \"DP-9\" is not a connector of this machine. Allowed: auto, card0/HDMI-A-1,"),
        "{notice}"
    );
    assert!(!notice.contains('\n'));
    assert_eq!(fit_notice("short."), "short.");
}

/// Each error of the include step names its file and keeps its cause.
#[test]
fn an_error_of_the_include_step_names_its_file() {
    let counter = IncludeError::Counter {
        path: PathBuf::from("/state/video-restarts"),
        source: refused(),
    };
    assert_eq!(
        counter.to_string(),
        "cannot store the restart counter /state/video-restarts: refused"
    );
    let include = IncludeError::from(BootWriteError::Write {
        path: PathBuf::from("/boot/neptron-output.txt"),
        source: refused(),
    });
    assert_eq!(
        include.to_string(),
        "cannot write /boot/neptron-output.txt: refused"
    );
}

#[test]
fn the_interlace_row_shows_for_a_board_that_offers_interlace_on_the_model() {
    use crate::video_output::{Board, MonitorAnswer};
    let vga = VideoChoice::Board {
        board: Board::Vga666,
        monitor: Some(MonitorAnswer::Khz15),
    };
    let file = |text: &str| FileRead::Read(text.as_bytes().to_vec());
    let base = "[video]\noutput = \"vga666\"\nmonitor = \"15khz\"\n";
    for model in [Model::Pi3, Model::Pi4] {
        assert_eq!(interlace_row(&vga, model, &file(base)), Some(true));
        assert_eq!(interlace_row(&vga, model, &FileRead::Missing), Some(true));
        let off = format!("{base}interlace = false\n");
        assert_eq!(interlace_row(&vga, model, &file(&off)), Some(false));
        let bad = format!("{base}interlace = \"off\"\n");
        assert_eq!(interlace_row(&vga, model, &file(&bad)), Some(true));
    }
    assert_eq!(interlace_row(&vga, Model::Pi5, &file(base)), None);
    assert_eq!(
        interlace_row(&VideoChoice::Auto, Model::Pi4, &file(base)),
        None
    );
}

/// The result of start checks that passed for `DPI-1` on `card1`, with
/// the caps of the Pi 4 entry.
fn checked_dpi() -> Result<DpiOpen, DpiRefusal> {
    Ok(DpiOpen {
        card: "card1".to_owned(),
        connector: "DPI-1".to_owned(),
        caps: pi4_dpi_caps(),
        entry: String::new(),
        tree: crate::dpi_start::TreeShown::default(),
        log: Vec::new(),
    })
}

fn pi4_dpi_caps() -> neptron_types::GpuCaps {
    let gpu = neptron_platform::Gpu {
        card: "card1".to_owned(),
        driver: Some("vc4-drm".to_owned()),
        pci_id: None,
        of_compatible: vec!["brcm,bcm2711-vc5".to_owned()],
    };
    neptron_platform::Matrix::builtin()
        .expect("the table")
        .caps_for(&gpu, "DPI")
}

fn vga666_15() -> (MachineFacts, Applied) {
    let cards = platform(&[("card1", "HDMI-A-1"), ("card1", "DPI-1")]);
    let facts = MachineFacts::of_platform(Model::Pi4, &cards, None, String::new());
    let choice = VideoChoice::Board {
        board: crate::video_output::Board::Vga666,
        monitor: Some(MonitorAnswer::Khz15),
    };
    let applied = validate(&choice, &facts).expect("valid");
    (facts, applied)
}

#[test]
fn a_board_opens_its_dpi_connector_only_when_the_start_checks_pass() {
    let (_, applied) = vga666_15();
    let cards = platform(&[("card1", "HDMI-A-1"), ("card1", "DPI-1")]);
    assert_eq!(
        run_plan(
            &applied,
            &cards,
            None,
            RuleOutput::Hdmi,
            Some(&checked_dpi())
        ),
        OpenPlan::Named {
            card: "card1".to_owned(),
            connector: "DPI-1".to_owned()
        }
    );
    let no_table = Err(DpiRefusal::NoClockTable {
        model: Model::Pi4,
        entry: None,
        wanted: "pi4_vc4_dpi",
    });
    assert_eq!(
        run_plan(
            &applied,
            &cards,
            None,
            RuleOutput::Composite,
            Some(&no_table)
        ),
        OpenPlan::Rule {
            notice: Some(
                "NEPTRON cannot use the RGB board on this Pi model. This start uses composite."
                    .to_owned()
            )
        }
    );
    assert_eq!(
        run_plan(
            &applied,
            &cards,
            None,
            RuleOutput::Composite,
            Some(&Err(DpiRefusal::NoConnector))
        ),
        OpenPlan::Rule {
            notice: Some("The video output did not change. This start uses composite.".to_owned())
        }
    );
    let auto = validate(&VideoChoice::Auto, &vga666_15().0).expect("valid");
    assert_eq!(
        run_plan(&auto, &cards, None, RuleOutput::Hdmi, None),
        open_plan(&auto, &cards, None, RuleOutput::Hdmi)
    );
}

#[test]
fn a_board_run_takes_the_caps_and_the_screen_type_of_its_checks() {
    let (_, applied) = vga666_15();
    let presets = Presets::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/monitors"))
        .expect("the presets")
        .0;
    let detected = Detected {
        caps: Some(neptron_platform::UNKNOWN_GPU_CAPS),
        ..Detected::default()
    };
    let checked = checked_dpi();
    let video = board_video(
        &applied,
        Some(&checked),
        Some("card1"),
        Some("DPI-1"),
        "pc_31_120",
        &presets,
        &detected,
    );
    assert_eq!(video.board, Some(MonitorAnswer::Khz15));
    assert_eq!(
        video.monitor, "generic_15",
        "a screen type inside the class"
    );
    let backend = detected.backend_caps("generic_15");
    assert_eq!(
        video.caps,
        crate::dpi_start::board_caps(&backend, checked.as_ref().expect("checked"))
    );
    assert_eq!(video.caps.pclock_grid, pi4_dpi_caps().pclock_grid);
    assert_eq!(video.dpi, Some(("card1".to_owned(), "DPI-1".to_owned())));
    assert_eq!(video.log, None);
    assert_eq!(
        video.check_opened(Some("card1"), "DPI-1", Some("DPI")),
        Ok(())
    );
}

/// The shipped presets of `data/monitors`.
fn shipped_presets() -> Presets {
    Presets::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/monitors"))
        .expect("the monitor folder")
        .0
}

#[test]
fn a_start_that_gives_another_output_drops_the_board_state() {
    let (_, applied) = vga666_15();
    let presets = Presets::default();
    let detected = Detected {
        caps: Some(neptron_platform::UNKNOWN_GPU_CAPS),
        ..Detected::default()
    };
    let checked = checked_dpi();
    for (card, output) in [
        (Some("card1"), Some("HDMI-A-1")),
        (Some("card0"), Some("DPI-1")),
        (None, Some("DPI-1")),
        (Some("card1"), None),
    ] {
        let video = board_video(
            &applied,
            Some(&checked),
            card,
            output,
            "pc_31_120",
            &presets,
            &detected,
        );
        assert_eq!(video.board, None, "{card:?} {output:?}");
        assert_eq!(video.dpi, None);
        assert_eq!(video.monitor, "pc_31_120", "the setting as it is");
        assert_eq!(video.caps, detected.backend_caps("pc_31_120"));
        let log = video.log.clone().expect("a line for the log");
        assert!(log.contains("not the checked DPI-1 on card1"), "{log}");
        let opened = output.unwrap_or("HDMI-A-1");
        let kind = if opened.starts_with("DPI") {
            "DPI"
        } else {
            "HDMI-A"
        };
        assert_eq!(
            video.check_opened(card, opened, Some(kind)).is_err(),
            kind == "DPI",
            "a DPI connector with no board state stops the run: {card:?} {opened}"
        );
    }
    for checked in [None, Some(Err(DpiRefusal::NoConnector))] {
        let video = board_video(
            &applied,
            checked.as_ref(),
            Some("card1"),
            Some("DPI-1"),
            "pc_31_120",
            &presets,
            &detected,
        );
        assert_eq!((video.board, video.log), (None, None));
    }
}

#[test]
fn a_board_run_stops_when_the_display_opens_another_output() {
    let (_, applied) = vga666_15();
    let checked = checked_dpi();
    let detected = Detected::default();
    let video = board_video(
        &applied,
        Some(&checked),
        Some("card1"),
        Some("DPI-1"),
        "auto",
        &shipped_presets(),
        &detected,
    );
    assert_eq!(
        video.check_opened(Some("card1"), "DPI-1", Some("DPI")),
        Ok(())
    );
    for (card, connector, kind) in [
        (Some("card1"), "HDMI-A-1", "HDMI-A"),
        (Some("card2"), "DPI-1", "DPI"),
        (None, "DPI-1", "DPI"),
    ] {
        let err = video.check_opened(card, connector, Some(kind)).unwrap_err();
        assert!(err.contains("not the checked DPI-1 on card1"), "{err}");
    }
}

#[test]
fn a_run_with_no_board_state_stops_when_the_display_opens_a_dpi_connector() {
    let (_, applied) = vga666_15();
    let detected = Detected::default();
    for checked in [None, Some(Err(DpiRefusal::NoConnector))] {
        let video = board_video(
            &applied,
            checked.as_ref(),
            Some("card1"),
            Some("DPI-1"),
            "auto",
            &shipped_presets(),
            &detected,
        );
        let err = video
            .check_opened(Some("card1"), "DPI-1", Some("DPI"))
            .expect_err("no check passed");
        assert!(err.contains("no start check passed"), "{err}");
        assert_eq!(
            video.check_opened(Some("card1"), "HDMI-A-1", Some("HDMI-A")),
            Ok(())
        );
        assert_eq!(video.check_opened(Some("card1"), "HDMI-A-1", None), Ok(()));
    }
}

#[test]
fn a_board_whose_presets_have_no_screen_type_of_its_class_is_dropped() {
    let (_, applied) = vga666_15();
    let checked = checked_dpi();
    let detected = Detected::default();
    let video = board_video(
        &applied,
        Some(&checked),
        Some("card1"),
        Some("DPI-1"),
        "auto",
        &Presets::default(),
        &detected,
    );
    assert_eq!((video.board, video.dpi.clone()), (None, None));
    let log = video.log.clone().expect("a line for the log");
    assert!(log.contains("generic_15"), "{log}");
    assert!(log.contains("the run drives no board"), "{log}");
    assert!(
        video
            .check_opened(Some("card1"), "DPI-1", Some("DPI"))
            .is_err(),
        "the DPI does not run with no board state"
    );
}

#[test]
fn a_board_run_allows_interlace_only_while_its_row_is_on() {
    let boot_cards = platform(&[("card1", "HDMI-A-1")]);
    let facts = MachineFacts::of_platform(Model::Pi4, &boot_cards, None, String::new());
    let board = VideoChoice::Board {
        board: crate::video_output::Board::Vga666,
        monitor: Some(MonitorAnswer::Khz15),
    };
    let file = |text: &str| FileRead::Read(text.as_bytes().to_vec());
    let mut run = RunVideo::new(
        facts.clone(),
        board.clone(),
        &file("[video]\noutput = \"vga666\"\nmonitor = \"15khz\"\n"),
        &boot_cards,
    );
    assert_eq!(run.board, None, "the start checks set it");
    assert!(run.interlace_allowed(), "the run drives no board");
    run.board = Some(MonitorAnswer::Khz15);
    assert!(run.interlace_allowed(), "the row is On");
    run.interlace = Some(false);
    assert!(!run.interlace_allowed(), "the row is Off");
    run.interlace = None;
    assert!(
        !run.interlace_allowed(),
        "no row: no interlace on the model"
    );
    let mut hdmi = RunVideo::new(facts, VideoChoice::Auto, &file(""), &boot_cards);
    hdmi.interlace = Some(false);
    assert!(hdmi.interlace_allowed());
}

#[test]
fn a_rewrite_on_a_board_run_keeps_the_stored_screen_type_that_it_maps() {
    let presets = Presets::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/monitors"))
        .expect("the presets")
        .0;
    let (facts, _) = vga666_15();
    let cards = platform(&[("card1", "HDMI-A-1"), ("card1", "DPI-1")]);
    let file = FileRead::Read(b"[video]\noutput = \"vga666\"\nmonitor = \"15khz\"\n".to_vec());
    let choice = VideoChoice::Board {
        board: crate::video_output::Board::Vga666,
        monitor: Some(MonitorAnswer::Khz15),
    };
    let mut run = RunVideo::new(facts, choice, &file, &cards);
    run.board = Some(MonitorAnswer::Khz15);
    // The setting of the other class, and auto, give generic_15 on this
    // board: the picture of generic_15 does not replace them.
    for stored in ["pc_31_120", "auto"] {
        assert_eq!(
            run.monitor_to_store("generic_15", stored, &presets),
            None,
            "{stored}"
        );
    }
    // A picture of another screen type inside the class is stored.
    assert_eq!(
        run.monitor_to_store("arcade_15", "pc_31_120", &presets),
        Some("arcade_15".to_owned())
    );
    assert_eq!(
        run.monitor_to_store("arcade_15", "generic_15", &presets),
        Some("arcade_15".to_owned())
    );
    // A run with no board stores the picture as before.
    run.board = None;
    assert_eq!(
        run.monitor_to_store("generic_15", "pc_31_120", &presets),
        Some("generic_15".to_owned())
    );
}

#[test]
fn the_place_of_a_board_run_names_the_board_and_the_answer() {
    let cards = platform(&[("card1", "HDMI-A-1"), ("card1", "DPI-1")]);
    let facts = MachineFacts::of_platform(Model::Pi4, &cards, None, String::new());
    let file = FileRead::Read(b"[video]\noutput = \"vga666\"\nmonitor = \"31khz\"\n".to_vec());
    let choice = VideoChoice::Board {
        board: crate::video_output::Board::Vga666,
        monitor: Some(MonitorAnswer::Khz31),
    };
    let mut run = RunVideo::new(facts.clone(), choice, &file, &cards);
    assert_eq!(run.place_identity(), None, "the start checks did not pass");
    run.board = Some(MonitorAnswer::Khz31);
    assert_eq!(run.place_identity().as_deref(), Some("dpi-vga666-31khz"));
    run.board = Some(MonitorAnswer::Khz15);
    assert_eq!(run.place_identity().as_deref(), Some("dpi-vga666-15khz"));

    let scart = VideoChoice::Board {
        board: crate::video_output::Board::Pi2Scart,
        monitor: None,
    };
    let mut run = RunVideo::new(facts.clone(), scart, &file, &cards);
    run.board = Some(MonitorAnswer::Khz15);
    assert_eq!(run.place_identity().as_deref(), Some("dpi-pi2scart-15khz"));

    let mut hdmi = RunVideo::new(facts, VideoChoice::Auto, &file, &cards);
    hdmi.board = Some(MonitorAnswer::Khz15);
    assert_eq!(hdmi.place_identity(), None, "no board choice");
}

/// A refused value of the old place gives `auto` with the notices of the
/// HAT after its Warning.
#[test]
fn a_refused_old_place_value_keeps_the_notices_of_the_hat() {
    let facts = MachineFacts {
        hat: Hat::RgbDual2,
        ..pi4_hdmi()
    };
    let start = choice_of(
        &ThisStart::Value("DPI-1".to_owned()),
        &FileRead::Missing,
        &facts,
    );
    assert_eq!(start.applied, applied_auto(&facts));
    assert_eq!(start.notices.len(), 2, "{:?}", start.notices);
    assert_eq!(start.notices[0].kind, NoticeKind::Warning);
    assert_eq!(start.notices[1].text, RGB_DUAL_2_NOTICE);
}

/// The facts of a Pi 4 whose include drives the VGA666, with an RGB Dual
/// fitted: the swap of the two boards.
fn swapped_to_rgb_dual() -> MachineFacts {
    let vga666 = VideoChoice::Board {
        board: Board::Vga666,
        monitor: Some(MonitorAnswer::Khz15),
    };
    let include = validate(&vga666, &pi4_hdmi())
        .expect("a VGA666 with no HAT")
        .include
        .expect("a Pi")
        .text;
    MachineFacts {
        hat: Hat::RgbDual,
        include,
        ..pi4_hdmi()
    }
}

const VGA666_FILE: &str = "[video]\noutput = \"vga666\"\nmonitor = \"15khz\"\n";

/// The VGA666 include is on disk and an RGB Dual is fitted: the file
/// gives `auto`, and the start writes the `auto` include and restarts.
#[test]
fn a_board_include_with_an_rgb_dual_fitted_writes_auto_and_restarts() {
    let facts = swapped_to_rgb_dual();
    let start = choose(&FileRead::Read(VGA666_FILE.as_bytes().to_vec()), &facts);
    assert_eq!(start.applied, applied_auto(&facts));
    let step = include_step(
        start.applied.include.as_ref(),
        &facts.include,
        0,
        true,
        &mut NoHold,
    );
    let auto_text = applied_auto(&facts).include.expect("a Pi").text;
    assert_eq!(
        step,
        IncludeStep::Restart {
            text: auto_text.clone(),
            counter: 1
        }
    );
    let dir = boot("swap");
    let mut mount = Writable;
    let mut files = BootFiles::new(
        &dir,
        PI_MARKER,
        dir.join("state").join(RESTARTS_FILE),
        dir.join("state"),
        &mut mount,
    );
    let mut log = Vec::new();
    let outcome = carry_out(
        step,
        start.applied,
        &facts,
        RuleOutput::Hdmi,
        &mut files,
        &mut log,
    );
    assert_eq!(outcome, IncludeOutcome::Restart);
    assert_eq!(
        crate::video_output::directive_lines(&crate::boot_write::read_include(&dir)),
        crate::video_output::directive_lines(&auto_text)
    );
    // The folder is the test's own; a failed removal leaves a temp folder.
    let _ = fs::remove_dir_all(&dir);
}

/// In the swap state, a failed write of the include or a spent restart
/// counter ends with a notice and the output rule: the run never opens
/// the DPI from this choice.
#[test]
fn a_swap_that_cannot_restart_takes_the_rule_with_a_notice() {
    let facts = swapped_to_rgb_dual();
    let start = choose(&FileRead::Read(VGA666_FILE.as_bytes().to_vec()), &facts);
    let dir = boot("swap-fails");
    // The include on disk is not read here: a partition with no marker
    // refuses the write.
    fs::remove_file(dir.join(PI_MARKER)).expect("remove");
    let step = include_step(
        start.applied.include.as_ref(),
        &facts.include,
        0,
        true,
        &mut NoHold,
    );
    let mut mount = Writable;
    let mut files = BootFiles::new(
        &dir,
        PI_MARKER,
        dir.join("state").join(RESTARTS_FILE),
        dir.join("state"),
        &mut mount,
    );
    let mut log = Vec::new();
    let failed = carry_out(
        step,
        start.applied.clone(),
        &facts,
        RuleOutput::Hdmi,
        &mut files,
        &mut log,
    );
    let spent = include_step(
        start.applied.include.as_ref(),
        &facts.include,
        crate::video_restart::PRESTART_RESTARTS_MAX,
        true,
        &mut NoHold,
    );
    assert_eq!(spent, IncludeStep::SafeRule(Stopped::Counter));
    let counted = carry_out(
        spent,
        start.applied,
        &facts,
        RuleOutput::Hdmi,
        &mut Refuses,
        &mut log,
    );
    for outcome in [failed, counted] {
        let IncludeOutcome::Run {
            applied,
            notice: Some(_),
        } = &outcome
        else {
            panic!("a run with a notice: {outcome:?}");
        };
        assert_eq!(applied.open, Open::Rule, "{outcome:?}");
        assert!(
            matches!(
                open_plan(applied, &Platform::default(), None, RuleOutput::Hdmi),
                OpenPlan::Rule { .. }
            ),
            "{outcome:?}"
        );
    }
    // The folder is the test's own; a failed removal leaves a temp folder.
    let _ = fs::remove_dir_all(&dir);
}

/// In the swap state, a restart that the start stops (a spent counter, a
/// damaged counter, a launcher with no reboot) still writes the `auto`
/// include, with no restart and no change of the counter. No pin is
/// driven by `auto` and no restart follows, so no loop: the next
/// power-on is safe. The notice says that the pins are off only then.
#[test]
fn a_stopped_swap_writes_the_auto_include_with_no_restart() {
    let facts = swapped_to_rgb_dual();
    let start = choose(&FileRead::Read(VGA666_FILE.as_bytes().to_vec()), &facts);
    let auto_text = applied_auto(&facts).include.expect("a Pi").text;
    let spent = format!("{PRESTART_RESTARTS_MAX}\n");
    let cases = [
        ("spent", Some(spent.as_str()), true),
        ("damaged", Some("two\n"), true),
        ("no-power", None, false),
    ];
    for (name, counter_text, power) in cases {
        let dir = boot(&format!("stopped-{name}"));
        fs::write(dir.join(INCLUDE_FILE), &facts.include).expect("include");
        let counter_path = dir.join("state").join(RESTARTS_FILE);
        if let Some(text) = counter_text {
            fs::write(&counter_path, text).expect("counter");
        }
        let before = fs::read(&counter_path).ok();
        let step = include_step(
            start.applied.include.as_ref(),
            &facts.include,
            counter_value(&read_counter(&counter_path)),
            power,
            &mut NoHold,
        );
        assert!(matches!(step, IncludeStep::SafeRule(_)), "{name}: {step:?}");
        let mut mount = Writable;
        let mut files = BootFiles::new(
            &dir,
            PI_MARKER,
            counter_path.clone(),
            dir.join("state"),
            &mut mount,
        );
        let mut log = Vec::new();
        let outcome = carry_out(
            step,
            start.applied.clone(),
            &facts,
            RuleOutput::Hdmi,
            &mut files,
            &mut log,
        );
        let IncludeOutcome::Run {
            applied,
            notice: Some(notice),
        } = &outcome
        else {
            panic!("{name}: a run with a notice: {outcome:?}");
        };
        assert_eq!(applied.open, Open::Rule, "{name}");
        assert!(notice.contains("This start uses HDMI."), "{name}: {notice}");
        assert!(notice.ends_with(PINS_OFF_SENTENCE), "{name}: {notice}");
        assert_eq!(
            crate::video_output::directive_lines(&crate::boot_write::read_include(&dir)),
            crate::video_output::directive_lines(&auto_text),
            "{name}"
        );
        assert_eq!(fs::read(&counter_path).ok(), before, "{name}: the counter");
        // The folder is the test's own; a failed removal leaves a temp folder.
        let _ = fs::remove_dir_all(&dir);
    }
}

/// In the swap state, a stopped restart whose write of `auto` fails gives
/// the notice of the stopped restart with no word on the pins, and the
/// output rule.
#[test]
fn a_stopped_swap_whose_write_fails_keeps_the_plain_notice() {
    let facts = swapped_to_rgb_dual();
    let start = choose(&FileRead::Read(VGA666_FILE.as_bytes().to_vec()), &facts);
    let cases = [
        (Stopped::Counter, no_effect_notice(RuleOutput::Hdmi)),
        (Stopped::NoPower, did_not_change_notice(RuleOutput::Hdmi)),
    ];
    for (stopped, wanted) in cases {
        let mut log = Vec::new();
        let outcome = carry_out(
            IncludeStep::SafeRule(stopped),
            start.applied.clone(),
            &facts,
            RuleOutput::Hdmi,
            &mut Refuses,
            &mut log,
        );
        assert_eq!(
            outcome,
            IncludeOutcome::Run {
                applied: applied_auto(&facts),
                notice: Some(wanted),
            },
            "{stopped:?}"
        );
        assert!(
            log.iter().any(|line| line.contains("refused")),
            "{stopped:?}: {log:?}"
        );
    }
}

/// A stopped restart whose include on disk drives no pin that the choice
/// does not drive leaves the include as it is: `Refuses` fails any write.
#[test]
fn a_stopped_restart_with_no_extra_pins_writes_nothing() {
    let vga666 = VideoChoice::Board {
        board: Board::Vga666,
        monitor: Some(MonitorAnswer::Khz15),
    };
    let facts = pi4_hdmi();
    let applied = validate(&vga666, &facts).expect("a VGA666 with no HAT");
    for stopped in [Stopped::Counter, Stopped::NoPower] {
        let mut log = Vec::new();
        let outcome = carry_out(
            IncludeStep::SafeRule(stopped),
            applied.clone(),
            &facts,
            RuleOutput::Hdmi,
            &mut Refuses,
            &mut log,
        );
        let IncludeOutcome::Run {
            notice: Some(notice),
            ..
        } = &outcome
        else {
            panic!("a run with a notice: {outcome:?}");
        };
        assert!(!notice.contains(PINS_OFF_SENTENCE), "{stopped:?}: {notice}");
        assert!(
            !log.iter().any(|line| line.contains("refused")),
            "{stopped:?}: {log:?}"
        );
    }
}
