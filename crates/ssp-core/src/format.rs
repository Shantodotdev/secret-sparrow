//! The vault file, version 1.
//!
//! ```text
//! magic         8 bytes   "SSPARROW"
//! version       u16       format version
//! header length u32
//! header        JSON      vault id, counter, KDF cost and salt, wrapped keys, item count
//! items         repeated  namespace u8, id 16, sealed length u32, nonce 24, ciphertext
//! code          32 bytes  HMAC-SHA256 over everything above, with a key from the vault key
//! checksum      32 bytes  SHA-256 over everything above, to tell damage from tampering
//! ```
//!
//! Numbers are little endian. This module only splits bytes into fields and back, with limits on
//! every length. It holds no keys and trusts nothing: [`crate::vault`] checks the code before
//! any item is used.

use crate::{
    Error, Id, Result,
    crypto::{KdfParams, NONCE_LEN, Sealed, TAG_LEN, base64_bytes},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

/// The format version this build writes, and the newest it reads.
pub const FORMAT_VERSION: u16 = 1;
/// The largest vault file accepted.
pub const MAX_FILE_LEN: u64 = 256 * 1024 * 1024;

const MAGIC: &[u8; 8] = b"SSPARROW";
const MAX_HEADER_LEN: usize = 16 * 1024;
const MAX_ITEMS: u32 = 200_000;
const MAX_ITEM_LEN: usize = 4 * 1024 * 1024;
const CODE_LEN: usize = 32;
const ITEM_HEAD_LEN: usize = 1 + 16 + 4 + NONCE_LEN;

/// Which half of the vault an item belongs to. Each half has its own key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Namespace {
    /// Project env values, approval rules and settings.
    Env = 1,
    /// Personal items, which only the desktop app can reach.
    Personal = 2,
}

impl TryFrom<u8> for Namespace {
    type Error = Error;

    fn try_from(byte: u8) -> Result<Self> {
        match byte {
            1 => Ok(Self::Env),
            2 => Ok(Self::Personal),
            _ => Err(Error::Damaged("unknown namespace")),
        }
    }
}

/// The readable part of the file. Its content is authenticated by the code at the end.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Header {
    /// Names this vault. Bound into every sealed key and item.
    pub vault_id: Id,
    /// Grows by one with every write, so an older copy can be recognized.
    pub counter: u64,
    /// Argon2id cost.
    pub kdf: KdfParams,
    /// Argon2id salt.
    #[serde(with = "base64_bytes")]
    pub salt: [u8; 16],
    /// The vault key, sealed with the key from the master password and secret key.
    pub vault_key: Sealed,
    /// The `env` key, sealed with the vault key.
    pub env_key: Sealed,
    /// The `personal` key, sealed with the vault key.
    pub personal_key: Sealed,
    /// When the vault was created, in milliseconds since 1970.
    pub created_at: i64,
    /// When this file was written, in milliseconds since 1970.
    pub written_at: i64,
    /// Number of items that follow.
    pub items: u32,
}

/// Items by namespace and id, still sealed.
pub type SealedItems = BTreeMap<(Namespace, Id), Sealed>;

/// A file split into its fields. Nothing in it has been authenticated yet.
#[derive(Clone, Debug)]
pub struct ParsedFile {
    /// The readable part.
    pub header: Header,
    /// The sealed items.
    pub items: SealedItems,
    /// The authentication code stored in the file.
    pub code: [u8; CODE_LEN],
    /// The bytes the code covers.
    pub covered: Vec<u8>,
}

/// Reads bytes from the front of a slice.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, length: usize) -> Result<&'a [u8]> {
        let (taken, rest) =
            self.0.split_at_checked(length).ok_or(Error::Damaged("the file ends early"))?;
        self.0 = rest;

        Ok(taken)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        self.take(N)?.try_into().map_err(|_| Error::Damaged("the file ends early"))
    }

    fn length(&mut self) -> Result<usize> {
        usize::try_from(u32::from_le_bytes(self.array()?))
            .map_err(|_| Error::Damaged("a length is too large"))
    }
}

