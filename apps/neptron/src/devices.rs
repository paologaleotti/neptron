//! Devices that may be missing on a machine: a run goes on without them.

use std::fmt::Write as _;

use neptron_audio::{
    AUTO_OUTPUT, AudioOutputs, OutputDevice, OutputError, OutputKind, OutputNotice, open_output_on,
};
use neptron_backend::AudioSink;
use neptron_library::MachineClass;
use neptron_settings::{AUDIO_OUTPUT, Schema, Storage, Target};

use crate::Paths;
use crate::video_output::BoardSound;

/// The rate the silent sink reports, in hertz.
pub const NULL_SINK_RATE_HZ: u32 = 48_000;

/// The notice of a Raspberry Pi 5 on composite or on a board with no sound
/// device but HDMI: the output has no analog audio.
pub const NO_BOARD_SOUND_NOTICE: &str =
    "No audio output on this board. Connect a USB audio adapter.";

/// The sound card of the HDMI port that `output` names on a Raspberry Pi
/// 4 or 5: `vc4-hdmi-0` for `HDMI-A-1` (the port HDMI0), `vc4-hdmi-1` for
/// `HDMI-A-2`. `None` on another machine or connector.
pub fn pi_hdmi_audio_card(machine: MachineClass, output: &str) -> Option<String> {
    if !matches!(machine, MachineClass::Pi4 | MachineClass::Pi5) {
        return None;
    }
    let port: u32 = output.strip_prefix("HDMI-A-")?.parse().ok()?;
    Some(format!("vc4-hdmi-{}", port.checked_sub(1)?))
}

/// The notice of a Raspberry Pi 5 that drives composite, or a board
/// (`board`) with `audio.output` set to `setting` = `auto`, and lists no
/// sound device but HDMI ones, which play on no TV or monitor of that
/// output. `None` in every other case.
pub fn board_sound_notice(
    machine: MachineClass,
    output: &str,
    board: bool,
    setting: &str,
    devices: &[OutputDevice],
) -> Option<&'static str> {
    // A device that the player named plays as chosen, also on HDMI.
    let board = board && setting == AUTO_OUTPUT;
    let composite = output.starts_with("Composite-");
    let sound = devices.iter().any(|d| d.kind != OutputKind::Hdmi);
    (machine == MachineClass::Pi5 && (composite || board) && !sound)
        .then_some(NO_BOARD_SOUND_NOTICE)
}

/// The card name of the jack of a Raspberry Pi 3 and 4: the PWM sound
/// that the include routes to the jack or to GPIO 18 and 19.
pub const PI_JACK_CARD: &str = "bcm2835 Headphones";

/// The sound backend of a board run with `audio.output = "auto"`: it lists
/// no HDMI device and does not open the default device, which can be
/// HDMI. HDMI is not the output of a board run, and with no EDID nothing
/// tells that a display on it listens. So on a Pi 3 and 4 `auto` takes the
/// jack card, whose PWM the include routes, and on a Pi 5 a USB device or
/// nothing.
#[derive(Debug)]
pub struct BoardOutputs<O> {
    inner: O,
    jack_first: bool,
}

impl<O: AudioOutputs> BoardOutputs<O> {
    /// The backend `inner`, for a board whose sound goes to `sound`.
    pub fn new(inner: O, sound: BoardSound) -> Self {
        Self {
            inner,
            jack_first: matches!(sound, BoardSound::Jack | BoardSound::Gpio18And19),
        }
    }
}

impl<O: AudioOutputs> AudioOutputs for BoardOutputs<O> {
    type Sink = O::Sink;

    fn driver(&self) -> &str {
        self.inner.driver()
    }

    fn devices(&mut self) -> Result<Vec<OutputDevice>, OutputError> {
        let mut devices = self.inner.devices()?;
        devices.retain(|d| d.kind != OutputKind::Hdmi);
        // `auto` takes the first analog device: the jack card carries the
        // sound of the board, and a USB card listed before it is not the
        // TV of the board.
        if self.jack_first {
            devices.sort_by_key(|d| d.card_name != PI_JACK_CARD);
        }
        Ok(devices)
    }

    fn open(&mut self, device: Option<&str>) -> Result<Self::Sink, OutputError> {
        match device {
            Some(name) => self.inner.open(Some(name)),
            None => Err(OutputError::Open {
                device: "default".to_owned(),
                reason: "a board run does not take the default device".to_owned(),
            }),
        }
    }
}

