//! The ALSA playback PCMs, from the text of `/proc/asound`: the cards, the
//! playback PCMs, and the ELD of each HDMI or DisplayPort pin.
//!
//! Parsing is pure. [`AlsaText::read`] is the only file access: it runs
//! once at start, off the frame loop, and a file it cannot read is empty
//! text.

use std::path::Path;

use crate::{Monitor, OutputDevice, OutputKind};

/// The prefix of a stored ALSA name: `hw:CARD=<id>,DEV=<n>`.
pub const ALSA_NAME_PREFIX: &str = "hw:";

/// The text of `/proc/asound` that the list needs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AlsaText {
    /// `/proc/asound/cards`.
    pub cards: String,
    /// `/proc/asound/pcm`.
    pub pcm: String,
    /// The ELD files of each card: the card index and the text of one
    /// `card<N>/eld#*` file.
    pub elds: Vec<(u32, String)>,
}

impl AlsaText {
    /// Reads the text under `root` (`/proc/asound` on a device), with a
    /// lossy UTF-8 conversion. A missing or unreadable file is empty
    /// text, so the list is empty or shorter,
    /// and nothing stops the start.
    pub fn read(root: &Path) -> Self {
        // Lossy: one bad byte in a monitor name must not drop its ELD.
        let read = |path: &Path| {
            std::fs::read(path)
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                .unwrap_or_default()
        };
        let cards = read(&root.join("cards"));
        let pcm = read(&root.join("pcm"));
        let mut elds = Vec::new();
        for card in parse_cards(&cards) {
            let dir = root.join(format!("card{}", card.index));
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            let mut names: Vec<_> = entries
                .filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.starts_with("eld#"))
                .collect();
            names.sort();
            for name in names {
                elds.push((card.index, read(&dir.join(name))));
            }
        }
        Self { cards, pcm, elds }
    }
}

/// One sound card of `/proc/asound/cards`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlsaCard {
    /// The card index.
    pub index: u32,
    /// The card id, such as `PCH`: stable when another card is plugged in.
    pub id: String,
    /// The driver, such as `HDA-Intel` or `vc4-hdmi`. The kernel cuts it
    /// to 15 characters.
    pub driver: String,
    /// The card name, such as `HDA Intel PCH`.
    pub name: String,
}

/// One playback PCM of `/proc/asound/pcm`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlsaPcm {
    /// The card index.
    pub card: u32,
    /// The PCM device number.
    pub device: u32,
    /// The PCM id, such as `HDMI 0`.
    pub id: String,
    /// The PCM name, such as `ALC221 Analog`.
    pub name: String,
}

/// What one ELD file says about the monitor on its pin.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Eld {
    /// `monitor_present 1`.
    pub present: bool,
    /// `eld_valid 1`: the monitor takes audio.
    pub valid: bool,
    /// `monitor_name`, when the file has one.
    pub name: Option<String>,
}

/// The cards of the text of `/proc/asound/cards`. Lines of another form
/// are skipped.
pub fn parse_cards(text: &str) -> Vec<AlsaCard> {
    text.lines()
        .filter_map(|line| {
            let (index, rest) = line.trim_start().split_once(' ')?;
            let index = index.parse().ok()?;
            let (id, rest) = rest.trim_start().strip_prefix('[')?.split_once(']')?;
            let rest = rest.strip_prefix(':')?;
            let (driver, name) = rest.split_once(" - ").unwrap_or(("", rest));
            Some(AlsaCard {
                index,
                id: id.trim().to_owned(),
                driver: driver.trim().to_owned(),
                name: name.trim().to_owned(),
            })
        })
        .collect()
}

/// The playback PCMs of the text of `/proc/asound/pcm`. A capture-only
/// PCM and a line of another form are skipped.
pub fn parse_pcms(text: &str) -> Vec<AlsaPcm> {
    text.lines()
        .filter_map(|line| {
            let (address, rest) = line.split_once(": ")?;
            let (card, device) = address.trim().split_once('-')?;
            let mut parts = rest.split(" : ");
            let id = parts.next()?.trim();
            let name = parts.next()?.trim();
            let playback = parts.any(|p| p.trim().starts_with("playback"));
            playback.then(|| AlsaPcm {
                card: card.parse().unwrap_or(u32::MAX),
                device: device.parse().unwrap_or(u32::MAX),
                id: id.to_owned(),
                name: name.to_owned(),
            })
        })
        .filter(|p| p.card != u32::MAX && p.device != u32::MAX)
        .collect()
}

