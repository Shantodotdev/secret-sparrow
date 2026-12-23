//! Moving data in from another password manager, and out to standard formats.

use super::{EnvData, Handled, NewActivity, count, env_import::absolute, invalid};
use crate::{clock, open::OpenVault};
use ssp_core::{
    Id, export,
    files::shred,
    import::{self, Imported},
    model::{FieldKind, ItemKind, PersonalItem},
};
use ssp_proto::{ProtoError, Response, types::*};
use std::collections::HashMap;

/// An import file, sorted into what is new and what is not.
struct Sorted {
    fresh: Vec<PersonalItem>,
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
    let Sorted { fresh, preview } = sort(open, import::read(path)?)?;

    let items: Vec<_> = fresh
        .into_iter()
        .map(|item| Ok((Id::random()?, item)))
        .collect::<Result<_, ssp_core::Error>>()?;
    open.change(|draft| {
        let keys = draft.personal()?;
        for (id, item) in &items {
            draft.vault.put_personal(keys, *id, item)?;
        }
        Ok::<_, ProtoError>(())
    })?;

    // Only now is everything safely in the vault. The file stays when something in it was left
    // out, because it may be the only copy.
    let shredded = args.shred && preview.skipped.is_empty() && shred(path).is_ok();
    let result = ItemImportResult {
        added: count(items.len()),
        duplicates: preview.duplicates,
        skipped: preview.skipped,
        shredded,
    };
    let activity = NewActivity::new(ActivityEvent::Imported);

    Ok(Handled::logged(Response::ImportItems(result), activity))
}

pub(super) fn export(open: &OpenVault, args: &Export) -> Result<Handled, ProtoError> {
    let items = open.vault().personal_items(open.personal()?)?;
    let folder = absolute(&args.folder)?;
    if args.passphrase.is_empty() {
        return Err(invalid("the export needs a passphrase"));
    }
    let env: Vec<_> = EnvData::of(open)?.secrets.into_iter().map(|(_, secret)| secret).collect();

    let data = export::ExportData { items: &items, env: &env, exported_at: clock::wall_ms() };
    let files = export::write(folder, &args.passphrase, &data)?;

    let result = ExportResult {
        files: files.iter().map(|file| file.display().to_string()).collect(),
        items: count(items.len()),
        env_values: count(env.len()),
    };
    let activity = NewActivity::new(ActivityEvent::Exported);

    Ok(Handled::logged(Response::Export(result), activity))
}

/// Splits a file into new items, duplicates and what cannot be stored.
fn sort(open: &OpenVault, imported: Imported) -> Result<Sorted, ProtoError> {
    let existing = open.vault().personal_items(open.personal()?)?;
    let mut known: HashMap<(ItemKind, &str), Vec<&PersonalItem>> = HashMap::new();
    for (_, item) in &existing {
        known.entry((item.kind, &item.title)).or_default().push(item);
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
    let mut fresh = Vec::new();
    for item in &imported.items {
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

        let alike = known.entry((item.kind, &item.title)).or_default();
        if alike.iter().any(|other| content(other) == content(item)) {
            preview.duplicates += 1;
        } else {
            alike.push(item);
            fresh.push(item.clone());
        }
    }

    Ok(Sorted { fresh, preview })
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
