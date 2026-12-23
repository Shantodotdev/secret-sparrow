//! The printed secret key on arbitrary text.

#![no_main]

use libfuzzer_sys::fuzz_target;
use ssp_core::recovery::SecretKey;

fuzz_target!(|text: &str| {
    let Ok(key) = SecretKey::from_text(text) else { return };

    // Whatever was accepted prints in a form that reads back as the same key.
    let again = SecretKey::from_text(key.to_text().expose()).map(|key| *key.expose());
    assert_eq!(again.ok(), Some(*key.expose()));
});
