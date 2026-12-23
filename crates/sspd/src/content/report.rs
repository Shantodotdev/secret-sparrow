//! Weak and reused passwords, and the password tools that need no vault.

use super::{Handled, count, items::subtitle};
use crate::open::OpenVault;
use ssp_core::{
    Id, SecretText, generator,
    model::{FieldKind, ItemKind, PersonalItem},
    strength as estimator,
};
use ssp_proto::{ErrorCode, ProtoError, Response, types::*};
use std::{
    collections::{HashMap, HashSet},
    num::NonZero,
    sync::PoisonError,
    thread,
};

/// Passwords scoring below this are reported.
const STRONG_ENOUGH: u8 = 3;

/// Estimates a password's strength.
pub fn strength(args: &CheckStrength) -> Strength {
    estimate(&args.password, &[])
}

/// Makes a password or passphrase and estimates it.
pub fn generate(args: &Generate) -> Result<Generated, ProtoError> {
    let value = match args {
        Generate::Characters(spec) => generator::characters(&generator::Characters {
            length: spec.length as usize,
            lowercase: spec.lowercase,
            uppercase: spec.uppercase,
            digits: spec.digits,
            symbols: spec.symbols,
            avoid_ambiguous: spec.avoid_ambiguous,
        })?,
        Generate::Words(spec) => generator::words(&generator::Words {
            words: spec.words as usize,
            separator: spec.separator.clone(),
            capitalize: spec.capitalize,
            add_digit: spec.add_digit,
        })?,
    };
    let strength = estimate(&value, &[]);

    Ok(Generated { value, strength })
}

fn estimate(password: &SecretText, context: &[&str]) -> Strength {
    let estimator::Strength { score, crack_time, advice } = estimator::estimate(password, context);

    Strength { score, crack_time, advice }
}

pub(super) fn report(open: &OpenVault) -> Result<Handled, ProtoError> {
    Ok(Handled::quiet(Response::Report(build(open)?)))
}

/// One password of one item, borrowed so that no copy of it is made.
struct Entry<'a> {
    item: usize,
    value: &'a SecretText,
    context: [&'a str; 2],
}

pub(super) fn build(open: &OpenVault) -> Result<Report, ProtoError> {
    let items = open.vault().personal_items(open.personal()?)?;
    let entries: Vec<_> = items.iter().enumerate().flat_map(passwords).collect();
    let listed: Vec<_> = items
        .iter()
        .map(|(id, item)| ReportItem {
            id: *id,
            title: item.title.clone(),
            subtitle: subtitle(item),
        })
        .collect();
    let order = |item: &ReportItem| (item.title.to_lowercase(), item.id);

    // The weakest password of each item.
    let mut weakest: HashMap<usize, Strength> = HashMap::new();
    for (entry, strength) in entries.iter().zip(estimate_all(open, &entries)?) {
        let worse = weakest.get(&entry.item).is_none_or(|known| strength.score < known.score);
        if strength.score < STRONG_ENOUGH && worse {
            weakest.insert(entry.item, strength);
        }
    }
    let mut weak: Vec<_> = weakest
        .into_iter()
        .filter_map(|(item, strength)| {
            Some(WeakPassword { item: listed.get(item)?.clone(), strength })
        })
        .collect();
    weak.sort_by_cached_key(|weak| order(&weak.item));

    let mut uses: HashMap<&str, Vec<usize>> = HashMap::new();
    for entry in &entries {
        let used = uses.entry(entry.value.expose()).or_default();
        // Entries come item by item, so a repeat within one item is always the last one.
        if used.last() != Some(&entry.item) {
            used.push(entry.item);
        }
    }
    let mut reused: Vec<Vec<ReportItem>> = uses
        .into_values()
        .filter(|used| used.len() > 1)
        .map(|used| {
            let mut group: Vec<_> =
                used.into_iter().filter_map(|item| listed.get(item).cloned()).collect();
            group.sort_by_cached_key(order);
            group
        })
        .collect();
    reused.sort_by_cached_key(|group| group.iter().map(order).collect::<Vec<_>>());

    Ok(Report { checked: count(entries.len()), weak, reused })
}

/// The passwords of an item that are set.
fn passwords<'a>(
    (index, (_, item)): (usize, &'a (Id, PersonalItem)),
) -> impl Iterator<Item = Entry<'a>> {
    let username = item
        .field("username")
        .filter(|field| item.kind == ItemKind::Login && !field.kind.is_secret())
        .map_or("", |field| field.value.expose());

    item.fields
        .iter()
        .filter(|field| field.kind == FieldKind::Password && !field.value.is_empty())
        .map(move |field| Entry {
            item: index,
            value: &field.value,
            context: [&item.title, username],
        })
}

/// Estimates every password. The ones not known yet are spread over the processors, because
/// thousands take a while.
fn estimate_all(open: &OpenVault, entries: &[Entry<'_>]) -> Result<Vec<Strength>, ProtoError> {
    let keys = open.personal()?;
    let digests = entries
        .iter()
        .map(|entry| keys.digest(&[entry.value.expose(), entry.context[0], entry.context[1]]))
        .collect::<Result<Vec<_>, _>>()?;
    let mut known = open.estimates().lock().unwrap_or_else(PoisonError::into_inner);
    let unknown: Vec<_> =
        digests.iter().zip(entries).filter(|(digest, _)| !known.contains_key(*digest)).collect();

    let threads = thread::available_parallelism().map_or(1, NonZero::get);
    let share = unknown.len().div_ceil(threads).max(16);
    thread::scope(|scope| {
        let workers: Vec<_> = unknown
            .chunks(share)
            .map(|chunk| {
                scope.spawn(move || {
                    let one = |(digest, entry): &(&[u8; 32], &Entry<'_>)| {
                        (**digest, estimate(entry.value, &entry.context))
                    };
                    chunk.iter().map(one).collect::<Vec<_>>()
                })
            })
            .collect();
        for worker in workers {
            let failed = |_| ProtoError::new(ErrorCode::Internal, "the report failed");
            known.extend(worker.join().map_err(failed)?);
        }
        Ok::<_, ProtoError>(())
    })?;

    let all = digests.iter().filter_map(|digest| known.get(digest).cloned()).collect();
    // Passwords that were changed or deleted are forgotten.
    let current: HashSet<_> = digests.iter().collect();
    known.retain(|digest, _| current.contains(digest));

    Ok(all)
}
