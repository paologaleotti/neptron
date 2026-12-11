//! Calls of the core from a thread of its own (`docs/spec/core-threads.md`):
//! the calls that report a change reach the frame thread, and the others
//! are refused with one log line each.
//!
//! The queues and the refusal marks are process globals, as the fake core
//! is: each test needs a process of its own, which `cargo nextest` gives.

use super::*;

fn av(fps: f64) -> retro_system_av_info {
    retro_system_av_info {
        geometry: retro_game_geometry {
            base_width: 320,
            base_height: 240,
            max_width: 320,
            max_height: 240,
            aspect_ratio: 0.0,
        },
        timing: retro_system_timing {
            fps,
            sample_rate: 48_000.0,
        },
    }
}

fn geometry(width: u32, height: u32) -> retro_game_geometry {
    retro_game_geometry {
        base_width: width,
        base_height: height,
        max_width: 0,
        max_height: 0,
        aspect_ratio: 0.0,
    }
}

/// Runs `f` on a new thread, as a thread of the core, and waits for it.
fn on_core_thread<R: Send>(f: impl FnOnce() -> R + Send) -> R {
    std::thread::scope(|s| s.spawn(f).join().unwrap())
}

/// The log function that the host gives, asked on the frame thread.
fn log_function(cb: &Callbacks) -> retro_log_printf_t {
    let mut log = retro_log_callback { log: None };
    assert!(cb.env(RETRO_ENVIRONMENT_GET_LOG_INTERFACE, &raw mut log));
    log.log
}

/// Writes `count` lines through the log function `log`.
fn log_lines(log: retro_log_printf_t, count: usize) {
    let log = log.unwrap();
    for _ in 0..count {
        // SAFETY: the host's log function, with a format that takes no
        // argument.
        unsafe { log(RETRO_LOG_INFO, c"line\n".as_ptr()) };
    }
}

#[test]
fn the_calls_of_a_core_thread_reach_the_frame_that_made_them() {
    script(|s| {
        s.on_run = Some(|cb| {
            let log = log_function(cb).unwrap();
            let answers = on_core_thread(|| {
                // SAFETY: the host's log function, with a format that takes
                // no argument.
                unsafe { log(RETRO_LOG_INFO, c"[REIOS] Booting up\n".as_ptr()) };
                let frame = [0u8; 4];
                cb.video(Some(frame.as_slice()), 1, 1, 4);
                cb.video(Some(frame.as_slice()), 1, 1, 4);
                cb.sample(1, 2);
                let input = cb.input(0, RETRO_DEVICE_JOYPAD, 0, 0);
                let mut slower = av(50.0);
                let mut smaller = geometry(256, 224);
                let mut message = retro_message {
                    msg: c"VMU saved".as_ptr(),
                    frames: 60,
                };
                let mut dupe = false;
                [
                    input == 0,
                    cb.env(RETRO_ENVIRONMENT_SET_SYSTEM_AV_INFO, &raw mut slower),
                    cb.env(RETRO_ENVIRONMENT_SET_GEOMETRY, &raw mut smaller),
                    cb.env(RETRO_ENVIRONMENT_SET_MESSAGE, &raw mut message),
                    !cb.env(RETRO_ENVIRONMENT_GET_CAN_DUPE, &raw mut dupe),
                    !cb.env(RETRO_ENVIRONMENT_GET_CAN_DUPE, &raw mut dupe),
                    cb.audio(std::ptr::null(), 5) == 5,
                ]
            });
            fake().seen.calls.push(format!("thread {answers:?}"));
        });
    });
    let mut host = loaded();
    let out = host.run_frame().unwrap();
    assert!(
        matches!(
            out.events,
            [
                Event::AvInfo(info),
                Event::Geometry(geometry),
                Event::Message { text, frames: 60 },
            ] if info.timing.fps_mhz == 50_000
                && geometry.base_width == 256
                && geometry.base_height == 224
                && text == "VMU saved"
        ),
        "{:?}",
        out.events
    );
    let logs: Vec<_> = out
        .logs
        .iter()
        .map(|l| (l.source, l.text.as_str()))
        .collect();
    assert_eq!(
        logs,
        [
            (
                LogSource::Host,
                "video_refresh outside a call of the host ignored"
            ),
            (
                LogSource::Host,
                "audio_sample outside a call of the host ignored"
            ),
            (
                LogSource::Host,
                "input_state outside a call of the host ignored"
            ),
            (
                LogSource::Host,
                "environment call 0x3 outside a call of the host refused"
            ),
            (LogSource::Core, "[REIOS] Booting up"),
        ],
        "one line per refused kind, also for two calls"
    );
    assert_eq!(
        out.video,
        Video::Missing,
        "the frame of the thread is not kept"
    );
    assert!(
        out.audio.is_empty(),
        "the samples of the thread are not kept"
    );
    assert_eq!(
        seen().calls.last().unwrap(),
        "thread [true, true, true, true, true, true, true]"
    );
    assert_eq!(host.av_info().unwrap().timing.fps_mhz, 50_000);
}

