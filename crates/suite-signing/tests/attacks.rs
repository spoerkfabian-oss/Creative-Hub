//! Attacks on signed releases: whatever is changed, the release must be refused.

use suite_signing::{sign, verify, PublicKey, SecretKey, SignatureError, SignedFile, Statement};

const APP: &str = "creative-hub";

fn key(number: u8) -> SecretKey {
    SecretKey::from_seed(&[number; SecretKey::SEED])
}

fn statement(app: &str, build: u64) -> Statement {
    let file = |name: &str, byte| SignedFile {
        name: name.to_owned(),
        size: 1_000,
        sha256: [byte; 32],
    };
    let files = vec![file("Setup.exe", 1), file("portable.zip", 2)];
    Statement::new(app, build, files).unwrap()
}

fn check(content: &str, keys: &[PublicKey]) -> Result<Statement, SignatureError> {
    verify(content.as_bytes(), keys, APP, 38)
}

/// The id of the key and the signature in hex.
fn signature(content: &str) -> (&str, &str) {
    content.lines().last().unwrap().split_once(' ').unwrap()
}

#[test]
fn a_signed_release_is_accepted_by_every_trusted_key() {
    let keys = [key(1).public(), key(2).public(), key(3).public()];
    for number in 1..=3 {
        let content = sign(&statement(APP, 38), &key(number));
        assert_eq!(check(&content, &keys), Ok(statement(APP, 38)));
    }
    let foreign = sign(&statement(APP, 38), &key(4));
    assert_eq!(check(&foreign, &keys), Err(SignatureError::NotTrusted));
    assert_eq!(check(&foreign, &[]), Err(SignatureError::NotTrusted));
}

#[test]
fn keys_survive_being_written_down() {
    let public = key(1).public();
    let read = PublicKey::parse(&public.to_text()).unwrap();
    assert_eq!(read.id(), public.id());
    let content = sign(&statement(APP, 38), &key(1));
    assert!(check(&content, &[read]).is_ok());
    let text = public.to_text();
    let weak = "00".repeat(32) + &text[64..];
    for bad in ["", "zz", &text[2..], &text.to_uppercase(), &weak] {
        assert!(PublicKey::parse(bad).is_err());
    }
    let (_, first) = SecretKey::generate().unwrap();
    let (_, second) = SecretKey::generate().unwrap();
    assert_ne!(first.public().id(), second.public().id());
}

#[test]
fn every_changed_letter_is_noticed() {
    let keys = [key(1).public()];
    let content = sign(&statement(APP, 38), &key(1));
    // All of the text and the start of the signatures, then samples of the long rest.
    let places = (0..600).chain((600..content.len() - 1).step_by(97));
    for at in places {
        let mut bad = content.clone().into_bytes();
        bad[at] ^= 1;
        assert!(verify(&bad, &keys, APP, 38).is_err(), "letter {at}");
    }
    for length in (0..content.len() - 1).step_by(50) {
        assert!(check(&content[..length], &keys).is_err(), "cut at {length}");
    }
}

#[test]
fn both_kinds_of_signature_are_needed() {
    let keys = [key(1).public()];
    let good = sign(&statement(APP, 38), &key(1));
    let other = sign(&statement(APP, 39), &key(1));
    let ((id, good_hex), (_, other_hex)) = (signature(&good), signature(&other));
    let text = &good[..good.find("signatures\n").unwrap()];
    let with = |hex: &str| check(&format!("{text}signatures\n{id} {hex}\n"), &keys);
    assert!(with(good_hex).is_ok());
    // Ed25519 takes the first 64 bytes. Each half alone is right here, the other one is not.
    let only_classic = format!("{}{}", &good_hex[..128], &other_hex[128..]);
    let only_quantum = format!("{}{}", &other_hex[..128], &good_hex[128..]);
    for bad in [
        &only_classic,
        &only_quantum,
        &good_hex[..128],
        &good_hex[128..],
        "",
    ] {
        assert_eq!(with(bad), Err(SignatureError::NotTrusted));
    }
}

#[test]
fn a_signature_of_another_release_does_not_count() {
    let keys = [key(1).public()];
    for other in [statement(APP, 37), statement("musiton", 38)] {
        let content = sign(&other, &key(1));
        assert_eq!(check(&content, &keys), Err(SignatureError::OtherRelease));
    }
}

#[test]
fn a_foreign_signature_beside_a_right_one_does_no_harm() {
    let keys = [key(1).public()];
    let content = sign(&statement(APP, 38), &key(1));
    let foreign = sign(&statement(APP, 38), &key(4));
    let (id, hex) = signature(&foreign);
    let more = format!("signatures\n{id} {hex}\nrubbish\n");
    assert!(check(&content.replace("signatures\n", &more), &keys).is_ok());
    // The id says which key to take, it proves nothing.
    let wrong_id = foreign.replace(id, keys[0].id());
    assert_eq!(check(&wrong_id, &keys), Err(SignatureError::NotTrusted));
}

#[test]
fn a_second_list_of_files_is_not_read() {
    let keys = [key(1).public()];
    let content = sign(&statement(APP, 38), &key(1));
    let evil = statement(APP, 38).to_text().replace("01", "ff");
    for bad in [
        format!("{evil}{content}"),
        format!("{evil}signatures\n{content}"),
    ] {
        assert!(check(&bad, &keys).is_err());
    }
    let after = check(&format!("{content}{evil}"), &keys).unwrap();
    assert_eq!(after, statement(APP, 38));
}

#[test]
fn rubbish_is_refused() {
    let keys = [key(1).public()];
    let huge = vec![b'a'; suite_signing::MAX_LEN + 1];
    for bad in [&[][..], &[0xff; 50], b"\nsignatures\n", &huge] {
        assert!(verify(bad, &keys, APP, 38).is_err());
    }
}
