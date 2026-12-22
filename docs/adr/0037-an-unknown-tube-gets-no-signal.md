# 0037: An unknown tube gets no signal, and an EDID allows no line rate under 30 kHz

- Status: accepted (owner, 2026-12-15, T152)
- Date: 2026-12-15
- Task: T152

## Context

The CRT safety model of the first definition (`05-crt-safety-model.md`, in the git history before 2026-12-22) and ADR 0013 start a display with no EDID and no named preset at 15 kHz (`generic_15`): "a 31 kHz monitor shows out of range harmlessly". ADR 0027 found no source for that claim for a fixed-frequency chassis, and some evidence against it (facts F1 to F7: a line that is too long stresses the horizontal output transistor, and one such line can be enough). ADR 0027 changed the rule only for a named preset with no range under 19 kHz.

With `display.monitor = auto`, a 31 kHz PC monitor behind a bad cable, a KVM switch or a converter gives no EDID, and it got 15 kHz with no prompt. A timed revert cannot protect it: the harm can come in one frame.

The research of T152 (`docs/spec/tube-choice.md`, section 1) adds: converters and KVM switches answer the EDID read and can change, replace or cache the EDID; a real CRT EDID never gives a lowest line rate under 27 kHz, and an EDID with a 15 kHz minimum is a projector, a plasma, a KVM switch or a converter; many CRT EDIDs are version 1.0 to 1.2, which the parser refused.

## Decision

The owner decided on 2026-12-15:

1. On a physical output that is no TV, with no Screen type that the user chose and no usable EDID, NEPTRON sends no signal and plays the tone of no signal. It stays so until the user sets `[display] monitor` in `neptron.toml` on the boot partition, or with `neptronctl`. There is no choice with a pad. The revert, the timeout, safe mode and the blind recovery at such a place give no signal, never 15 kHz.
2. An EDID never allows a line rate under 30 kHz. Only a Screen type that the user chose does. An EDID range under 30 kHz is cut at 30 kHz.
3. A valid EDID 1.0 to 1.2 with a range limits descriptor counts, under the sanity rules of `docs/spec/tube-choice.md`, section 5.
4. With `auto`, the EDID of a converter is used, cut to the limits of the converter (a lowest pixel clock of 25 MHz), and the dialog "Keep this picture?" opens at the first boot of the place. Its revert goes to no signal.
5. A DP connector that ends in a VGA converter is an analog connector in the rules that protect analog connectors.

The design is in `docs/spec/tube-choice.md`. No signal is the profile with no range of ADR 0027, with the id `<setting>@no_screen_type`: one display path, a blank, no new backend code. The validator and the hard rails do not change.

This amends ADR 0013 (the safe default of a display with no EDID is no longer `generic_15`) and extends ADR 0027 (no signal is also the safe default of a display that nobody named). `05-crt-safety-model.md` still says that an unknown display starts at 15 kHz; the task report asks the owner to change it.

## Consequences

- A user with a 15 kHz tube and `auto` gets no picture after the update until the Screen type is set. The release notes, the website and the comment in `neptron.toml` say how. A 15 kHz last known good in the record does not count as a choice.
- A digital connector with no EDID (an HDMI output whose EDID read failed) gets no signal with `auto`, because it can be an adapter to a tube.
- A `Virtual` connector and a run that opened no DRM display (the desktop window, a test backend) keep `generic_15`: no tube can be on them. The tier 3 boot check runs on `vkms` and does not change.
- The owner's bench (a DP-to-VGA bridge and a SyncMaster 750s) opens the boot prompt once after the update.
- EDIDs that the parser refused (1.0 to 1.2) now give a profile; EDIDs that it took and that disagree with their own timings, or that claim 1.4 before 2006, now give none.

## Alternatives

- **Keep 15 kHz for `auto` with no EDID.** No source supports it for a fixed-frequency or 31 kHz-only chassis (ADR 0027).
- **Choose the line rate with a pad button at boot.** The owner refused it: a pad can have a wrong mapping, and a wrong press sends a wrong line rate to an unknown tube.
- **31 kHz (640x480) for `auto` with no EDID.** It can harm a 15 kHz tube, which is the most common tube of the users.
- **Distrust every EDID with a minimum under 27 kHz.** The owner chose to cut such a range at 30 kHz: the upper part of the range is still the best information NEPTRON has.
