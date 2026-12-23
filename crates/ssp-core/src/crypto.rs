//! The cryptography of the vault, built only from standard primitives.
//!
//! - Argon2id turns the master password and the device secret key into a wrapping key.
//! - XChaCha20-Poly1305 seals every key and item with a fresh random nonce.
//! - HMAC-SHA256 derives purpose-bound keys, authenticates the file and makes fingerprints.

use crate::{Error, Result, SecretText};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};
use hmac::{Hmac, Mac};
use secrets::SecretBox;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use zeroize::Zeroizing;

/// Length of a nonce for XChaCha20-Poly1305.
pub const NONCE_LEN: usize = 24;
/// Length of the authentication tag that follows a ciphertext.
pub const TAG_LEN: usize = 16;

/// Values shorter than this get no fingerprint, because a short value can be guessed.
pub const FINGERPRINT_MIN_CHARS: usize = 12;

/// Fills an array from the operating system's random source.
pub fn random_bytes<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| Error::Crypto("no randomness available"))?;

    Ok(bytes)
}

/// A 256-bit key in guarded memory: locked against swapping, unreadable while unused, and wiped
/// when dropped.
pub struct Key(SecretBox<[u8; 32]>);

impl Key {
    /// A new random key.
    pub fn random() -> Result<Self> {
        SecretBox::try_new(|key: &mut [u8; 32]| getrandom::fill(key))
            .map(Self)
            .map_err(|_| Error::Crypto("no randomness available"))
    }

    /// Copies key bytes into guarded memory. The caller keeps them in memory that is wiped.
    pub fn from_slice(bytes: &[u8]) -> Result<Self> {
        if bytes.len() != 32 {
            return Err(Error::Crypto("a key must be 32 bytes"));
        }

        Ok(Self(SecretBox::new(|key: &mut [u8; 32]| key.copy_from_slice(bytes))))
    }

    /// Derives the key for one purpose. Different labels give unrelated keys.
    pub fn derive(&self, label: &str) -> Result<Self> {
        let mut mac = self.mac()?;
        mac.update(b"secret-sparrow/v1/");
        mac.update(label.as_bytes());
        let mut output = Zeroizing::new([0; 32]);
        output.copy_from_slice(&mac.finalize().into_bytes());

        Self::from_slice(output.as_slice())
    }

    /// Seals `plain` with a fresh random nonce and binds it to `context`, which must be given
    /// again to open it.
    pub fn seal(&self, context: &[u8], plain: &[u8]) -> Result<Sealed> {
        let nonce = random_bytes::<NONCE_LEN>()?;
        let data = self
            .cipher()
            .encrypt(&XNonce::from(nonce), Payload { msg: plain, aad: context })
            .map_err(|_| Error::Crypto("sealing failed"))?;

        Ok(Sealed { nonce, data })
    }

    /// Opens sealed data. Fails when the key, the context or any byte differs.
    pub fn open(&self, context: &[u8], sealed: &Sealed) -> Result<Zeroizing<Vec<u8>>> {
        self.opener().open(context, sealed)
    }

    /// Prepares to open many pieces of sealed data, also from several threads.
    pub fn opener(&self) -> Opener {
        Opener(self.cipher())
    }

    /// Seals another key under this one.
    pub fn wrap(&self, context: &[u8], key: &Self) -> Result<Sealed> {
        self.seal(context, key.0.borrow().as_slice())
    }

    /// Opens a key sealed with [`Key::wrap`].
    pub fn unwrap_key(&self, context: &[u8], sealed: &Sealed) -> Result<Self> {
        Self::from_slice(&self.open(context, sealed)?)
    }

    /// Authenticates a list of parts. The parts are concatenated, so the caller must make their
    /// borders unambiguous.
    pub fn authenticate(&self, parts: &[&[u8]]) -> Result<[u8; 32]> {
        let mut mac = self.mac()?;
        parts.iter().for_each(|part| mac.update(part));

        Ok(mac.finalize().into_bytes().into())
    }

    /// Checks an authentication code in constant time.
    pub fn verify(&self, parts: &[&[u8]], code: &[u8]) -> Result<bool> {
        let mut mac = self.mac()?;
        parts.iter().for_each(|part| mac.update(part));

        Ok(mac.verify_slice(code).is_ok())
    }

    /// The fingerprint of a value: 8 hex characters, equal for equal values, and none for a
    /// value short enough to guess.
    pub fn fingerprint(&self, value: &SecretText) -> Result<Option<String>> {
        if value.chars() < FINGERPRINT_MIN_CHARS {
            return Ok(None);
        }

        let code = self.authenticate(&[value.expose().as_bytes()])?;
        Ok(Some(code.iter().take(4).map(|byte| format!("{byte:02x}")).collect()))
    }

