use super::*;
use crate::{import, model::PersonalItem};
use serde_json::{Value, json};
use std::{io::Write, path::PathBuf};
use tempfile::TempDir;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

fn archive(entries: &[(&str, &[u8])]) -> (TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("export.1pux");
    let mut zip = ZipWriter::new(File::create(&path).unwrap());
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, data) in entries {
        zip.start_file(*name, options).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();

    (folder, path)
}

fn import_items(items: Vec<Value>) -> Imported {
    let data = json!({"accounts": [{"attrs": {"name": "Invented"}, "vaults": [{"items": items}]}]});
    let data = serde_json::to_vec(&data).unwrap();
    let (_folder, path) = archive(&[("export.attributes", b"{}"), ("export.data", &data)]);
    let imported = import::read(&path).unwrap();
    for item in &imported.items {
        item.validate().unwrap();
    }

    imported
}

fn item(category: &str, title: &str, details: Value) -> Value {
    json!({
        "uuid": "abc", "categoryUuid": category, "createdAt": 1_700_000_000,
        "updatedAt": 1_700_000_100, "overview": {"title": title}, "details": details,
    })
}

fn field(id: &str, title: &str, value: Value) -> Value {
    json!({"id": id, "title": title, "value": value})
}

/// The id, kind and value of every field.
fn fields(item: &PersonalItem) -> Vec<(&str, FieldKind, &str)> {
    item.fields.iter().map(|f| (f.id.as_str(), f.kind, f.value.expose())).collect()
}

#[test]
fn a_login_keeps_its_passwords_addresses_codes_and_history() {
    let login = json!({
        "favIndex": 1, "state": "archived", "categoryUuid": "001",
        "createdAt": 1_700_000_000, "updatedAt": 1_700_000_100,
        "overview": {
            "title": "Mail", "url": "https://mail.example.com", "tags": ["work"],
            "urls": [
                {"label": "", "url": "https://mail.example.com"},
                {"label": "Admin", "url": "https://admin.example.com"},
            ],
        },
        "details": {
            "loginFields": [
                {"value": "alice", "designation": "username", "fieldType": "T"},
                {"value": "invented-pass", "designation": "password", "fieldType": "P"},
                {"value": "blue", "name": "color", "fieldType": "T"},
            ],
            "notesPlain": "first\nsecond",
            "sections": [{"title": "Security", "fields": [
                field("a", "one-time password", json!({"totp": "JBSWY3DPEHPK3PXP"})),
                field("b", "backup code", json!({"totp": "GEZDGNBVGY3TQOJQ"})),
                field("c", "empty", json!({"string": ""})),
                field("d", "linked", json!({"reference": "xyz"})),
            ]}],
            "passwordHistory": [
                {"value": "invented-older", "time": 1_600_000_000},
                {"value": "invented-old", "time": 1_650_000_000},
            ],
        },
    });

    let imported = import_items(vec![json!({"item": login})]);

    let item = &imported.items[0];
    assert_eq!((item.kind, item.favorite), (ItemKind::Login, true));
    assert_eq!((item.created_at, item.updated_at), (1_700_000_000_000, 1_700_000_100_000));
    assert_eq!(item.tags.iter().collect::<Vec<_>>(), ["archived", "work"]);
    assert_eq!(
        fields(item),
        [
            ("username", FieldKind::Text, "alice"),
            ("password", FieldKind::Password, "invented-pass"),
            ("totp", FieldKind::Totp, "JBSWY3DPEHPK3PXP"),
            ("url", FieldKind::Url, "https://mail.example.com"),
            ("url-2", FieldKind::Url, "https://admin.example.com"),
            ("field-1", FieldKind::Text, "blue"),
            ("field-2", FieldKind::Totp, "GEZDGNBVGY3TQOJQ"),
            ("field-3", FieldKind::Text, "xyz"),
            ("notes", FieldKind::Note, "first\nsecond"),
        ]
    );
    let history: Vec<_> = item.history.iter().map(|p| (p.value.expose(), p.replaced_at)).collect();
    assert_eq!(
        history,
        [("invented-old", 1_650_000_000_000), ("invented-older", 1_600_000_000_000)]
    );
}

