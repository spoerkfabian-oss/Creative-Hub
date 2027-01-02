//! The form of signed releases that programs in use rely on.

use suite_signing::{sign, verify, PublicKey, SecretKey};

const KEY: &str = include_str!("data/public-key.txt");
const RELEASE: &str = include_str!("data/SIGNED-RELEASE.txt");

#[test]
fn the_stored_example_is_still_accepted() {
    let key = PublicKey::parse(KEY).unwrap();
    let statement = verify(RELEASE.as_bytes(), &[key], "example", 1).unwrap();
    let names = statement.files().iter().map(|file| file.name.as_str());
    assert!(names.eq(["portable.zip", "Setup.exe"]));
}

#[test]
fn the_same_seed_still_makes_the_same_signature() {
    let key = SecretKey::from_seed(&std::array::from_fn(|i| i as u8));
    assert_eq!(key.public().to_text(), KEY.trim_end());
    let public = [key.public()];
    let statement = verify(RELEASE.as_bytes(), &public, "example", 1).unwrap();
    assert_eq!(sign(&statement, &key), RELEASE);
}

#[test]
fn windows_line_ends_are_refused() {
    let key = PublicKey::parse(KEY).unwrap();
    let (text, signatures) = RELEASE.split_once("signatures\n").unwrap();
    let signatures = signatures.replace('\n', "\r\n");
    for bad in [
        RELEASE.replace('\n', "\r\n"),
        format!("{text}signatures\n{signatures}"),
    ] {
        assert!(verify(bad.as_bytes(), std::slice::from_ref(&key), "example", 1).is_err());
    }
}
