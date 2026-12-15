use std::fs;
use std::path::PathBuf;

use super::*;

/// A fresh folder for one test, removed when the guard drops.
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        // The folder is in the temp folder: a leftover costs nothing.
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn text(value: &str) -> Vec<u8> {
    let mut bytes = value.as_bytes().to_vec();
    bytes.push(0);
    bytes
}

fn folder(name: &str) -> Folder {
    let dir = std::env::temp_dir().join(format!("neptron-hat-{}-{name}", std::process::id()));
    // A leftover of an earlier run with the same process id; absence is fine.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("the folder");
    Folder(dir)
}

#[test]
fn the_rule_finds_each_hat_of_its_table() {
    let dual = text("Recalbox RGB Dual");
    let dual_2 = text("Recalbox RGB Dual 2");
    let uuid = text(RGB_DUAL_UUID);
    let other_uuid = text("00000000-0000-0000-0000-000000000001");
    assert_eq!(Hat::of(Some(&dual_2), None), Hat::RgbDual2);
    assert_eq!(
        Hat::of(Some(&dual_2), Some(&uuid)),
        Hat::RgbDual2,
        "the longer name is checked first"
    );
    assert_eq!(Hat::of(Some(&dual), None), Hat::RgbDual);
    assert_eq!(Hat::of(None, Some(&uuid)), Hat::RgbDual, "the uuid alone");
    assert_eq!(
        Hat::of(Some(&text("Some other HAT")), Some(&uuid)),
        Hat::RgbDual,
        "either fact is enough"
    );
    assert_eq!(
        Hat::of(Some(&text("Some other HAT")), Some(&other_uuid)),
        Hat::Other("00000000-0000-0000-0000-000000000001".to_owned())
    );
    assert_eq!(
        Hat::of(Some(&text("Some other HAT")), None),
        Hat::Other(String::new())
    );
    assert_eq!(Hat::of(None, None), Hat::None);
}

#[test]
fn the_product_matches_at_its_start_with_case_ignored() {
    assert_eq!(
        Hat::of(Some(&text("RECALBOX rgb dual rev B")), None),
        Hat::RgbDual
    );
    assert_eq!(
        Hat::of(Some(&text("recalbox RGB DUAL 2 v1")), None),
        Hat::RgbDual2
    );
    assert_eq!(
        Hat::of(Some(&text("Recalbox RGB Du")), None),
        Hat::Other(String::new()),
        "a shorter string is no match"
    );
    assert_eq!(
        Hat::of(Some(&text("A Recalbox RGB Dual")), None),
        Hat::Other(String::new()),
        "the name must be at the start"
    );
    assert_eq!(
        Hat::of(None, Some(&text("1C955808-681F-4BBC-A2EF-B7EA47CD388E"))),
        Hat::RgbDual,
        "the uuid is matched whole, with case ignored"
    );
    assert_eq!(
        Hat::of(None, Some(&text("1c955808-681f-4bbc-a2ef-b7ea47cd388"))),
        Hat::Other("1c955808-681f-4bbc-a2ef-b7ea47cd388".to_owned()),
        "a part of the uuid is no match"
    );
}

#[test]
fn a_property_is_its_bytes_before_the_first_nul() {
    assert_eq!(
        Hat::of(Some(b"Recalbox RGB Dual"), None),
        Hat::RgbDual,
        "no final NUL"
    );
    assert_eq!(
        Hat::of(None, Some(b"1c955808-681f-4bbc-a2ef-b7ea47cd388e\0junk")),
        Hat::RgbDual
    );
    assert_eq!(
        Hat::of(Some(b"\xffRecalbox"), None),
        Hat::Other(String::new()),
        "bytes that are not UTF-8 give no match and no panic"
    );
}

