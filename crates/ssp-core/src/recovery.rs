//! The device secret key: a second secret mixed with the master password.
//!
//! It never leaves the device except on the printed recovery kit, so a stolen vault or backup
//! cannot be attacked by guessing passwords.

use crate::{Error, Result, SecretText, crypto::random_bytes};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

const PREFIX: &str = "SSP1";
/// Crockford's base32: no I, L, O or U, so the printed key is hard to misread.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const CHECK_LEN: usize = 4;

/// 128 random bits that belong to one device or recovery kit.
#[derive(Clone)]
pub struct SecretKey(Zeroizing<[u8; 16]>);

impl SecretKey {
    /// A new random key.
    pub fn random() -> Result<Self> {
        random_bytes().map(|bytes| Self(Zeroizing::new(bytes)))
    }

    /// The raw bytes, for the key derivation.
    pub fn expose(&self) -> &[u8; 16] {
        &self.0
    }

    /// The printed form: `SSP1-` and eight groups of four characters, with a check part that
    /// catches typing mistakes.
    pub fn to_text(&self) -> SecretText {
        let mut bytes = Zeroizing::new([0; 20]);
        bytes[..16].copy_from_slice(self.0.as_slice());
        bytes[16..].copy_from_slice(&check(&self.0));

        let mut text = String::with_capacity(PREFIX.len() + 40);
        text.push_str(PREFIX);
        // 20 bytes are 4 blocks of 40 bits, and each block is 8 characters of 5 bits.
        for block in bytes.as_chunks::<5>().0 {
            let bits = block.iter().fold(0_u64, |bits, byte| bits << 8 | u64::from(*byte));
            for position in 0..8 {
                if position % 4 == 0 {
                    text.push('-');
                }
                let index = (bits >> (35 - 5 * position)) & 31;
                text.push(char::from(ALPHABET[index as usize]));
            }
        }

        SecretText::new(text)
    }

    /// Reads the printed form. Case, spaces and dashes do not matter, and the letters people mix
    /// up (O and 0, I or L and 1) are accepted.
    pub fn from_text(text: &str) -> Result<Self> {
        let invalid = || Error::invalid("the secret key is not complete or has a typing mistake");
        if text.len() > 200 {
            return Err(invalid());
        }

        let compact: Zeroizing<String> = Zeroizing::new(
            text.chars()
                .filter(|c| !c.is_whitespace() && *c != '-')
                .map(|c| c.to_ascii_uppercase())
                .collect(),
        );
        let digits = compact.strip_prefix(PREFIX).ok_or_else(invalid)?;
        if digits.len() != 32 {
            return Err(invalid());
        }

        let mut bytes = Zeroizing::new([0; 20]);
        for (block, digits) in
            bytes.as_chunks_mut::<5>().0.iter_mut().zip(digits.as_bytes().as_chunks::<8>().0)
        {
            let mut bits = 0_u64;
            for digit in digits {
                let digit = match digit {
                    b'O' => b'0',
                    b'I' | b'L' => b'1',
                    other => *other,
                };
                let value = ALPHABET.iter().position(|c| *c == digit).ok_or_else(invalid)?;
                bits = bits << 5 | value as u64;
            }
            block.copy_from_slice(&bits.to_be_bytes()[3..]);
        }

        let mut key = Zeroizing::new([0; 16]);
        key.copy_from_slice(&bytes[..16]);
        if !bool::from(check(&key).ct_eq(&bytes[16..])) {
            return Err(invalid());
        }

        Ok(Self(key))
    }
}

fn check(key: &[u8; 16]) -> [u8; CHECK_LEN] {
    let digest =
        Sha256::new().chain_update(b"secret-sparrow secret key").chain_update(key).finalize();
    let mut code = [0; CHECK_LEN];
    code.copy_from_slice(&digest[..CHECK_LEN]);

    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_printed_form_reads_back_even_when_retyped_loosely() {
        for _ in 0..50 {
            let key = SecretKey::random().unwrap();
            let text = key.to_text();
            assert_eq!(text.expose().len(), 44);

            let loose =
                text.expose().to_lowercase().replace('-', " ").replace('0', "o").replace('1', "l");
            // The prefix itself holds a 1, which is retyped as is.
            let loose = loose.replacen("sspl", "ssp1", 1);
            assert_eq!(SecretKey::from_text(&loose).unwrap().expose(), key.expose());
        }
    }

    #[test]
    fn every_single_typing_mistake_is_caught() {
        let text = SecretKey::from_text(SecretKey(Zeroizing::new([42; 16])).to_text().expose())
            .unwrap()
            .to_text();
        for index in 5..text.expose().len() {
            let mut wrong = text.expose().as_bytes().to_vec();
            if wrong[index] == b'-' {
                continue;
            }
            wrong[index] = if wrong[index] == b'7' { b'8' } else { b'7' };
            assert!(SecretKey::from_text(std::str::from_utf8(&wrong).unwrap()).is_err());
        }
    }
}