    fn cipher(&self) -> XChaCha20Poly1305 {
        XChaCha20Poly1305::new(&(*self.0.borrow()).into())
    }

    fn mac(&self) -> Result<Hmac<Sha256>> {
        <Hmac<Sha256> as KeyInit>::new_from_slice(self.0.borrow().as_slice())
            .map_err(|_| Error::Crypto("invalid authentication key"))
    }
}

/// Opens data sealed with one key. It holds a copy of the key in ordinary memory, wiped when
/// dropped, so keep it only as long as the work takes.
pub struct Opener(XChaCha20Poly1305);

impl Opener {
    /// See [`Key::open`].
    pub fn open(&self, context: &[u8], sealed: &Sealed) -> Result<Zeroizing<Vec<u8>>> {
        self.0
            .decrypt(&XNonce::from(sealed.nonce), Payload { msg: &sealed.data, aad: context })
            .map(Zeroizing::new)
            .map_err(|_| Error::Tampered("sealed data does not match its key and place"))
    }
}

/// Encrypted bytes with the nonce they were sealed with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sealed {
    /// Random, never reused.
    #[serde(with = "base64_bytes")]
    pub nonce: [u8; NONCE_LEN],
    /// Ciphertext followed by its tag.
    #[serde(with = "base64_bytes")]
    pub data: Vec<u8>,
}

/// Argon2id cost, stored in the vault header so it can be raised later.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KdfParams {
    /// Memory in KiB.
    pub memory_kib: u32,
    /// Number of passes.
    pub passes: u32,
    /// Number of lanes.
    pub lanes: u32,
}

impl KdfParams {
    /// The floor: RFC 9106's second recommended option. A file that asks for less is refused.
    pub const MINIMUM: Self = Self { memory_kib: 64 * 1024, passes: 3, lanes: 4 };
    /// The ceiling, so a hostile file cannot use up the machine.
    pub const MAXIMUM: Self = Self { memory_kib: 2 * 1024 * 1024, passes: 32, lanes: 16 };
    /// Where tuning starts.
    const STARTING_POINT: Self = Self { memory_kib: 256 * 1024, passes: 3, lanes: 4 };

    /// Refuses a cost below the floor or above the ceiling.
    pub fn check(&self) -> Result<()> {
        let inside = |value: u32, low: u32, high: u32| (low..=high).contains(&value);
        let (low, high) = (Self::MINIMUM, Self::MAXIMUM);

        if inside(self.memory_kib, low.memory_kib, high.memory_kib)
            && inside(self.passes, low.passes, high.passes)
            && inside(self.lanes, low.lanes, high.lanes)
        {
            Ok(())
        } else {
            Err(Error::KdfCost)
        }
    }

    /// Measures this machine and picks a cost near one second, never below 256 MiB and 3 passes
    /// unless that much memory cannot be used.
    pub fn tuned() -> Self {
        const TARGET_MS: u128 = 1_000;

        let start = std::time::Instant::now();
        let probe = derive_wrapping_key(b"probe", &[0; 16], &[0; 16], Self::STARTING_POINT);
        if probe.is_err() {
            return Self::MINIMUM;
        }

        let per_pass =
            (start.elapsed().as_millis() / u128::from(Self::STARTING_POINT.passes)).max(1);
        let passes = u32::try_from(TARGET_MS / per_pass)
            .unwrap_or(Self::MAXIMUM.passes)
            .clamp(Self::STARTING_POINT.passes, Self::MAXIMUM.passes);

        Self { passes, ..Self::STARTING_POINT }
    }
}

/// Stretches the master password, mixed with the device secret key, into a wrapping key.
///
/// The secret key goes in as Argon2's own secret input, so a stolen vault cannot be attacked by
/// guessing passwords without it.
pub fn derive_wrapping_key(
    password: &[u8],
    secret_key: &[u8],
    salt: &[u8; 16],
    params: KdfParams,
) -> Result<Key> {
    params.check()?;
    let cost = Params::new(params.memory_kib, params.passes, params.lanes, Some(32))
        .map_err(|_| Error::KdfCost)?;
    let argon = Argon2::new_with_secret(secret_key, Algorithm::Argon2id, Version::V0x13, cost)
        .map_err(|_| Error::Crypto("key derivation could not start"))?;

    let mut output = Zeroizing::new([0; 32]);
    argon
        .hash_password_into(password, salt, output.as_mut_slice())
        .map_err(|_| Error::Crypto("key derivation failed"))?;

    Key::from_slice(output.as_slice())
}

