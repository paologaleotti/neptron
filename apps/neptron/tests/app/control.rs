//! The control protocol on a real socket: the I/O thread hands each
//! command to the frame thread, which answers between two frames.

use std::sync::mpsc;

use neptron::control::ControlServer;
use neptron_ipc::{
    CanvasSize, Client, ClientError, Command, ErrorCode, Reply, ScreenshotArgs, SessionState,
    SettingsGetArgs, Stage, WaitArgs, WaitCondition,
};

use crate::rig::Rig;

#[test]
fn the_socket_serves_the_frame_thread() {
    let dir = std::env::temp_dir().join(format!("nctl-app-{}", std::process::id()));
    // A leftover of an earlier run with the same process id; absence is fine.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the folder");
    let mut rig = Rig::new(&dir);
    rig.boot(None);
    let socket = dir.join("c.sock");
    let (server, mut port) = ControlServer::start(&socket).expect("the socket");

    let (done_tx, done) = mpsc::channel();
    let client = std::thread::spawn(move || {
        let mut client = Client::connect(&socket).expect("connect");
        let mut call = |command| client.call(command).expect("a reply");
        let hello = call(Command::Hello);
        let tree = call(Command::UiTree);
        let state = call(Command::SessionState);
        let style = call(Command::SettingsGet(SettingsGetArgs {
            key: "display.style".to_owned(),
            level: None,
        }));
        let waited = call(Command::Wait(WaitArgs {
            until: WaitCondition::Frame(20),
            timeout_ms: 10_000,
        }));
        let step = client.call(Command::ClockStep(neptron_ipc::ClockStepArgs { frames: 1 }));
        // The frame thread stops when the client is done.
        let _ = done_tx.send(());
        (hello, tree, state, style, waited, step)
    });
    while done.try_recv().is_err() {
        let now_ns = rig.shell().now_ns();
        port.serve(rig.shell(), now_ns);
        rig.frames(1);
    }
    let (hello, tree, state, style, waited, step) = client.join().expect("the client");
    server.stop(port);
    rig.finish();

    assert!(matches!(hello, Reply::Hello(h) if h.server.starts_with("neptron")));
    let Reply::UiTree(tree) = tree else {
        panic!("ui_tree");
    };
    assert_eq!(
        tree.screen, "home",
        "the game list: the safe default needs no boot prompt"
    );
    assert_eq!(
        tree.canvas,
        Some(CanvasSize {
            width: 320,
            height: 240
        }),
        "the bounds are in the landscape canvas"
    );
    assert!(matches!(state, Reply::SessionState(s) if s.state == SessionState::Idle));
    let Reply::SettingsGet(style) = style else {
        panic!("settings_get");
    };
    assert_eq!(
        style.value,
        Some(serde_json::Value::String("auto".to_owned()))
    );
    assert!(matches!(waited, Reply::Wait(f) if f.frame >= 20));
    assert!(step.is_err(), "clock_step needs simulated time");
}

/// Starts a run in the game list with a control socket under a new folder.
fn socket_rig(name: &str) -> (Rig, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("nctl-{name}-{}", std::process::id()));
    // A leftover of an earlier run with the same process id; absence is fine.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the folder");
    let mut rig = Rig::new(&dir);
    rig.boot(None);
    let socket = dir.join("c.sock");
    (rig, socket)
}

/// The longest a test waits for its client thread: a guard against a hang
/// only, far above what a passing run takes.
const HANG_GUARD: std::time::Duration = std::time::Duration::from_secs(60);

/// The frames a test runs at most while it waits for its client.
const FRAMES_MAX: u32 = 1_000_000;

/// Serves frames until `ready` holds, at most [`FRAMES_MAX`].
fn serve_until(
    rig: &mut Rig,
    port: &mut neptron::control::ControlPort,
    ready: impl Fn(&neptron::control::ControlPort) -> bool,
) {
    for _ in 0..FRAMES_MAX {
        if ready(port) {
            return;
        }
        let now_ns = rig.shell().now_ns();
        port.serve(rig.shell(), now_ns);
        rig.frames(1);
    }
    panic!("the client did not reach the port in {FRAMES_MAX} frames");
}

