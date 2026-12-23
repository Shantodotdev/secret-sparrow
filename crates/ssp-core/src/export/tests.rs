use super::*;
use crate::model::{Field, FieldKind, ItemKind, PastValue};
use keepass::{Database, DatabaseKey};
use std::{collections::BTreeSet, os::unix::fs::PermissionsExt};

const PASSPHRASE: &str = "invented passphrase";
/// 2026-12-23 14:05:09.250 UTC.
const EXPORTED_AT: i64 = 1_798_034_709_250;

fn field(id: &str, label: &str, kind: FieldKind, value: &str) -> Field {
    Field { id: id.into(), label: label.into(), kind, value: value.into() }
}

fn item(number: u8, title: &str, fields: Vec<Field>) -> (Id, PersonalItem) {
    let item = PersonalItem {
        kind: ItemKind::Login,
        title: title.into(),
        fields,
        tags: BTreeSet::new(),
        favorite: false,
        history: Vec::new(),
        created_at: 1_700_000_000_123,
        updated_at: 1_700_000_100_456,
    };

    (Id::from_bytes([number; 16]), item)
}

/// Items with everything XML, KeePass and JSON could get wrong.
fn awkward_items() -> Vec<(Id, PersonalItem)> {
    use FieldKind::{Note, Password, Text, Totp, Url};

    let mut login = item(
        1,
        "  Mail <&> \"quoted\"  ",
        vec![
            field("username", "Username", Text, "alice "),
            field("password", "Password", Password, "invented]]>&amp;"),
            field("totp", "Code", Totp, "jbsw y3dp ehpk 3pxp"),
            field("url", "Website", Url, "https://example.com/?a=1&b=<2>"),
            field("notes", "Notes", Note, "line\r\nnext\ttab\u{1}\u{0}"),
            field("field-1", "Password", Text, ""),
            field("field-2", "Title", Text, "   "),
            field("field-3", "key", Text, "one\u{fffe}"),
            field("field-4", "Key", Text, "{REF:P@I:invented}"),
            field("field-5", "", Totp, "otpauth://totp/x?secret=GEZDGNBVGY3TQOJQ"),
            field("field-6", "otp", Password, "emoji 🔑 invented"),
        ],
    );
    login.1.tags = ["a;b", "c,d", " spaced ", "plain"].map(String::from).into();
    login.1.favorite = true;
    login.1.history = vec![
        PastValue { field: "password".into(), value: "invented-new\n".into(), replaced_at: 2_000 },
        PastValue { field: "gone".into(), value: "invented-gone".into(), replaced_at: 1_000 },
        PastValue { field: "password".into(), value: "".into(), replaced_at: -5_000 },
    ];

    let mut note = item(2, "Note", vec![field("notes", "Notes", Note, "a\nb")]);
    note.1.kind = ItemKind::Note;
    note.1.created_at = -1;

    vec![login, note, item(3, "Empty", Vec::new())]
}

fn env(name: &str, project: &str, value: &str) -> EnvSecret {
    EnvSecret {
        project: project.into(),
        stage: "dev".into(),
        name: name.into(),
        value: value.into(),
        note: "for tests".into(),
        created_at: 1_000,
        rotated_at: 2_000,
        updated_at: 3_000,
    }
}

fn open(path: &Path) -> Database {
    let bytes = fs::read(path).unwrap();
    Database::parse(&bytes, DatabaseKey::new().with_password(PASSPHRASE)).unwrap()
}

fn decrypted(path: &Path) -> serde_json::Value {
    let bytes = fs::read(path).unwrap();
    let json = age_json::decrypt(&bytes, &PASSPHRASE.into()).unwrap();

    serde_json::from_slice(&json).unwrap()
}

