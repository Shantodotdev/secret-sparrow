//! 1Password's `.1pux`: a zip archive with the items in `export.data`.
//!
//! Only `export.data` is read, by name. Nothing is ever extracted to a path. The JSON is walked
//! one item at a time, so the item limit holds before memory is spent on what lies beyond it.

use super::{Draft, Imported, MAX_ITEMS, Raw, clean, clean_title};
use crate::{
    Error, Result, SecretText,
    export::civil_date,
    model::{FieldKind, ItemKind, PastValue},
};
use serde::de::{DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use std::{
    fmt,
    fs::File,
    io::{BufReader, Read},
};
use zeroize::Zeroizing;
use zip::ZipArchive;

const MAX_DATA_LEN: u64 = 128 * 1024 * 1024;
/// The most JSON values one item may hold.
const MAX_NODES: usize = 200_000;
/// The last second of the year 9999. Later times are not believable.
const MAX_SECONDS: i64 = 253_402_300_799;

const ATTACHMENT: &str = "the attached file was not imported";
const DOCUMENT: &str = "documents are files and were not imported";
const SSH_KEY: &str = "the SSH key was not imported";

pub(super) fn read(file: File) -> Result<Imported> {
    let data = read_data(file)?;
    parse(&data)
}

/// The content of `export.data`, never more than the limit whatever the archive claims.
fn read_data(file: File) -> Result<Zeroizing<Vec<u8>>> {
    let damaged = || Error::invalid("the .1pux file is damaged");
    let mut archive = ZipArchive::new(BufReader::new(file)).map_err(|_| damaged())?;
    let entry = archive
        .by_name("export.data")
        .map_err(|_| Error::invalid("the .1pux file is damaged or has no export.data"))?;
    let too_large = || Error::invalid("export.data is larger than 128 MiB");
    let size = entry.size();
    if size > MAX_DATA_LEN {
        return Err(too_large());
    }

    // The buffer holds the declared size from the start, so it never moves and leaves a copy.
    let capacity = usize::try_from(size).map_err(|_| too_large())? + 1;
    let mut data = Zeroizing::new(Vec::with_capacity(capacity));
    entry.take(size + 1).read_to_end(&mut data).map_err(|_| damaged())?;
    if data.len() as u64 != size {
        return Err(damaged());
    }

    Ok(data)
}

fn parse(data: &[u8]) -> Result<Imported> {
    let mut walk = Walk { imported: Imported::new(), count: 0, found: false, refused: None };
    let mut json = serde_json::Deserializer::from_slice(data);
    let walked =
        Level { walk: &mut walk, depth: 0 }.deserialize(&mut json).and_then(|()| json.end());

    if let Some(reason) = walk.refused {
        return Err(Error::invalid(reason));
    }
    // The error text of serde_json could quote a value, so it is dropped.
    walked.map_err(|_| Error::invalid("export.data is not readable JSON"))?;
    if !walk.found {
        return Err(Error::invalid("export.data is not a 1Password export"));
    }

    Ok(walk.imported)
}

struct Walk {
    imported: Imported,
    count: usize,
    found: bool,
    refused: Option<&'static str>,
}

/// The objects on the way to the items: the export, an account and a vault.
struct Level<'a> {
    walk: &'a mut Walk,
    depth: usize,
}

/// The list inside one of those objects.
struct List<'a> {
    walk: &'a mut Walk,
    depth: usize,
}

const KEYS: [&str; 3] = ["accounts", "vaults", "items"];

impl<'de> DeserializeSeed<'de> for Level<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, input: D) -> std::result::Result<(), D::Error> {
        input.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for Level<'_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<(), A::Error> {
        while let Some(key) = map.next_key::<String>()? {
            if KEYS.get(self.depth) == Some(&key.as_str()) {
                self.walk.found |= self.depth == 0;
                map.next_value_seed(List { walk: &mut *self.walk, depth: self.depth })?;
            } else {
                map.next_value::<IgnoredAny>()?;
            }
        }

        Ok(())
    }
}

impl<'de> DeserializeSeed<'de> for List<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, input: D) -> std::result::Result<(), D::Error> {
        input.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for List<'_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list")
    }

    fn visit_unit<E>(self) -> std::result::Result<(), E> {
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<(), A::Error> {
        if self.depth + 1 < KEYS.len() {
            let depth = self.depth + 1;
            while seq.next_element_seed(Level { walk: &mut *self.walk, depth })?.is_some() {}
            return Ok(());
        }

        let mut budget = MAX_NODES;
        while let Some(item) = seq.next_element_seed(NodeSeed(&mut budget))? {
            self.walk.count += 1;
            if self.walk.count > MAX_ITEMS {
                self.walk.refused = Some("the export has more than 100,000 items");
                return Err(serde::de::Error::custom("too many items"));
            }
            add_item(&mut self.walk.imported, &item);
            budget = MAX_NODES;
        }

        Ok(())
    }
}