#[test]
fn a_call_between_two_frames_comes_before_the_calls_of_the_next_frame() {
    let mut host = loaded();
    assert!(host.run_frame().unwrap().events.is_empty());
    let cb = fake().callbacks;
    let sent = on_core_thread(|| {
        let mut slower = av(50.0);
        cb.env(RETRO_ENVIRONMENT_SET_SYSTEM_AV_INFO, &raw mut slower)
    });
    assert!(sent);
    script(|s| {
        s.on_run = Some(|cb| {
            let mut smaller = geometry(256, 224);
            assert!(cb.env(RETRO_ENVIRONMENT_SET_GEOMETRY, &raw mut smaller));
        });
    });
    let out = host.run_frame().unwrap();
    assert!(
        matches!(
            out.events,
            [Event::AvInfo(info), Event::Geometry(_)] if info.timing.fps_mhz == 50_000
        ),
        "{:?}",
        out.events
    );
    let av = host.av_info().unwrap();
    assert_eq!(
        (av.geometry.base_width, av.geometry.base_height),
        (256, 224),
        "the geometry of the frame wins"
    );
    assert_eq!(av.timing.fps_mhz, 50_000);
}

#[test]
fn an_older_av_info_of_a_core_thread_keeps_the_later_geometry_of_the_frame() {
    script(|s| {
        s.on_run = Some(|cb| {
            let sent = on_core_thread(|| {
                let mut slower = av(50.0);
                cb.env(RETRO_ENVIRONMENT_SET_SYSTEM_AV_INFO, &raw mut slower)
            });
            assert!(sent);
            let mut smaller = geometry(256, 224);
            assert!(cb.env(RETRO_ENVIRONMENT_SET_GEOMETRY, &raw mut smaller));
        });
    });
    let mut host = loaded();
    let out = host.run_frame().unwrap();
    assert!(
        matches!(
            out.events,
            [Event::Geometry(_), Event::AvInfo(_), Event::Geometry(last)]
                if last.base_width == 256 && last.base_height == 224
        ),
        "{:?}",
        out.events
    );
    let av = host.av_info().unwrap();
    assert_eq!(
        (av.geometry.base_width, av.geometry.base_height),
        (256, 224)
    );
    assert_eq!(av.timing.fps_mhz, 50_000, "the rate of the thread applies");
}

#[test]
fn a_bad_av_info_of_a_core_thread_is_refused_by_the_frame_thread() {
    script(|s| {
        s.on_run = Some(|cb| {
            let sent = on_core_thread(|| {
                let mut bad = av(f64::NAN);
                cb.env(RETRO_ENVIRONMENT_SET_SYSTEM_AV_INFO, &raw mut bad)
            });
            assert!(sent, "the check runs on the frame thread");
        });
    });
    let mut host = loaded();
    let out = host.run_frame().unwrap();
    assert!(
        matches!(out.events, [Event::Refused(Refusal::AvInfo(_))]),
        "{:?}",
        out.events
    );
    assert_eq!(host.av_info().unwrap().timing.fps_mhz, 60_000);
}

#[test]
fn bad_data_of_a_core_thread_is_refused() {
    script(|s| {
        s.on_run = Some(|cb| {
            let answers = on_core_thread(|| {
                let mut no_text = retro_message {
                    msg: std::ptr::null(),
                    frames: 1,
                };
                let mut too_large = geometry(400, 300);
                [
                    !cb.env(RETRO_ENVIRONMENT_SET_GEOMETRY, std::ptr::null_mut::<u8>()),
                    !cb.env(RETRO_ENVIRONMENT_SET_MESSAGE, std::ptr::null_mut::<u8>()),
                    !cb.env(RETRO_ENVIRONMENT_SET_MESSAGE, &raw mut no_text),
                    cb.env(RETRO_ENVIRONMENT_SET_GEOMETRY, &raw mut too_large),
                ]
            });
            fake().seen.calls.push(format!("thread {answers:?}"));
        });
    });
    let mut host = loaded();
    let out = host.run_frame().unwrap();
    assert!(
        matches!(
            out.events,
            [Event::Refused(Refusal::Geometry(
                crate::GeometryError::BaseOverMax { .. }
            ))]
        ),
        "{:?}",
        out.events
    );
    assert!(out.logs.is_empty(), "{:?}", out.logs);
    assert_eq!(
        seen().calls.last().unwrap(),
        "thread [true, true, true, true]"
    );
}