#[test]
fn a_wait_open_at_the_end_of_the_run_gets_unavailable() {
    let (mut rig, socket) = socket_rig("wait");
    let (server, mut port) = ControlServer::start(&socket).expect("the socket");
    let (answer_tx, answer) = mpsc::channel();
    let client = std::thread::spawn(move || {
        let mut client = Client::connect(&socket).expect("connect");
        let reply = client.call(Command::Wait(WaitArgs {
            until: WaitCondition::Frame(u64::MAX),
            timeout_ms: u32::MAX,
        }));
        // The test thread may have panicked; then nobody reads the answer.
        let _ = answer_tx.send(reply);
    });
    serve_until(&mut rig, &mut port, |p| p.open_waits() == 1);
    server.stop(port);
    let reply = answer
        .recv_timeout(HANG_GUARD)
        .expect("the answer of the wait");
    let Err(ClientError::Server(error)) = reply else {
        panic!("the open wait gets an error: {reply:?}");
    };
    assert_eq!(error.code, ErrorCode::Unavailable, "{error:?}");
    client.join().expect("the client");
    rig.finish();
}

#[test]
fn a_busy_client_does_not_hold_the_end_of_the_run() {
    let (mut rig, socket) = socket_rig("busy");
    let (server, mut port) = ControlServer::start(&socket).expect("the socket");
    let (busy_tx, busy) = mpsc::channel();
    let (calls_tx, calls) = mpsc::channel();
    let client = std::thread::spawn(move || {
        let mut client = Client::connect(&socket).expect("connect");
        let mut count = 0u64;
        while client.call(Command::Hello).is_ok() {
            count += 1;
            if count == 10 {
                // The test thread may have panicked; then nobody reads it.
                let _ = busy_tx.send(());
            }
        }
        let _ = calls_tx.send(count);
    });
    serve_until(&mut rig, &mut port, |_| busy.try_recv().is_ok());
    server.stop(port);
    let count = calls
        .recv_timeout(HANG_GUARD)
        .expect("the client ends after the stop");
    assert!(count >= 10, "{count}");
    client.join().expect("the client");
    rig.finish();
}

#[test]
fn the_output_cannot_be_set_over_the_protocol() {
    let (mut rig, _) = socket_rig("output");
    let result = rig.shell().set_from_protocol(
        "display.output",
        neptron_settings::Level::Global,
        &serde_json::Value::String("VGA-1".to_owned()),
    );
    assert!(result.is_err(), "{result:?}");
    rig.finish();
}

#[test]
#[ignore = "tier 2"]
fn the_screen_orientation_cannot_be_set_over_the_protocol_in_a_game() {
    crate::rig::in_child(
        &crate::rig::test_name(
            module_path!(),
            "the_screen_orientation_cannot_be_set_over_the_protocol_in_a_game",
        ),
        |dir| {
            let mut rig = Rig::new(dir);
            rig.boot(Some(neptron::NextRun {
                pads: Vec::new(),
                game: Some(neptron::relaunch::GameRef {
                    system: "nes".to_owned(),
                    path: "nes/Test Game.nes".to_owned(),
                }),
                notice: None,
            }));
            rig.frames(30);
            assert!(rig.shell().in_game());
            let result = rig.shell().set_from_protocol(
                "display.orientation",
                neptron_settings::Level::Global,
                &serde_json::Value::String("90".to_owned()),
            );
            assert!(result.is_err(), "{result:?}");
            rig.frames(2);
            let normal = neptron_types::Orientation::NORMAL;
            assert_eq!(rig.shell().config().orientation(), normal);
            let engine = rig.shell().engine().expect("the engine").orientation();
            assert_eq!(engine, normal);
            rig.finish();
            assert!(
                !rig.state_file("config/global.toml").contains("orientation"),
                "{}",
                rig.state_file("config/global.toml")
            );
        },
    );
}

/// What one client took over the socket: `ui`, `output` and `scanout`.
struct Shots {
    ui: Result<Reply, ClientError>,
    output: Result<Reply, ClientError>,
    scanout: Result<Reply, ClientError>,
}

/// Takes the three screenshots over a socket while the frame loop runs,
/// and stops the socket. The socket is in the temp folder: the folder of a
/// child run is too long for a socket path.
fn take_shots(rig: &mut Rig) -> Shots {
    let socket = std::env::temp_dir().join(format!("nshot-{}.sock", std::process::id()));
    let (server, mut port) = ControlServer::start(&socket).expect("the socket");
    let (done_tx, done) = mpsc::channel();
    let client = std::thread::spawn(move || {
        let mut client = Client::connect(&socket).expect("connect");
        let mut shot = |stage| client.call(Command::Screenshot(ScreenshotArgs { stage }));
        let shots = Shots {
            ui: shot(Stage::Ui),
            output: shot(Stage::Output),
            scanout: shot(Stage::Scanout),
        };
        // The test thread may have panicked; then nobody reads it.
        let _ = done_tx.send(());
        shots
    });
    serve_until(rig, &mut port, |_| done.try_recv().is_ok());
    server.stop(port);
    client.join().expect("the client")
}