#[test]
fn the_read_takes_the_hat_node_of_the_device_tree() {
    let dir = folder("read");
    let tree = &dir.0;
    assert_eq!(Hat::read(tree), Hat::None, "no /hat node");
    let hat = tree.join(HAT_FOLDER);
    fs::create_dir_all(&hat).expect("the node");
    assert_eq!(Hat::read(tree), Hat::None, "a node with no properties");
    fs::write(hat.join("product"), text("Recalbox RGB Dual")).expect("product");
    assert_eq!(Hat::read(tree), Hat::RgbDual);
    fs::write(hat.join("product"), text("Other")).expect("product");
    fs::write(hat.join("uuid"), text(RGB_DUAL_UUID)).expect("uuid");
    assert_eq!(Hat::read(tree), Hat::RgbDual);
    fs::remove_file(hat.join("product")).expect("product");
    fs::write(hat.join("uuid"), text("abc")).expect("uuid");
    assert_eq!(Hat::read(tree), Hat::Other("abc".to_owned()));
}

#[test]
fn the_read_takes_at_most_the_limit_of_a_property() {
    let dir = folder("limit");
    let tree = &dir.0;
    let hat = tree.join(HAT_FOLDER);
    fs::create_dir_all(&hat).expect("the node");
    let long = format!(
        "Recalbox RGB Dual{}",
        "x".repeat(usize::try_from(HAT_PROPERTY_LIMIT_BYTES).expect("small") * 4)
    );
    fs::write(hat.join("product"), long).expect("product");
    assert_eq!(Hat::read(tree), Hat::RgbDual, "the start is read");
    fs::write(
        hat.join("uuid"),
        "y".repeat(usize::try_from(HAT_PROPERTY_LIMIT_BYTES).expect("small") * 4),
    )
    .expect("uuid");
    fs::write(hat.join("product"), text("Other")).expect("product");
    let Hat::Other(uuid) = Hat::read(tree) else {
        panic!("another HAT");
    };
    assert_eq!(
        uuid.len(),
        usize::try_from(HAT_PROPERTY_LIMIT_BYTES).expect("small")
    );
}

#[test]
fn a_property_that_cannot_be_read_gives_an_unreadable_hat_with_its_path() {
    let dir = folder("unreadable");
    let hat = dir.0.join(HAT_FOLDER);
    fs::create_dir_all(hat.join("product")).expect("a folder in place of the file");
    fs::write(hat.join("uuid"), text("abc")).expect("uuid");
    let Hat::Unreadable(why) = Hat::read(&dir.0) else {
        panic!("a product that cannot be read");
    };
    assert!(why.contains("hat/product"), "{why}");
    fs::remove_dir(hat.join("product")).expect("product");
    fs::remove_file(hat.join("uuid")).expect("uuid");
    fs::create_dir_all(hat.join("uuid")).expect("a folder in place of the uuid");
    let Hat::Unreadable(why) = Hat::read(&dir.0) else {
        panic!("a uuid that cannot be read");
    };
    assert!(why.contains("hat/uuid"), "{why}");
}

/// A property that cannot be read does not hide what the other one gives:
/// an RGB Dual 2 product with a uuid that cannot be read is the RGB Dual
/// 2, and a product that cannot be read with the RGB Dual uuid is the RGB
/// Dual.
#[test]
fn a_property_that_reads_decides_when_it_names_an_rgb_dual() {
    let dir = folder("partial");
    let hat = dir.0.join(HAT_FOLDER);
    fs::create_dir_all(hat.join("uuid")).expect("a folder in place of the uuid");
    fs::write(hat.join("product"), text("Recalbox RGB Dual 2 rev A")).expect("product");
    assert_eq!(Hat::read(&dir.0), Hat::RgbDual2);
    fs::remove_dir(hat.join("uuid")).expect("uuid");
    fs::remove_file(hat.join("product")).expect("product");
    fs::create_dir_all(hat.join("product")).expect("a folder in place of the product");
    fs::write(hat.join("uuid"), text(RGB_DUAL_UUID)).expect("uuid");
    assert_eq!(Hat::read(&dir.0), Hat::RgbDual);
}

/// The error of a property read names the property and the error.
#[test]
fn a_read_error_names_the_property() {
    let dir = folder("error");
    fs::create_dir_all(dir.0.join("product")).expect("a folder in place of the file");
    let err = read_property(&dir.0.join("product")).expect_err("a folder");
    let PropertyError::Read { path, .. } = &err;
    assert_eq!(path, &dir.0.join("product"));
    assert!(err.to_string().contains("product"), "{err}");
    assert_eq!(read_property(&dir.0.join("uuid")).expect("missing"), None);
}
