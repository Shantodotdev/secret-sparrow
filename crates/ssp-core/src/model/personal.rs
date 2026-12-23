//! Personal items: logins, notes, cards and identities.

use super::{check_name, check_text};
use crate::{Error, Result, SecretText};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const MAX_FIELDS: usize = 100;
const MAX_FIELD_LEN: usize = 256 * 1024;
/// How many tags an item can have.
pub const MAX_TAGS: usize = 50;
/// How many earlier passwords an item keeps.
pub const MAX_HISTORY: usize = 20;

/// One personal item. Everything it holds is a list of fields, so reveal, copy, import and
/// export treat all kinds alike.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonalItem {
    /// What kind of item it is.
    pub kind: ItemKind,
    /// The name in lists.
    pub title: String,
    /// The content, in display order.
    pub fields: Vec<Field>,
    /// Labels to filter by.
    #[serde(default)]
    pub tags: BTreeSet<String>,
    /// Shown in Favorites.
    #[serde(default)]
    pub favorite: bool,
    /// Earlier passwords, newest first.
    #[serde(default)]
    pub history: Vec<PastValue>,
    /// When the item was added, in milliseconds since 1970.
    pub created_at: i64,
    /// When it last changed.
    pub updated_at: i64,
}

/// The kinds of personal item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ItemKind {
    /// A website or app account.
    Login,
    /// Free text.
    Note,
    /// A payment card.
    Card,
    /// Name, address and contact details.
    Identity,
}

/// One value of an item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    /// Unique within the item. The app gives well-known fields fixed ids such as `username`,
    /// `password`, `totp` and `notes`.
    pub id: String,
    /// The name shown beside the value.
    pub label: String,
    /// What the value is, which decides how it is shown and whether it is masked.
    pub kind: FieldKind,
    /// The value.
    pub value: SecretText,
}

/// What a field holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum FieldKind {
    /// Plain text on one line, such as a user name.
    Text,
    /// A web address.
    Url,
    /// An email address.
    Email,
    /// A phone number.
    Phone,
    /// A date, or a card's month and year.
    Date,
    /// A password or another secret on one line. Its earlier values are kept.
    Password,
    /// A card number, security code or PIN.
    Number,
    /// The secret of one-time codes: an `otpauth://` address or a base32 secret.
    Totp,
    /// Text on several lines.
    Note,
}

impl FieldKind {
    /// Whether the value stays masked until the user reveals it.
    pub const fn is_secret(self) -> bool {
        matches!(self, Self::Password | Self::Number | Self::Totp | Self::Note)
    }
}

/// A password that was replaced.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PastValue {
    /// Id of the field it belonged to.
    pub field: String,
    /// The old value.
    pub value: SecretText,
    /// When it was replaced, in milliseconds since 1970.
    pub replaced_at: i64,
}

impl PersonalItem {
    /// The field with this id.
    pub fn field(&self, id: &str) -> Option<&Field> {
        self.fields.iter().find(|field| field.id == id)
    }

    /// Carries over the history of the item this one replaces, and adds every password that
    /// changed or was removed.
    pub fn keep_history(&mut self, previous: &Self, now: i64) {
        let replaced = previous
            .fields
            .iter()
            .filter(|old| old.kind == FieldKind::Password && !old.value.is_empty())
            .filter(|old| self.field(&old.id).is_none_or(|new| new.value != old.value))
            .map(|old| PastValue {
                field: old.id.clone(),
                value: old.value.clone(),
                replaced_at: now,
            });
        self.history = replaced.chain(previous.history.iter().cloned()).take(MAX_HISTORY).collect();
    }

    /// Checks every field against its limits.
    pub fn validate(&self) -> Result<()> {
        check_name("title", &self.title, 200)?;
        if self.fields.len() > MAX_FIELDS {
            return Err(Error::invalid(format!("an item has at most {MAX_FIELDS} fields")));
        }
        if self.tags.len() > MAX_TAGS || self.history.len() > MAX_HISTORY {
            return Err(Error::invalid("the item has too many tags or old passwords"));
        }
        self.tags.iter().try_for_each(|tag| check_name("tag", tag, 50))?;

        let mut ids = BTreeSet::new();
        for field in &self.fields {
            check_name("field id", &field.id, 100)?;
            check_text("field label", &field.label, 100)?;
            if !ids.insert(&field.id) {
                return Err(Error::invalid("two fields have the same id"));
            }
            if field.value.expose().len() > MAX_FIELD_LEN {
                return Err(Error::invalid(format!("{} is too long", field.label)));
            }
            if field.kind != FieldKind::Note && field.value.expose().contains(['\n', '\r', '\0']) {
                return Err(Error::invalid(format!("{} must be on one line", field.label)));
            }
        }

        Ok(())
    }
}
