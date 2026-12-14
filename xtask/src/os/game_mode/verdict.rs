//! The output of the guest and of the simulator, taken apart, and the
//! verdict of each case.

use serde_json::Value;

use super::cases::GameCase;

/// The marker of the session state line of the guest.
pub const SESSION_LINE: &str = "game-mode-session";
/// The marker of the video state line of the guest.
pub const VIDEO_LINE: &str = "game-mode-video";
/// The marker of the log line of the guest.
pub const LOG_LINE: &str = "game-mode-log";
/// The marker of a failure of the guest script.
pub const FAIL_LINE: &str = "game-mode-fail";
/// The start of a log line of the frontend that names the mode it chose.
pub const MODE_SET: &str = "mode set:";
/// The start of a log line of the frontend with an error line of the core
/// at the launch of a game that then ran.
pub const CORE_START_ERROR: &str = "the core logged at the launch: ";
/// The first reason of a failed load.
pub const LOAD_FAILED: &str =
    "the core did not load the game: it logged an error at the launch and shows its own screen";
/// Every field of a modeline, in the order of `neptron_types::Modeline`.
pub const MODE_FIELDS: [&str; 13] = [
    "pclock_hz",
    "hactive",
    "hsync_start",
    "hsync_end",
    "htotal",
    "vactive",
    "vsync_start",
    "vsync_end",
    "vtotal",
    "interlace",
    "doublescan",
    "hsync_positive",
    "vsync_positive",
];

/// What the guest of one case printed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GuestOutput {
    /// The reply of `neptronctl session state`.
    pub session: Option<Value>,
    /// The reply of `neptronctl video state`.
    pub video: Option<Value>,
    /// The log lines of the frontend that name the mode it chose.
    pub mode_lines: Vec<String>,
    /// The error lines of the core at the launch, from the log of the
    /// frontend, without [`CORE_START_ERROR`].
    pub core_errors: Vec<String>,
    /// The failure the script reported.
    pub failure: Option<String>,
    /// Each reply line of `neptronctl` as the guest printed it, its marker
    /// first, also one whose JSON does not parse: a failed case shows
    /// what the frontend said, not only what the check read from it.
    pub replies: Vec<String>,
    /// Every other line.
    pub other: Vec<String>,
}

impl GuestOutput {
    /// Takes the guest output apart. A marker line whose JSON does not
    /// parse counts as no reply.
    pub fn parse(text: &str) -> Self {
        let mut out = Self::default();
        for line in text.lines() {
            let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
            if [SESSION_LINE, VIDEO_LINE, LOG_LINE].contains(&word) {
                out.replies.push(line.to_owned());
            }
            match word {
                SESSION_LINE => out.session = serde_json::from_str(rest).ok(),
                VIDEO_LINE => out.video = serde_json::from_str(rest).ok(),
                LOG_LINE => {
                    let lines = serde_json::from_str::<Value>(rest)
                        .ok()
                        .and_then(|v| v["lines"].as_array().cloned())
                        .unwrap_or_default();
                    let lines = lines.iter().filter_map(Value::as_str);
                    out.mode_lines.extend(
                        lines
                            .clone()
                            .filter(|l| l.starts_with(MODE_SET))
                            .map(str::to_owned),
                    );
                    out.core_errors.extend(
                        lines
                            .filter_map(|l| l.strip_prefix(CORE_START_ERROR))
                            .map(str::to_owned),
                    );
                }
                FAIL_LINE => out.failure = Some(rest.to_owned()),
                _ => out.other.push(line.to_owned()),
            }
        }
        out
    }
}

/// The mode of one stored case of the simulator.
#[derive(Debug, Clone, PartialEq)]
pub struct Expected {
    /// The stored case.
    pub case: String,
    /// Its display: the monitor profile the guest must use.
    pub display: String,
    /// The mode its display read back, `None` with no picture.
    pub mode: Option<Value>,
}

/// Takes apart the lines of `screen modeline`.
///
/// # Errors
///
/// The line that is not a mode line of the simulator.
pub fn parse_expected(text: &str) -> Result<Vec<Expected>, String> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| {
            let v: Value = serde_json::from_str(line).map_err(|_| line.to_owned())?;
            let text = |key: &str| v[key].as_str().map(str::to_owned);
            match (text("case"), text("display")) {
                (Some(case), Some(display)) => Ok(Expected {
                    case,
                    display,
                    mode: Some(v["mode"].clone()).filter(|m| !m.is_null()),
                }),
                _ => Err(line.to_owned()),
            }
        })
        .collect()
}