/// The monitor state of the text of one ELD file.
pub fn parse_eld(text: &str) -> Eld {
    let mut eld = Eld::default();
    for line in text.lines() {
        let line = line.trim();
        let (key, value) = line
            .split_once(char::is_whitespace)
            .map_or((line, ""), |(k, v)| (k, v.trim()));
        match key {
            "monitor_present" => eld.present = value == "1",
            "eld_valid" => eld.valid = value == "1",
            "monitor_name" if !value.is_empty() => eld.name = Some(value.to_owned()),
            _ => {}
        }
    }
    eld
}

/// True for an HDMI or DisplayPort PCM, from its id.
pub fn is_digital(pcm: &AlsaPcm) -> bool {
    pcm.id.starts_with("HDMI") || pcm.id.starts_with("DP") || pcm.id.contains("DisplayPort")
}

/// True for a card of HDMI or DisplayPort outputs only: its id or its
/// driver holds `HDMI`, in any case. The `vc4-hdmi` card of a Raspberry Pi
/// names its PCM `MAI PCM i2s-hifi-0`, so its PCM id tells nothing.
pub fn is_hdmi_card(card: &AlsaCard) -> bool {
    [card.id.as_str(), card.driver.as_str()]
        .iter()
        .any(|text| text.to_ascii_uppercase().contains("HDMI"))
}

/// True for an S/PDIF PCM: its id or name holds `Digital`, `S/PDIF`,
/// `SPDIF` or `IEC958`. It is not an analog output.
pub fn is_spdif(pcm: &AlsaPcm) -> bool {
    [pcm.id.as_str(), pcm.name.as_str()].iter().any(|text| {
        let upper = text.to_ascii_uppercase();
        ["DIGITAL", "S/PDIF", "SPDIF", "IEC958"]
            .iter()
            .any(|word| upper.contains(word))
    })
}

/// The stored name of a PCM: `hw:CARD=<id>,DEV=<n>`.
pub fn alsa_name(card_id: &str, device: u32) -> String {
    format!("{ALSA_NAME_PREFIX}CARD={card_id},DEV={device}")
}

/// The PCM that ALSA opens for a stored name: `plughw:` in place of `hw:`,
/// so that ALSA converts the format and the rate when the hardware needs
/// it. Another name is opened as it is.
pub fn open_name(name: &str) -> String {
    match name.strip_prefix(ALSA_NAME_PREFIX) {
        Some(rest) => format!("plughw:{rest}"),
        None => name.to_owned(),
    }
}