/// Opens the sound device of a run that drives a board whose sound goes to
/// `sound`. With `audio.output = "auto"` the device comes from
/// [`BoardOutputs`]; a named device keeps its meaning, as on every output.
/// On a Pi 5 with no device, the notice of [`board_sound_notice`] is the
/// only notice: the log keeps the reasons.
pub fn open_board_audio<O: AudioOutputs>(
    outputs: Result<O, String>,
    setting: &str,
    sound: BoardSound,
) -> OpenedAudio<O::Sink> {
    if setting != AUTO_OUTPUT {
        return open_audio(outputs, setting, None);
    }
    let usb_only = sound == BoardSound::UsbOnly;
    open_audio_keeping(
        outputs.map(|o| BoardOutputs::new(o, sound)),
        setting,
        None,
        |notice| !(usb_only && matches!(notice, OutputNotice::NoSound { .. })),
    )
}

/// An audio sink, or none: a machine with no usable sound device still
/// shows the picture and reads the input, so a run does not fail on it.
#[derive(Debug)]
pub enum MaybeSink<S> {
    /// The sound device.
    Device(S),
    /// No sound device: every sample is dropped, and the queue stays empty.
    Silent,
}

/// The sound device of a run, opened once at the start of the process.
#[derive(Debug)]
pub struct OpenedAudio<S> {
    /// The sink, or the silent sink when no device opened.
    pub sink: MaybeSink<S>,
    /// The options of the audio output row after `auto`.
    pub outputs: Vec<OutputDevice>,
    /// The notices for the player, in order.
    pub notices: Vec<String>,
    /// One line for the log: the driver, the devices, the choice of `auto`
    /// and the device that opened.
    pub log: String,
}

/// The `audio.output` setting of the global file: `auto` when the file
/// does not set it or cannot be read.
pub fn audio_output_setting(paths: &Paths) -> String {
    let schema = Schema::builtin();
    let global = Storage::new(paths.config())
        .load(&schema, Target::Global)
        .ok();
    global
        .as_ref()
        .and_then(|l| l.parsed.layer.get(AUDIO_OUTPUT).map(ToString::to_string))
        .unwrap_or_else(|| neptron_audio::AUTO_OUTPUT.to_owned())
}

/// Opens the sound device that `setting` names, through `outputs`, the
/// backend that started or the reason it did not. A device that is absent
/// or does not open gives way to the default device; no device at all
/// gives the silent sink. The setting is never changed. `display_card` is
/// the sound card of the display in use, which `auto` takes when it is
/// listed ([`pi_hdmi_audio_card`]).
pub fn open_audio<O: AudioOutputs>(
    outputs: Result<O, String>,
    setting: &str,
    display_card: Option<&str>,
) -> OpenedAudio<O::Sink> {
    open_audio_keeping(outputs, setting, display_card, |_| true)
}

/// [`open_audio`], with only the notices that `keep` takes.
fn open_audio_keeping<O: AudioOutputs>(
    outputs: Result<O, String>,
    setting: &str,
    display_card: Option<&str>,
    keep: impl Fn(&OutputNotice) -> bool,
) -> OpenedAudio<O::Sink> {
    let mut outputs = match outputs {
        Ok(outputs) => outputs,
        Err(reason) => {
            return OpenedAudio {
                sink: MaybeSink::Silent,
                outputs: Vec::new(),
                notices: vec![format!(
                    "No sound: the audio device did not open ({reason})."
                )],
                log: format!("audio: the backend did not start: {reason}"),
            };
        }
    };
    let opened = open_output_on(&mut outputs, setting, display_card);
    let mut log = format!("audio: driver {}; devices", outputs.driver());
    if opened.devices.is_empty() {
        log.push_str(" none");
    }
    for (i, device) in opened.devices.iter().enumerate() {
        let sep = if i == 0 { " " } else { ", " };
        // Writing to a String cannot fail.
        let _ = write!(log, "{sep}\"{}\"", device.name);
    }
    if let Some(error) = &opened.list_error {
        let _ = write!(log, " ({error})");
    }
    if let Some(auto) = &opened.auto {
        let _ = write!(log, "; auto: {}", auto.reason);
    }
    for (device, error) in &opened.failures {
        let _ = write!(log, "; failed \"{device}\" ({error})");
    }
    match &opened.opened {
        Some(device) => {
            let _ = write!(log, "; opened {device}");
        }
        None => log.push_str("; none opened"),
    }
    OpenedAudio {
        sink: opened.sink.map_or(MaybeSink::Silent, MaybeSink::Device),
        outputs: opened.devices,
        notices: opened
            .notices
            .iter()
            .filter(|n| keep(n))
            .map(ToString::to_string)
            .collect(),
        log,
    }
}

