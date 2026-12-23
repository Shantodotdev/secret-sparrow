//! Imports from other password managers: 1Password's `.1pux` and the common CSV exports.
//!
//! The files are untrusted. Sizes and counts are limited, and no error or skip reason carries a
//! value from them.

mod csv;
mod onepux;

use crate::{
    Error, Result, SecretText, files,
    model::{Field, FieldKind, ItemKind, PastValue, PersonalItem, personal::MAX_HISTORY},
};
use std::{
    collections::BTreeSet,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

const MAX_ARCHIVE_LEN: u64 = 512 * 1024 * 1024;
const MAX_CSV_LEN: u64 = 64 * 1024 * 1024;
const MAX_ITEMS: usize = 100_000;

// The limits of `PersonalItem::validate`.
const MAX_FIELDS: usize = 100;
const MAX_FIELD_LEN: usize = 256 * 1024;
const MAX_TITLE_CHARS: usize = 200;
const MAX_LABEL_CHARS: usize = 100;
const MAX_TAG_CHARS: usize = 50;
const MAX_TAGS: usize = 50;

/// Fields an item keeps as they are when it has too many. The rest are joined into notes.
const KEPT_FIELDS: usize = 90;

/// The fixed field ids, in the order they are shown. Notes always come last.
const SLOT_ORDER: [&str; 15] = [
    "username", "password", "totp", "url", "holder", "number", "expiry", "code", "pin", "name",
    "email", "phone", "address", "birthday", "company",
];

/// What an import file held.
#[derive(Debug)]
pub struct Imported {
    /// The items, each of which passes [`PersonalItem::validate`].
    pub items: Vec<PersonalItem>,
    /// What could not be brought over, so the user can move it by hand.
    pub skipped: Vec<Skipped>,
}

/// An item, or a part of one, that was not imported.
#[derive(Debug, PartialEq, Eq)]
pub struct Skipped {
    /// The title of the item.
    pub title: String,
    /// Why, without any value of the item.
    pub reason: String,
}

/// Reads a `.1pux` or CSV export.
///
/// A file that starts like a zip is read as `.1pux`, anything else as CSV unless its name ends in
/// `.1pux`. Fails for a symlink, a file over the size limit or one that is neither.
pub fn read(path: &Path) -> Result<Imported> {
    let mut file = files::open_regular(path)?;
    let failed = |error| Error::io(format!("read {}", path.display()), error);

    let mut magic = Vec::with_capacity(4);
    Read::by_ref(&mut file).take(4).read_to_end(&mut magic).map_err(failed)?;
    file.seek(SeekFrom::Start(0)).map_err(failed)?;

    if magic == b"PK\x03\x04" || magic == b"PK\x05\x06" {
        if file.metadata().map_err(failed)?.len() > MAX_ARCHIVE_LEN {
            return Err(Error::invalid("the export is larger than 512 MiB"));
        }
        return onepux::read(file);
    }
    if path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("1pux")) {
        return Err(Error::invalid("the .1pux file is damaged: it is not a zip archive"));
    }
    drop(file);

    csv::read(&files::read_limited(path, MAX_CSV_LEN)?)
}

impl Imported {
    fn new() -> Self {
        Self { items: Vec::new(), skipped: Vec::new() }
    }

    fn skip(&mut self, title: &str, reason: &str) {
        self.skipped.push(Skipped { title: title.to_owned(), reason: reason.to_owned() });
    }

    /// Fits a draft into the limits of an item and adds it, listing what did not fit.
    fn add(&mut self, draft: Draft) {
        let title = clean_title(&draft.title);
        let (item, losses) = draft.finish(title.clone());
        for reason in losses {
            self.skip(&title, reason);
        }
        match item.validate() {
            Ok(()) => self.items.push(item),
            // Validation errors name the broken limit, never a value.
            Err(error) => self.skip(&title, &error.to_string()),
        }
    }
}

/// An item as the source describes it, before it is made to fit.
struct Draft {
    kind: ItemKind,
    title: String,
    fields: Vec<Raw>,
    tags: Vec<String>,
    favorite: bool,
    history: Vec<PastValue>,
    created_at: i64,
    updated_at: i64,
}

/// A value of a draft. `slot` is the fixed id it asks for.
struct Raw {
    slot: Option<String>,
    label: String,
    kind: FieldKind,
    value: SecretText,
}

impl Raw {
    fn new(slot: Option<&str>, label: &str, kind: FieldKind, value: SecretText) -> Self {
        Self { slot: slot.map(str::to_owned), label: label.to_owned(), kind, value }
    }
}

impl Draft {
    fn new(kind: ItemKind, title: String, now: i64) -> Self {
        Self {
            kind,
            title,
            fields: Vec::new(),
            tags: Vec::new(),
            favorite: false,
            history: Vec::new(),
            created_at: now,
            updated_at: now,
        }
    }

    fn finish(mut self, title: String) -> (PersonalItem, Vec<&'static str>) {
        let mut losses = Vec::new();

        let mut tags = BTreeSet::new();
        for tag in &self.tags {
            let tag = clean(tag, MAX_TAG_CHARS);
            if tag.is_empty() || tags.contains(&tag) {
                continue;
            }
            if tags.len() == MAX_TAGS {
                losses.push("tags beyond the first 50 were not imported");
                break;
            }
            tags.insert(tag);
        }

        self.history.sort_by_key(|past| std::cmp::Reverse(past.replaced_at));
        if self.history.len() > MAX_HISTORY {
            self.history.truncate(MAX_HISTORY);
            losses.push("old passwords beyond the newest 20 were not imported");
        }

        let mut fields = assign_ids(self.fields);
        if fields.len() > MAX_FIELDS && join_overflow(&mut fields) {
            losses.push("some fields did not fit into one item");
        }

        let item = PersonalItem {
            kind: self.kind,
            title,
            fields,
            tags,
            favorite: self.favorite,
            history: self.history,
            created_at: self.created_at,
            updated_at: self.updated_at,
        };

        (item, losses)
    }
}