#[test]
fn cards_identities_notes_and_passwords_use_the_fixed_ids() {
    let card = item(
        "002",
        "Card",
        json!({"sections": [{"fields": [
            field("cardholder", "cardholder name", json!({"string": "A. Invented"})),
            field("type", "type", json!({"creditCardType": "visa"})),
            field("ccnum", "number", json!({"creditCardNumber": "4111 invented"})),
            field("expiry", "expiry date", json!({"monthYear": 202_712})),
            field("cvv", "verification number", json!({"concealed": "123-invented"})),
            field("pin", "PIN", json!({"concealed": "9876-invented"})),
        ]}]}),
    );
    let identity = item(
        "004",
        "Me",
        json!({"sections": [{"fields": [
            field("firstname", "first name", json!({"string": "Ada"})),
            field("lastname", "last name", json!({"string": "Invented"})),
            field("birthdate", "birth date", json!({"date": 86_400})),
            field("company", "company", json!({"string": "Invented Ltd"})),
            field("address", "address", json!({"address": {
                "street": "1 Road", "city": "Town", "country": "nl", "zip": "1000", "state": "",
            }})),
            field("email", "email", json!({"email": {"email_address": "ada@example.com"}})),
            field("defphone", "default phone", json!({"phone": "+1 555 0100"})),
            field("cellphone", "cell", json!({"phone": "+1 555 0101"})),
            field("g", "gender", json!({"gender": "female"})),
            field("m", "menu", json!({"menu": "savings"})),
        ]}]}),
    );
    let note = item("003", "Note", json!({"notesPlain": "invented note"}));
    let password = item("005", "Password", json!({"password": "invented-only"}));

    let imported = import_items(vec![card, identity, note, password]);

    let [card, identity, note, password] = imported.items.as_slice() else {
        panic!("four items expected");
    };
    assert_eq!(card.kind, ItemKind::Card);
    assert_eq!(
        fields(card),
        [
            ("holder", FieldKind::Text, "A. Invented"),
            ("number", FieldKind::Number, "4111 invented"),
            ("expiry", FieldKind::Date, "2027-12"),
            ("code", FieldKind::Number, "123-invented"),
            ("pin", FieldKind::Number, "9876-invented"),
            ("field-1", FieldKind::Text, "visa"),
        ]
    );
    assert_eq!(identity.kind, ItemKind::Identity);
    assert_eq!(
        fields(identity),
        [
            ("name", FieldKind::Text, "Ada Invented"),
            ("email", FieldKind::Email, "ada@example.com"),
            ("phone", FieldKind::Phone, "+1 555 0100"),
            ("address", FieldKind::Text, "1 Road, Town, 1000, nl"),
            ("birthday", FieldKind::Date, "1970-01-02"),
            ("company", FieldKind::Text, "Invented Ltd"),
            ("field-1", FieldKind::Phone, "+1 555 0101"),
            ("field-2", FieldKind::Text, "female"),
            ("field-3", FieldKind::Text, "savings"),
        ]
    );
    assert_eq!(
        (note.kind, fields(note)),
        (ItemKind::Note, vec![("notes", FieldKind::Note, "invented note")])
    );
    assert_eq!(password.kind, ItemKind::Login);
    assert_eq!(fields(password), [("password", FieldKind::Password, "invented-only")]);
}

#[test]
fn other_categories_keep_their_fields_and_files_and_keys_are_listed() {
    let categories = [
        "100", "101", "102", "103", "104", "105", "106", "107", "108", "109", "110", "111", "112",
        "113", "115", "999",
    ];
    let mut items: Vec<Value> = categories
        .iter()
        .map(|category| {
            let fields = json!([field("x", "key", json!({"concealed": "invented"}))]);
            item(category, category, json!({"sections": [{"fields": fields}]}))
        })
        .collect();
    items.push(item("006", "Scan", json!({"documentAttributes": {"fileName": "a.pdf"}})));
    items.push(item(
        "001",
        "With file",
        json!({
            "notesPlain": "invented",
            "sections": [{"fields": [field("f", "file", json!({"file": {"fileName": "a.txt"}}))]}],
        }),
    ));
    items.push(item(
        "114",
        "Key",
        json!({"sections": [{"fields": [
            field("k", "private key", json!({"sshKey": {"privateKey": "invented-private"}})),
        ]}]}),
    ));

    let imported = import_items(items);

    assert_eq!(imported.items.len(), categories.len() + 1);
    assert!(imported.items[..categories.len()].iter().all(|item| {
        item.kind == ItemKind::Note
            && fields(item) == [("field-1", FieldKind::Password, "invented")]
    }));
    let skipped: Vec<_> =
        imported.skipped.iter().map(|s| (s.title.as_str(), s.reason.as_str())).collect();
    assert_eq!(skipped, [("Scan", DOCUMENT), ("With file", ATTACHMENT), ("Key", SSH_KEY)]);
}