/// One JSON value. Reading items into this tree tolerates any type where another was expected,
/// and every string is held in memory that is wiped.
enum Node {
    Null,
    Bool(bool),
    Int(i64),
    Text(SecretText),
    List(Vec<Node>),
    Map(Vec<(String, Node)>),
}

impl Node {
    fn get(&self, key: &str) -> &Node {
        let found = match self {
            Node::Map(entries) => entries.iter().find(|(name, _)| name == key),
            _ => None,
        };

        found.map_or(&Node::Null, |(_, node)| node)
    }

    fn list(&self) -> &[Node] {
        match self {
            Node::List(nodes) => nodes,
            _ => &[],
        }
    }

    /// The text of a string or number, or nothing.
    fn secret(&self) -> SecretText {
        match self {
            Node::Text(text) => text.clone(),
            Node::Int(number) => number.to_string().into(),
            _ => SecretText::default(),
        }
    }

    /// Like [`Node::secret`], for names and other text that is shown anyway.
    fn text(&self) -> String {
        self.secret().expose().to_owned()
    }

    fn int(&self) -> Option<i64> {
        match self {
            Node::Int(number) => Some(*number),
            Node::Text(text) => text.expose().parse().ok(),
            _ => None,
        }
    }
}

struct NodeSeed<'a>(&'a mut usize);

