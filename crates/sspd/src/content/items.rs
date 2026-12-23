//! Personal items. Every function asks for the personal keys before it does anything else.

use super::{Handled, NewActivity, count, invalid, not_found};
use crate::{clock, open::OpenVault};
use ssp_core::{
    Id, SecretText,
    format::Namespace,
    model::{Field, FieldKind, ItemKind, PersonalItem},
    totp,
};
use ssp_proto::{ProtoError, Response, types::*};
use url::Url;

pub(super) fn list(open: &OpenVault) -> Result<Handled, ProtoError> {
    let items = open.vault().personal_items(open.personal()?)?;
    let mut list: Vec<_> = items
        .into_iter()
        .map(|(id, item)| ItemSummary {
            id,
            kind: item.kind,
            subtitle: subtitle(&item),
            hosts: hosts(&item),
            has_one_time_code: item
                .fields
                .iter()
                .any(|field| field.kind == FieldKind::Totp && !field.value.is_empty()),
            title: item.title,
            tags: item.tags,
            favorite: item.favorite,
            updated_at: item.updated_at,
        })
        .collect();
    list.sort_by_cached_key(|item| (item.title.to_lowercase(), item.id));

    Ok(Handled::quiet(Response::Items(list)))
}

pub(super) fn detail(open: &OpenVault, id: Id) -> Result<Handled, ProtoError> {
    let item = load(open, id)?;

    let history = item.history.iter().map(|past| PastView {
        field: past.field.clone(),
        label: item.field(&past.field).map_or(&past.field, |field| &field.label).clone(),
        replaced_at: past.replaced_at,
    });
    let history = history.collect();
    let fields = item.fields.into_iter().map(|field| FieldView {
        value: (!field.kind.is_secret()).then(|| field.value.expose().to_owned()),
        empty: field.value.is_empty(),
        id: field.id,
        label: field.label,
        kind: field.kind,
    });

    Ok(Handled::quiet(Response::Item(ItemDetail {
        id,
        kind: item.kind,
        title: item.title,
        fields: fields.collect(),
        tags: item.tags,
        favorite: item.favorite,
        history,
        created_at: item.created_at,
        updated_at: item.updated_at,
    })))
}

pub(super) fn save(open: &mut OpenVault, args: SaveItem) -> Result<Handled, ProtoError> {
    open.personal()?;
    let previous = args.id.map(|id| load(open, id)).transpose()?;
    let now = clock::wall_ms();

    let fields = args
        .fields
        .into_iter()
        .map(|input| field(input, previous.as_ref()))
        .collect::<Result<_, _>>()?;
    let mut item = PersonalItem {
        kind: args.kind,
        title: args.title,
        fields,
        tags: args.tags,
        favorite: args.favorite,
        history: Vec::new(),
        created_at: previous.as_ref().map_or(now, |previous| previous.created_at),
        updated_at: now,
    };
    if let Some(previous) = &previous {
        item.keep_history(previous, now);
    }

    let id = match args.id {
        Some(id) => id,
        None => Id::random()?,
    };
    put(open, id, &item)?;

    Ok(Handled::quiet(Response::SaveItem(SavedItem { id })))
}

/// A field as it will be stored.
fn field(input: FieldInput, previous: Option<&PersonalItem>) -> Result<Field, ProtoError> {
    let old = previous.and_then(|item| item.field(&input.id));
    let value = match (input.value, old) {
        (Some(value), _) => value,
        // Keeping a secret under a kind that is not masked would show it without a reveal.
        (None, Some(old)) if old.kind.is_secret() && !input.kind.is_secret() => {
            return Err(invalid("enter the value again to stop hiding this field"));
        }
        (None, Some(old)) => old.value.clone(),
        (None, None) => SecretText::default(),
    };

    // A value that was stored before stays editable around, even if it is not a good secret.
    let new_code = old.is_none_or(|old| old.kind != FieldKind::Totp || old.value != value);
    if input.kind == FieldKind::Totp && !value.is_empty() && new_code {
        totp::check(&value).map_err(|_| invalid("the one-time code secret cannot be read"))?;
    }

    Ok(Field { id: input.id, label: input.label, kind: input.kind, value })
}

pub(super) fn delete(open: &mut OpenVault, id: Id) -> Result<Handled, ProtoError> {
    open.personal()?;
    open.change(|draft| {
        draft.vault.remove(Namespace::Personal, id).map_err(|_| not_found("there is no such item"))
    })?;

    Ok(Handled::quiet(Response::DeleteItem(Done {})))
}