impl<S: AudioSink> AudioSink for MaybeSink<S> {
    fn rate_hz(&self) -> u32 {
        match self {
            Self::Device(sink) => sink.rate_hz(),
            Self::Silent => NULL_SINK_RATE_HZ,
        }
    }

    fn queued_frames(&self) -> usize {
        match self {
            Self::Device(sink) => sink.queued_frames(),
            Self::Silent => 0,
        }
    }

    fn write(&mut self, stereo: &[i16]) -> usize {
        match self {
            Self::Device(sink) => sink.write(stereo),
            Self::Silent => stereo.len() / 2,
        }
    }
}

#[cfg(test)]
mod tests {
    use neptron_audio::{ALSA_DRIVER, AlsaText, OutputError, alsa_outputs};
    use neptron_testkit::{FakeAudio, SimClock};

    use crate::video_output::{Board, Model, MonitorAnswer};

    use super::*;

    /// A backend with the analog output and one HDMI output of one card,
    /// where `refuse` names the devices that do not open.
    struct Outputs {
        refuse: Vec<Option<&'static str>>,
    }

    impl AudioOutputs for Outputs {
        type Sink = FakeAudio;

        fn driver(&self) -> &str {
            ALSA_DRIVER
        }

        fn devices(&mut self) -> Result<Vec<OutputDevice>, OutputError> {
            Ok(alsa_outputs(&AlsaText {
                cards: " 0 [PCH            ]: HDA-Intel - HDA Intel PCH\n".to_owned(),
                pcm: "00-00: ALC221 Analog : ALC221 Analog : playback 1\n00-03: HDMI 0 : HDMI 0 : playback 1\n".to_owned(),
                elds: Vec::new(),
            }))
        }

        fn open(&mut self, device: Option<&str>) -> Result<FakeAudio, OutputError> {
            if self.refuse.contains(&device) {
                return Err(OutputError::Open {
                    device: device.unwrap_or("default").to_owned(),
                    reason: "busy".to_owned(),
                });
            }
            Ok(FakeAudio::new(SimClock::new(), 48_000, 6_144))
        }
    }

    #[test]
    fn the_named_device_opens_and_the_log_names_it() {
        let outputs = Outputs { refuse: Vec::new() };
        let audio = open_audio(Ok(outputs), "hw:CARD=PCH,DEV=3", None);
        assert!(matches!(audio.sink, MaybeSink::Device(_)));
        assert!(audio.notices.is_empty());
        assert_eq!(audio.outputs.len(), 2);
        assert_eq!(
            audio.log,
            "audio: driver alsa; devices \"hw:CARD=PCH,DEV=0\", \"hw:CARD=PCH,DEV=3\"; opened \"hw:CARD=PCH,DEV=3\""
        );
    }

    #[test]
    fn an_absent_device_plays_on_the_first_analog_output_with_a_notice() {
        let outputs = Outputs { refuse: Vec::new() };
        let audio = open_audio(Ok(outputs), "hw:CARD=Device,DEV=0", None);
        assert!(matches!(audio.sink, MaybeSink::Device(_)));
        assert_eq!(
            audio.notices,
            ["The audio output \"hw:CARD=Device,DEV=0\" is not connected. Another output plays."]
        );
        assert!(
            audio.log.ends_with(
                "; auto: the first analog output \"Analog (HDA Intel PCH)\", because no HDMI/DP output has a monitor that takes audio; opened \"hw:CARD=PCH,DEV=0\""
            ),
            "{}",
            audio.log
        );
    }

