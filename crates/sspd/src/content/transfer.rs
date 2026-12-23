//! Moving data in from another password manager, and out to standard formats.

use super::{EnvData, Handled, NewActivity, count, env_import::absolute};
use crate::{clock, open::OpenVault};
use ssp_core::{
    Id, SecretText, export,
    files::shred,
    import::{self, Imported},
    model::{
        EnvSecret, FieldKind, ItemKind, PersonalItem,
        personal::{MAX_HISTORY, MAX_TAGS},
    },
};
use ssp_proto::{ProtoError, Response, types::*};
use std::{
    collections::HashMap,
    hash::{BuildHasher, RandomState},
    path::PathBuf,
};

/// An import file, sorted into what is new and what is not.
struct Sorted {
    /// New items, and existing ones that gain tags or old passwords.
    changed: Vec<(Id, PersonalItem)>,
    added: usize,
    preview: ItemImportPreview,
}

pub(super) fn preview(open: &OpenVault, path: &str) -> Result<Handled, ProtoError> {
    open.personal()?;
    let sorted = sort(open, import::read(absolute(path)?)?)?;

    Ok(Handled::quiet(Response::PreviewItemImport(sorted.preview)))
}

pub(super) fn import(open: &mut OpenVault, args: &ImportItems) -> Result<Handled, ProtoError> {
    open.personal()?;
    let path = absolute(&args.path)?;
    let Sorted { changed, added, preview } = sort(open, import::read(path)?)?;

    open.change(|draft| {
        let keys = draft.personal()?;
        for (id, item) in &changed {
            draft.vault.put_personal(keys, *id, item)?;
        }
        Ok::<_, ProtoError>(())
    })?;

    // Only now is everything safely in the vault. The file stays when something in it was left
    // out, because it may be the only copy.
    let shredded = args.shred && preview.skipped.is_empty() && shred(path).is_ok();
    let result = ItemImportResult {
        added: count(added),
        duplicates: preview.duplicates,
        skipped: preview.skipped,
        shredded,
    };
    let activity = NewActivity::new(ActivityEvent::Imported);

    Ok(Handled::logged(Response::ImportItems(result), activity))
}

/// Everything an export holds, copied out so that the slow encryption needs no access to the vault.
pub struct ExportContent {
    items: Vec<(Id, PersonalItem)>,
    env: Vec<EnvSecret>,
    folder: PathBuf,
    passphrase: SecretText,
}

/// Collects what an export holds. The caller has checked its proof.
pub fn collect_export(open: &OpenVault, args: Export) -> Result<ExportContent, ProtoError> {
    let items = open.vault().personal_items(open.personal()?)?;
    let env = EnvData::of(open)?.secrets.into_iter().map(|(_, secret)| secret).collect();

    Ok(ExportContent {
        items,
        env,
        folder: absolute(&args.folder)?.to_owned(),
        passphrase: args.passphrase,
    })
}

/// Encrypts, checks and writes both export files. This takes seconds.
pub fn write_export(content: &ExportContent) -> Result<ExportResult, ProtoError> {
    let ExportContent { items, env, folder, passphrase } = content;
    let data = export::ExportData { items, env, exported_at: clock::wall_ms() };
    let files = export::write(folder, passphrase, &data)?;

    Ok(ExportResult {
        files: files.iter().map(|file| file.display().to_string()).collect(),
        items: count(items.len()),
        env_values: count(env.len()),
    })
}

/// Splits a file into new items, duplicates and what cannot be stored.
fn sort(open: &OpenVault, imported: Imported) -> Result<Sorted, ProtoError> {
    let existing = open.vault().personal_items(open.personal()?)?;
    let mut slots: Vec<Slot> = existing
        .into_iter()
        .map(|(id, item)| Slot { id: Some(id), item, changed: false })
        .collect();
    // By a hash, because a file may hold very many items with the same title.
    let hasher = RandomState::new();
    let digest = |item: &PersonalItem| hasher.hash_one((item.kind, &item.title, content(item)));
    let mut known: HashMap<u64, Vec<usize>> = HashMap::new();
    for (index, slot) in slots.iter().enumerate() {
        known.entry(digest(&slot.item)).or_default().push(index);
    }

    let mut preview = ItemImportPreview {
        logins: 0,
        notes: 0,
        cards: 0,
        identities: 0,
        duplicates: 0,
        skipped: imported
            .skipped
            .into_iter()
            .map(|skipped| SkippedItem { title: skipped.title, reason: skipped.reason })
            .collect(),
    };
    for item in imported.items {
        if let Err(error) = item.validate() {
            let title = item.title.chars().take(200).collect();
            preview.skipped.push(SkippedItem { title, reason: error.to_string() });
            continue;
        }
        match item.kind {
            ItemKind::Login => preview.logins += 1,
            ItemKind::Note => preview.notes += 1,
            ItemKind::Card => preview.cards += 1,
            ItemKind::Identity => preview.identities += 1,
        }

        let alike = known.entry(digest(&item)).or_default();
        let same = alike.iter().copied().find(|index| {
            slots.get(*index).is_some_and(|Slot { item: other, .. }| {
                (other.kind, &other.title) == (item.kind, &item.title)
                    && content(other) == content(&item)
            })
        });
        match same.and_then(|index| slots.get_mut(index)) {
            Some(slot) => {
                preview.duplicates += 1;
                slot.changed |= merge(&mut slot.item, &item);
            }
            None => {
                alike.push(slots.len());
                slots.push(Slot { id: None, item, changed: true });
            }
        }
    }

    let added = slots.iter().filter(|slot| slot.id.is_none()).count();
    let changed = slots
        .into_iter()
        .filter(|slot| slot.changed)
        .map(|slot| Ok((slot.id.map_or_else(Id::random, Ok)?, slot.item)))
        .collect::<Result<_, ssp_core::Error>>()?;

    Ok(Sorted { changed, added, preview })
}

/// An item of the vault, or one that will be added.
struct Slot {
    /// None for a new one.
    id: Option<Id>,
    item: PersonalItem,
    changed: bool,
}

/// Takes over what a duplicate has beyond the same values: tags, the star and old passwords. The
/// import file may be shredded afterwards, so nothing of it may get lost. Returns whether
/// anything was new.
pub(super) fn merge(item: &mut PersonalItem, duplicate: &PersonalItem) -> bool {
    let before = (item.tags.len(), item.favorite, item.history.len());
    let room = MAX_TAGS.saturating_sub(item.tags.len());
    let tags: Vec<_> = duplicate.tags.difference(&item.tags).take(room).cloned().collect();
    item.tags.extend(tags);
    item.favorite |= duplicate.favorite;

    for past in &duplicate.history {
        if !item.history.iter().any(|known| known.value == past.value) {
            item.history.push(past.clone());
        }
    }
    item.history.sort_by_key(|past| std::cmp::Reverse(past.replaced_at));
    item.history.truncate(MAX_HISTORY);

    before != (item.tags.len(), item.favorite, item.history.len())
}

/// The values of an item, in an order that does not depend on how its fields are arranged.
fn content(item: &PersonalItem) -> Vec<(bool, &str)> {
    let mut values: Vec<_> = item
        .fields
        .iter()
        .filter(|field| !field.value.is_empty())
        .map(|field| (field.kind == FieldKind::Password, field.value.expose()))
        .collect();
    values.sort_unstable();

    values
}
