//! The KDBX4 export, which KeePassXC and other KeePass programs open.
//!
//! Personal items are in the group `Personal` and env values in `Env / <project> / <stage>`.
//! KeePass has no item kinds or field ids and keeps times to the second; the JSON export has all.
//! The `keepass` crate holds unprotected values and the XML in memory that it does not wipe.

use super::ExportData;
use crate::{
    Error, Result, SecretText,
    model::{EnvSecret, FieldKind, PersonalItem},
};
use keepass::{
    Database, DatabaseKey,
    config::{DatabaseConfig, KdfConfig},
    db::{Entry, EntryId, GroupId, History, Times, Value, fields},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

const PERSONAL: &str = "Personal";
const ENV: &str = "Env";
const FAVORITE_TAG: &str = "Favorite";
const EXACT_TAGS: &str = "Tags (exact)";

const KDF_MEMORY: u64 = 256 * 1024 * 1024;
const KDF_ITERATIONS: u64 = 3;
const KDF_LANES: u32 = 4;

/// What one entry must hold.
struct Planned {
    group: Vec<String>,
    values: BTreeMap<String, (SecretText, bool)>,
    tags: BTreeSet<String>,
    created: i64,
    modified: i64,
    /// Earlier values, newest first: the key, the old value and when it was replaced.
    history: Vec<(String, SecretText, i64)>,
}

impl Planned {
    fn set(&mut self, key: &str, value: &SecretText, secret: bool) {
        let protect = secret || needs_protection(value.expose());
        self.values.insert(key.to_owned(), (value.clone(), protect));
    }
}

/// The key each field of an item is stored under, in the order of the fields.
fn keys(item: &PersonalItem) -> Vec<String> {
    let standard = [
        ("username", fields::USERNAME),
        ("password", fields::PASSWORD),
        ("url", fields::URL),
        ("notes", fields::NOTES),
        ("totp", fields::OTP),
    ];
    let mut used: BTreeSet<String> = [fields::TITLE, EXACT_TAGS]
        .into_iter()
        .chain(standard.map(|(_, key)| key))
        .map(str::to_lowercase)
        .collect();

    item.fields
        .iter()
        .map(|field| {
            if let Some((_, key)) = standard.iter().find(|(id, _)| *id == field.id) {
                return (*key).to_owned();
            }
            unique_key(&mut used, &field.label, &field.id)
        })
        .collect()
}

/// A readable key from a label that no other field of the entry has.
fn unique_key(used: &mut BTreeSet<String>, label: &str, fallback: &str) -> String {
    let readable = |text: &str| {
        let unsafe_in_xml = |c: char| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}');
        text.replace(unsafe_in_xml, "?").trim().to_owned()
    };
    let mut base = readable(label);
    if base.is_empty() {
        base = readable(fallback);
    }

    let mut key = base.clone();
    let mut number = 1;
    while !used.insert(key.to_lowercase()) {
        number += 1;
        key = format!("{base} ({number})");
    }

    key
}

/// Whether XML could change or refuse this text unless it is stored encoded.
fn needs_protection(text: &str) -> bool {
    text.trim() != text
        || text.chars().any(|c| {
            (c.is_control() && c != '\n' && c != '\t') || matches!(c, '\u{fffe}' | '\u{ffff}')
        })
}

/// The one-time code secret as the `otpauth` address KeePassXC reads.
fn otp_value(title: &str, value: &SecretText) -> SecretText {
    let text = value.expose();
    if text.starts_with("otpauth://") {
        return value.clone();
    }

    let title = title.trim();
    let secret = zeroize::Zeroizing::new(
        text.chars()
            .filter(|c| !matches!(c, ' ' | '-' | '='))
            .map(|c| c.to_ascii_uppercase())
            .collect::<String>(),
    );
    let base32 = !secret.is_empty() && secret.chars().all(|c| matches!(c, 'A'..='Z' | '2'..='7'));
    let address = url::Url::parse("otpauth://totp/").ok().and_then(|mut url| {
        url.path_segments_mut().ok()?.clear().push(title);
        url.query_pairs_mut()
            .append_pair("secret", &secret)
            .append_pair("period", "30")
            .append_pair("digits", "6")
            .append_pair("issuer", title);
        Some(SecretText::new(url.into()))
    });

    // Anything else is kept as it is, so nothing is lost.
    address.filter(|_| base32).unwrap_or_else(|| value.clone())
}

