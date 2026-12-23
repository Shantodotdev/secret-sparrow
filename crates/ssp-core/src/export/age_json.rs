//! The JSON export, encrypted with a passphrase in the `age` format.
//!
//! The schema is described in `docs/EXPORT_FORMAT.md`.

use super::ExportData;
use crate::{
    Error, Id, Result, SecretText,
    model::{EnvSecret, PersonalItem},
    secret::to_secret_json,
};
use age::secrecy::SecretString;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use zeroize::Zeroizing;

const FORMAT: &str = "secret-sparrow-export";
const VERSION: u32 = 1;
/// The scrypt cost as a power of two: about a second and 256 MiB. The `age` tool accepts up to 22.
const WORK_FACTOR: u8 = 18;

#[derive(Serialize)]
struct Document<'a> {
    format: &'static str,
    version: u32,
    exported_at: i64,
    items: Vec<ItemOut<'a>>,
    env: &'a [EnvSecret],
}

#[derive(Serialize)]
struct ItemOut<'a> {
    id: Id,
    item: &'a PersonalItem,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DocumentRead {
    format: String,
    version: u32,
    exported_at: i64,
    items: Vec<ItemRead>,
    env: Vec<EnvSecret>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemRead {
    id: Id,
    item: PersonalItem,
}

pub(super) fn encode(passphrase: &SecretText, data: &ExportData<'_>) -> Result<Vec<u8>> {
    let document = Document {
        format: FORMAT,
        version: VERSION,
        exported_at: data.exported_at,
        items: data.items.iter().map(|(id, item)| ItemOut { id: *id, item }).collect(),
        env: data.env,
    };
    let json = to_secret_json(&document)?;

    let failed = |_| Error::Crypto("age encryption");
    let mut recipient = age::scrypt::Recipient::new(secret_string(passphrase));
    recipient.set_work_factor(WORK_FACTOR);
    let encryptor =
        age::Encryptor::with_recipients(std::iter::once(&recipient as &dyn age::Recipient))
            .map_err(|_| Error::Crypto("age encryption"))?;
    let mut output = Vec::new();
    let mut writer = encryptor.wrap_output(&mut output).map_err(failed)?;
    writer.write_all(&json).map_err(failed)?;
    writer.finish().map_err(failed)?;

    Ok(output)
}

/// Decrypts the bytes and checks that they hold exactly the input.
pub(super) fn verify(bytes: &[u8], passphrase: &SecretText, data: &ExportData<'_>) -> Result<()> {
    let differs = || Error::invalid("the JSON export did not read back as written");

    let json = decrypt(bytes, passphrase).ok_or_else(differs)?;
    // The error text of serde_json could quote a value, so it is dropped.
    let read: DocumentRead = serde_json::from_slice(&json).map_err(|_| differs())?;

    let same_header =
        read.format == FORMAT && read.version == VERSION && read.exported_at == data.exported_at;
    let same_items = read.items.len() == data.items.len()
        && read
            .items
            .iter()
            .zip(data.items)
            .all(|(read, (id, item))| read.id == *id && read.item == *item);
    if !same_header || !same_items || read.env != data.env {
        return Err(differs());
    }

    Ok(())
}

pub(super) fn decrypt(bytes: &[u8], passphrase: &SecretText) -> Option<Zeroizing<Vec<u8>>> {
    let mut identity = age::scrypt::Identity::new(secret_string(passphrase));
    identity.set_max_work_factor(WORK_FACTOR);
    let mut reader = age::Decryptor::new_buffered(bytes)
        .ok()?
        .decrypt(std::iter::once(&identity as &dyn age::Identity))
        .ok()?;

    // The plain text is shorter than the file, so the buffer never moves.
    let mut json = Zeroizing::new(Vec::with_capacity(bytes.len()));
    reader.read_to_end(&mut json).ok()?;

    Some(json)
}

/// The copy that `age` wants, which it wipes itself.
fn secret_string(passphrase: &SecretText) -> SecretString {
    SecretString::from(passphrase.expose().to_owned())
}