#[test]
fn awkward_values_survive_both_formats() {
    let folder = tempfile::tempdir().unwrap();
    let items = awkward_items();
    let env = [env("DATABASE_URL", "demo", "  invented\nvalue\u{1} "), env("A", "other", "")];
    let data = ExportData { items: &items, env: &env, exported_at: EXPORTED_AT };

    let paths = write(folder.path(), &PASSPHRASE.into(), &data).unwrap();

    let names: Vec<_> = paths.iter().map(|p| p.file_name().unwrap().to_str().unwrap()).collect();
    assert_eq!(
        names,
        ["secret-sparrow-20261223-140509.kdbx", "secret-sparrow-20261223-140509.json.age"]
    );
    for path in &paths {
        assert_eq!(fs::metadata(path).unwrap().permissions().mode() & 0o777, 0o600);
    }

    let database = open(&paths[0]);
    assert_eq!(database.num_entries(), 5);
    let root = database.root();
    let personal = root.group_by_path(&["Personal"]).unwrap();
    let login = personal.entries().next().unwrap();
    assert_eq!(login.get("Password"), Some("invented]]>&amp;"));
    assert_eq!(login.get("Notes"), Some("line\r\nnext\ttab\u{1}\u{0}"));
    assert_eq!(login.get("Password (2)"), Some(""));
    assert_eq!(login.get("Title (2)"), Some("   "));
    assert_eq!(login.get("Key (2)"), Some("{REF:P@I:invented}"));
    let otp = url::Url::parse(login.get("otp").unwrap()).unwrap();
    assert!(otp.query_pairs().any(|(k, v)| k == "secret" && v == "JBSWY3DPEHPK3PXP"));
    let stage = root.group_by_path(&["Env", "demo", "dev"]).unwrap();
    let value = stage.entries().next().unwrap();
    assert_eq!(value.get("Password"), Some("  invented\nvalue\u{1} "));

    let json = decrypted(&paths[1]);
    assert_eq!(json["version"], 1);
    assert_eq!(json["exported_at"], EXPORTED_AT);
    let first: PersonalItem = serde_json::from_value(json["items"][0]["item"].clone()).unwrap();
    assert_eq!(first, items[0].1);
    assert_eq!(json["env"][0]["rotated_at"], 2_000);
}

#[test]
fn three_hundred_items_are_all_there() {
    let folder = tempfile::tempdir().unwrap();
    let items: Vec<_> = (0..300_u16)
        .map(|n| {
            let password = format!("invented-{n}");
            let fields = vec![field("password", "Password", FieldKind::Password, &password)];
            item(n.to_le_bytes()[0], &format!("Site {n}"), fields)
        })
        .collect();
    let data = ExportData { items: &items, env: &[], exported_at: EXPORTED_AT };

    let paths = write(folder.path(), &PASSPHRASE.into(), &data).unwrap();

    let database = open(&paths[0]);
    assert_eq!(database.num_entries(), 300);
    for entry in database.iter_all_entries() {
        let number = entry.get("Title").unwrap().strip_prefix("Site ").unwrap();
        assert_eq!(entry.get("Password"), Some(format!("invented-{number}").as_str()));
    }
    let json = decrypted(&paths[1]);
    assert_eq!(json["items"].as_array().unwrap().len(), 300);
    for (n, (_, expected)) in items.iter().enumerate() {
        let read: PersonalItem = serde_json::from_value(json["items"][n]["item"].clone()).unwrap();
        assert_eq!(&read, expected);
    }
}

#[test]
fn a_file_that_differs_from_the_input_fails_the_check() {
    let passphrase = SecretText::from(PASSPHRASE);
    let items = awkward_items();
    let env = [env("KEY", "demo", "invented")];
    let data = ExportData { items: &items, env: &env, exported_at: EXPORTED_AT };
    let kdbx = kdbx::encode(&passphrase, &data).unwrap();
    let json = age_json::encode(&passphrase, &data).unwrap();

    let changes: [fn(&mut PersonalItem); 5] = [
        |item| item.fields[1].value = "invented other".into(),
        |item| item.fields.truncate(10),
        |item| item.history[0].value = "invented other".into(),
        |item| {
            item.tags.remove("plain");
        },
        |item| item.updated_at += 1_000,
    ];
    for change in changes {
        let mut other = items.clone();
        change(&mut other[0].1);
        let data = ExportData { items: &other, env: &env, exported_at: EXPORTED_AT };
        assert!(kdbx::verify(&kdbx, &passphrase, &data).is_err());
        assert!(age_json::verify(&json, &passphrase, &data).is_err());
    }
    let fewer = ExportData { items: &items, env: &[], exported_at: EXPORTED_AT };
    assert!(kdbx::verify(&kdbx, &passphrase, &fewer).is_err());
    assert!(age_json::verify(&json, &passphrase, &fewer).is_err());
    assert!(age_json::verify(&json, &"invented wrong one".into(), &data).is_err());
}

#[test]
fn nothing_is_overwritten_or_left_half_done() {
    let folder = tempfile::tempdir().unwrap();
    let data = ExportData { items: &[], env: &[], exported_at: EXPORTED_AT };
    let second = folder.path().join("secret-sparrow-20261223-140509.json.age");
    fs::write(&second, "keep me").unwrap();

    assert!(write(folder.path(), &PASSPHRASE.into(), &data).is_err());
    assert!(write(folder.path(), &"too short".into(), &data).is_err());

    assert_eq!(fs::read_to_string(&second).unwrap(), "keep me");
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
}

#[test]
fn dates_follow_the_calendar() {
    assert_eq!(civil_date(0), (1970, 1, 1));
    assert_eq!(civil_date(-1), (1969, 12, 31));
    assert_eq!(civil_date(951_782_400), (2000, 2, 29));
    assert_eq!(civil_date(4_107_542_399), (2100, 2, 28));
    assert_eq!(civil_date(4_107_542_400), (2100, 3, 1));
}
