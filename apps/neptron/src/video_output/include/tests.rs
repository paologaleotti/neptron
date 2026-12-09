use super::*;

fn connector(name: &str) -> VideoChoice {
    VideoChoice::Connector {
        card: None,
        name: name.to_owned(),
    }
}

/// The content of the boot file of 0.1 for composite on a Pi 4.
const COMPOSITE_0_1: &str = "enable_tvout=1\ndtparam=composite\n";

#[test]
fn only_directive_lines_count() {
    let text = "# a comment\n\n  enable_tvout=1  \r\n   # another\ndtparam=composite\n";
    assert_eq!(
        directive_lines(text),
        ["enable_tvout=1", "dtparam=composite"]
    );
    assert!(directive_lines("").is_empty());
    assert!(directive_lines("# only\n# comments\n").is_empty());
}

#[test]
fn a_machine_with_no_boot_include_has_no_forms() {
    for model in [Model::Pc, Model::OtherArm] {
        assert_eq!(forms(model, &VideoChoice::Auto), None);
        assert_eq!(forms(model, &connector("HDMI-A-1")), None);
    }
}

#[test]
fn the_pi4_composite_form_is_the_file_of_0_1() {
    let forms = forms(Model::Pi4, &connector("Composite-1")).expect("a Pi");
    assert_eq!(
        forms.text,
        "# Written by NEPTRON from [video] in neptron.toml at each change.\n\
         # Do not edit: NEPTRON writes it again at the next start.\n\
         # output = \"Composite-1\"\n\
         enable_tvout=1\n\
         dtparam=composite\n"
    );
    assert!(forms.accepts(COMPOSITE_0_1));
    assert!(forms.accepts(&forms.text));
    assert!(!forms.accepts(""));
}

#[test]
fn pi4_auto_accepts_the_empty_and_the_composite_form() {
    let forms = forms(Model::Pi4, &VideoChoice::Auto).expect("a Pi");
    assert!(directive_lines(&forms.text).is_empty());
    assert!(forms.accepts(""));
    assert!(forms.accepts(COMPOSITE_0_1));
    assert!(!forms.accepts("dtoverlay=vc4-kms-dpi-generic\n"));
}

#[test]
fn a_named_hdmi_port_of_a_pi4_needs_the_empty_form() {
    for name in ["HDMI-A-1", "HDMI-A-2"] {
        let forms = forms(Model::Pi4, &connector(name)).expect("a Pi");
        assert!(forms.accepts(""));
        assert!(!forms.accepts(COMPOSITE_0_1));
    }
}

#[test]
fn every_connector_of_a_pi3_and_a_pi5_has_the_empty_form() {
    for model in [Model::Pi3, Model::Pi5] {
        for choice in [
            VideoChoice::Auto,
            connector("HDMI-A-1"),
            connector("Composite-1"),
        ] {
            let forms = forms(model, &choice).expect("a Pi");
            assert!(
                directive_lines(&forms.text).is_empty(),
                "{model:?} {choice}"
            );
            assert_eq!(forms.accepted, vec![Vec::<String>::new()]);
            assert!(!forms.accepts(COMPOSITE_0_1), "{model:?} {choice}");
        }
    }
}

#[test]
fn the_header_names_the_choice() {
    let forms = forms(Model::Pi5, &VideoChoice::Auto).expect("a Pi");
    assert!(
        forms.text.ends_with("# output = \"auto\"\n"),
        "{}",
        forms.text
    );
}