/// The playback devices of the text, in menu order: the cards in index
/// order with their PCMs in device order, and the HDMI or DisplayPort PCMs
/// with no monitor last. A PCM of a card that `cards` does not list is
/// left out.
///
/// The monitor of an HDMI PCM comes from the counts of its card: `/proc`
/// does not say which PCM a pin uses. With `v` ELDs that are present and
/// valid and `h` HDMI PCMs, `v = 0` means no monitor on any of them, and
/// `v = h` means a monitor on each, named when `h = 1`. Any other count
/// leaves the monitor of each PCM unknown.
pub fn alsa_outputs(text: &AlsaText) -> Vec<OutputDevice> {
    let cards = parse_cards(&text.cards);
    let pcms = parse_pcms(&text.pcm);
    let digital_on = |card: &AlsaCard, pcm: &AlsaPcm| {
        pcm.card == card.index && (is_digital(pcm) || is_hdmi_card(card))
    };
    let hdmi_cards = cards
        .iter()
        .filter(|c| pcms.iter().any(|p| digital_on(c, p)))
        .count();
    let mut listed = Vec::new();
    let mut last = Vec::new();
    let mut k = 0;
    for card in &cards {
        let card_elds = text.elds.iter().filter(|(index, _)| *index == card.index);
        // The HDMI card of a Pi has no ELD file in /proc, so the monitor of
        // a PCM that is HDMI by its card only is unknown, not absent.
        let no_eld_file = card_elds.clone().next().is_none();
        let elds: Vec<Eld> = card_elds
            .map(|(_, t)| parse_eld(t))
            .filter(|e| e.present && e.valid)
            .collect();
        let digital = pcms.iter().filter(|p| digital_on(card, p)).count();
        // One card with HDMI PCMs counts them per card; with two or more
        // cards the count runs across them, so the labels differ early.
        if hdmi_cards < 2 {
            k = 0;
        }
        for pcm in pcms.iter().filter(|p| p.card == card.index) {
            let entry = |head: String, tail: &str, detail: String, monitor, kind| Labelled {
                head,
                tail: tail.to_owned(),
                card_id: card.id.clone(),
                pcm_name: pcm.name.clone(),
                device_number: pcm.device,
                device: OutputDevice {
                    name: alsa_name(&card.id, pcm.device),
                    label: String::new(),
                    detail,
                    monitor,
                    kind,
                    card_name: card.name.clone(),
                },
            };
            if !digital_on(card, pcm) {
                let (head, kind) = if is_spdif(pcm) {
                    ("Digital", OutputKind::Digital)
                } else {
                    ("Analog", OutputKind::Analog)
                };
                listed.push(entry(
                    head.to_owned(),
                    &card.name,
                    pcm.name.clone(),
                    Monitor::NotDigital,
                    kind,
                ));
                continue;
            }
            k += 1;
            let numbered = |detail: &str, monitor| {
                entry(
                    format!("HDMI/DP {k}"),
                    &card.name,
                    detail.to_owned(),
                    monitor,
                    OutputKind::Hdmi,
                )
            };
            let item = match (elds.len(), digital) {
                (0, _) if no_eld_file && !is_digital(pcm) => numbered("", Monitor::Unknown),
                (0, _) => numbered("Nothing connected", Monitor::Absent),
                (1, 1) => match elds[0].name.clone() {
                    Some(monitor) => entry(
                        monitor.clone(),
                        "HDMI/DP",
                        "Monitor connected".to_owned(),
                        Monitor::Present(Some(monitor)),
                        OutputKind::Hdmi,
                    ),
                    None => numbered("Monitor connected", Monitor::Present(None)),
                },
                (v, h) if v == h => numbered("Monitor connected", Monitor::Present(None)),
                _ => numbered("", Monitor::Unknown),
            };
            if item.device.monitor == Monitor::Absent {
                last.push(item);
            } else {
                listed.push(item);
            }
        }
    }
    listed.extend(last);
    label_all(listed)
}

/// A device whose label is still to be made: `<head> (<tail>)`, with
/// what can tell two equal labels apart.
struct Labelled {
    head: String,
    tail: String,
    card_id: String,
    pcm_name: String,
    device_number: u32,
    device: OutputDevice,
}

impl Labelled {
    /// The label with the brackets at `level`: 0 the tail, 1 the card id
    /// too, 2 the PCM name too, 3 the device number too.
    fn label(&self, level: u8) -> String {
        let mut inside = self.tail.clone();
        if level >= 1 {
            inside = format!("{inside}, {}", self.card_id);
        }
        if level >= 2 {
            inside = format!("{inside}, {}", self.pcm_name);
        }
        if level >= 3 {
            inside = format!("{inside}, {}", self.device_number);
        }
        format!("{} ({inside})", self.head)
    }
}

/// The most that [`Labelled::label`] adds to the brackets.
const LABEL_LEVEL_MAX: u8 = 3;