/// The verdict of one case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The game ran and its mode equals the stored case.
    Pass,
    /// Each reason why not.
    Fail(Vec<String>),
    /// The case did not run, and why.
    Skip(String),
}

impl Verdict {
    /// The word of the result line.
    pub fn word(&self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Fail(_) => "FAIL",
            Self::Skip(_) => "SKIP",
        }
    }
}

/// The verdict of `case` from the exit code of its guest script, its
/// output and the mode of its stored case: the game runs with its ROM,
/// the profile is the display of the stored case, and every field of the
/// mode on the wire equals the stored mode, with no tolerance. The game is
/// at the frame of the case or later, and a field that is missing on
/// either side fails.
///
/// A case that fails after the core logged an error at the launch is a
/// failed load, not a wrong mode: the core runs its own error screen
/// (FinalBurn Neo does so for a set with a missing file), so the verdict
/// gives the lines of the core instead of the fields of the mode. A case
/// that passes with such lines still passes.
pub fn judge(case: &GameCase, exit_code: i32, guest: &GuestOutput, expected: &Expected) -> Verdict {
    let mut failures = Vec::new();
    if let Some(failure) = &guest.failure {
        failures.push(failure.clone());
    } else if exit_code != 0 {
        failures.push(format!("the guest script exited with {exit_code}"));
    }
    match &guest.session {
        Some(s) if s["state"] != "running" || s["rom"] != case.rom_path().as_str() => {
            failures.push(format!(
                "the session is {} with {}, not running with {}",
                s["state"],
                s["rom"],
                case.rom_path()
            ));
        }
        Some(s)
            if s["frame"]
                .as_u64()
                .is_none_or(|f| f < u64::from(case.frame)) =>
        {
            failures.push(format!(
                "the session is at frame {}, not at frame {} or later",
                s["frame"], case.frame
            ));
        }
        Some(_) => {}
        None => failures.push("no session state".to_owned()),
    }
    let Some(video) = &guest.video else {
        failures.push("no video state".to_owned());
        return Verdict::Fail(failures);
    };
    if video["profile"] != expected.display.as_str() {
        failures.push(format!(
            "the profile is {}, the screen case {} has {}",
            video["profile"], expected.case, expected.display
        ));
    }
    match (&video["mode"], &expected.mode) {
        (wire, _) if !wire.is_object() => failures.push("no mode on the wire".to_owned()),
        (_, None) => failures.push(format!(
            "the screen case {} shows no picture",
            expected.case
        )),
        (wire, Some(stored)) => failures.extend(
            MODE_FIELDS
                .iter()
                .filter(|field| {
                    wire.get(**field).is_none()
                        || stored.get(**field).is_none()
                        || wire[**field] != stored[**field]
                })
                .map(|field| format!("{field}: wire {}, simulator {}", wire[field], stored[field])),
        ),
    }
    if failures.is_empty() {
        Verdict::Pass
    } else if guest.core_errors.is_empty() {
        Verdict::Fail(failures)
    } else {
        let mut load = vec![LOAD_FAILED.to_owned()];
        load.extend(
            guest
                .core_errors
                .iter()
                .map(|l| format!("the core says: {l}")),
        );
        Verdict::Fail(load)
    }
}

/// A modeline on one line: the clock, the four horizontal values, the
/// four vertical values and the flags.
pub fn modeline_text(mode: &Value) -> String {
    if !mode.is_object() {
        return "none".to_owned();
    }
    let n = |k: &str| mode[k].to_string();
    let mut flags = Vec::new();
    for (key, on, off) in [
        ("interlace", Some("interlace"), None),
        ("doublescan", Some("doublescan"), None),
        ("hsync_positive", Some("+hsync"), Some("-hsync")),
        ("vsync_positive", Some("+vsync"), Some("-vsync")),
    ] {
        let flag = if mode[key] == true { on } else { off };
        flags.extend(flag);
    }
    format!(
        "{} Hz {} {} {} {} / {} {} {} {} {}",
        n("pclock_hz"),
        n("hactive"),
        n("hsync_start"),
        n("hsync_end"),
        n("htotal"),
        n("vactive"),
        n("vsync_start"),
        n("vsync_end"),
        n("vtotal"),
        flags.join(" ")
    )
}