/// Serializes bytes as base64 text, and refuses a wrong length for arrays.
pub(crate) mod base64_bytes {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(bytes: impl AsRef<[u8]>, out: S) -> Result<S::Ok, S::Error> {
        out.serialize_str(&STANDARD.encode(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>, T: TryFrom<Vec<u8>>>(
        input: D,
    ) -> Result<T, D::Error> {
        let text = String::deserialize(input)?;
        let bytes = STANDARD.decode(text).map_err(|_| D::Error::custom("invalid base64"))?;

        T::try_from(bytes).map_err(|_| D::Error::custom("wrong length"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(byte: u8) -> Key {
        Key::from_slice(&[byte; 32]).unwrap()
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    fn sealed_data_opens_only_with_its_key_and_context() {
        let sealed = key(1).seal(b"slot a", b"value").unwrap();

        assert_eq!(key(1).open(b"slot a", &sealed).unwrap().as_slice(), b"value");
        assert!(key(2).open(b"slot a", &sealed).is_err());
        assert!(key(1).open(b"slot b", &sealed).is_err());

        for index in 0..sealed.data.len() {
            let mut changed = sealed.clone();
            changed.data[index] ^= 1;
            assert!(key(1).open(b"slot a", &changed).is_err());
        }
    }

    #[test]
    fn nonces_are_never_repeated() {
        let first = key(1).seal(b"", b"same").unwrap();
        let second = key(1).seal(b"", b"same").unwrap();
        assert_ne!(first.nonce, second.nonce);
        assert_ne!(first.data, second.data);
    }

    // draft-irtf-cfrg-xchacha-03, appendix A.3.1.
    #[test]
    fn xchacha20poly1305_matches_the_published_vector() {
        let key = Key::from_slice(&(0x80..=0x9f).collect::<Vec<u8>>()).unwrap();
        let nonce: Vec<u8> = (0x40..=0x57).collect();
        let context = [0x50, 0x51, 0x52, 0x53, 0xc0, 0xc1, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7];
        let plain = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";

        let data = key
            .cipher()
            .encrypt(
                &XNonce::from(<[u8; 24]>::try_from(nonce).unwrap()),
                Payload { msg: plain, aad: &context },
            )
            .unwrap();
        assert_eq!(hex(&data[..16]), "bd6d179d3e83d43b9576579493c0e939");
        assert_eq!(hex(&data[data.len() - 16..]), "c0875924c1c7987947deafd8780acf49");
    }

    // RFC 4231, test case 2, with the key padded with zeros as HMAC does itself.
    #[test]
    fn hmac_matches_the_published_vector() {
        let mut bytes = [0; 32];
        bytes[..4].copy_from_slice(b"Jefe");
        let code = Key::from_slice(&bytes)
            .unwrap()
            .authenticate(&[b"what do ya want ", b"for nothing?"])
            .unwrap();
        assert_eq!(hex(&code), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    }

    // Computed with the reference C implementation through argon2_ctx, with 64 MiB, 3 passes and
    // 4 lanes, to check the crate and the way the secret key goes in.
    #[test]
    fn argon2id_matches_the_reference_implementation() {
        let wrapping =
            derive_wrapping_key(b"invented password", &[7; 16], &[9; 16], KdfParams::MINIMUM)
                .unwrap();
        assert_eq!(hex(wrapping.0.borrow().as_slice()), ARGON2ID_VECTOR);
    }

    const ARGON2ID_VECTOR: &str =
        "7c8662dfb20d8b5966896ff564febefbf347669b033173cdcc4a0662f13fbd14";

    #[test]
    fn a_cost_outside_the_range_is_refused() {
        let weak = KdfParams { memory_kib: 19 * 1024, ..KdfParams::MINIMUM };
        let huge = KdfParams { memory_kib: u32::MAX, ..KdfParams::MINIMUM };
        for cost in [weak, huge, KdfParams { passes: 1, ..KdfParams::MINIMUM }] {
            assert!(matches!(
                derive_wrapping_key(b"p", &[0; 16], &[0; 16], cost),
                Err(Error::KdfCost)
            ));
        }
    }

    #[test]
    fn short_values_have_no_fingerprint() {
        assert_eq!(key(1).fingerprint(&"elevenchars".into()).unwrap(), None);

        let first = key(1).fingerprint(&"twelve-chars".into()).unwrap().unwrap();
        assert_eq!(first.len(), 8);
        assert_eq!(key(1).fingerprint(&"twelve-chars".into()).unwrap().unwrap(), first);
        assert_ne!(key(2).fingerprint(&"twelve-chars".into()).unwrap().unwrap(), first);
    }
}
