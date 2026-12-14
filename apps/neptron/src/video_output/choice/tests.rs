use super::*;
use crate::video_output::Board;

fn connector(card: Option<&str>, name: &str) -> VideoChoice {
    VideoChoice::Connector {
        card: card.map(str::to_owned),
        name: name.to_owned(),
    }
}

#[test]
fn auto_ignores_ascii_case() {
    for value in ["auto", "AUTO", "Auto"] {
        assert_eq!(VideoChoice::parse(value), Ok(VideoChoice::Auto), "{value}");
    }
}

#[test]
fn a_connector_name_keeps_its_case() {
    assert_eq!(
        VideoChoice::parse("HDMI-A-1"),
        Ok(connector(None, "HDMI-A-1"))
    );
    assert_eq!(
        VideoChoice::parse("hdmi-a-1"),
        Ok(connector(None, "hdmi-a-1"))
    );
}

#[test]
fn a_card_prefix_names_the_card() {
    assert_eq!(
        VideoChoice::parse("card1/HDMI-A-1"),
        Ok(connector(Some("card1"), "HDMI-A-1"))
    );
}

#[test]
fn a_prefix_that_is_not_a_card_node_name_is_refused() {
    for value in [
        "gpu1/HDMI-A-1",
        "card/HDMI-A-1",
        "Card1/HDMI-A-1",
        "card1a/HDMI-A-1",
        "/HDMI-A-1",
    ] {
        let refusal = VideoChoice::parse(value).expect_err(value);
        assert_eq!(refusal.reason, Reason::NotACard, "{value}");
        assert!(refusal.allowed.is_empty());
    }
    assert_eq!(
        VideoChoice::parse("gpu1/HDMI-A-1")
            .expect_err("no card")
            .to_string(),
        "output = \"gpu1/HDMI-A-1\": the part before \"/\" must be a card, such as card0."
    );
}

#[test]
fn the_file_value_reads_back_as_the_same_choice() {
    for choice in [
        VideoChoice::Auto,
        connector(None, "VGA-1"),
        connector(Some("card2"), "DP-1"),
        VideoChoice::Custom,
    ] {
        assert_eq!(VideoChoice::parse(&choice.file_value()), Ok(choice));
    }
    for board in Board::ALL {
        let choice = VideoChoice::Board {
            board,
            monitor: None,
        };
        assert_eq!(VideoChoice::parse(&choice.file_value()), Ok(choice));
    }
}

#[test]
fn the_board_values_and_custom_ignore_ascii_case() {
    for (value, board) in [
        ("VGA666", Board::Vga666),
        ("Pi2SCART", Board::Pi2Scart),
        ("RGB-Pi", Board::RgbPi),
        ("RGB-Dual", Board::RgbDual),
    ] {
        assert_eq!(
            VideoChoice::parse(value),
            Ok(VideoChoice::Board {
                board,
                monitor: None
            })
        );
    }
    assert_eq!(VideoChoice::parse("Custom"), Ok(VideoChoice::Custom));
    assert_eq!(VideoChoice::parse("vga66"), Ok(connector(None, "vga66")));
}

#[test]
fn auto_and_the_connectors_are_offered_everywhere_and_the_boards_on_a_pi() {
    assert_eq!(CHOICES[0].value, ChoiceValue::Auto);
    assert_eq!(CHOICES[1].value, ChoiceValue::Connector);
    for row in &CHOICES[..2] {
        assert_eq!(row.models, Model::ALL);
        assert!(!row.needs_monitor);
    }
    let boards: Vec<ChoiceValue> = CHOICES[2..].iter().map(|r| r.value).collect();
    assert_eq!(
        boards,
        Board::ALL.map(ChoiceValue::Board),
        "the boards in the order of the menu"
    );
    for row in &CHOICES[2..] {
        let ChoiceValue::Board(board) = row.value else {
            unreachable!("a board row");
        };
        assert_eq!(row.models, Model::PI);
        assert_eq!(row.needs_monitor, board.preset().needs_monitor);
    }
}

#[test]
fn a_card_node_name_is_card_and_a_number() {
    assert!(is_card_node("card0"));
    assert!(is_card_node("card12"));
    assert!(!is_card_node("card"));
    assert!(!is_card_node("renderD128"));
    assert!(!is_card_node("card-1"));
}
