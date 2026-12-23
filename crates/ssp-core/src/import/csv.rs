//! CSV exports of 1Password, browsers, Bitwarden and KeePassXC, matched by their column names.

use super::{Draft, Imported, MAX_ITEMS, Raw};
use crate::{
    Error, Result, SecretText,
    model::{FieldKind, ItemKind},
};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_COLUMNS: usize = 200;

/// Where each known meaning is in a row.
struct Columns {
    title: Option<usize>,
    url: Option<usize>,
    username: Option<usize>,
    password: Option<usize>,
    notes: Option<usize>,
    totp: Option<usize>,
    tags: Option<usize>,
    favorite: Option<usize>,
    archived: Option<usize>,
    kind: Option<usize>,
}

impl Columns {
    fn find(headers: &[String]) -> Self {
        let find = |names: &[&str]| {
            headers.iter().position(|header| names.contains(&header.to_lowercase().as_str()))
        };

        Self {
            title: find(&["title", "name"]),
            url: find(&["url", "website", "login_uri"]),
            username: find(&["username", "login_username"]),
            password: find(&["password", "login_password"]),
            notes: find(&["notes", "extra"]),
            totp: find(&["otpauth", "totp", "login_totp"]),
            tags: find(&["tags", "group", "folder"]),
            favorite: find(&["favorite", "fav"]),
            archived: find(&["archived"]),
            kind: find(&["type"]),
        }
    }

    fn is_known(&self, index: usize) -> bool {
        [
            self.title,
            self.url,
            self.username,
            self.password,
            self.notes,
            self.totp,
            self.tags,
            self.favorite,
            self.archived,
            self.kind,
        ]
        .contains(&Some(index))
    }
}

pub(super) fn read(data: &[u8]) -> Result<Imported> {
    let data = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
    // The error text of the reader could quote a row, so only the line number is kept.
    let unreadable = |error: ::csv::Error| {
        let line = error.position().map_or(1, ::csv::Position::line);
        Error::invalid(format!("line {line} of the CSV file cannot be read"))
    };
    let mut reader = ::csv::ReaderBuilder::new().flexible(true).from_reader(data);
    let headers: Vec<String> = reader
        .headers()
        .map_err(unreadable)?
        .iter()
        .map(|header| header.trim().to_owned())
        .collect();
    let columns = Columns::find(&headers);
    if columns.password.is_none() && columns.username.is_none() {
        return Err(Error::invalid("the CSV file has no username or password column"));
    }
    if headers.len() > MAX_COLUMNS {
        return Err(Error::invalid("the CSV file has too many columns"));
    }

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| i64::try_from(time.as_millis()).unwrap_or(i64::MAX));
    let mut imported = Imported::new();
    for (number, row) in reader.records().enumerate() {
        if number == MAX_ITEMS {
            return Err(Error::invalid("the CSV file has more than 100,000 rows"));
        }
        let row = row.map_err(unreadable)?;
        if row.iter().all(str::is_empty) {
            continue;
        }
        add_row(&mut imported, &columns, &headers, &row, now);
    }

    Ok(imported)
}