    #[test]
    fn no_device_and_no_backend_give_the_silent_sink() {
        let outputs = Outputs {
            refuse: vec![Some("hw:CARD=PCH,DEV=0"), None],
        };
        let audio = open_audio(Ok(outputs), "auto", None);
        assert!(matches!(audio.sink, MaybeSink::Silent));
        assert_eq!(
            audio.notices,
            [
                "The audio output \"Analog (HDA Intel PCH)\" did not open (busy).",
                "No sound: the audio device did not open (busy).",
            ]
        );
        assert!(
            audio.log.ends_with(
                "; failed \"hw:CARD=PCH,DEV=0\" (busy); failed \"default\" (busy); none opened"
            ),
            "{}",
            audio.log
        );
        let audio = open_audio::<Outputs>(Err("no ALSA".to_owned()), "auto", None);
        assert!(matches!(audio.sink, MaybeSink::Silent));
        assert_eq!(
            audio.notices,
            ["No sound: the audio device did not open (no ALSA)."]
        );
    }

    struct Fixed;

    impl AudioSink for Fixed {
        fn rate_hz(&self) -> u32 {
            44_100
        }
        fn queued_frames(&self) -> usize {
            7
        }
        fn write(&mut self, _stereo: &[i16]) -> usize {
            1
        }
    }

    #[test]
    fn the_silent_sink_takes_every_frame_and_queues_none() {
        let mut sink = MaybeSink::<Fixed>::Silent;
        assert_eq!(sink.rate_hz(), NULL_SINK_RATE_HZ);
        assert_eq!(
            sink.write(&[1, 2, 3, 4, 5]),
            2,
            "an odd last sample is not taken"
        );
        assert_eq!(sink.queued_frames(), 0);
    }

    #[test]
    fn a_device_sink_passes_through() {
        let mut sink = MaybeSink::Device(Fixed);
        assert_eq!(sink.rate_hz(), 44_100);
        assert_eq!(sink.queued_frames(), 7);
        assert_eq!(sink.write(&[0; 8]), 1);
    }

    fn device(name: &str, kind: OutputKind, card: &str) -> OutputDevice {
        OutputDevice {
            name: name.to_owned(),
            label: name.to_owned(),
            detail: String::new(),
            monitor: neptron_audio::Monitor::Unknown,
            kind,
            card_name: card.to_owned(),
        }
    }

    #[test]
    fn the_hdmi_port_in_use_names_its_sound_card_on_a_pi_4_and_5_only() {
        use MachineClass::{Pc, Pi3, Pi4, Pi5};
        assert_eq!(
            pi_hdmi_audio_card(Pi4, "HDMI-A-1").as_deref(),
            Some("vc4-hdmi-0")
        );
        assert_eq!(
            pi_hdmi_audio_card(Pi5, "HDMI-A-2").as_deref(),
            Some("vc4-hdmi-1")
        );
        assert_eq!(pi_hdmi_audio_card(Pi4, "Composite-1"), None);
        assert_eq!(pi_hdmi_audio_card(Pi4, "HDMI-A-0"), None);
        assert_eq!(pi_hdmi_audio_card(Pi3, "HDMI-A-1"), None);
        assert_eq!(pi_hdmi_audio_card(Pc, "HDMI-A-1"), None);
    }

    #[test]
    fn a_pi_5_on_composite_with_hdmi_sound_only_gets_the_notice() {
        let hdmi = [
            device("hw:CARD=vc4hdmi0,DEV=0", OutputKind::Hdmi, "vc4-hdmi-0"),
            device("hw:CARD=vc4hdmi1,DEV=0", OutputKind::Hdmi, "vc4-hdmi-1"),
        ];
        assert_eq!(
            board_sound_notice(MachineClass::Pi5, "Composite-1", false, AUTO_OUTPUT, &hdmi),
            Some(NO_BOARD_SOUND_NOTICE)
        );
        assert_eq!(
            board_sound_notice(MachineClass::Pi5, "Composite-1", false, AUTO_OUTPUT, &[]),
            Some(NO_BOARD_SOUND_NOTICE)
        );
        let mut usb = hdmi.to_vec();
        usb.push(device(
            "hw:CARD=Device,DEV=0",
            OutputKind::Analog,
            "USB Audio",
        ));
        assert_eq!(
            board_sound_notice(MachineClass::Pi5, "Composite-1", false, AUTO_OUTPUT, &usb),
            None
        );
        assert_eq!(
            board_sound_notice(MachineClass::Pi5, "HDMI-A-1", false, AUTO_OUTPUT, &hdmi),
            None
        );
        assert_eq!(
            board_sound_notice(MachineClass::Pi3, "Composite-1", false, AUTO_OUTPUT, &[]),
            None
        );
    }