impl<'de> DeserializeSeed<'de> for NodeSeed<'_> {
    type Value = Node;

    fn deserialize<D: Deserializer<'de>>(self, input: D) -> std::result::Result<Node, D::Error> {
        *self.0 = self
            .0
            .checked_sub(1)
            .ok_or_else(|| serde::de::Error::custom("an item is too large"))?;
        input.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for NodeSeed<'_> {
    type Value = Node;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a value")
    }

    fn visit_unit<E>(self) -> std::result::Result<Node, E> {
        Ok(Node::Null)
    }

    fn visit_bool<E>(self, value: bool) -> std::result::Result<Node, E> {
        Ok(Node::Bool(value))
    }

    fn visit_i64<E>(self, value: i64) -> std::result::Result<Node, E> {
        Ok(Node::Int(value))
    }

    fn visit_u64<E>(self, value: u64) -> std::result::Result<Node, E> {
        Ok(Node::Int(i64::try_from(value).unwrap_or(i64::MAX)))
    }

    fn visit_f64<E>(self, value: f64) -> std::result::Result<Node, E> {
        Ok(Node::Int(value as i64))
    }

    fn visit_str<E>(self, value: &str) -> std::result::Result<Node, E> {
        Ok(Node::Text(value.into()))
    }

    fn visit_string<E>(self, value: String) -> std::result::Result<Node, E> {
        Ok(Node::Text(value.into()))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<Node, A::Error> {
        let mut nodes = Vec::new();
        while let Some(node) = seq.next_element_seed(NodeSeed(&mut *self.0))? {
            nodes.push(node);
        }

        Ok(Node::List(nodes))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<Node, A::Error> {
        let mut entries = Vec::new();
        while let Some(key) = map.next_key::<String>()? {
            entries.push((key, map.next_value_seed(NodeSeed(&mut *self.0))?));
        }

        Ok(Node::Map(entries))
    }
}

fn add_item(imported: &mut Imported, node: &Node) {
    // Some exports wrap each item as {"item": {...}}.
    let node = match node.get("item") {
        Node::Null => node,
        wrapped => wrapped,
    };
    let (overview, details) = (node.get("overview"), node.get("details"));
    let title = clean_title(&overview.get("title").text());
    let category = node.get("categoryUuid").text();
    let kind = match category.as_str() {
        "001" | "005" => ItemKind::Login,
        "002" => ItemKind::Card,
        "004" => ItemKind::Identity,
        _ => ItemKind::Note,
    };

    let mut draft = Draft::new(kind, title.clone(), 0);
    draft.created_at = millis(node.get("createdAt")).unwrap_or(0);
    draft.updated_at = millis(node.get("updatedAt")).unwrap_or(draft.created_at);
    draft.favorite = node.get("favIndex").int().is_some_and(|index| index > 0);
    if node.get("state").text() == "archived" {
        draft.tags.push("archived".to_owned());
    }
    draft.tags.extend(overview.get("tags").list().iter().map(Node::text));

    let mut losses = Vec::new();
    add_login_fields(&mut draft, details);
    add_urls(&mut draft, overview);
    for section in details.get("sections").list() {
        for field in section.get("fields").list() {
            add_section_field(&mut draft, section, field, &mut losses);
        }
    }
    if kind == ItemKind::Identity {
        join_name(&mut draft);
    }
    push(&mut draft, Some("notes"), "Notes", FieldKind::Note, details.get("notesPlain").secret());

    for past in details.get("passwordHistory").list() {
        let value = past.get("value").secret();
        if !value.is_empty() {
            draft.history.push(PastValue {
                field: "password".to_owned(),
                value,
                replaced_at: millis(past.get("time")).unwrap_or(0),
            });
        }
    }

    let is_document = category == "006";
    if !matches!(details.get("documentAttributes"), Node::Null) {
        losses.push(if is_document { DOCUMENT } else { ATTACHMENT });
    }

    losses.dedup();
    let nothing_left = draft.fields.is_empty() && draft.history.is_empty();
    for reason in &losses {
        imported.skip(&title, reason);
    }
    // An item that was only a file or a key would arrive empty.
    if !nothing_left || losses.is_empty() {
        imported.add(draft);
    }
}

/// Adds a value unless it is empty: 1Password exports every field of a template.
fn push(draft: &mut Draft, slot: Option<&str>, label: &str, kind: FieldKind, value: SecretText) {
    if !value.is_empty() {
        draft.fields.push(Raw::new(slot, label, kind, value));
    }
}

/// The fields of the web form, and the password of an item that is only a password.
fn add_login_fields(draft: &mut Draft, details: &Node) {
    let fields = details.get("loginFields").list();
    let designated = |name: &str| fields.iter().any(|f| f.get("designation").text() == name);
    let mut has_password = designated("password");

    for field in fields {
        let designation = field.get("designation").text();
        let field_type = field.get("fieldType").text();
        let value = field.get("value").secret();
        let (slot, label, kind) = match (designation.as_str(), field_type.as_str()) {
            ("username", _) => (Some("username"), "Username".to_owned(), FieldKind::Text),
            ("password", _) => (Some("password"), "Password".to_owned(), FieldKind::Password),
            (_, "P") if !has_password && !value.is_empty() => {
                has_password = true;
                (Some("password"), "Password".to_owned(), FieldKind::Password)
            }
            (_, field_type) => {
                let kind = match field_type {
                    "P" => FieldKind::Password,
                    "E" => FieldKind::Email,
                    "U" => FieldKind::Url,
                    _ => FieldKind::Text,
                };
                let name = field.get("name").text();
                let label = if name.is_empty() { field.get("id").text() } else { name };
                (None, label, kind)
            }
        };
        push(draft, slot, &label, kind, value);
    }

    let slot = (!has_password).then_some("password");
    push(draft, slot, "Password", FieldKind::Password, details.get("password").secret());
}

fn add_urls(draft: &mut Draft, overview: &Node) {
    let listed = overview.get("urls").list().iter().map(|url| (url.get("label"), url.get("url")));
    let mut seen: Vec<String> = Vec::new();

    for (label, url) in std::iter::once((&Node::Null, overview.get("url"))).chain(listed) {
        let address = url.text();
        if address.is_empty() || seen.contains(&address) {
            continue;
        }
        seen.push(address);

        let slot = match seen.len() {
            1 => "url".to_owned(),
            count => format!("url-{count}"),
        };
        let label = match clean(&label.text(), 100) {
            label if label.is_empty() => "Website".to_owned(),
            label => label,
        };
        push(draft, Some(&slot), &label, FieldKind::Url, url.secret());
    }
}

fn add_section_field(
    draft: &mut Draft,
    section: &Node,
    field: &Node,
    losses: &mut Vec<&'static str>,
) {
    let Node::Map(value) = field.get("value") else {
        return;
    };
    let Some((tag, value)) = value.first() else {
        return;
    };
    let id = field.get("id").text();
    let title = [field.get("title"), field.get("id"), section.get("title")]
        .into_iter()
        .map(Node::text)
        .find(|text| !text.trim().is_empty())
        .unwrap_or_default();

    let (kind, value) = match tag.as_str() {
        "file" => return losses.push(ATTACHMENT),
        "sshKey" => return losses.push(SSH_KEY),
        "concealed" => (FieldKind::Password, value.secret()),
        "totp" => (FieldKind::Totp, value.secret()),
        "date" => (FieldKind::Date, date(value)),
        "monthYear" => (FieldKind::Date, month_year(value)),
        "creditCardNumber" => (FieldKind::Number, value.secret()),
        "phone" => (FieldKind::Phone, value.secret()),
        "url" => (FieldKind::Url, value.secret()),
        "email" => match value {
            Node::Map(_) => (FieldKind::Email, value.get("email_address").secret()),
            _ => (FieldKind::Email, value.secret()),
        },
        "address" => (FieldKind::Text, address(value)),
        _ => match value {
            Node::Map(_) => (FieldKind::Note, lines(value)),
            Node::Bool(flag) => (FieldKind::Text, flag.to_string().into()),
            _ => (FieldKind::Text, value.secret()),
        },
    };

    let slot = match (draft.kind, id.to_ascii_lowercase().as_str(), kind) {
        (ItemKind::Login, _, FieldKind::Totp) => Some("totp"),
        (ItemKind::Card, "cardholder", _) => Some("holder"),
        (ItemKind::Card, "ccnum", _) => Some("number"),
        (ItemKind::Card, "expiry", _) => Some("expiry"),
        (ItemKind::Card, "cvv", _) => Some("code"),
        (ItemKind::Card, "pin", _) => Some("pin"),
        (ItemKind::Identity, "email", _) => Some("email"),
        (ItemKind::Identity, "defphone" | "cellphone" | "homephone" | "busphone", _) => {
            Some("phone")
        }
        (ItemKind::Identity, "address", _) => Some("address"),
        (ItemKind::Identity, "birthdate", _) => Some("birthday"),
        (ItemKind::Identity, "company", _) => Some("company"),
        _ => None,
    };
    // Card numbers, security codes and PINs are numbers wherever they are.
    let kind = match slot {
        Some("number" | "code" | "pin") => FieldKind::Number,
        _ if id.eq_ignore_ascii_case("pin") && kind == FieldKind::Password => FieldKind::Number,
        _ => kind,
    };

    if value.is_empty() {
        return;
    }
    // The names are kept apart until all are known.
    let name_part = draft.kind == ItemKind::Identity
        && matches!(id.as_str(), "firstname" | "initial" | "lastname");
    let slot = if name_part { Some(id.as_str()) } else { slot };
    push(draft, slot, &title, kind, value);
}

/// Makes one `name` out of the first name, initial and last name.
fn join_name(draft: &mut Draft) {
    let mut parts = Vec::new();
    for id in ["firstname", "initial", "lastname"] {
        let found = draft.fields.iter().position(|raw| raw.slot.as_deref() == Some(id));
        if let Some(index) = found {
            parts.push(draft.fields.remove(index).value);
        }
    }

    let name: Vec<&str> = parts.iter().map(SecretText::expose).collect();
    push(draft, Some("name"), "Name", FieldKind::Text, name.join(" ").into());
}

fn millis(node: &Node) -> Option<i64> {
    node.int().map(|seconds| seconds.clamp(0, MAX_SECONDS) * 1000)
}

/// Unix seconds as `YYYY-MM-DD`.
fn date(node: &Node) -> SecretText {
    match node.int().filter(|seconds| seconds.unsigned_abs() <= MAX_SECONDS.unsigned_abs()) {
        Some(seconds) => {
            let (year, month, day) = civil_date(seconds);
            format!("{year:04}-{month:02}-{day:02}").into()
        }
        None => node.secret(),
    }
}

/// The number 202712 as `2027-12`.
fn month_year(node: &Node) -> SecretText {
    match node.int() {
        Some(number @ 100_001..=999_912) if (1..=12).contains(&(number % 100)) => {
            format!("{:04}-{:02}", number / 100, number % 100).into()
        }
        Some(0) => SecretText::default(),
        _ => node.secret(),
    }
}

fn address(node: &Node) -> SecretText {
    let parts: Vec<String> = ["street", "city", "state", "zip", "country"]
        .into_iter()
        .map(|key| node.get(key).text())
        .filter(|part| !part.is_empty())
        .collect();

    parts.join(", ").into()
}

/// The parts of a value of a type this version does not know, one per line.
fn lines(node: &Node) -> SecretText {
    let Node::Map(entries) = node else {
        return node.secret();
    };
    let lines: Vec<String> = entries
        .iter()
        .filter(|(_, value)| !value.secret().is_empty())
        .map(|(key, value)| format!("{key}: {}", value.secret().expose()))
        .collect();

    lines.join("\n").into()
}

#[cfg(test)]
mod tests;