fn plan_item(item: &PersonalItem) -> Planned {
    let mut planned = Planned {
        group: vec![PERSONAL.to_owned()],
        values: BTreeMap::new(),
        tags: BTreeSet::new(),
        created: seconds(item.created_at),
        modified: seconds(item.updated_at),
        history: Vec::new(),
    };
    planned.set(fields::TITLE, &item.title.as_str().into(), false);

    let keys = keys(item);
    for (field, key) in item.fields.iter().zip(&keys) {
        if key == fields::OTP {
            planned.set(key, &otp_value(&item.title, &field.value), true);
        } else if [fields::USERNAME, fields::URL, fields::NOTES].contains(&key.as_str()) {
            planned.set(key, &field.value, field.kind == FieldKind::Password);
        } else {
            let secret = key == fields::PASSWORD || field.kind.is_secret();
            planned.set(key, &field.value, secret);
        }
    }

    // A semicolon or comma would split a tag in two, and outer spaces are trimmed away.
    let exact: Vec<&str> = item.tags.iter().map(String::as_str).collect();
    planned.tags = exact.iter().map(|tag| tag.replace([';', ','], "_").trim().to_owned()).collect();
    if planned.tags.iter().map(String::as_str).ne(exact.iter().copied()) {
        planned.set(EXACT_TAGS, &exact.join("\n").into(), false);
    }
    if item.favorite {
        planned.tags.insert(FAVORITE_TAG.to_owned());
    }

    let mut used: BTreeSet<String> = planned.values.keys().map(|key| key.to_lowercase()).collect();
    let mut removed = BTreeMap::new();
    for past in &item.history {
        let current = item.fields.iter().position(|field| field.id == past.field);
        let key = match current.and_then(|index| keys.get(index)) {
            Some(key) => key.clone(),
            None if past.field == "password" => fields::PASSWORD.to_owned(),
            None => removed
                .entry(past.field.as_str())
                .or_insert_with(|| unique_key(&mut used, &past.field, "old value"))
                .clone(),
        };
        planned.history.push((key, past.value.clone(), seconds(past.replaced_at)));
    }

    planned
}

fn plan_env(secret: &EnvSecret) -> Planned {
    let mut planned = Planned {
        group: vec![ENV.to_owned(), secret.project.clone(), secret.stage.clone()],
        values: BTreeMap::new(),
        tags: BTreeSet::new(),
        created: seconds(secret.created_at),
        modified: seconds(secret.updated_at),
        history: Vec::new(),
    };
    planned.set(fields::TITLE, &secret.name.as_str().into(), false);
    planned.set(fields::PASSWORD, &secret.value, true);
    if !secret.note.is_empty() {
        planned.set(fields::NOTES, &secret.note.as_str().into(), false);
    }

    planned
}

fn plan(data: &ExportData<'_>) -> impl Iterator<Item = Planned> {
    let items = data.items.iter().map(|(_, item)| plan_item(item));
    items.chain(data.env.iter().map(plan_env))
}

/// Whole seconds, kept within the years KeePass can write.
fn seconds(millis: i64) -> i64 {
    millis.div_euclid(1000).clamp(-62_000_000_000, 253_000_000_000)
}

fn value(text: &SecretText, protected: bool) -> Value<String> {
    if protected { Value::protected(text.expose()) } else { Value::unprotected(text.expose()) }
}

/// The `keepass` time for a number of seconds. Its type cannot be named here, so it comes back
/// as the creation time of an otherwise empty record.
fn stamp(seconds: i64) -> Times {
    let distance = Duration::from_secs(seconds.unsigned_abs());
    let mut times = Times::default();
    times.creation =
        Some(if seconds < 0 { Times::epoch() - distance } else { Times::epoch() + distance });

    times
}

fn fill(entry: &mut Entry, planned: &Planned) {
    for (key, (text, protected)) in &planned.values {
        entry.set(key.as_str(), value(text, *protected));
    }
    entry.tags = planned.tags.iter().cloned().collect();
    entry.times.creation = stamp(planned.created).creation;
    entry.times.last_modification = stamp(planned.modified).creation;

    // Each old version goes in front of the one added before it, so the oldest ends up first,
    // which is the order KeePass expects.
    let current = entry.clone();
    let history = entry.history.get_or_insert_with(History::default);
    for (key, old, replaced_at) in &planned.history {
        let mut version = current.clone();
        version.set(key.as_str(), value(old, true));
        version.times.last_modification = stamp(*replaced_at).creation;
        history.add_entry(version);
    }
}