/// The lines that show a failed case: the mode on the wire and the mode of
/// the stored case, the choice of the frontend, each reply of the guest as
/// it printed it, and the other lines of the guest.
pub fn failure_details(guest: &GuestOutput, stored: &Expected) -> Vec<String> {
    let wire = guest.video.as_ref().map_or(&Value::Null, |v| &v["mode"]);
    let simulator = stored.mode.as_ref().unwrap_or(&Value::Null);
    let mut details = vec![
        format!("wire:      {}", modeline_text(wire)),
        format!("simulator: {}", modeline_text(simulator)),
    ];
    details.extend(guest.mode_lines.iter().map(|l| format!("frontend:  {l}")));
    details.extend(guest.replies.iter().map(|l| format!("reply:     {l}")));
    details.extend(guest.other.iter().map(|l| format!("guest:     {l}")));
    details
}

/// The counts of a run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    /// Cases that passed.
    pub passed: usize,
    /// Cases that failed.
    pub failed: usize,
    /// Cases that were skipped.
    pub skipped: usize,
}

impl Counts {
    /// The counts of `verdicts`.
    pub fn of(verdicts: &[Verdict]) -> Self {
        let mut c = Self::default();
        for v in verdicts {
            match v {
                Verdict::Pass => c.passed += 1,
                Verdict::Fail(_) => c.failed += 1,
                Verdict::Skip(_) => c.skipped += 1,
            }
        }
        c
    }

    /// The summary line of a run on `arch`.
    pub fn line(&self, arch: &str) -> String {
        format!(
            "game-mode-check on {arch}: {} cases, {} passed, {} failed, {} skipped",
            self.passed + self.failed + self.skipped,
            self.passed,
            self.failed,
            self.skipped
        )
    }