/// Where a field with this id is shown.
fn rank(id: &str) -> usize {
    let slot = if id.starts_with("url-") { "url" } else { id };
    match SLOT_ORDER.iter().position(|known| *known == slot) {
        Some(position) => position,
        None if slot == "notes" => SLOT_ORDER.len() + 1,
        None => SLOT_ORDER.len(),
    }
}

/// Gives each value a unique id and a kind that can hold it, and puts them in display order.
fn assign_ids(raws: Vec<Raw>) -> Vec<Field> {
    let mut used = BTreeSet::new();
    let mut ranked = Vec::with_capacity(raws.len());
    let mut next = 0;

    for raw in raws {
        let mut label = clean(&raw.label, MAX_LABEL_CHARS);
        if label.is_empty() {
            label = "Field".to_owned();
        }
        let long = raw.value.expose().len() > MAX_FIELD_LEN;
        let multi_line = raw.value.expose().contains(['\n', '\r', '\0']);
        let kind = if long || multi_line { FieldKind::Note } else { raw.kind };

        let parts: Vec<SecretText> = if long {
            chunks(raw.value.expose()).map(SecretText::from).collect()
        } else {
            vec![raw.value]
        };
        let mut slot = raw.slot;
        // The parts of a split value stay together, where the first one belongs.
        let mut place = None;
        for (index, value) in parts.into_iter().enumerate() {
            let id = slot.take().filter(|slot| !used.contains(slot)).unwrap_or_else(|| {
                next += 1;
                format!("field-{next}")
            });
            used.insert(id.clone());
            let place = *place.get_or_insert_with(|| rank(&id));
            let label = match index {
                0 => label.clone(),
                _ => clean(&format!("part {} of {label}", index + 1), MAX_LABEL_CHARS),
            };
            ranked.push((place, Field { id, label, kind, value }));
        }
    }
    ranked.sort_by_key(|(place, _)| *place);

    ranked.into_iter().map(|(_, field)| field).collect()
}

/// Joins the fields that are over the limit into notes. Returns whether some were lost.
fn join_overflow(fields: &mut Vec<Field>) -> bool {
    let rest = fields.split_off(KEPT_FIELDS);
    let length = rest.iter().map(|field| field.label.len() + field.value.expose().len() + 3).sum();
    let mut text = zeroize::Zeroizing::new(String::with_capacity(length));
    for field in &rest {
        for part in [&field.label, ": ", field.value.expose(), "\n"] {
            text.push_str(part);
        }
    }

    let mut parts = chunks(&text);
    for (index, part) in parts.by_ref().take(MAX_FIELDS - KEPT_FIELDS).enumerate() {
        fields.push(Field {
            id: format!("more-{}", index + 1),
            label: "More fields".to_owned(),
            kind: FieldKind::Note,
            value: part.into(),
        });
    }

    parts.next().is_some()
}

/// Cuts text into pieces that each fit one field.
fn chunks(mut text: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        if text.is_empty() {
            return None;
        }
        let (part, rest) = text.split_at(text.floor_char_boundary(MAX_FIELD_LEN));
        text = rest;

        Some(part)
    })
}

/// Visible text on one line, cut to fit.
fn clean(text: &str, max_chars: usize) -> String {
    let spaced: String =
        text.trim().chars().map(|c| if c.is_control() { ' ' } else { c }).take(max_chars).collect();

    spaced.trim().to_owned()
}

fn clean_title(title: &str) -> String {
    let title = clean(title, MAX_TITLE_CHARS);
    if title.is_empty() { "Untitled".to_owned() } else { title }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn symlinks_and_wrong_files_are_refused() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("logins.csv");
        fs::write(&file, "username,password\nalice,invented-pass\n").unwrap();
        let link = folder.path().join("link.csv");
        symlink(&file, &link).unwrap();
        let fake = folder.path().join("export.1pux");
        fs::write(&fake, "username,password\nalice,invented-pass\n").unwrap();

        assert_eq!(read(&file).unwrap().items.len(), 1);
        assert!(read(&link).is_err());
        assert!(read(&fake).is_err());
        assert!(read(folder.path()).is_err());
    }

    #[test]
    fn oversized_values_and_field_lists_are_fitted_without_loss() {
        let mut draft = Draft::new(ItemKind::Note, "x".repeat(300), 0);
        let long = "é".repeat(MAX_FIELD_LEN);
        draft.fields.push(Raw::new(Some("notes"), "Notes", FieldKind::Note, long.as_str().into()));
        for number in 0..150 {
            let value = format!("invented-{number}");
            draft.fields.push(Raw::new(None, "Extra", FieldKind::Text, value.into()));
        }

        let mut imported = Imported::new();
        imported.add(draft);

        let item = &imported.items[0];
        item.validate().unwrap();
        assert!(imported.skipped.is_empty());
        let all: String = item.fields.iter().map(|field| field.value.expose()).collect();
        assert_eq!(all.matches('é').count(), MAX_FIELD_LEN);
        assert!((0..150).all(|number| all.contains(&format!("invented-{number}"))));
    }
}