#[test]
fn hostile_strings_are_made_to_fit_instead_of_dropped() {
    let title = format!("evil\u{0}\u{1b}[2J\n{}", "t".repeat(500));
    let hostile = json!({
        "categoryUuid": "001", "createdAt": i64::MAX, "updatedAt": "not a time",
        "favIndex": "nonsense",
        "overview": {"title": title, "tags": ["a\nb", "", "  ", "z".repeat(90)], "urls": null},
        "details": {
            "loginFields": [{"value": "line one\nline two", "designation": "username"}],
            "sections": [{"fields": [
                field("p", &"l".repeat(300), json!({"concealed": "invented\u{0}nul"})),
                field("d", "date", json!({"date": i64::MIN})),
                field("u", "unknown", json!({"newType": {"a": "invented", "b": null}})),
                {"value": "not an object"}, {"value": {}}, 7,
            ]}],
        },
    });

    let imported = import_items(vec![hostile, json!({}), json!("junk")]);

    assert_eq!(imported.items.len(), 3);
    assert!(imported.skipped.is_empty());
    let item = &imported.items[0];
    assert!(item.title.starts_with("evil  [2J ttt"));
    assert_eq!(item.field("username").unwrap().kind, FieldKind::Note);
    assert!(item.fields.iter().any(|f| f.value.expose() == "invented\u{0}nul"));
    assert!(item.fields.iter().any(|f| f.value.expose() == "a: invented"));
    assert_eq!(imported.items[1].title, "Untitled");
}

#[test]
fn three_hundred_items_arrive_one_for_one() {
    let items: Vec<Value> = (0..300)
        .map(|n| {
            item(
                "001",
                &format!("Site {n}"),
                json!({"loginFields": [
                    {"value": format!("user-{n}"), "designation": "username"},
                    {"value": format!("invented-{n}"), "designation": "password"},
                ]}),
            )
        })
        .collect();

    let imported = import_items(items);

    assert_eq!((imported.items.len(), imported.skipped.len()), (300, 0));
    for (n, item) in imported.items.iter().enumerate() {
        assert_eq!(item.title, format!("Site {n}"));
        assert_eq!(item.field("username").unwrap().value.expose(), format!("user-{n}"));
        assert_eq!(item.field("password").unwrap().value.expose(), format!("invented-{n}"));
    }
}

#[test]
fn broken_and_hostile_archives_are_refused() {
    let error = |path: &PathBuf| import::read(path).unwrap_err().to_string();

    // Zeros compress about a thousandfold.
    let bomb = vec![b' '; usize::try_from(MAX_DATA_LEN).unwrap() + 1];
    let (_bomb_folder, path) = archive(&[("export.data", &bomb)]);
    assert!(std::fs::metadata(&path).unwrap().len() < 1024 * 1024);
    assert!(error(&path).contains("128 MiB"));

    let (_folder, path) = archive(&[("../export.data", b"{}"), ("files/a", b"x")]);
    assert!(error(&path).contains("export.data"));

    let data = br#"{"accounts": [{"vaults": [{"items": [{"secret": "invented-value"#;
    let (_folder, path) = archive(&[("export.data", data)]);
    assert!(!error(&path).contains("invented"));

    let (_folder, path) = archive(&[("export.data", br#"{"accounts": "invented-value"}"#)]);
    assert!(!error(&path).contains("invented"));

    let (_folder, path) = archive(&[("export.data", b"{\"other\": 1}")]);
    assert!(error(&path).contains("not a 1Password export"));

    let deep = format!("{{\"accounts\":[{{\"vaults\":[{{\"items\":[{}", "[".repeat(100_000));
    let (_folder, path) = archive(&[("export.data", deep.as_bytes())]);
    assert!(import::read(&path).is_err());

    let (_folder, path) = archive(&[("export.data", &[b'{'; 1000])]);
    let whole = std::fs::read(&path).unwrap();
    std::fs::write(&path, &whole[..whole.len() / 2]).unwrap();
    assert!(import::read(&path).is_err());
}

#[test]
fn more_than_the_item_limit_is_refused() {
    let items = vec!["{}"; MAX_ITEMS + 1].join(",");
    let data = format!("{{\"accounts\":[{{\"vaults\":[{{\"items\":[{items}]}}]}}]}}");
    let (_folder, path) = archive(&[("export.data", data.as_bytes())]);

    assert!(import::read(&path).unwrap_err().to_string().contains("100,000"));
}
