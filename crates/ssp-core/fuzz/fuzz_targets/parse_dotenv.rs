//! The `.env` parser on arbitrary text.

#![no_main]

use libfuzzer_sys::fuzz_target;
use ssp_core::{SecretText, dotenv};
use std::collections::HashSet;

fuzz_target!(|text: &str| {
    let Ok(parsed) = dotenv::parse(&SecretText::from(text)) else { return };

    let lines = text.split('\n').count();
    assert!(parsed.values.len() <= 2_000);
    assert!(parsed.skipped_lines.iter().all(|line| (1..=lines).contains(&(*line as usize))));
    assert!(parsed.skipped_lines.is_sorted());

    let mut keys = HashSet::new();
    assert!(parsed.values.iter().all(|(key, _)| !key.is_empty() && keys.insert(key)));
});