    /// The run succeeds when no case failed, also when every case was
    /// skipped.
    pub fn success(&self) -> bool {
        self.failed == 0
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::cases::CASES;
    use super::*;

    fn wire_mode() -> Value {
        json!({
            "doublescan": false, "hactive": 1520, "hsync_end": 1718, "hsync_positive": false,
            "hsync_start": 1575, "htotal": 1938, "interlace": false, "pclock_hz": 30393000,
            "vactive": 224, "vsync_end": 239, "vsync_positive": false, "vsync_start": 236,
            "vtotal": 265
        })
    }

    fn expected() -> Expected {
        Expected {
            case: "neogeo-generic_15".into(),
            display: "generic_15".into(),
            mode: Some(wire_mode()),
        }
    }

    fn running() -> GuestOutput {
        GuestOutput {
            session: Some(
                json!({"core": "fbneo", "frame": 121, "rom": "neogeo/mslugx.zip", "state": "running"}),
            ),
            video: Some(json!({"mode": wire_mode(), "profile": "generic_15", "switch_count": 1})),
            ..GuestOutput::default()
        }
    }

    #[test]
    fn the_guest_output_is_taken_apart() {
        let text = format!(
            "boot line\n{SESSION_LINE} {}\n{VIDEO_LINE} {}\n\
             {LOG_LINE} {{\"lines\":[\"guard: GoodBoot\",\"mode set: Chosen {{ index: 0 }}\"]}}\n\
             {FAIL_LINE} the game did not start\n{VIDEO_LINE} {{broken\n",
            json!({"state": "running"}),
            json!({"profile": "generic_15"}),
        );
        let out = GuestOutput::parse(&text);
        assert_eq!(out.session, Some(json!({"state": "running"})));
        assert_eq!(out.video, None, "the broken line is the last video line");
        assert_eq!(out.mode_lines, ["mode set: Chosen { index: 0 }"]);
        assert_eq!(out.failure.as_deref(), Some("the game did not start"));
        assert_eq!(out.other, ["boot line"]);
    }

    #[test]
    fn the_error_lines_of_the_core_at_the_launch_are_taken_apart() {
        let text = format!(
            "{LOG_LINE} {{\"lines\":[\"{CORE_START_ERROR}ROM 089-v1.v1 is required\",\
             \"guard: GoodBoot\"]}}\n"
        );
        let out = GuestOutput::parse(&text);
        assert_eq!(out.core_errors, ["ROM 089-v1.v1 is required"]);
        assert!(out.mode_lines.is_empty());
    }

    /// The mode of the error screen of the core differs from the mode of
    /// the game: the verdict names the failed load and the words of the
    /// core, not the fields of the mode.
    #[test]
    fn a_wrong_mode_after_an_error_of_the_core_is_a_failed_load() {
        let mut guest = running();
        guest.video.as_mut().unwrap()["mode"]["vactive"] = json!(480);
        guest.core_errors = vec!["ROM 089-v1.v1 is required".into()];
        assert_eq!(
            judge(&CASES[0], 0, &guest, &expected()),
            Verdict::Fail(vec![
                LOAD_FAILED.into(),
                "the core says: ROM 089-v1.v1 is required".into(),
            ])
        );
    }

    #[test]
    fn an_equal_mode_after_an_error_of_the_core_passes() {
        let mut guest = running();
        guest.core_errors = vec!["a harmless line".into()];
        assert_eq!(judge(&CASES[0], 0, &guest, &expected()), Verdict::Pass);
    }

    #[test]
    fn the_lines_of_the_simulator_are_taken_apart() {
        let text = format!(
            "{}\n{}\n",
            json!({"case": "a", "display": "generic_15", "mode": wire_mode()}),
            json!({"case": "b", "display": "ntsc", "mode": null}),
        );
        let lines = parse_expected(&text).unwrap();
        assert_eq!(lines[0].mode, Some(wire_mode()));
        assert_eq!(lines[1].display, "ntsc");
        assert_eq!(lines[1].mode, None);
        assert_eq!(parse_expected("not json").unwrap_err(), "not json");
        assert!(parse_expected("{\"case\":\"a\"}").is_err());
    }

    #[test]
    fn an_equal_mode_passes() {
        assert_eq!(judge(&CASES[0], 0, &running(), &expected()), Verdict::Pass);
    }

    #[test]
    fn each_field_that_differs_fails_with_both_values() {
        for field in MODE_FIELDS {
            let mut guest = running();
            let value = &mut guest.video.as_mut().unwrap()["mode"][field];
            let changed = match &*value {
                Value::Bool(b) => json!(!*b),
                other => json!(other.as_u64().unwrap() + 1),
            };
            *value = changed;
            let Verdict::Fail(failures) = judge(&CASES[0], 0, &guest, &expected()) else {
                panic!("{field} passed");
            };
            assert_eq!(failures.len(), 1, "{failures:?}");
            assert!(
                failures[0].starts_with(&format!("{field}: wire ")),
                "{failures:?}"
            );
            assert!(failures[0].contains(", simulator "), "{failures:?}");
        }
    }

    #[test]
    fn a_field_missing_on_either_side_fails() {
        let mut guest = running();
        guest.video.as_mut().unwrap()["mode"]
            .as_object_mut()
            .unwrap()
            .remove("doublescan");
        let mut stored = expected();
        stored
            .mode
            .as_mut()
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove("doublescan");
        assert_eq!(
            judge(&CASES[0], 0, &guest, &stored),
            Verdict::Fail(vec!["doublescan: wire null, simulator null".into()])
        );
        assert_eq!(
            judge(&CASES[0], 0, &running(), &stored),
            Verdict::Fail(vec!["doublescan: wire false, simulator null".into()])
        );
    }

    #[test]
    fn a_game_before_the_frame_of_the_case_fails() {
        for frame in [json!(119), Value::Null] {
            let mut guest = running();
            guest.session.as_mut().unwrap()["frame"] = frame.clone();
            assert_eq!(
                judge(&CASES[0], 0, &guest, &expected()),
                Verdict::Fail(vec![format!(
                    "the session is at frame {frame}, not at frame 120 or later"
                )])
            );
        }
        let mut guest = running();
        guest.session.as_mut().unwrap()["frame"] = json!(120);
        assert_eq!(judge(&CASES[0], 0, &guest, &expected()), Verdict::Pass);
    }

    #[test]
    fn a_sync_value_one_pixel_off_fails() {
        let mut guest = running();
        guest.video.as_mut().unwrap()["mode"]["hsync_start"] = json!(1576);
        assert_eq!(
            judge(&CASES[0], 0, &guest, &expected()),
            Verdict::Fail(vec!["hsync_start: wire 1576, simulator 1575".into()])
        );
    }

    #[test]
    fn another_profile_fails() {
        let mut guest = running();
        guest.video.as_mut().unwrap()["profile"] = json!("pc_31_120");
        let Verdict::Fail(failures) = judge(&CASES[0], 0, &guest, &expected()) else {
            panic!("passed");
        };
        assert_eq!(
            failures,
            ["the profile is \"pc_31_120\", the screen case neogeo-generic_15 has generic_15"]
        );
    }

    #[test]
    fn a_game_that_does_not_run_fails() {
        let mut guest = running();
        guest.session = Some(json!({"state": "idle", "rom": null}));
        let Verdict::Fail(failures) = judge(&CASES[0], 0, &guest, &expected()) else {
            panic!("passed");
        };
        assert!(
            failures[0].contains("not running with neogeo/mslugx.zip"),
            "{failures:?}"
        );
        let other_rom = GuestOutput {
            session: Some(json!({"state": "running", "rom": "arcade/mslugx.zip"})),
            ..running()
        };
        assert!(matches!(
            judge(&CASES[0], 0, &other_rom, &expected()),
            Verdict::Fail(_)
        ));
    }

    #[test]
    fn a_failure_of_the_script_no_state_and_no_mode_fail() {
        let guest = GuestOutput {
            failure: Some("the game did not start".into()),
            ..GuestOutput::default()
        };
        assert_eq!(
            judge(&CASES[0], 1, &guest, &expected()),
            Verdict::Fail(vec![
                "the game did not start".into(),
                "no session state".into(),
                "no video state".into(),
            ])
        );
        let mut no_mode = running();
        no_mode.video.as_mut().unwrap()["mode"] = Value::Null;
        assert_eq!(
            judge(&CASES[0], 0, &no_mode, &expected()),
            Verdict::Fail(vec!["no mode on the wire".into()])
        );
        let dark = Expected {
            mode: None,
            ..expected()
        };
        assert_eq!(
            judge(&CASES[0], 0, &running(), &dark),
            Verdict::Fail(vec![
                "the screen case neogeo-generic_15 shows no picture".into()
            ])
        );
        assert_eq!(
            judge(&CASES[0], 137, &running(), &expected()),
            Verdict::Fail(vec!["the guest script exited with 137".into()])
        );
    }

    /// A reply that the check cannot read as a session still shows as the
    /// guest printed it: the verdict alone says only that the session is
    /// null.
    #[test]
    fn a_failed_case_prints_the_raw_replies_of_the_guest() {
        let session = r#"{"error":"no_session","message":"no game runs"}"#;
        let text = format!(
            "{SESSION_LINE} {session}\n{VIDEO_LINE} {{broken\n\
             {LOG_LINE} {{\"lines\":[\"relaunch: the relaunch file is not valid\"]}}\n\
             kernel line\n"
        );
        let guest = GuestOutput::parse(&text);
        let Verdict::Fail(failures) = judge(&CASES[0], 0, &guest, &expected()) else {
            panic!("passed");
        };
        assert!(
            failures[0].starts_with("the session is null with null"),
            "{failures:?}"
        );
        let details = failure_details(&guest, &expected());
        assert_eq!(
            details,
            [
                "wire:      none".to_owned(),
                format!("simulator: {}", modeline_text(&wire_mode())),
                format!("reply:     {SESSION_LINE} {session}"),
                format!("reply:     {VIDEO_LINE} {{broken"),
                format!(
                    "reply:     {LOG_LINE} {{\"lines\":[\"relaunch: the relaunch file is not valid\"]}}"
                ),
                "guest:     kernel line".to_owned(),
            ]
        );
    }

    #[test]
    fn a_modeline_prints_on_one_line_with_its_flags() {
        assert_eq!(
            modeline_text(&wire_mode()),
            "30393000 Hz 1520 1575 1718 1938 / 224 236 239 265 -hsync -vsync"
        );
        let mut m = wire_mode();
        m["interlace"] = json!(true);
        m["hsync_positive"] = json!(true);
        assert!(modeline_text(&m).ends_with("265 interlace +hsync -vsync"));
        assert_eq!(modeline_text(&Value::Null), "none");
    }

    #[test]
    fn the_summary_counts_and_a_run_with_every_case_skipped_succeeds() {
        let skipped = vec![Verdict::Skip("no sets folder".into()); 4];
        let c = Counts::of(&skipped);
        assert!(c.success());
        assert_eq!(
            c.line("aarch64"),
            "game-mode-check on aarch64: 4 cases, 0 passed, 0 failed, 4 skipped"
        );
        let mixed = [
            Verdict::Pass,
            Verdict::Fail(vec!["x".into()]),
            Verdict::Skip("y".into()),
        ];
        let c = Counts::of(&mixed);
        assert_eq!(
            c,
            Counts {
                passed: 1,
                failed: 1,
                skipped: 1
            }
        );
        assert!(!c.success());
        assert_eq!(
            [Verdict::Pass.word(), mixed[1].word(), mixed[2].word()],
            ["PASS", "FAIL", "SKIP"]
        );
    }
}
