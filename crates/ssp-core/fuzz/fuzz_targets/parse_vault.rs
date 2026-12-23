//! The vault parser on arbitrary bytes. Seed the corpus with `tests/vectors/vault-v1.ssv`.

#![no_main]

use libfuzzer_sys::fuzz_target;
use sha2::{Digest, Sha256};
use ssp_core::vault::LockedVault;

/// Length of the SHA-256 checksum that ends a vault file.
const CHECKSUM_LEN: usize = 32;

fuzz_target!(|data: &[u8]| {
    let _ = LockedVault::parse(data);

    // Almost every change breaks the checksum, so it is also repaired to reach what follows it.
    let Some(body_len) = data.len().checked_sub(CHECKSUM_LEN) else { return };
    let mut repaired = data[..body_len].to_vec();
    let checksum = Sha256::digest(&repaired);
    repaired.extend_from_slice(&checksum);
    let _ = LockedVault::parse(&repaired);
});
