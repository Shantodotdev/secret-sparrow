//! Exports to standard formats, so a fault in Secret Sparrow never locks anyone out of their data.
//!
//! Every export writes two files under one passphrase: KDBX4 for KeePass programs and encrypted
//! JSON for the `age` tool (see `docs/EXPORT_FORMAT.md`). Both are decrypted again and compared
//! with the input before anything is written.

mod age_json;
mod kdbx;

use crate::{
    Error, Id, Result, SecretText, files,
    model::{EnvRecord, EnvSecret, PersonalItem},
};
use std::{
    fs::{self, OpenOptions},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

const MIN_PASSPHRASE_CHARS: usize = 10;

/// What goes into an export.
pub struct ExportData<'a> {
    /// The personal items with their ids.
    pub items: &'a [(Id, PersonalItem)],
    /// The env values.
    pub env: &'a [EnvSecret],
    /// When the export was asked for, in milliseconds since 1970. It names the files.
    pub exported_at: i64,
}

/// Writes `secret-sparrow-YYYYMMDD-HHMMSS.kdbx` and `.json.age` (UTC) into a folder and returns
/// their paths.
///
/// Fails, leaving nothing behind, when the passphrase is under 10 characters, an item is invalid,
/// a file of that name exists, or either file does not read back exactly as the input.
pub fn write(
    folder: &Path,
    passphrase: &SecretText,
    data: &ExportData<'_>,
) -> Result<Vec<PathBuf>> {
    if passphrase.chars() < MIN_PASSPHRASE_CHARS {
        return Err(Error::invalid("the export passphrase needs at least 10 characters"));
    }
    data.items.iter().try_for_each(|(_, item)| item.validate())?;
    data.env.iter().try_for_each(|secret| EnvRecord::Secret(secret.clone()).validate())?;

    let kdbx = kdbx::encode(passphrase, data)?;
    kdbx::verify(&kdbx, passphrase, data)?;
    let json = age_json::encode(passphrase, data)?;
    age_json::verify(&json, passphrase, data)?;

    let stem = file_stem(data.exported_at)?;
    write_new(&[
        (folder.join(format!("{stem}.kdbx")), &kdbx),
        (folder.join(format!("{stem}.json.age")), &json),
    ])
}

/// Writes files that must not exist yet. Either all are written or none stays.
fn write_new(outputs: &[(PathBuf, &[u8])]) -> Result<Vec<PathBuf>> {
    let mut written = Vec::with_capacity(outputs.len());
    let result = outputs.iter().try_for_each(|(path, content)| {
        // Creating the name first fails for anything already there, a symlink included.
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .map_err(|error| Error::io(format!("create {}", path.display()), error))?;
        written.push(path.clone());

        files::write_atomic(path, content)
    });

    if let Err(error) = result {
        for path in &written {
            // The first failure is the one to report.
            let _ = fs::remove_file(path);
        }
        return Err(error);
    }

    Ok(written)
}

/// The name of a file written at a time in milliseconds since 1970, without its extension.
pub fn file_stem(exported_at: i64) -> Result<String> {
    let seconds = exported_at.div_euclid(1000);
    let (year, month, day) = civil_date(seconds);
    if !(1970..=9999).contains(&year) {
        return Err(Error::invalid("the time is out of range"));
    }
    let of_day = seconds.rem_euclid(86_400);
    let (hour, minute, second) = (of_day / 3600, of_day / 60 % 60, of_day % 60);

    Ok(format!("secret-sparrow-{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}"))
}

/// The UTC year, month and day of a time in seconds since 1970.
pub(crate) fn civil_date(seconds: i64) -> (i64, i64, i64) {
    // Howard Hinnant's days-from-civil algorithm, run backwards. Years start in March.
    let days = seconds.div_euclid(86_400) + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);

    (year, month, day)
}

#[cfg(test)]
mod tests;