/// Splits a vault file into its fields.
///
/// Fails when the checksum, a length or the header is wrong, when items repeat, or when bytes are
/// left over. Success only means the file is well formed, not that it is authentic.
pub fn parse(file: &[u8]) -> Result<ParsedFile> {
    if file.len() as u64 > MAX_FILE_LEN {
        return Err(Error::Damaged("the file is too large"));
    }

    let mut reader = Reader(file);
    if reader.array::<8>()? != *MAGIC {
        return Err(Error::Damaged("this is not a Secret Sparrow vault"));
    }
    let version = u16::from_le_bytes(reader.array()?);
    if version != FORMAT_VERSION {
        return Err(Error::UnsupportedVersion { found: version, supported: FORMAT_VERSION });
    }

    // The checksum comes first, so an accidental change is reported as damage.
    let (rest, checksum) = file
        .split_at_checked(file.len().saturating_sub(CODE_LEN))
        .ok_or(Error::Damaged("the file ends early"))?;
    if Sha256::digest(rest).as_slice() != checksum {
        return Err(Error::Damaged("the checksum does not match"));
    }
    let covered_len =
        rest.len().checked_sub(CODE_LEN).ok_or(Error::Damaged("the file ends early"))?;
    let (covered, code) = rest.split_at(covered_len);
    let mut reader = Reader(covered);
    reader.take(MAGIC.len() + 2)?;

    let header_len = reader.length()?;
    if header_len > MAX_HEADER_LEN {
        return Err(Error::Damaged("the header is too large"));
    }
    let header: Header = serde_json::from_slice(reader.take(header_len)?)
        .map_err(|_| Error::Damaged("the header cannot be read"))?;
    header.kdf.check()?;
    if header.items > MAX_ITEMS {
        return Err(Error::Damaged("too many items"));
    }

    let mut items = SealedItems::new();
    for _ in 0..header.items {
        let namespace = Namespace::try_from(reader.array::<1>()?[0])?;
        let id = Id::from_bytes(reader.array()?);
        let length = reader.length()?;
        if !(TAG_LEN..=MAX_ITEM_LEN).contains(&length) {
            return Err(Error::Damaged("an item has an impossible size"));
        }
        let sealed = Sealed { nonce: reader.array()?, data: reader.take(length)?.to_vec() };
        if items.insert((namespace, id), sealed).is_some() {
            return Err(Error::Damaged("an item appears twice"));
        }
    }
    if !reader.0.is_empty() {
        return Err(Error::Damaged("unexpected data after the items"));
    }

    Ok(ParsedFile {
        header,
        items,
        code: code.try_into().map_err(|_| Error::Damaged("the file ends early"))?,
        covered: covered.to_vec(),
    })
}

/// Writes the file. `authenticate` computes the code over the bytes it is given.
pub fn serialize(
    header: &Header,
    items: &SealedItems,
    authenticate: impl FnOnce(&[u8]) -> Result<[u8; CODE_LEN]>,
) -> Result<Vec<u8>> {
    let too_large = || Error::invalid("the vault is full");
    let count = u32::try_from(items.len()).ok().filter(|count| *count <= MAX_ITEMS);
    let header = Header { items: count.ok_or_else(too_large)?, ..header.clone() };
    let header =
        serde_json::to_vec(&header).map_err(|_| Error::invalid("the header is invalid"))?;
    let length = |bytes: usize| u32::try_from(bytes).map_err(|_| too_large());

    let size: usize = items.values().map(|item| ITEM_HEAD_LEN + item.data.len()).sum();
    let mut file = Vec::with_capacity(size + header.len() + 128);
    file.extend_from_slice(MAGIC);
    file.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    file.extend_from_slice(&length(header.len())?.to_le_bytes());
    file.extend_from_slice(&header);
    for ((namespace, id), item) in items {
        if item.data.len() > MAX_ITEM_LEN {
            return Err(Error::invalid("an item is too large"));
        }
        file.push(*namespace as u8);
        file.extend_from_slice(id.as_bytes());
        file.extend_from_slice(&length(item.data.len())?.to_le_bytes());
        file.extend_from_slice(&item.nonce);
        file.extend_from_slice(&item.data);
    }

    let code = authenticate(&file)?;
    file.extend_from_slice(&code);
    let checksum = Sha256::digest(&file);
    file.extend_from_slice(&checksum);
    if file.len() as u64 > MAX_FILE_LEN {
        return Err(too_large());
    }

    Ok(file)
}

/// What an item is bound to when it is sealed, so it opens only in its own vault, namespace and
/// slot, and under this format version.
pub(crate) fn item_context(vault: &Id, namespace: Namespace, item: &Id) -> Vec<u8> {
    let mut context = b"secret-sparrow item".to_vec();
    context.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    context.extend_from_slice(vault.as_bytes());
    context.push(namespace as u8);
    context.extend_from_slice(item.as_bytes());

    context
}

/// What a wrapped key is bound to: its purpose and vault, and for the vault key the KDF inputs.
pub(crate) fn key_context(
    vault: &Id,
    purpose: &str,
    kdf: Option<(&KdfParams, &[u8; 16])>,
) -> Vec<u8> {
    let mut context = b"secret-sparrow key".to_vec();
    context.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    context.extend_from_slice(vault.as_bytes());
    context.extend_from_slice(purpose.as_bytes());
    if let Some((params, salt)) = kdf {
        for number in [params.memory_kib, params.passes, params.lanes] {
            context.extend_from_slice(&number.to_le_bytes());
        }
        context.extend_from_slice(salt);
    }

    context
}