pub(super) fn set_favorite(
    open: &mut OpenVault,
    id: Id,
    favorite: bool,
) -> Result<Handled, ProtoError> {
    let mut item = load(open, id)?;
    if item.favorite != favorite {
        item.favorite = favorite;
        item.updated_at = clock::wall_ms();
        put(open, id, &item)?;
    }

    Ok(Handled::quiet(Response::SetFavorite(Done {})))
}

pub(super) fn reveal_field(open: &OpenVault, id: Id, field: &str) -> Result<Handled, ProtoError> {
    let item = load(open, id)?;
    let field = item.field(field).ok_or_else(|| not_found("there is no such field"))?;
    let reply = Revealed { value: field.value.clone() };

    Ok(Handled::logged(Response::RevealField(reply), revealed(&item.title, &field.label)))
}

pub(super) fn reveal_past(open: &OpenVault, id: Id, index: u32) -> Result<Handled, ProtoError> {
    let item = load(open, id)?;
    let past = usize::try_from(index)
        .ok()
        .and_then(|index| item.history.get(index))
        .ok_or_else(|| not_found("there is no such earlier password"))?;
    let label = item.field(&past.field).map_or(&past.field, |field| &field.label);
    let reply = Revealed { value: past.value.clone() };

    Ok(Handled::logged(Response::RevealPast(reply), revealed(&item.title, label)))
}

pub(super) fn one_time_code(open: &OpenVault, id: Id, field: &str) -> Result<Handled, ProtoError> {
    let item = load(open, id)?;
    let field = item
        .field(field)
        .filter(|field| field.kind == FieldKind::Totp && !field.value.is_empty())
        .ok_or_else(|| not_found("there is no one-time code here"))?;
    let code = totp::current(&field.value, clock::wall_ms())?;

    Ok(Handled::quiet(Response::OneTimeCode(OneTimeCode {
        code: code.code,
        valid_until: code.valid_until,
        period: code.period,
    })))
}

fn load(open: &OpenVault, id: Id) -> Result<PersonalItem, ProtoError> {
    open.vault().personal_item(open.personal()?, id).map_err(|error| match error {
        ssp_core::Error::NotFound => not_found("there is no such item"),
        error => error.into(),
    })
}

fn put(open: &mut OpenVault, id: Id, item: &PersonalItem) -> Result<(), ProtoError> {
    open.change(|draft| {
        let keys = draft.personal()?;
        Ok(draft.vault.put_personal(keys, id, item)?)
    })
}

fn revealed(title: &str, label: &str) -> NewActivity {
    NewActivity {
        detail: Some(format!("{title}: {label}")),
        ..NewActivity::new(ActivityEvent::Revealed)
    }
}

/// The text of a field that may be shown in lists: present, not empty and never a secret kind.
fn visible(field: Option<&Field>) -> Option<&str> {
    field
        .filter(|field| !field.kind.is_secret() && !field.value.is_empty())
        .map(|field| field.value.expose())
}

fn first_of(item: &PersonalItem, kind: FieldKind) -> Option<&str> {
    item.fields.iter().filter(|field| field.kind == kind).find_map(|field| visible(Some(field)))
}

/// The line under an item's title.
pub(super) fn subtitle(item: &PersonalItem) -> String {
    let text = match item.kind {
        ItemKind::Login => visible(item.field("username"))
            .or_else(|| first_of(item, FieldKind::Email))
            .map(str::to_owned),
        ItemKind::Card => item.field("number").and_then(card_ending),
        ItemKind::Identity => first_of(item, FieldKind::Email)
            .or_else(|| first_of(item, FieldKind::Phone))
            .map(str::to_owned),
        ItemKind::Note => None,
    };

    text.unwrap_or_default()
}

/// The last four digits of a card number. A shorter number would give away too much of itself.
fn card_ending(field: &Field) -> Option<String> {
    let digits = || field.value.expose().chars().filter(char::is_ascii_digit);
    let total = count(digits().count());
    if field.kind != FieldKind::Number || total < 12 {
        return None;
    }
    let last: String = digits().skip(total as usize - 4).collect();

    Some(format!("•••• {last}"))
}

/// The host names of an item's addresses, without `www.` and without repeats.
fn hosts(item: &PersonalItem) -> Vec<String> {
    let mut hosts = Vec::new();
    for field in item.fields.iter().filter(|field| field.kind == FieldKind::Url) {
        let address = field.value.expose().trim();
        let parsed = if address.contains("://") {
            Url::parse(address)
        } else {
            Url::parse(&format!("https://{address}"))
        };
        let Some(host) = parsed.ok().and_then(|url| url.host_str().map(str::to_lowercase)) else {
            continue;
        };
        let host = host.strip_prefix("www.").unwrap_or(&host).to_owned();
        if !hosts.contains(&host) {
            hosts.push(host);
        }
    }

    hosts
}
