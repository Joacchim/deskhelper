#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;

use dh_text::{catalogue_keys, fr, TextKey};

#[test]
fn catalogue_and_keys_match_exactly() {
    let in_file: BTreeSet<String> = catalogue_keys().into_iter().collect();
    let in_code: BTreeSet<String> = TextKey::ALL.iter().map(|k| k.key().to_string()).collect();
    assert!(!in_file.is_empty(), "fr.toml did not parse");
    assert_eq!(in_file, in_code);
}

#[test]
fn every_sentence_is_non_empty_and_not_its_key() {
    for key in TextKey::ALL {
        let text = fr(*key);
        assert!(!text.trim().is_empty());
        assert_ne!(text, key.key());
    }
}
