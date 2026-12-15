//! Runs the neptronctl binary against a server on a Unix socket in a
//! temporary directory, and checks its output and its exit code.

#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::{Command as Process, Output};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::Duration;

use neptron_ipc::{
    CanvasSize, ClockReadBack, ClockStepArgs, ControlListener, ErrorBody, ErrorCode, FrameReached,
    GpuStats, Handler, InputScriptArgs, OutputReport, Screenshot, ScreenshotArgs, ScriptQueued,
    Stats, UiTree, WaitArgs, serve_stream,
};
use serde_json::Value;

struct Fixture;

impl Handler for Fixture {
    fn server_name(&self) -> &str {
        "cli fixture"
    }

    fn clock_step(&mut self, args: ClockStepArgs) -> Result<FrameReached, ErrorBody> {
        Ok(FrameReached {
            frame: u64::from(args.frames) + 100,
        })
    }

    fn screenshot(&mut self, args: ScreenshotArgs) -> Result<Screenshot, ErrorBody> {
        Ok(Screenshot {
            stage: args.stage,
            width: 1,
            height: 1,
            png: vec![0x89, b'P', b'N', b'G', 0, 1, 2],
        })
    }

    fn output(&mut self) -> Result<OutputReport, ErrorBody> {
        Ok(OutputReport {
            model: "pi4".into(),
            include: None,
            board: None,
            card: Some("card1".into()),
            connector: Some("DPI-1".into()),
            mode: None,
            line_rate_mhz: None,
            field_rate_mhz: None,
            clock: Some(ClockReadBack {
                rate_hz: 6_400_000,
                parent: "osc".into(),
            }),
            clock_error: None,
            rp1_dpi: None,
            kernel_log_error: None,
        })
    }

    fn stats(&mut self) -> Result<Stats, ErrorBody> {
        Ok(Stats {
            frames_presented: 6776,
            frames_dropped: 0,
            frames_repeated: 1,
            audio_underruns: 59,
            audio_queued_frames: 1303,
            input_to_frame_ns: 42_198_864,
            fields_missed: Some(1068),
            late_frames: Some(2100),
            late_flips: Some(3),
            gpu: Some(GpuStats {
                samples: 600,
                core_p50_ns: Some(3_000_000),
                core_p99_ns: Some(3_400_000),
                compose_p50_ns: 1_100_000,
                compose_p99_ns: 1_300_000,
                gap_p50_ns: Some(40_000),
                gap_p99_ns: Some(90_000),
                span_p50_ns: Some(4_150_000),
                span_p99_ns: Some(4_700_000),
            }),
        })
    }

    fn ui_tree(&mut self) -> Result<UiTree, ErrorBody> {
        Ok(UiTree {
            screen: "home".into(),
            focused: None,
            rows: Vec::new(),
            canvas: Some(CanvasSize {
                width: 240,
                height: 320,
            }),
        })
    }

    fn input_script(&mut self, args: InputScriptArgs) -> Result<ScriptQueued, ErrorBody> {
        Ok(ScriptQueued {
            start_frame: 5,
            events: u32::try_from(args.events.len()).unwrap(),
        })
    }
}

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("nctl-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        // Cleanup is best effort: a leftover directory does not change a
        // test result.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs neptronctl with `args` against a server that serves one connection.
fn run_with_server(dir: &TempDir, args: &[&str]) -> Output {
    let socket = dir.path("c.sock");
    let listener = ControlListener::bind(&socket).unwrap();
    let server = thread::spawn(move || {
        let stream = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        serve_stream(&stream, &mut Fixture).unwrap();
    });
    let output = neptronctl(&socket, args);
    server.join().unwrap();
    output
}

fn neptronctl(socket: &std::path::Path, args: &[&str]) -> Output {
    Process::new(env!("CARGO_BIN_EXE_neptronctl"))
        .env("NEPTRON_CONTROL_SOCKET", socket)
        .args(args)
        .output()
        .unwrap()
}

fn json(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).unwrap()
}

