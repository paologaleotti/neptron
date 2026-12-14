//! Audio out: rubato resampler, dynamic rate control, the SDL3 sink, and
//! the beep of the recovery hold.
//!
//! `docs/spec/pacing-audio.md` is the specification.

#![forbid(unsafe_code)]

mod alsa;
mod beep;
mod control;
mod error;
mod gain;
mod meter;
mod outputs;
mod pipeline;
mod rates;
#[cfg(feature = "sdl3")]
mod sdl;
mod speaker;

pub use alsa::{
    ALSA_NAME_PREFIX, AlsaCard, AlsaPcm, AlsaText, Eld, alsa_name, alsa_outputs, is_digital,
    is_hdmi_card, is_spdif, open_name, parse_cards, parse_eld, parse_pcms,
};
pub use beep::{
    BEEP_DEVICE_TAIL_NS, BEEP_LENGTH_NS, BEEP_PEAK_SAMPLE, BEEP_TONES, BeepError, BeepGate,
    TONE_STEPS, Tone, ToneDevice, ToneGuard, ToneStep, beep_frames, beep_samples, play_tones,
    tone_steps,
};
pub use control::{CONTROL_SPAN_MS, MAX_RATE_DEVIATION_PPM, RateControl};
pub use error::AudioError;
pub use gain::{GAIN_UNITY_Q24, VOLUME_MAX_PERCENT, VOLUME_RAMP_MS, gain_q24, scale};
pub use meter::{FLIP_METER_INTERVALS, FLIP_METER_MIN_INTERVALS, FlipRateMeter};
pub use outputs::{
    ALSA_DRIVER, AUTO_OUTPUT, AudioOutputs, AutoChoice, Monitor, OpenedDevice, OpenedOutput,
    OutputDevice, OutputError, OutputKind, OutputNotice, auto_choice, auto_choice_on, open_output,
    open_output_on, output_label,
};
pub use pipeline::{
    AudioPipeline, AudioStats, FADE_MS, MAX_INPUT_PER_FRAME_MS, MUTE_COVER_MS, Resampling,
};
pub use rates::{
    CoreTiming, MAX_CORE_FRAME_RATE_MHZ, MAX_CORE_SAMPLE_RATE_MHZ, MAX_DEVICE_RATE_HZ,
    MIN_CORE_FRAME_RATE_MHZ, MIN_CORE_SAMPLE_RATE_MHZ, MIN_DEVICE_RATE_HZ, check_device_rate,
};
#[cfg(feature = "sdl3")]
pub use sdl::{
    DEVICE_BUFFER_FRAMES, DEVICE_PERIOD_FRAMES, SINK_CAPACITY_MS, Sdl3Outputs, Sdl3Sink, SinkError,
};
pub use speaker::{
    EV_SND, INPUT_EVENT_BYTES, PcSpeaker, SND_TONE, has_tone, open_tone_devices,
    silence_tone_devices, tone_devices, tone_event,
};