/// Gives each device its label. A label that two devices share gets more
/// in its brackets, step by step, until it is unique.
fn label_all(entries: Vec<Labelled>) -> Vec<OutputDevice> {
    let mut levels = vec![0u8; entries.len()];
    for _ in 0..LABEL_LEVEL_MAX {
        let labels: Vec<String> = entries
            .iter()
            .zip(&levels)
            .map(|(e, level)| e.label(*level))
            .collect();
        let mut changed = false;
        for (i, label) in labels.iter().enumerate() {
            if labels.iter().filter(|l| *l == label).count() > 1 && levels[i] < LABEL_LEVEL_MAX {
                levels[i] += 1;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    entries
        .into_iter()
        .zip(levels)
        .map(|(e, level)| {
            let label = e.label(level);
            OutputDevice { label, ..e.device }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::OutputKind;

    /// The text of the bench PC on 2026-11-13: one HDA card, a DELL
    /// monitor on DisplayPort, three HDMI PCMs.
    pub(crate) fn bench() -> AlsaText {
        let present = "monitor_present\t\t1\neld_valid\t\t1\ncodec_pin_nid\t\t0x5\nmonitor_name\t\tDELL U2724D\nconnection_type\t\tDisplayPort\n";
        let absent = "monitor_present\t\t0\neld_valid\t\t0\ncodec_pin_nid\t\t0x5\n";
        let mut elds = vec![(0, present.to_owned())];
        elds.extend((1..9).map(|_| (0, absent.to_owned())));
        AlsaText {
            cards: " 0 [PCH            ]: HDA-Intel - HDA Intel PCH\n                      HDA Intel PCH at 0xe1224000 irq 128\n".to_owned(),
            pcm: "00-00: ALC221 Analog : ALC221 Analog : playback 1 : capture 1\n00-03: HDMI 0 : HDMI 0 : playback 1\n00-07: HDMI 1 : HDMI 1 : playback 1\n00-08: HDMI 2 : HDMI 2 : playback 1\n".to_owned(),
            elds,
        }
    }

    fn eld(present: bool, valid: bool, name: &str) -> String {
        format!(
            "monitor_present\t\t{}\neld_valid\t\t{}\nmonitor_name\t\t{name}\n",
            u8::from(present),
            u8::from(valid)
        )
    }

    /// A card with one HDMI PCM (an AMD or NVIDIA style codec) and one USB
    /// card, with the ELDs of the HDMI card.
    fn one_hdmi(elds: &[String]) -> AlsaText {
        AlsaText {
            cards: " 0 [HDMI           ]: HDA-Intel - HDA ATI HDMI\n                      HDA ATI HDMI at 0x1 irq 1\n 1 [Device         ]: USB-Audio - USB Audio Device\n                      Generic USB Audio at usb-1\n".to_owned(),
            pcm: "00-03: HDMI 0 : HDMI 0 : playback 1\n01-00: USB Audio : USB Audio : playback 1 : capture 1\n01-01: USB Audio #1 : USB Audio #1 : capture 1\n".to_owned(),
            elds: elds.iter().map(|t| (0, t.clone())).collect(),
        }
    }

    fn view(devices: &[OutputDevice]) -> Vec<(&str, &str, &str)> {
        devices
            .iter()
            .map(|d| (d.name.as_str(), d.label.as_str(), d.detail.as_str()))
            .collect()
    }

    #[test]
    fn cards_pcms_and_elds_parse_from_the_proc_text() {
        let text = bench();
        assert_eq!(
            parse_cards(&text.cards),
            [AlsaCard {
                index: 0,
                id: "PCH".to_owned(),
                driver: "HDA-Intel".to_owned(),
                name: "HDA Intel PCH".to_owned()
            }]
        );
        let pcms = parse_pcms(&text.pcm);
        let devices: Vec<_> = pcms.iter().map(|p| (p.device, p.id.as_str())).collect();
        assert_eq!(
            devices,
            [
                (0, "ALC221 Analog"),
                (3, "HDMI 0"),
                (7, "HDMI 1"),
                (8, "HDMI 2")
            ]
        );
        assert_eq!(pcms[0].name, "ALC221 Analog");
        assert_eq!(
            parse_eld(&text.elds[0].1),
            Eld {
                present: true,
                valid: true,
                name: Some("DELL U2724D".to_owned())
            }
        );
        assert_eq!(parse_eld(&text.elds[1].1), Eld::default());
        assert_eq!(parse_eld(""), Eld::default());
        assert!(parse_cards("garbage\n[x]\n").is_empty());
        assert!(parse_pcms("00-00: Only : capture 1\nbad line\n").is_empty());
    }

    #[test]
    fn the_bench_lists_the_analog_output_and_three_hdmi_outputs_of_unknown_monitor() {
        let devices = alsa_outputs(&bench());
        assert_eq!(
            view(&devices),
            [
                (
                    "hw:CARD=PCH,DEV=0",
                    "Analog (HDA Intel PCH)",
                    "ALC221 Analog"
                ),
                ("hw:CARD=PCH,DEV=3", "HDMI/DP 1 (HDA Intel PCH)", ""),
                ("hw:CARD=PCH,DEV=7", "HDMI/DP 2 (HDA Intel PCH)", ""),
                ("hw:CARD=PCH,DEV=8", "HDMI/DP 3 (HDA Intel PCH)", ""),
            ]
        );
        assert_eq!(devices[0].monitor, Monitor::NotDigital);
        assert_eq!(devices[0].kind, OutputKind::Analog);
        assert!(devices[1..].iter().all(|d| d.kind == OutputKind::Hdmi));
        assert!(devices[1..].iter().all(|d| d.monitor == Monitor::Unknown));
    }

    #[test]
    fn a_single_hdmi_pcm_with_a_valid_eld_carries_the_monitor_name() {
        let devices = alsa_outputs(&one_hdmi(&[eld(true, true, "SONY TV")]));
        assert_eq!(
            view(&devices),
            [
                (
                    "hw:CARD=HDMI,DEV=3",
                    "SONY TV (HDMI/DP)",
                    "Monitor connected"
                ),
                (
                    "hw:CARD=Device,DEV=0",
                    "Analog (USB Audio Device)",
                    "USB Audio"
                ),
            ]
        );
        assert_eq!(
            devices[0].monitor,
            Monitor::Present(Some("SONY TV".to_owned()))
        );
    }

    #[test]
    fn hdmi_pcms_with_no_valid_eld_have_nothing_connected_and_come_last() {
        for elds in [
            vec![],
            vec![eld(false, false, "")],
            vec![eld(true, false, "CRT DAC")],
        ] {
            let devices = alsa_outputs(&one_hdmi(&elds));
            assert_eq!(
                view(&devices),
                [
                    (
                        "hw:CARD=Device,DEV=0",
                        "Analog (USB Audio Device)",
                        "USB Audio"
                    ),
                    (
                        "hw:CARD=HDMI,DEV=3",
                        "HDMI/DP 1 (HDA ATI HDMI)",
                        "Nothing connected"
                    ),
                ],
                "{elds:?}"
            );
            assert_eq!(devices[1].monitor, Monitor::Absent);
        }
    }

    #[test]
    fn more_valid_elds_than_pcms_leave_the_monitor_unknown() {
        let devices = alsa_outputs(&one_hdmi(&[eld(true, true, "A"), eld(true, true, "B")]));
        assert_eq!(devices[0].monitor, Monitor::Unknown);
        assert_eq!(devices[0].label, "HDMI/DP 1 (HDA ATI HDMI)");
    }

    #[test]
    fn every_hdmi_pcm_with_a_monitor_is_present_with_no_name() {
        let mut text = bench();
        text.elds = (0..3)
            .map(|i| (0, eld(true, true, &format!("M{i}"))))
            .collect();
        let devices = alsa_outputs(&text);
        assert!(
            devices[1..]
                .iter()
                .all(|d| d.monitor == Monitor::Present(None))
        );
        assert_eq!(devices[1].detail, "Monitor connected");
    }

    #[test]
    fn missing_text_gives_an_empty_list() {
        assert!(alsa_outputs(&AlsaText::default()).is_empty());
        let mut text = bench();
        text.cards.clear();
        assert!(alsa_outputs(&text).is_empty(), "a PCM of no listed card");
        let dir = std::env::temp_dir().join(format!("neptron-alsa-none-{}", std::process::id()));
        assert_eq!(AlsaText::read(&dir), AlsaText::default());
    }

    #[test]
    fn the_reader_takes_the_files_of_a_proc_tree() {
        let dir = std::env::temp_dir().join(format!("neptron-alsa-{}", std::process::id()));
        let card = dir.join("card0");
        std::fs::create_dir_all(&card).unwrap();
        let text = bench();
        std::fs::write(dir.join("cards"), &text.cards).unwrap();
        std::fs::write(dir.join("pcm"), &text.pcm).unwrap();
        std::fs::write(card.join("eld#2.0"), &text.elds[0].1).unwrap();
        std::fs::write(card.join("eld#2.1"), &text.elds[1].1).unwrap();
        std::fs::write(card.join("codec#0"), "Codec: Realtek ALC221\n").unwrap();
        let read = AlsaText::read(&dir);
        assert_eq!(read.cards, text.cards);
        assert_eq!(read.pcm, text.pcm);
        assert_eq!(read.elds, text.elds[..2]);
        // A leftover folder in the temp dir does no harm.
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_bench_labels_differ_in_their_first_14_characters() {
        let labels: Vec<String> = alsa_outputs(&bench())
            .iter()
            .map(|d| d.label.chars().take(14).collect())
            .collect();
        for (i, label) in labels.iter().enumerate() {
            assert!(!labels[..i].contains(label), "{labels:?}");
        }
    }

    #[test]
    fn two_cards_of_one_model_get_their_card_id_in_the_label() {
        let text = AlsaText {
            cards: " 0 [Device         ]: USB-Audio - USB Audio\n 1 [Device_1       ]: USB-Audio - USB Audio\n".to_owned(),
            pcm: "00-00: USB Audio : USB Audio : playback 1\n01-00: USB Audio : USB Audio : playback 1\n".to_owned(),
            elds: Vec::new(),
        };
        let labels: Vec<String> = alsa_outputs(&text).into_iter().map(|d| d.label).collect();
        assert_eq!(
            labels,
            ["Analog (USB Audio, Device)", "Analog (USB Audio, Device_1)"]
        );
    }

    #[test]
    fn a_bad_byte_in_a_monitor_name_keeps_the_eld() {
        let dir = std::env::temp_dir().join(format!("neptron-alsa-lossy-{}", std::process::id()));
        let card = dir.join("card0");
        std::fs::create_dir_all(&card).unwrap();
        let text = bench();
        std::fs::write(dir.join("cards"), &text.cards).unwrap();
        std::fs::write(dir.join("pcm"), &text.pcm).unwrap();
        let mut eld = b"monitor_present\t1\neld_valid\t1\nmonitor_name\tTV ".to_vec();
        eld.extend_from_slice(&[0xFF, b'X', b'\n']);
        std::fs::write(card.join("eld#2.0"), eld).unwrap();
        let read = AlsaText::read(&dir);
        assert_eq!(read.elds.len(), 1);
        let parsed = parse_eld(&read.elds[0].1);
        assert!(parsed.present && parsed.valid);
        assert_eq!(parsed.name.as_deref(), Some("TV \u{FFFD}X"));
        // A leftover folder in the temp dir does no harm.
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_spdif_pcm_is_digital_and_equal_labels_get_the_pcm_name() {
        let text = AlsaText {
            cards: " 0 [PCH            ]: HDA-Intel - HDA Intel PCH\n".to_owned(),
            pcm: "00-00: ALC892 Analog : ALC892 Analog : playback 1 : capture 1\n00-01: ALC892 Digital : ALC892 Digital : playback 1\n00-02: ALC892 Alt Analog : ALC892 Alt Analog : playback 1 : capture 1\n".to_owned(),
            elds: Vec::new(),
        };
        let devices = alsa_outputs(&text);
        assert_eq!(
            view(&devices),
            [
                (
                    "hw:CARD=PCH,DEV=0",
                    "Analog (HDA Intel PCH, PCH, ALC892 Analog)",
                    "ALC892 Analog"
                ),
                (
                    "hw:CARD=PCH,DEV=1",
                    "Digital (HDA Intel PCH)",
                    "ALC892 Digital"
                ),
                (
                    "hw:CARD=PCH,DEV=2",
                    "Analog (HDA Intel PCH, PCH, ALC892 Alt Analog)",
                    "ALC892 Alt Analog"
                ),
            ]
        );
        let kinds: Vec<_> = devices.iter().map(|d| d.kind).collect();
        assert_eq!(
            kinds,
            [OutputKind::Analog, OutputKind::Digital, OutputKind::Analog]
        );
        for id in ["S/PDIF", "SPDIF Out", "IEC958", "Realtek Digital"] {
            let pcm = AlsaPcm {
                card: 0,
                device: 1,
                id: id.to_owned(),
                name: id.to_owned(),
            };
            assert!(is_spdif(&pcm), "{id}");
        }
    }

    #[test]
    fn labels_equal_after_the_pcm_name_get_the_device_number() {
        let text = AlsaText {
            cards: " 0 [PCH            ]: HDA-Intel - HDA Intel PCH\n".to_owned(),
            pcm: "00-00: Out : Out : playback 1\n00-01: Out : Out : playback 1\n".to_owned(),
            elds: Vec::new(),
        };
        let labels: Vec<String> = alsa_outputs(&text).into_iter().map(|d| d.label).collect();
        assert_eq!(
            labels,
            [
                "Analog (HDA Intel PCH, PCH, Out, 0)",
                "Analog (HDA Intel PCH, PCH, Out, 1)"
            ]
        );
    }

    #[test]
    fn hdmi_outputs_of_two_cards_are_numbered_across_the_cards() {
        let text = AlsaText {
            cards: " 0 [PCH            ]: HDA-Intel - HDA Intel PCH\n 1 [NVidia         ]: HDA-Intel - HDA NVidia\n".to_owned(),
            pcm: "00-00: ALC892 Analog : ALC892 Analog : playback 1\n00-03: HDMI 0 : HDMI 0 : playback 1\n01-03: HDMI 0 : HDMI 0 : playback 1\n01-07: HDMI 1 : HDMI 1 : playback 1\n".to_owned(),
            elds: vec![(0, "monitor_present 1\neld_valid 1\n".to_owned())],
        };
        let labels: Vec<String> = alsa_outputs(&text).into_iter().map(|d| d.label).collect();
        assert_eq!(
            labels,
            [
                "Analog (HDA Intel PCH)",
                "HDMI/DP 1 (HDA Intel PCH)",
                "HDMI/DP 2 (HDA NVidia)",
                "HDMI/DP 3 (HDA NVidia)",
            ]
        );
        let short: Vec<String> = labels
            .iter()
            .map(|l| l.chars().take(14).collect())
            .collect();
        for (i, label) in short.iter().enumerate() {
            assert!(!short[..i].contains(label), "{short:?}");
        }
    }

    /// The text of a Pi 3 B with `vc4-kms-v3d` and `dtparam=audio=on`:
    /// the jack card of `snd_bcm2835` and the HDMI card of `vc4`. The
    /// `vc4-hdmi` card has no ELD file in `/proc`.
    fn pi3(jack: bool) -> AlsaText {
        let mut cards = String::new();
        let mut pcm = String::new();
        let hdmi = u32::from(jack);
        if jack {
            cards.push_str(" 0 [Headphones     ]: bcm2835_headpho - bcm2835 Headphones\n                      bcm2835 Headphones\n");
            pcm.push_str("00-00: bcm2835 Headphones : bcm2835 Headphones : playback 8\n");
        }
        cards.push_str(&format!(
            " {hdmi} [vc4hdmi        ]: vc4-hdmi - vc4-hdmi\n                      vc4-hdmi\n"
        ));
        pcm.push_str(&format!(
            "0{hdmi}-00: MAI PCM i2s-hifi-0 : MAI PCM i2s-hifi-0 : playback 1\n"
        ));
        AlsaText {
            cards,
            pcm,
            elds: Vec::new(),
        }
    }

    #[test]
    fn the_pi_hdmi_card_is_hdmi_and_the_jack_card_is_analog() {
        let devices = alsa_outputs(&pi3(true));
        assert_eq!(
            view(&devices),
            [
                (
                    "hw:CARD=Headphones,DEV=0",
                    "Analog (bcm2835 Headphones)",
                    "bcm2835 Headphones"
                ),
                ("hw:CARD=vc4hdmi,DEV=0", "HDMI/DP 1 (vc4-hdmi)", ""),
            ]
        );
        assert_eq!(devices[0].kind, OutputKind::Analog);
        assert_eq!(devices[1].kind, OutputKind::Hdmi);
        // No ELD file: /proc cannot tell whether HDMI is on.
        assert_eq!(devices[1].monitor, Monitor::Unknown);
        let choice = crate::auto_choice(&devices);
        assert_eq!(choice.device.as_deref(), Some("hw:CARD=Headphones,DEV=0"));
    }

    /// The text of a Pi 4 on HDMI: the jack card, and one `vc4-hdmi` card
    /// for each port, each with no ELD file.
    fn pi4() -> AlsaText {
        AlsaText {
            cards: " 0 [Headphones     ]: bcm2835_headpho - bcm2835 Headphones\n                      bcm2835 Headphones\n 1 [vc4hdmi0       ]: vc4-hdmi - vc4-hdmi-0\n                      vc4-hdmi-0\n 2 [vc4hdmi1       ]: vc4-hdmi - vc4-hdmi-1\n                      vc4-hdmi-1\n".to_owned(),
            pcm: "00-00: bcm2835 Headphones : bcm2835 Headphones : playback 8\n01-00: MAI PCM i2s-hifi-0 : MAI PCM i2s-hifi-0 : playback 1\n02-00: MAI PCM i2s-hifi-0 : MAI PCM i2s-hifi-0 : playback 1\n".to_owned(),
            elds: Vec::new(),
        }
    }

    #[test]
    fn auto_takes_the_hdmi_card_of_the_port_in_use_on_a_pi() {
        let devices = alsa_outputs(&pi4());
        assert_eq!(
            devices
                .iter()
                .map(|d| d.card_name.as_str())
                .collect::<Vec<_>>(),
            ["bcm2835 Headphones", "vc4-hdmi-0", "vc4-hdmi-1"]
        );
        let on = |card| crate::auto_choice_on(&devices, card).device;
        assert_eq!(
            on(Some("vc4-hdmi-0")).as_deref(),
            Some("hw:CARD=vc4hdmi0,DEV=0")
        );
        assert_eq!(
            on(Some("vc4-hdmi-1")).as_deref(),
            Some("hw:CARD=vc4hdmi1,DEV=0")
        );
        assert_eq!(
            on(None).as_deref(),
            Some("hw:CARD=Headphones,DEV=0"),
            "with no display card, the rule of every machine"
        );
        assert_eq!(
            on(Some("bcm2835 Headphones")).as_deref(),
            Some("hw:CARD=Headphones,DEV=0"),
            "only an HDMI device of the card counts"
        );
        assert_eq!(
            on(Some("vc4-hdmi-2")).as_deref(),
            Some("hw:CARD=Headphones,DEV=0")
        );
    }

    #[test]
    fn with_no_jack_card_auto_does_not_take_the_pi_hdmi_card() {
        let devices = alsa_outputs(&pi3(false));
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].kind, OutputKind::Hdmi);
        assert_eq!(devices[0].label, "HDMI/DP 1 (vc4-hdmi)");
        assert_eq!(crate::auto_choice(&devices).device, None);
    }

    #[test]
    fn the_card_id_or_driver_marks_an_hdmi_card() {
        let card = |id: &str, driver: &str| AlsaCard {
            index: 0,
            id: id.to_owned(),
            driver: driver.to_owned(),
            name: String::new(),
        };
        assert!(is_hdmi_card(&card("vc4hdmi", "vc4-hdmi")));
        assert!(is_hdmi_card(&card("vc4hdmi0", "vc4-hdmi")));
        assert!(is_hdmi_card(&card("x", "vc4hdmi")));
        assert!(!is_hdmi_card(&card("Headphones", "bcm2835_headpho")));
        assert!(!is_hdmi_card(&card("PCH", "HDA-Intel")));
        assert!(!is_hdmi_card(&card("Device", "USB-Audio")));
    }

    #[test]
    fn a_stored_name_opens_through_plughw() {
        assert_eq!(alsa_name("PCH", 3), "hw:CARD=PCH,DEV=3");
        assert_eq!(open_name("hw:CARD=PCH,DEV=3"), "plughw:CARD=PCH,DEV=3");
        assert_eq!(open_name("default"), "default");
    }
}