#[test]
fn a_reply_prints_its_data_as_one_json_line() {
    let dir = TempDir::new();
    let out = run_with_server(&dir, &["clock", "step", "3"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "{\"frame\":103}\n");
    assert!(out.stderr.is_empty());
}

/// The stats of this version print every field of the newest protocol,
/// the late pacing counters too.
#[test]
fn stats_print_the_late_pacing_counters() {
    let dir = TempDir::new();
    let out = run_with_server(&dir, &["stats"]);
    assert_eq!(out.status.code(), Some(0), "{:?}", out);
    let stats = json(&out.stdout);
    assert_eq!(stats["late_frames"], 2100, "{stats}");
    assert_eq!(stats["late_flips"], 3, "{stats}");
    assert_eq!(stats["fields_missed"], 1068, "{stats}");
}

/// The stats print the GPU times of protocol version 6.
#[test]
fn stats_print_the_gpu_times() {
    let dir = TempDir::new();
    let out = run_with_server(&dir, &["stats"]);
    assert_eq!(out.status.code(), Some(0), "{:?}", out);
    let gpu = &json(&out.stdout)["gpu"];
    assert_eq!(gpu["samples"], 600, "{gpu}");
    assert_eq!(gpu["compose_p50_ns"], 1_100_000, "{gpu}");
    assert_eq!(gpu["gap_p99_ns"], 90_000, "{gpu}");
    assert_eq!(gpu["span_p50_ns"], 4_150_000, "{gpu}");
}

/// The tree prints the size of the canvas that its row bounds are in.
#[test]
fn the_tree_prints_the_canvas_size() {
    let dir = TempDir::new();
    let out = run_with_server(&dir, &["ui", "tree"]);
    assert_eq!(out.status.code(), Some(0), "{:?}", out);
    let tree = json(&out.stdout);
    assert_eq!(tree["canvas"]["width"], 240, "{tree}");
    assert_eq!(tree["canvas"]["height"], 320, "{tree}");
}

#[test]
fn hello_names_the_server() {
    let dir = TempDir::new();
    let out = run_with_server(&dir, &["hello"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        json(&out.stdout),
        serde_json::json!({"protocol": 7, "server": "cli fixture"})
    );
}

#[test]
fn the_socket_flag_wins_over_the_environment() {
    let dir = TempDir::new();
    let socket = dir.path("c.sock");
    let listener = ControlListener::bind(&socket).unwrap();
    let server = thread::spawn(move || {
        let stream = listener.accept().unwrap();
        serve_stream(&stream, &mut Fixture).unwrap();
    });
    let out = neptronctl(
        &dir.path("missing.sock"),
        &["--socket", socket.to_str().unwrap(), "hello"],
    );
    server.join().unwrap();
    assert_eq!(out.status.code(), Some(0));
}

#[test]
fn a_screenshot_is_written_to_the_local_file() {
    let dir = TempDir::new();
    let png = dir.path("shot.png");
    let out = run_with_server(&dir, &["screenshot", "ui", "--out", png.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{:?}", out);
    assert_eq!(
        std::fs::read(&png).unwrap(),
        [0x89, b'P', b'N', b'G', 0, 1, 2]
    );
    let summary = json(&out.stdout);
    assert_eq!(summary["stage"], "ui");
    assert_eq!(summary["bytes"], 7);
}

#[test]
fn an_input_script_is_read_from_a_local_file() {
    let dir = TempDir::new();
    let script = dir.path("script.json");
    std::fs::write(
        &script,
        r#"[{"frame":0,"port":0,"control":"a","value":1},{"frame":1,"port":0,"control":"a","value":0}]"#,
    )
    .unwrap();
    let out = run_with_server(&dir, &["input", "script", script.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{:?}", out);
    assert_eq!(
        json(&out.stdout),
        serde_json::json!({"start_frame": 5, "events": 2})
    );
}

#[test]
fn output_prints_the_video_output_as_one_json_line() {
    let dir = TempDir::new();
    let out = run_with_server(&dir, &["output"]);
    assert_eq!(out.status.code(), Some(0), "{:?}", out);
    let reply = json(&out.stdout);
    assert_eq!(reply["model"], "pi4");
    assert_eq!(reply["connector"], "DPI-1");
    assert_eq!(
        reply["clock"],
        serde_json::json!({"rate_hz": 6_400_000, "parent": "osc"})
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).lines().count(), 1);
}

#[test]
fn a_server_error_exits_with_one_and_prints_the_code() {
    let dir = TempDir::new();
    let out = run_with_server(&dir, &["video", "state"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(json(&out.stderr)["error"]["code"], "unavailable");
}

#[test]
fn a_usage_error_exits_with_two() {
    let dir = TempDir::new();
    let out = neptronctl(&dir.path("c.sock"), &["clock", "step"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(json(&out.stderr)["error"]["code"], "usage");
}

#[test]
fn a_missing_socket_exits_with_three() {
    let dir = TempDir::new();
    let out = neptronctl(&dir.path("c.sock"), &["hello"]);
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(json(&out.stderr)["error"]["code"], "connect");
}

#[test]
fn a_server_that_never_answers_exits_with_four() {
    let dir = TempDir::new();
    let socket = dir.path("c.sock");
    let listener = ControlListener::bind(&socket).unwrap();
    let server = thread::spawn(move || {
        let stream = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        // Hold the connection open without an answer until the client
        // gives up and closes it.
        let mut sink = Vec::new();
        std::io::Read::read_to_end(&mut &stream, &mut sink).unwrap();
    });
    let out = neptronctl(&socket, &["--timeout-ms", "50", "hello"]);
    server.join().unwrap();
    assert_eq!(out.status.code(), Some(4));
    assert_eq!(json(&out.stderr)["error"]["code"], "no_response");
}

/// Accepts one connection, reads one line, answers with `answer` and
/// closes the connection.
fn answer_once(dir: &TempDir, answer: &'static [u8]) -> (PathBuf, thread::JoinHandle<()>) {
    let socket = dir.path("c.sock");
    let listener = ControlListener::bind(&socket).unwrap();
    let server = thread::spawn(move || {
        let stream = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let mut line = String::new();
        std::io::BufRead::read_line(&mut std::io::BufReader::new(&stream), &mut line).unwrap();
        std::io::Write::write_all(&mut &stream, answer).unwrap();
    });
    (socket, server)
}

#[test]
fn a_broken_reply_exits_with_four() {
    let dir = TempDir::new();
    let (socket, server) = answer_once(&dir, b"this is not json\n");
    let out = neptronctl(&socket, &["hello"]);
    server.join().unwrap();
    assert_eq!(out.status.code(), Some(4));
    assert_eq!(json(&out.stderr)["error"]["code"], "protocol");
}

#[test]
fn a_connection_closed_before_the_reply_exits_with_four() {
    let dir = TempDir::new();
    let (socket, server) = answer_once(&dir, b"");
    let out = neptronctl(&socket, &["hello"]);
    server.join().unwrap();
    assert_eq!(out.status.code(), Some(4));
    assert_eq!(json(&out.stderr)["error"]["code"], "transport");
}

/// A run of the frontend that ends: it answers a wait with `unavailable`,
/// as a run does at a relaunch.
struct Ending;

impl Handler for Ending {
    fn server_name(&self) -> &str {
        "ending run"
    }

    fn wait(&mut self, _args: WaitArgs) -> Result<FrameReached, ErrorBody> {
        Err(ErrorBody::new(ErrorCode::Unavailable, "the run has ended"))
    }
}

/// The next run of the frontend: its wait holds at once.
struct NextRun;

impl Handler for NextRun {
    fn server_name(&self) -> &str {
        "next run"
    }

    fn wait(&mut self, _args: WaitArgs) -> Result<FrameReached, ErrorBody> {
        Ok(FrameReached { frame: 3 })
    }
}

/// Binds `socket`, serves one connection with `handler`, and removes the
/// socket file, as a run of the frontend does when it ends.
fn serve_one_run(socket: &std::path::Path, handler: &mut dyn Handler) {
    let listener = ControlListener::bind(socket).unwrap();
    let stream = listener.accept().unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    serve_stream(&stream, handler).unwrap();
}

#[test]
fn a_wait_holds_across_a_relaunch_of_the_frontend() {
    let dir = TempDir::new();
    let socket = dir.path("c.sock");
    // The client starts before any run binds the socket, as right after a
    // relaunch, and then meets the end of one run and the next run.
    let client = Process::new(env!("CARGO_BIN_EXE_neptronctl"))
        .env("NEPTRON_CONTROL_SOCKET", &socket)
        .args(["wait", "frame", "3", "--within-ms", "20000"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let runs = thread::spawn(move || {
        serve_one_run(&socket, &mut Ending);
        serve_one_run(&socket, &mut NextRun);
    });
    let out = client.wait_with_output().unwrap();
    // A client that gives up leaves the runs waiting for a connection, so
    // the check of its output comes before the join.
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert_eq!(json(&out.stdout)["frame"], 3);
    runs.join().unwrap();
}

#[test]
fn a_wait_with_no_frontend_exits_with_three_after_its_time() {
    let dir = TempDir::new();
    let out = neptronctl(
        &dir.path("c.sock"),
        &["wait", "frame", "1", "--within-ms", "300"],
    );
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(json(&out.stderr)["error"]["code"], "connect");
}

#[test]
fn a_zero_timeout_exits_with_two() {
    let dir = TempDir::new();
    let out = neptronctl(&dir.path("c.sock"), &["--timeout-ms", "0", "hello"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(json(&out.stderr)["error"]["code"], "usage");
}

#[test]
fn a_screenshot_that_cannot_be_written_exits_with_five() {
    let dir = TempDir::new();
    let png = dir.path("missing").join("shot.png");
    let out = run_with_server(&dir, &["screenshot", "ui", "--out", png.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(5));
    assert_eq!(json(&out.stderr)["error"]["code"], "file");
}

#[test]
fn a_missing_local_file_exits_with_five() {
    let dir = TempDir::new();
    let out = neptronctl(
        &dir.path("c.sock"),
        &["input", "script", dir.path("none.json").to_str().unwrap()],
    );
    assert_eq!(out.status.code(), Some(5));
    assert_eq!(json(&out.stderr)["error"]["code"], "file");
}

fn monitors_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/monitors")
}

#[test]
fn a_selftest_dry_run_prints_the_plan_and_sets_no_mode() {
    let dir = TempDir::new();
    let out = neptronctl(
        &dir.path("c.sock"),
        &[
            "selftest",
            "video",
            "--profile",
            "pc_31_120",
            "--monitors",
            monitors_dir().to_str().unwrap(),
            "--sysfs",
            dir.path("no-sysfs").to_str().unwrap(),
            "--report",
            dir.path("r.json").to_str().unwrap(),
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let report = json(&std::fs::read(dir.path("r.json")).unwrap());
    assert_eq!(report["dry_run"], true);
    assert_eq!(report["profile"]["id"], "pc_31_120");
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("dry run, no mode is set"), "{text}");
    assert!(text.contains("Profile pc_31_120 (preset)"), "{text}");
    assert!(text.contains("480p"), "{text}");
}

#[test]
fn a_selftest_with_a_missing_preset_exits_with_six() {
    let dir = TempDir::new();
    let out = neptronctl(
        &dir.path("c.sock"),
        &[
            "selftest",
            "video",
            "--profile",
            "no_such_monitor",
            "--monitors",
            monitors_dir().to_str().unwrap(),
        ],
    );
    assert_eq!(out.status.code(), Some(6));
    assert_eq!(json(&out.stderr)["error"]["code"], "selftest_setup");
}

#[test]
fn a_selftest_report_that_cannot_be_written_exits_with_five() {
    let dir = TempDir::new();
    let out = neptronctl(
        &dir.path("c.sock"),
        &[
            "selftest",
            "video",
            "--profile",
            "ntsc",
            "--monitors",
            monitors_dir().to_str().unwrap(),
            "--report",
            dir.path("missing").join("r.json").to_str().unwrap(),
        ],
    );
    assert_eq!(out.status.code(), Some(5));
    assert_eq!(json(&out.stderr)["error"]["code"], "file");
}

fn selftest(dir: &TempDir, extra: &[&str]) -> Output {
    let monitors = monitors_dir();
    let sysfs = dir.path("no-sysfs");
    let report = dir.path("r.json");
    let mut args = vec![
        "selftest",
        "video",
        "--profile",
        "pc_31_120",
        "--monitors",
        monitors.to_str().unwrap(),
        "--sysfs",
        sysfs.to_str().unwrap(),
        "--report",
        report.to_str().unwrap(),
        "--device",
        "/nonexistent/card0",
    ];
    args.extend_from_slice(extra);
    neptronctl(&dir.path("c.sock"), &args)
}

#[test]
fn a_selftest_dry_run_prints_the_confirmation_to_add() {
    let dir = TempDir::new();
    let out = selftest(&dir, &[]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.contains("--i-have-checked-the-monitor pc_31_120"),
        "{text}"
    );
}

#[test]
fn a_selftest_confirmation_must_name_the_profile() {
    let dir = TempDir::new();
    let out = selftest(&dir, &["--i-have-checked-the-monitor", "ntsc"]);
    assert_eq!(out.status.code(), Some(6), "{out:?}");
    let error = json(&out.stderr);
    assert_eq!(error["error"]["code"], "selftest_setup");
    assert!(
        error["error"]["message"]
            .as_str()
            .unwrap()
            .contains("\"pc_31_120\"")
    );
    assert!(!dir.path("r.json").exists(), "a refused run writes nothing");
}

#[test]
fn a_selftest_refuses_while_the_frontend_answers() {
    let dir = TempDir::new();
    let socket = dir.path("c.sock");
    let _listener = ControlListener::bind(&socket).unwrap();
    let out = selftest(&dir, &["--i-have-checked-the-monitor", "pc_31_120"]);
    assert_eq!(out.status.code(), Some(6), "{out:?}");
    let message = json(&out.stderr)["error"]["message"].to_string();
    assert!(message.contains("control socket"), "{message}");
}

#[cfg(not(all(feature = "kms", target_os = "linux")))]
#[test]
fn a_selftest_without_kms_says_so() {
    let dir = TempDir::new();
    let out = selftest(&dir, &["--i-have-checked-the-monitor", "pc_31_120"]);
    assert_eq!(out.status.code(), Some(6), "{out:?}");
    let message = json(&out.stderr)["error"]["message"].to_string();
    assert!(message.contains("no KMS backend"), "{message}");
}

#[cfg(all(feature = "kms", target_os = "linux"))]
#[test]
fn a_selftest_on_a_missing_device_exits_with_six() {
    let dir = TempDir::new();
    let out = selftest(&dir, &["--i-have-checked-the-monitor", "pc_31_120"]);
    assert_eq!(out.status.code(), Some(6), "{out:?}");
    assert_eq!(json(&out.stderr)["error"]["code"], "selftest_device");
}

#[test]
fn a_selftest_refuses_a_device_of_another_card() {
    let dir = TempDir::new();
    let tree = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/neptron-platform/tests/fixtures/sysfs/i3_6100t_vga");
    let out = neptronctl(
        &dir.path("c.sock"),
        &[
            "selftest",
            "video",
            "--profile",
            "pc_31_120",
            "--monitors",
            monitors_dir().to_str().unwrap(),
            "--sysfs",
            tree.to_str().unwrap(),
            "--report",
            dir.path("r.json").to_str().unwrap(),
            "--device",
            "/nonexistent/card1",
            "--i-have-checked-the-monitor",
            "pc_31_120",
        ],
    );
    assert_eq!(out.status.code(), Some(6), "{out:?}");
    let message = json(&out.stderr)["error"]["message"].to_string();
    assert!(
        message.contains("card0") && message.contains("card1"),
        "{message}"
    );
}