fn config() -> DatabaseConfig {
    let mut config = DatabaseConfig::default();
    // The version type belongs to a crate only `keepass` depends on, so it comes from the default.
    if let KdfConfig::Argon2 { version, .. } = config.kdf_config {
        config.kdf_config = KdfConfig::Argon2id {
            iterations: KDF_ITERATIONS,
            memory: KDF_MEMORY,
            parallelism: KDF_LANES,
            version,
        };
    }

    config
}

pub(super) fn encode(passphrase: &SecretText, data: &ExportData<'_>) -> Result<Vec<u8>> {
    let mut database = Database::new();
    database.config = config();

    let mut groups: BTreeMap<Vec<String>, GroupId> = BTreeMap::new();
    let lost = || Error::invalid("the KDBX export could not be built");
    for planned in plan(data) {
        let mut parent = database.root().id();
        for depth in 1..=planned.group.len() {
            let path = planned.group.get(..depth).ok_or_else(lost)?;
            parent = match groups.get(path) {
                Some(id) => *id,
                None => {
                    let mut group = database.group_mut(parent).ok_or_else(lost)?;
                    let mut child = group.add_group();
                    child.name = path.last().cloned().ok_or_else(lost)?;
                    let id = child.id();
                    groups.insert(path.to_vec(), id);
                    id
                }
            };
        }

        let mut group = database.group_mut(parent).ok_or_else(lost)?;
        fill(&mut group.add_entry(), &planned);
    }

    let mut output = Vec::new();
    database
        .save(&mut output, DatabaseKey::new().with_password(passphrase.expose()))
        .map_err(|_| Error::Crypto("KDBX encryption"))?;

    Ok(output)
}

/// Whether a stored entry holds exactly what was planned, wherever it is.
fn matches(entry: &Entry, planned: &Planned) -> bool {
    let same_value = |found: Option<&Value<String>>, text: &SecretText, protected: bool| {
        found.is_some_and(|found| {
            found.get().as_str() == text.expose() && found.is_protected() == protected
        })
    };

    let same_values = entry.fields.len() == planned.values.len()
        && planned
            .values
            .iter()
            .all(|(key, (text, protected))| same_value(entry.fields.get(key), text, *protected));
    let tags: BTreeSet<&String> = entry.tags.iter().collect();
    let past = entry.history.as_ref().map(History::get_entries);
    let past = past.map_or(&[][..], Vec::as_slice);
    let same_history = past.len() == planned.history.len()
        && past.iter().rev().zip(&planned.history).all(|(version, (key, old, replaced_at))| {
            same_value(version.fields.get(key), old, true)
                && version.times.last_modification == stamp(*replaced_at).creation
        });

    same_values
        && same_history
        && tags.into_iter().eq(planned.tags.iter())
        && entry.times.creation == stamp(planned.created).creation
        && entry.times.last_modification == stamp(planned.modified).creation
}

/// The entries of the database in the order they were added, each with its group path.
fn entries(database: &Database) -> BTreeMap<Vec<String>, Vec<EntryId>> {
    let mut found = BTreeMap::new();
    let mut pending = vec![(database.root().id(), Vec::new())];
    while let Some((id, path)) = pending.pop() {
        let Some(group) = database.group(id) else {
            continue;
        };
        for child in group.groups() {
            let mut path: Vec<String> = path.clone();
            path.push(child.name.clone());
            pending.push((child.id(), path));
        }
        found.insert(path, group.entries().map(|entry| entry.id()).collect());
    }

    found
}

/// Decrypts the bytes and checks that every item and env value is there, unchanged.
pub(super) fn verify(bytes: &[u8], passphrase: &SecretText, data: &ExportData<'_>) -> Result<()> {
    let differs = || Error::invalid("the KDBX export did not read back as written");
    let key = DatabaseKey::new().with_password(passphrase.expose());
    let database = Database::parse(bytes, key).map_err(|_| differs())?;
    if database.num_entries() != data.items.len() + data.env.len() {
        return Err(differs());
    }

    let groups = entries(&database);
    let mut next: BTreeMap<Vec<String>, usize> = BTreeMap::new();
    for planned in plan(data) {
        let position = next.entry(planned.group.clone()).or_insert(0);
        let entry = groups
            .get(&planned.group)
            .and_then(|ids| ids.get(*position))
            .and_then(|id| database.entry(*id))
            .ok_or_else(differs)?;
        *position += 1;
        if !matches(&entry, &planned) {
            return Err(differs());
        }
    }

    Ok(())
}