/// The screenshot of a reply, or a panic that names the reply.
fn screenshot(reply: Result<Reply, ClientError>) -> neptron_ipc::Screenshot {
    match reply {
        Ok(Reply::Screenshot(shot)) => shot,
        other => panic!("a screenshot: {other:?}"),
    }
}

/// Checks the shots against what the run shows now. The picture does not
/// change from frame to frame in each case, so the frame the read took and
/// the frame on screen now hold the same pixels. Equal PNG files from one
/// encoder are equal pixels.
fn check_shots(rig: &mut Rig, shots: Shots, frames_before: usize) {
    let canvas = neptron_ui::golden::Image::from_canvas(rig.shell().canvas().canvas());
    let ui = screenshot(shots.ui);
    assert_eq!(ui.stage, Stage::Ui);
    assert_eq!((ui.width, ui.height), (canvas.width(), canvas.height()));
    let expected = neptron_ui::png::encode(canvas.width(), canvas.height(), canvas.rgb());
    assert!(ui.png == expected.expect("a PNG"), "the UI canvas");

    let output = screenshot(shots.output);
    let mode = rig.display.active_mode().expect("a mode");
    assert_eq!(output.stage, Stage::Output);
    assert_eq!(
        (output.width, output.height),
        (u32::from(mode.hactive), u32::from(mode.vactive)),
        "the size of the mode on the wire"
    );
    let screen = rig.display.screen().expect("a frame on screen");
    assert!(
        screen.bytes().iter().any(|&b| b != 0),
        "a picture, not black"
    );
    let expected = neptron_ui::png::encode(screen.width(), screen.height(), screen.bytes());
    assert!(
        output.png == expected.expect("a PNG"),
        "the frame on screen"
    );

    let Err(ClientError::Server(error)) = shots.scanout else {
        panic!("scanout is not served: {:?}", shots.scanout.is_ok());
    };
    assert_eq!(error.code, ErrorCode::Unavailable);
    assert_eq!(error.message, neptron::control::SCANOUT_UNAVAILABLE);

    let frames = rig.display.frames();
    assert!(frames.len() > frames_before, "the frames went on");
    assert!(
        rig.display.dropped_frames().is_empty(),
        "a screenshot drops no frame"
    );
    assert!(
        frames[frames_before..].iter().all(|f| f.present.is_ok()),
        "every present of the shots reached the display"
    );
}

#[test]
fn the_menu_gives_its_canvas_and_its_output() {
    let (mut rig, _) = socket_rig("shots");
    rig.scanned();
    let frames_before = rig.display.frames().len();
    let shots = take_shots(&mut rig);
    check_shots(&mut rig, shots, frames_before);
    let ui = rig.shell().canvas().canvas().size();
    let mode = rig.display.active_mode().expect("a mode");
    assert_eq!((ui.width(), ui.height()), (320, 240));
    assert!(mode.hactive >= 320, "the output has the size of the mode");
    rig.finish();
}

#[test]
fn a_display_that_cannot_read_gives_unavailable_for_the_output() {
    let dir = std::env::temp_dir().join(format!("nctl-blind-{}", std::process::id()));
    // A leftover of an earlier run with the same process id; absence is fine.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the folder");
    let mut rig = Rig::new(&dir);
    rig.display = neptron_testkit::FakeDisplay::with_options(
        rig.clock.clone(),
        neptron_testkit::preset::CAPS_LOW_CLOCK,
        neptron_testkit::DisplayOptions {
            render: neptron_testkit::Render::Off,
            ..neptron_testkit::DisplayOptions::default()
        },
    );
    rig.boot(None);
    let shots = take_shots(&mut rig);
    assert!(matches!(shots.ui, Ok(Reply::Screenshot(_))));
    let Err(ClientError::Server(error)) = shots.output else {
        panic!("no output picture: {:?}", shots.output.is_ok());
    };
    assert_eq!(error.code, ErrorCode::Unavailable, "{error:?}");
    assert!(error.message.contains("cannot read"), "{error:?}");
    rig.finish();
}

/// A software core that shows the same test card in every frame.
const SHAPE_SCRIPT: &str = "\
neptron-testcore 4
pattern shape
geometry 256 224 1333
timing 60099 48000
";

/// A GLES 2 core that draws the same GL card in every frame.
const GL_SCRIPT: &str = "\
neptron-testcore 5
hw_render gles2 2 0
geometry 256 224 1333
timing 60099 48000
";