#[test]
fn a_full_event_queue_reads_the_av_info_again() {
    script(|s| {
        s.on_run = Some(|cb| {
            // The core is at 50 Hz now; the last call says so, and the queue
            // drops it.
            fake().script.av.timing.fps = 50.0;
            let sent = on_core_thread(|| {
                let calls = crate::FOREIGN_EVENT_CAPACITY + 4;
                (0..calls)
                    .filter(|i| {
                        let fps = if *i + 1 < calls { 30.0 } else { 50.0 };
                        let mut info = av(fps);
                        cb.env(RETRO_ENVIRONMENT_SET_SYSTEM_AV_INFO, &raw mut info)
                    })
                    .count()
            });
            fake().seen.calls.push(format!("sent {sent}"));
        });
    });
    let mut host = loaded();
    let out = host.run_frame().unwrap();
    // The read gives the 256x224 base of the fake core; the 320x240 base
    // of the queued calls is in force and stays, with its own event.
    assert_eq!(
        out.events.len(),
        crate::FOREIGN_EVENT_CAPACITY + 2,
        "the queued events, the new read and the base kept"
    );
    assert!(
        matches!(
            out.events.last(),
            Some(Event::Geometry(g)) if g.base_width == 320 && g.base_height == 240
        ),
        "{:?}",
        out.events.last()
    );
    assert_eq!(out.dropped.events, 4);
    assert_eq!(
        seen().calls.last().unwrap(),
        &format!("sent {}", crate::FOREIGN_EVENT_CAPACITY)
    );
    assert_eq!(host.av_info().unwrap().timing.fps_mhz, 50_000);
}

#[test]
fn a_full_note_queue_counts_the_dropped_log_records() {
    script(|s| {
        s.on_run = Some(|cb| {
            let log = log_function(cb);
            on_core_thread(|| log_lines(log, crate::FOREIGN_NOTE_CAPACITY + 2));
        });
    });
    let mut host = loaded();
    let out = host.run_frame().unwrap();
    assert_eq!(out.logs.len(), crate::FOREIGN_NOTE_CAPACITY);
    assert_eq!(out.dropped.log_records, 2);
}

#[test]
fn a_refusal_line_survives_a_full_note_queue() {
    script(|s| {
        s.on_run = Some(|cb| {
            let log = log_function(cb);
            on_core_thread(|| {
                log_lines(log, crate::FOREIGN_NOTE_CAPACITY);
                cb.input(0, RETRO_DEVICE_JOYPAD, 0, 0)
            });
        });
    });
    let mut host = loaded();
    let out = host.run_frame().unwrap();
    assert_eq!(
        out.logs.first().map(|l| l.text.as_str()),
        Some("input_state outside a call of the host ignored")
    );
    assert_eq!(
        out.dropped.log_records, 1,
        "the last line of the thread did not fit the log of the frame"
    );
}

#[test]
fn the_events_of_a_core_thread_in_the_load_give_way_to_the_av_read() {
    script(|s| {
        s.on_load = Some(|cb| {
            let log = log_function(cb);
            let sent = on_core_thread(|| {
                log_lines(log, 1);
                let mut slower = av(50.0);
                cb.env(RETRO_ENVIRONMENT_SET_SYSTEM_AV_INFO, &raw mut slower)
            });
            assert!(sent);
        });
    });
    let mut host = loaded();
    let logs: Vec<_> = host.logs().iter().map(|l| l.text.clone()).collect();
    assert_eq!(logs, ["line"]);
    assert_eq!(host.av_info().unwrap().timing.fps_mhz, 60_000);
    assert!(host.run_frame().unwrap().events.is_empty());
    assert_eq!(host.av_info().unwrap().timing.fps_mhz, 60_000);
}

#[test]
fn a_refused_load_keeps_the_log_of_a_core_thread() {
    script(|s| {
        s.load_result = false;
        s.on_set_environment = Some(|cb| {
            let mut yes = true;
            assert!(cb.env(RETRO_ENVIRONMENT_SET_SUPPORT_NO_GAME, &raw mut yes));
        });
        s.on_load = Some(|cb| {
            let log = log_function(cb);
            on_core_thread(|| log_lines(log, 1));
        });
    });
    let mut host = open().unwrap();
    assert!(matches!(host.load_game(None), Err(LoadError::Refused)));
    let logs: Vec<_> = host.logs().iter().map(|l| l.text.clone()).collect();
    assert_eq!(logs, ["line"]);
}