fn add_row(
    imported: &mut Imported,
    columns: &Columns,
    headers: &[String],
    row: &::csv::StringRecord,
    now: i64,
) {
    let cell = |column: Option<usize>| column.and_then(|index| row.get(index)).unwrap_or_default();
    let is_set = |column| matches!(cell(column).to_lowercase().as_str(), "1" | "true" | "yes");

    let kind_name = cell(columns.kind).to_lowercase();
    let only_notes = !cell(columns.notes).is_empty()
        && [columns.username, columns.password, columns.totp, columns.url]
            .into_iter()
            .all(|column| cell(column).is_empty());
    let (kind, type_is_used) = match kind_name.as_str() {
        "login" => (ItemKind::Login, true),
        "note" | "securenote" | "secure_note" => (ItemKind::Note, true),
        "card" => (ItemKind::Card, true),
        "identity" => (ItemKind::Identity, true),
        _ if only_notes => (ItemKind::Note, false),
        _ => (ItemKind::Login, false),
    };

    let title = match cell(columns.title) {
        "" => url::Url::parse(cell(columns.url))
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .unwrap_or_default(),
        title => title.to_owned(),
    };
    let mut draft = Draft::new(kind, title, now);
    draft.favorite = is_set(columns.favorite);
    if is_set(columns.archived) {
        draft.tags.push("archived".to_owned());
    }
    draft.tags.extend(cell(columns.tags).split([',', ';']).map(str::to_owned));

    let known = [
        (columns.username, "username", "Username", FieldKind::Text),
        (columns.password, "password", "Password", FieldKind::Password),
        (columns.totp, "totp", "One-time password", FieldKind::Totp),
        (columns.url, "url", "Website", FieldKind::Url),
        (columns.notes, "notes", "Notes", FieldKind::Note),
    ];
    for (column, slot, label, kind) in known {
        push(&mut draft, Some(slot), label, kind, cell(column));
    }
    for (index, value) in row.iter().enumerate().take(headers.len()) {
        let used = columns.is_known(index) && (columns.kind != Some(index) || type_is_used);
        if !used {
            let label = headers.get(index).map_or("", String::as_str);
            // Hidden, because nothing says what it is. It may be a recovery code.
            push(&mut draft, None, label, FieldKind::Note, value);
        }
    }

    imported.add(draft);
}

fn push(draft: &mut Draft, slot: Option<&str>, label: &str, kind: FieldKind, value: &str) {
    if !value.is_empty() {
        draft.fields.push(Raw::new(slot, label, kind, SecretText::from(value)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value<'a>(imported: &'a Imported, item: usize, id: &str) -> &'a str {
        imported.items[item].field(id).map_or("", |field| field.value.expose())
    }

    #[test]
    fn a_bitwarden_export_maps_its_columns_and_keeps_the_others() {
        let data = "\u{feff}folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\n\
            Work,1,login,Mail,\"two\nlines\",recovery: invented,0,https://mail.example.com,alice,invented-pass,JBSWY3DPEHPK3PXP\n\
            ,,note,Wifi,invented-note,,,,,,\n";

        let imported = read(data.as_bytes()).unwrap();

        assert_eq!(imported.items.len(), 2);
        let login = &imported.items[0];
        assert_eq!(
            (login.kind, login.title.as_str(), login.favorite),
            (ItemKind::Login, "Mail", true)
        );
        assert!(login.tags.contains("Work"));
        assert_eq!(value(&imported, 0, "username"), "alice");
        assert_eq!(value(&imported, 0, "password"), "invented-pass");
        assert_eq!(value(&imported, 0, "totp"), "JBSWY3DPEHPK3PXP");
        assert_eq!(value(&imported, 0, "url"), "https://mail.example.com");
        assert_eq!(value(&imported, 0, "notes"), "two\nlines");
        assert!(
            login
                .fields
                .iter()
                .any(|f| f.label == "fields" && f.value.expose() == "recovery: invented")
        );
        assert_eq!(imported.items[1].kind, ItemKind::Note);
    }

    #[test]
    fn a_browser_export_without_titles_uses_the_host() {
        let data =
            "url,username,password\nhttps://shop.example.com/login,bob,\"inv\"\"ented,1\"\n,,\n";

        let imported = read(data.as_bytes()).unwrap();

        assert_eq!(imported.items.len(), 1);
        assert_eq!(imported.items[0].title, "shop.example.com");
        assert_eq!(value(&imported, 0, "password"), "inv\"ented,1");
    }

    #[test]
    fn bad_files_are_refused_without_quoting_them() {
        let no_columns = read(b"title,notes\nx,invented-secret\n").unwrap_err().to_string();
        let not_text = read(b"username,password\nalice,invented\xff\n").unwrap_err().to_string();

        assert!(!no_columns.contains("invented"));
        assert!(!not_text.contains("invented"), "{not_text}");
        assert!(read(b"\x00\x01\x02").is_err());
    }
}