/// Boots the test game with `display` options, takes the shots in the
/// game, and gives the rig before its finish.
fn game_shots(dir: &std::path::Path, options: neptron_testkit::DisplayOptions) -> Rig {
    let mut rig = Rig::new(dir);
    rig.display = neptron_testkit::FakeDisplay::with_options(
        rig.clock.clone(),
        neptron_testkit::preset::CAPS_LOW_CLOCK,
        options,
    );
    rig.boot(Some(neptron::NextRun {
        pads: Vec::new(),
        game: Some(neptron::relaunch::GameRef {
            system: "nes".to_owned(),
            path: "nes/Test Game.nes".to_owned(),
        }),
        notice: None,
    }));
    rig.frames(30);
    assert!(rig.shell().in_game());
    let frames_before = rig.display.frames().len();
    let shots = take_shots(&mut rig);
    check_shots(&mut rig, shots, frames_before);
    rig
}

#[test]
#[ignore = "tier 2"]
fn a_game_of_a_software_core_gives_its_output() {
    let name = crate::rig::test_name(module_path!(), "a_game_of_a_software_core_gives_its_output");
    crate::rig::in_child_with(&name, SHAPE_SCRIPT, |dir| {
        let mut rig = game_shots(dir, neptron_testkit::DisplayOptions::default());
        assert!(rig.display.core_calls().is_empty(), "a picture in memory");
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn a_game_of_a_gl_core_gives_its_output() {
    let name = crate::rig::test_name(module_path!(), "a_game_of_a_gl_core_gives_its_output");
    crate::rig::in_child_with(&name, GL_SCRIPT, |dir| {
        let mut rig = game_shots(
            dir,
            neptron_testkit::DisplayOptions {
                core_offer: Some(neptron_backend::ContextOffer {
                    gles: Some(neptron_backend::GlVersion::new(2, 0)),
                    gl_core: None,
                    gl_compatibility: None,
                }),
                ..neptron_testkit::DisplayOptions::default()
            },
        );
        assert!(
            !rig.display.core_calls().is_empty(),
            "the core drew in the GL context of the display"
        );
        rig.finish();
    });
}

/// A screenshot of the output that no present serves ends with `timeout`
/// after `SHOT_FRAMES_MAX` frames: every present fails on the display,
/// so no read comes. The run goes on in simulated time, with no sleep.
#[test]
fn an_output_shot_that_no_present_serves_times_out() {
    let (mut rig, _) = socket_rig("shot-timeout");
    rig.scanned();
    let first = rig.display.next_present_index();
    // The client thread connects after an unknown number of frames, so
    // every present of the test fails, far beyond the shots.
    let frames = 50_000;
    for index in first..first + frames {
        rig.display.fault_flip(
            index,
            neptron_testkit::FlipFault::PresentFails {
                reason: "no present reaches the display".to_owned(),
            },
        );
    }
    let shots = take_shots(&mut rig);
    let Err(ClientError::Server(error)) = shots.output else {
        panic!("no output picture: {:?}", shots.output.is_ok());
    };
    assert_eq!(error.code, ErrorCode::Timeout, "{error:?}");
    assert_eq!(
        error.message,
        format!(
            "no frame reached the display in {} frames",
            neptron::control::SHOT_FRAMES_MAX
        )
    );
    assert!(matches!(shots.ui, Ok(Reply::Screenshot(_))));
    rig.finish();
}

/// A run with no start facts of its own video output (the rig, as the
/// window) answers `output` with `unavailable`, and the I/O thread adds no
/// read to the error.
#[test]
fn output_is_unavailable_with_no_start_facts() {
    let (mut rig, socket) = socket_rig("output");
    let (server, mut port) = ControlServer::start(&socket).expect("the socket");
    let (answer_tx, answer) = mpsc::channel();
    let client = std::thread::spawn(move || {
        let mut client = Client::connect(&socket).expect("connect");
        let reply = client.call(Command::Output);
        // The test thread may have panicked; then nobody reads the answer.
        let _ = answer_tx.send(reply);
    });
    let mut reply = None;
    for _ in 0..FRAMES_MAX {
        if let Ok(r) = answer.try_recv() {
            reply = Some(r);
            break;
        }
        let now_ns = rig.shell().now_ns();
        port.serve(rig.shell(), now_ns);
        rig.frames(1);
    }
    server.stop(port);
    client.join().expect("the client");
    rig.finish();
    let Some(Err(ClientError::Server(error))) = reply else {
        panic!("an error answer: {reply:?}");
    };
    assert_eq!(error.code, ErrorCode::Unavailable, "{error:?}");
    assert!(
        error.message.contains("no video output"),
        "{}",
        error.message
    );
}
