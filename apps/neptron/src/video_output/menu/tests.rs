use super::*;
use crate::video_output::{Card, Model};

fn pc_two_cards() -> MachineFacts {
    MachineFacts::new(
        Model::Pc,
        vec![
            Card::new("card0", &["HDMI-A-1", "DP-1"]),
            Card::new("card1", &["HDMI-A-1", "VGA-1"]),
        ],
    )
}

fn labels(entries: &[MenuEntry]) -> Vec<&str> {
    entries.iter().map(|e| e.label.as_str()).collect()
}

fn choice(value: &str) -> VideoChoice {
    VideoChoice::parse(value).expect("a choice")
}

#[test]
fn a_pc_lists_every_connector_of_its_cards_with_the_prefix_only_on_two_cards() {
    let facts = pc_two_cards();
    let entries = menu_entries(&facts, &VideoChoice::Auto, &[]);
    assert_eq!(
        labels(&entries),
        ["auto", "card0/HDMI-A-1", "DP-1", "card1/HDMI-A-1", "VGA-1"]
    );
    assert_eq!(in_use(&entries), 0);
    for entry in &entries[1..] {
        assert_eq!(entry.restart, Some(RestartKind::App), "{}", entry.label);
        assert_eq!(entry.refused, None);
    }
}

#[test]
fn a_bare_name_in_the_file_is_the_entry_of_its_first_card() {
    let facts = pc_two_cards();
    let entries = menu_entries(&facts, &choice("HDMI-A-1"), &[]);
    assert_eq!(in_use(&entries), 1, "card0/HDMI-A-1 opens the same output");
    assert_eq!(entries[1].restart, None);
    assert_eq!(entries[3].restart, Some(RestartKind::App));
    assert_eq!(entries.len(), 5, "no extra entry");
}

#[test]
fn a_connector_of_a_pc_with_no_display_has_the_help() {
    let facts = pc_two_cards();
    let displays = [("card1".to_owned(), "VGA-1".to_owned())];
    let entries = menu_entries(&facts, &VideoChoice::Auto, &displays);
    let help: Vec<_> = entries.iter().map(|e| e.help).collect();
    assert_eq!(
        help,
        [
            None,
            Some(NO_DISPLAY_HELP),
            Some(NO_DISPLAY_HELP),
            Some(NO_DISPLAY_HELP),
            None
        ]
    );
    assert_eq!(NO_DISPLAY_HELP, "no display found");
}

#[test]
fn each_pi_lists_the_names_of_its_model_in_both_states() {
    for (model, names) in [
        (Model::Pi3, vec!["auto", "HDMI-A-1", "Composite-1"]),
        (
            Model::Pi4,
            vec!["auto", "HDMI-A-1", "HDMI-A-2", "Composite-1"],
        ),
        (
            Model::Pi5,
            vec!["auto", "HDMI-A-1", "HDMI-A-2", "Composite-1"],
        ),
    ] {
        for cards in [
            vec![Card::new("card1", &["HDMI-A-1"])],
            vec![Card::new("card1", &["Composite-1"])],
        ] {
            let facts = MachineFacts::new(model, cards);
            let entries = menu_entries(&facts, &VideoChoice::Auto, &[]);
            assert_eq!(labels(&entries), names, "{model:?}");
            assert!(entries.iter().all(|e| e.help.is_none()), "{model:?}");
        }
    }
}

/// The restart that each change needs: the include before and after
/// (3.8). A Pi 4 restarts the machine between HDMI and composite; every
/// other change restarts NEPTRON.
#[test]
fn a_pi_4_restarts_the_machine_only_between_hdmi_and_composite() {
    let hdmi = MachineFacts::new(
        Model::Pi4,
        vec![Card::new("card1", &["HDMI-A-1", "HDMI-A-2"])],
    );
    let entries = menu_entries(&hdmi, &choice("HDMI-A-1"), &[]);
    let kinds: Vec<_> = entries.iter().map(|e| e.restart).collect();
    assert_eq!(
        kinds,
        [
            Some(RestartKind::App),
            None,
            Some(RestartKind::App),
            Some(RestartKind::Machine)
        ]
    );
    let mut composite = MachineFacts::new(Model::Pi4, vec![Card::new("card1", &["Composite-1"])]);
    composite.include = "enable_tvout=1\ndtparam=composite\n".to_owned();
    let entries = menu_entries(&composite, &choice("Composite-1"), &[]);
    let kinds: Vec<_> = entries.iter().map(|e| e.restart).collect();
    assert_eq!(
        kinds,
        [
            Some(RestartKind::App),
            Some(RestartKind::Machine),
            Some(RestartKind::Machine),
            None
        ]
    );
}

#[test]
fn a_pi_3_and_a_pi_5_restart_only_neptron_for_a_connector() {
    for model in [Model::Pi3, Model::Pi5] {
        let facts = MachineFacts::new(model, vec![Card::new("card1", &["HDMI-A-1"])]);
        let entries = menu_entries(&facts, &VideoChoice::Auto, &[]);
        assert!(
            entries[1..]
                .iter()
                .all(|e| e.restart == Some(RestartKind::App)),
            "{model:?}"
        );
    }
}

#[test]
fn a_value_that_no_entry_opens_stays_on_show() {
    let facts = MachineFacts::new(Model::Pc, vec![Card::new("card0", &["VGA-1"])]);
    let gone = choice("card3/HDMI-A-1");
    let entries = menu_entries(&facts, &gone, &[]);
    assert_eq!(labels(&entries), ["auto", "VGA-1", "card3/HDMI-A-1"]);
    assert_eq!(in_use(&entries), 2);
}

#[test]
fn the_confirm_texts_are_the_texts_of_the_spec() {
    assert_eq!(CHANGE_QUESTION, "Change the video output?");
    assert_eq!(
        APP_RESTART_MESSAGE,
        "NEPTRON restarts to change the video output."
    );
    assert_eq!(
        MACHINE_RESTART_MESSAGE,
        "The Pi restarts to change the video output."
    );
}