    #[test]
    fn a_pi_5_driving_a_board_with_hdmi_sound_only_gets_the_notice() {
        let hdmi = [device(
            "hw:CARD=vc4hdmi0,DEV=0",
            OutputKind::Hdmi,
            "vc4-hdmi-0",
        )];
        assert_eq!(
            board_sound_notice(MachineClass::Pi5, "DPI-1", true, AUTO_OUTPUT, &hdmi),
            Some(NO_BOARD_SOUND_NOTICE)
        );
        assert_eq!(
            board_sound_notice(MachineClass::Pi5, "DPI-1", false, AUTO_OUTPUT, &hdmi),
            None
        );
        assert_eq!(
            board_sound_notice(MachineClass::Pi4, "DPI-1", true, AUTO_OUTPUT, &[]),
            None,
            "a Pi 4 board has the jack or the header"
        );
    }

    /// A named HDMI device plays on a Pi 5 board run as the player chose:
    /// the notice of a board with no sound is only for `auto`.
    #[test]
    fn a_pi_5_board_run_with_a_named_hdmi_device_gets_no_notice() {
        let hdmi = [device(
            "hw:CARD=vc4hdmi0,DEV=0",
            OutputKind::Hdmi,
            "vc4-hdmi-0",
        )];
        assert_eq!(
            board_sound_notice(
                MachineClass::Pi5,
                "DPI-1",
                true,
                "hw:CARD=vc4hdmi0,DEV=0",
                &hdmi
            ),
            None
        );
        assert_eq!(
            board_sound_notice(MachineClass::Pi5, "DPI-1", true, AUTO_OUTPUT, &hdmi),
            Some(NO_BOARD_SOUND_NOTICE)
        );
    }

    /// On a Pi 3 and 4 the jack card carries the sound of a board, also
    /// when a USB card is listed before it: a USB headset never takes the
    /// sound of the SCART TV.
    #[test]
    fn auto_of_a_board_run_takes_the_jack_card_before_a_usb_card() {
        for sound in [BoardSound::Jack, BoardSound::Gpio18And19] {
            for model in [Model::Pi3, Model::Pi4] {
                let opened = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
                let mut devices = pi_devices(model, true);
                let usb = devices.pop().expect("the USB card");
                devices.insert(0, usb);
                let outputs = PiOutputs {
                    devices,
                    opened: opened.clone(),
                };
                let audio = open_board_audio(Ok(outputs), AUTO_OUTPUT, sound);
                assert!(!matches!(audio.sink, MaybeSink::Silent));
                assert_eq!(
                    *opened.borrow(),
                    [Some(JACK.to_owned())],
                    "{sound:?} {model:?}: {}",
                    audio.log
                );
            }
        }
        let (calls, _, _) = board_run(Model::Pi4, true, USB, BoardSound::Jack);
        assert_eq!(calls, [Some(USB.to_owned())], "a named device");
    }

    /// A Raspberry Pi backend: the cards of `cards` by name, with the
    /// default device last, which plays on HDMI. Every open is recorded.
    struct PiOutputs {
        devices: Vec<OutputDevice>,
        opened: std::rc::Rc<std::cell::RefCell<Vec<Option<String>>>>,
    }

    impl AudioOutputs for PiOutputs {
        type Sink = FakeAudio;

        fn driver(&self) -> &str {
            ALSA_DRIVER
        }

        fn devices(&mut self) -> Result<Vec<OutputDevice>, OutputError> {
            Ok(self.devices.clone())
        }

        fn open(&mut self, device: Option<&str>) -> Result<FakeAudio, OutputError> {
            self.opened.borrow_mut().push(device.map(str::to_owned));
            Ok(FakeAudio::new(SimClock::new(), 48_000, 6_144))
        }
    }

    const JACK: &str = "hw:CARD=Headphones,DEV=0";
    const HDMI: &str = "hw:CARD=vc4hdmi0,DEV=0";
    const USB: &str = "hw:CARD=Device,DEV=0";

    /// The sound devices of `model` with a USB adapter when `usb`. The
    /// HDMI card has a monitor, so `auto` of any other output takes it.
    fn pi_devices(model: Model, usb: bool) -> Vec<OutputDevice> {
        let mut hdmi = device(HDMI, OutputKind::Hdmi, "vc4-hdmi-0");
        hdmi.monitor = neptron_audio::Monitor::Present(Some("TV".to_owned()));
        let mut devices = vec![hdmi];
        if model != Model::Pi5 {
            devices.insert(0, device(JACK, OutputKind::Analog, PI_JACK_CARD));
        }
        if usb {
            devices.push(device(USB, OutputKind::Analog, "USB Audio"));
        }
        devices
    }

    /// The device that a board run on `model` opens with `setting`, and
    /// its notices.
    fn board_run(
        model: Model,
        usb: bool,
        setting: &str,
        sound: BoardSound,
    ) -> (Vec<Option<String>>, Vec<String>, bool) {
        let opened = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let outputs = PiOutputs {
            devices: pi_devices(model, usb),
            opened: opened.clone(),
        };
        let audio = open_board_audio(Ok(outputs), setting, sound);
        let silent = matches!(audio.sink, MaybeSink::Silent);
        let calls = opened.borrow().clone();
        (calls, audio.notices, silent)
    }

    /// The route of each board, answer and model: the include moves the
    /// PWM to GPIO 18 and 19 only for RGB-Pi and the RGB Dual at 15 kHz on
    /// a Pi 3 and 4, and `auto` of a board run never plays on HDMI.
    #[test]
    fn each_board_answer_and_model_has_its_sound_route() {
        for board in Board::ALL {
            for answer in MonitorAnswer::ALL {
                for model in [Model::Pi3, Model::Pi4, Model::Pi5] {
                    let sound = board.sound(model, answer);
                    let expected = match (model, board, answer) {
                        (Model::Pi5, ..) => BoardSound::UsbOnly,
                        (_, Board::RgbDual, MonitorAnswer::Khz31)
                        | (_, Board::Vga666 | Board::Pi2Scart, _) => BoardSound::Jack,
                        (_, Board::RgbPi | Board::RgbDual, _) => BoardSound::Gpio18And19,
                    };
                    let case = format!("{board:?} {answer:?} {model:?}");
                    assert_eq!(sound, expected, "{case}");
                    let (calls, notices, silent) = board_run(model, false, AUTO_OUTPUT, sound);
                    match model {
                        Model::Pi5 => {
                            assert!(silent, "{case}");
                            assert!(calls.is_empty(), "{case}: nothing opens: {calls:?}");
                            assert!(notices.is_empty(), "{case}: {notices:?}");
                        }
                        _ => {
                            assert!(!silent, "{case}");
                            assert_eq!(calls, [Some(JACK.to_owned())], "{case}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_pi_5_board_run_plays_on_a_usb_adapter() {
        let (calls, notices, silent) =
            board_run(Model::Pi5, true, AUTO_OUTPUT, BoardSound::UsbOnly);
        assert!(!silent);
        assert_eq!(calls, [Some(USB.to_owned())]);
        assert!(notices.is_empty(), "{notices:?}");
    }

    #[test]
    fn a_named_device_keeps_its_meaning_on_a_board_run() {
        let (calls, _, silent) = board_run(Model::Pi4, false, HDMI, BoardSound::Jack);
        assert!(!silent);
        assert_eq!(calls, [Some(HDMI.to_owned())]);
    }

    #[test]
    fn the_board_backend_lists_no_hdmi_device_and_refuses_the_default_device() {
        let opened = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let mut outputs = BoardOutputs::new(
            PiOutputs {
                devices: pi_devices(Model::Pi4, true),
                opened: opened.clone(),
            },
            BoardSound::Jack,
        );
        let names: Vec<String> = outputs
            .devices()
            .expect("the list")
            .into_iter()
            .map(|d| d.name)
            .collect();
        assert_eq!(names, [JACK, USB]);
        assert!(matches!(outputs.open(None), Err(OutputError::Open { .. })));
        assert!(
            opened.borrow().is_empty(),
            "the default device is not opened"
        );
    }

    #[test]
    fn auto_plays_on_the_display_card_when_it_is_listed() {
        let outputs = Outputs { refuse: Vec::new() };
        let audio = open_audio(Ok(outputs), "auto", Some("no such card"));
        assert!(
            audio.log.contains("auto: the first analog output"),
            "{}",
            audio.log
        );
    }
}
