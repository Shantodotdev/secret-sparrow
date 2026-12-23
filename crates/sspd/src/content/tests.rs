use super::{transfer::merge, *};
use ssp_core::{
    SecretText,
    crypto::KdfParams,
    format::Namespace,
    model::{CommandScope, FieldKind, ItemKind, PersonalItem, Rule, Stage, personal::PastValue},
    recovery::SecretKey,
    store::Store,
};
use std::fs;

/// Reads as any kind of secret, a one-time code secret included.
const BASE32: &str = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP";

struct Fixture {
    folder: tempfile::TempDir,
    open: OpenVault,
}

fn fixture() -> Fixture {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::open(folder.path().join("data")).unwrap();
    let secret_key = SecretKey::random().unwrap();
    let (open, _) = OpenVault::create(
        &store,
        &"invented master password".into(),
        &secret_key,
        KdfParams::MINIMUM,
    )
    .unwrap();

    Fixture { folder, open }
}

impl Fixture {
    fn run(&mut self, request: impl Into<Request>) -> Handled {
        handle(request.into(), &mut self.open, &[]).unwrap()
    }

    fn fail(&mut self, request: impl Into<Request>) -> ErrorCode {
        handle(request.into(), &mut self.open, &[]).unwrap_err().code
    }

    fn project(&mut self, id: &str, stages: &[&str]) {
        self.run(AddProject {
            id: id.into(),
            name: format!("Project {id}"),
            origin: None,
            stages: stages.iter().map(|stage| (*stage).into()).collect(),
        });
    }

    fn key(&mut self, project: &str, stage: &str, name: &str, value: &str) {
        self.run(save_key(project, stage, name, Some(value)));
    }

    fn keys(&mut self, project: &str) -> Vec<MaskedKey> {
        match self.run(GetProject { id: project.into() }).response {
            Response::Project(detail) => detail.keys,
            other => panic_on(other),
        }
    }

    fn value(&mut self, id: Id) -> String {
        match self.run(RevealKey { id }).response {
            Response::RevealKey(revealed) => revealed.value.expose().into(),
            other => panic_on(other),
        }
    }

    fn save(&mut self, id: Option<Id>, kind: ItemKind, title: &str, fields: Vec<FieldInput>) -> Id {
        match self.run(item(id, kind, title, fields)).response {
            Response::SaveItem(saved) => saved.id,
            other => panic_on(other),
        }
    }

    fn detail(&mut self, id: Id) -> ItemDetail {
        match self.run(GetItem { id }).response {
            Response::Item(detail) => detail,
            other => panic_on(other),
        }
    }

    fn items(&mut self) -> Vec<ItemSummary> {
        match self.run(ListItems {}).response {
            Response::Items(items) => items,
            other => panic_on(other),
        }
    }

    fn stored(&self, id: Id) -> PersonalItem {
        self.open.vault().personal_item(self.open.personal().unwrap(), id).unwrap()
    }

    fn file(&self, name: &str, content: &str) -> String {
        let path = self.folder.path().join(name);
        fs::write(&path, content).unwrap();

        path.display().to_string()
    }
}

#[track_caller]
fn panic_on<T>(response: Response) -> T {
    unreachable!("unexpected response {response:?}")
}

fn export_to(folder: String) -> Export {
    Export {
        folder,
        passphrase: "invented passphrase".into(),
        proof: ssp_proto::types::Proof::Pin("0000".into()),
    }
}

fn save_key(project: &str, stage: &str, name: &str, value: Option<&str>) -> SaveKey {
    SaveKey {
        project: project.into(),
        stage: stage.into(),
        name: name.into(),
        value: value.map(SecretText::from),
        note: String::new(),
        create: false,
    }
}

fn input(id: &str, kind: FieldKind, value: Option<&str>) -> FieldInput {
    FieldInput { id: id.into(), label: id.into(), kind, value: value.map(SecretText::from) }
}

fn item(id: Option<Id>, kind: ItemKind, title: &str, fields: Vec<FieldInput>) -> SaveItem {
    SaveItem { id, kind, title: title.into(), fields, tags: BTreeSet::new(), favorite: false }
}

fn login(password: &str) -> Vec<FieldInput> {
    vec![
        input("username", FieldKind::Text, Some("demo@example.com")),
        input("password", FieldKind::Password, Some(password)),
    ]
}

fn named(name: &str, value: &str) -> NamedValue {
    NamedValue { name: name.into(), value: value.into() }
}

fn rule(open: &mut OpenVault, project: &str, stage: &str) {
    let record = EnvRecord::Rule(Rule {
        project: project.into(),
        stage: stage.into(),
        command: CommandScope::of(&["/usr/bin/bun".into(), "dev".into()]),
        root: "/home/demo/app".into(),
        keys: BTreeSet::new(),
        unmasked: false,
        created_at: 0,
    });
    open.change(|draft| {
        draft.vault.put_env(draft.env, Id::random()?, &record)?;
        Ok::<_, ssp_core::Error>(())
    })
    .unwrap();
}

#[test]
fn ids_and_origins_belong_to_one_project() {
    let mut vault = fixture();
    let add = |id: &str, origin: &str| AddProject {
        id: id.into(),
        name: "Demo".into(),
        origin: Some(origin.into()),
        stages: vec!["dev".into()],
    };
    vault.run(add("demo", "git@example.com:demo/app"));

    assert_eq!(vault.fail(add("demo", "other")), ErrorCode::Conflict);
    assert_eq!(vault.fail(add("copy", "git@example.com:demo/app")), ErrorCode::Conflict);
    assert_eq!(vault.fail(add("Bad Id", "")), ErrorCode::Invalid);
    let found = find_project(&vault.open, &ProjectRef::Origin("git@example.com:demo/app".into()));
    assert_eq!(found.unwrap().unwrap().1.id, "demo");
    assert!(find_project(&vault.open, &ProjectRef::Origin(String::new())).unwrap().is_none());
}

#[test]
fn a_key_keeps_its_value_and_rotation_date_until_the_value_changes() {
    let mut vault = fixture();
    vault.project("demo", &["dev"]);
    let added = vault.run(save_key("demo", "dev", "TOKEN", Some("invented-value-one")));
    assert_eq!(added.activity.unwrap().event, ActivityEvent::KeyAdded);
    let first = vault.keys("demo").remove(0);

    let note_only =
        vault.run(SaveKey { note: "a note".into(), ..save_key("demo", "dev", "TOKEN", None) });
    assert!(note_only.activity.is_none());
    let same = vault.run(SaveKey {
        note: "a note".into(),
        ..save_key("demo", "dev", "TOKEN", Some("invented-value-one"))
    });
    assert!(same.activity.is_none());
    assert_eq!(vault.keys("demo")[0].rotated_at, first.rotated_at);
    assert_eq!(vault.value(first.id), "invented-value-one");

    std::thread::sleep(std::time::Duration::from_millis(3));
    let rotated = vault.run(save_key("demo", "dev", "TOKEN", Some("invented-value-two")));
    assert_eq!(rotated.activity.unwrap().event, ActivityEvent::KeyRotated);
    let key = vault.keys("demo").remove(0);
    assert!(key.rotated_at > first.rotated_at);
    assert_eq!(key.created_at, first.created_at);
    assert_eq!(vault.value(key.id), "invented-value-two");

    let create = SaveKey { create: true, ..save_key("demo", "dev", "TOKEN", Some("x")) };
    assert_eq!(vault.fail(create), ErrorCode::Conflict);
    assert_eq!(vault.fail(save_key("demo", "dev", "OTHER", None)), ErrorCode::NotFound);
    assert_eq!(vault.fail(save_key("none", "dev", "A", Some("x"))), ErrorCode::NotFound);
    assert_eq!(vault.fail(save_key("demo", "qa", "A", Some("x"))), ErrorCode::NotFound);
    assert_eq!(vault.fail(save_key("demo", "dev", "LD_PRELOAD", Some("x"))), ErrorCode::Invalid);
    assert_eq!(vault.keys("demo").len(), 1);
}

#[test]
fn keys_are_masked_and_sorted_by_stage_then_name() {
    let mut vault = fixture();
    vault.project("demo", &["dev", "prod"]);
    vault.key("demo", "prod", "A", "short");
    vault.key("demo", "dev", "Z", "sk_test_invented_åäö");
    vault.key("demo", "dev", "B", "invented-long-value");

    let keys = vault.keys("demo");
    let order: Vec<_> = keys.iter().map(|key| (key.stage.as_str(), key.name.as_str())).collect();
    assert_eq!(order, [("dev", "B"), ("dev", "Z"), ("prod", "A")]);
    assert_eq!(keys[1].prefix.as_deref(), Some("sk_test_"));
    assert_eq!(keys[1].length, 20);
    assert!(keys[0].fingerprint.is_some());
    assert_eq!(keys[2].fingerprint, None);

    let only = list_keys(&vault.open, ListKeys { project: None, stage: Some("prod".into()) });
    assert_eq!(only.unwrap()[0].keys.len(), 1);
    let project = Some(ProjectRef::Id("demo".into()));
    let wrong = list_keys(&vault.open, ListKeys { project, stage: Some("qa".into()) });
    assert_eq!(wrong.unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn production_stays_protected_and_other_stages_may_be_lowered() {
    let mut vault = fixture();
    vault.project("demo", &["staging"]);
    let stage = |name: &str, protected| Stage { name: name.into(), protected };
    let update =
        |stages| UpdateProject { id: "demo".into(), name: "Demo".into(), origin: None, stages };

    vault.run(update(vec![stage("staging", true), stage("prod", false), stage("live", false)]));
    vault.run(update(vec![
        stage("staging", false),
        stage("prod", false),
        stage("production", false),
        stage("live", false),
    ]));

    let (_, project) = find_project(&vault.open, &ProjectRef::Id("demo".into())).unwrap().unwrap();
    let protected: Vec<_> = project.stages.iter().map(|stage| stage.protected).collect();
    assert_eq!(protected, [false, true, true, true]);
}

#[test]
fn dropping_a_stage_or_project_removes_its_keys_and_rules_in_one_write() {
    let mut vault = fixture();
    vault.project("demo", &["dev", "qa", "uat"]);
    vault.project("other", &["dev"]);
    for stage in ["dev", "qa", "uat"] {
        vault.key("demo", stage, "A", "invented-value");
        rule(&mut vault.open, "demo", stage);
    }
    vault.key("other", "dev", "A", "invented-value");
    rule(&mut vault.open, "other", "dev");

    let counter = vault.open.vault().counter();
    vault.run(UpdateProject {
        id: "demo".into(),
        name: "Demo".into(),
        origin: None,
        stages: vec![Stage::new("uat"), Stage { name: "dev".into(), protected: true }],
    });
    assert_eq!(vault.open.vault().counter(), counter + 1);
    let data = EnvData::of(&vault.open).unwrap();
    assert_eq!(data.secrets.len(), 3);
    // The rule of the stage that became protected is gone as well.
    let mut rules: Vec<_> =
        data.rules.iter().map(|(_, rule)| (rule.project.as_str(), rule.stage.as_str())).collect();
    rules.sort_unstable();
    assert_eq!(rules, [("demo", "uat"), ("other", "dev")]);
    assert_eq!(data.project("demo").unwrap().1.stages[0].name, "uat");

    let counter = vault.open.vault().counter();
    let handled = vault.run(DeleteProject { id: "demo".into() });
    assert_eq!(handled.activity.unwrap().keys, BTreeSet::from(["A".to_owned()]));
    assert_eq!(vault.open.vault().counter(), counter + 1);
    // What is left is the other project, its key and its rule.
    assert_eq!(vault.open.vault().count(Namespace::Env), 3);
}

#[test]
fn a_kept_secret_cannot_be_turned_into_a_visible_field() {
    let mut vault = fixture();
    let id = vault.save(None, ItemKind::Login, "Site", login("invented-password"));

    for secret in [FieldKind::Password, FieldKind::Number, FieldKind::Totp, FieldKind::Note] {
        vault.save(
            Some(id),
            ItemKind::Login,
            "Site",
            vec![input("password", secret, Some(BASE32))],
        );
        for visible in
            [FieldKind::Text, FieldKind::Url, FieldKind::Email, FieldKind::Phone, FieldKind::Date]
        {
            let trick =
                item(Some(id), ItemKind::Login, "Site", vec![input("password", visible, None)]);
            assert_eq!(vault.fail(trick), ErrorCode::Invalid, "{secret:?} to {visible:?}");
        }
    }
    assert_eq!(vault.stored(id).fields[0].kind, FieldKind::Note);

    // With a value from the caller, the kind may change.
    let changed = vec![input("password", FieldKind::Text, Some("visible now"))];
    vault.save(Some(id), ItemKind::Login, "Site", changed);
    assert_eq!(vault.detail(id).fields[0].value.as_deref(), Some("visible now"));
}

#[test]
fn edits_keep_values_history_and_the_creation_date() {
    let mut vault = fixture();
    let id = vault.save(None, ItemKind::Login, "Site", login("invented-old-password"));
    let created = vault.stored(id).created_at;

    let keep = vec![input("password", FieldKind::Password, None)];
    vault.save(Some(id), ItemKind::Login, "Renamed", keep);
    assert_eq!(vault.stored(id).fields[0].value.expose(), "invented-old-password");
    assert!(vault.detail(id).history.is_empty());

    vault.save(Some(id), ItemKind::Login, "Renamed", login("invented-new-password"));
    assert_eq!(vault.stored(id).created_at, created);
    let detail = vault.detail(id);
    assert_eq!(detail.history.len(), 1);
    assert_eq!(detail.fields[1].value, None);
    assert!(!detail.fields[1].empty);

    let past = vault.run(RevealPast { id, index: 0 });
    assert!(
        matches!(past.response, Response::RevealPast(r) if r.value.expose() == "invented-old-password")
    );
    assert_eq!(past.activity.unwrap().detail.as_deref(), Some("Renamed: password"));
    assert_eq!(vault.fail(RevealPast { id, index: 1 }), ErrorCode::NotFound);

    let missing = item(Some(Id::random().unwrap()), ItemKind::Login, "x", Vec::new());
    assert_eq!(vault.fail(missing), ErrorCode::NotFound);
    let empty = vec![input("password", FieldKind::Password, None)];
    vault.save(None, ItemKind::Login, "New", empty);
}

#[test]
fn one_time_code_secrets_are_checked() {
    let mut vault = fixture();
    let fields = |value: &str| vec![input("totp", FieldKind::Totp, Some(value))];

    let bad = item(None, ItemKind::Login, "Site", fields("invented not base32!"));
    let error = handle(bad.into(), &mut vault.open, &[]).unwrap_err();
    assert_eq!(error.code, ErrorCode::Invalid);
    assert!(!error.message.contains("base32!"));

    let id = vault.save(None, ItemKind::Login, "Site", fields(BASE32));
    assert!(vault.items()[0].has_one_time_code);
    vault.run(GetOneTimeCode { id, field: "totp".into() });
    assert_eq!(vault.fail(GetOneTimeCode { id, field: "other".into() }), ErrorCode::NotFound);
}

#[test]
fn subtitles_and_hosts_show_no_secret() {
    let mut vault = fixture();
    let card = |number: &str| vec![input("number", FieldKind::Number, Some(number))];
    vault.save(None, ItemKind::Card, "a long", card("4000 0000 0000 0002"));
    vault.save(None, ItemKind::Card, "b short", card("12345678901"));
    vault.save(
        None,
        ItemKind::Note,
        "c note",
        vec![input("notes", FieldKind::Note, Some("hidden"))],
    );
    vault.save(
        None,
        ItemKind::Identity,
        "d identity",
        vec![
            input("email", FieldKind::Email, Some("")),
            input("phone", FieldKind::Phone, Some("+1 555 0100")),
        ],
    );
    vault.save(
        None,
        ItemKind::Login,
        "e login",
        vec![
            input("username", FieldKind::Password, Some("invented-not-for-lists")),
            input("url", FieldKind::Url, Some("WWW.Example.com/login")),
            input("url2", FieldKind::Url, Some("https://user:pw@example.com:8443/")),
            input("url3", FieldKind::Url, Some("localhost:3000")),
        ],
    );

    let items = vault.items();
    let subtitles: Vec<_> = items.iter().map(|item| item.subtitle.as_str()).collect();
    assert_eq!(subtitles, ["•••• 0002", "", "", "+1 555 0100", ""]);
    assert_eq!(items[4].hosts, ["example.com", "localhost"]);
}

#[test]
fn the_report_finds_weak_and_shared_passwords() {
    let mut vault = fixture();
    let strong = "invented-Vf9#qLm2!xTz7&Rk4";
    let a = vault.save(None, ItemKind::Login, "b site", login(strong));
    let b = vault.save(None, ItemKind::Login, "a site", login(strong));
    let weak = vault.save(None, ItemKind::Login, "weak", login("abc123"));
    let mut twice = login("qwerty");
    twice.push(input("second", FieldKind::Password, Some("qwerty")));
    let alone = vault.save(None, ItemKind::Login, "twice in one", twice);
    vault.save(None, ItemKind::Login, "empty", login(""));

    let Response::Report(report) = vault.run(GetReport {}).response else { unreachable!() };
    assert_eq!(report.checked, 5);
    let ids: Vec<_> = report.weak.iter().map(|weak| weak.item.id).collect();
    assert_eq!(ids, [alone, weak]);
    let groups: Vec<Vec<Id>> =
        report.reused.iter().map(|group| group.iter().map(|item| item.id).collect()).collect();
    assert_eq!(groups, [vec![b, a]]);

    let counts = counts(&vault.open).unwrap();
    assert_eq!((counts.items, counts.weak, counts.reused), (5, Some(2), Some(2)));

    // The numbers follow the next change.
    vault.save(Some(weak), ItemKind::Login, "weak", login(strong));
    let counts = super::counts(&vault.open).unwrap();
    assert_eq!((counts.weak, counts.reused), (Some(1), Some(3)));
}

#[test]
fn a_locked_personal_half_answers_every_personal_request_the_same_way() {
    let mut vault = fixture();
    let id = vault.save(None, ItemKind::Login, "Site", login("invented-password"));
    vault.project("demo", &["dev"]);
    vault.open.lock_personal();

    let file = "/nonexistent".to_owned();
    let requests: Vec<Request> = vec![
        ListItems {}.into(),
        GetItem { id }.into(),
        item(None, ItemKind::Login, "", Vec::new()).into(),
        item(Some(id), ItemKind::Login, "x", Vec::new()).into(),
        DeleteItem { id }.into(),
        SetFavorite { id, favorite: true }.into(),
        RevealField { id, field: "password".into() }.into(),
        RevealPast { id, index: 0 }.into(),
        GetOneTimeCode { id, field: "totp".into() }.into(),
        GetReport {}.into(),
        PreviewItemImport { path: file.clone() }.into(),
        ImportItems { path: file.clone(), shred: true }.into(),
    ];
    for request in requests {
        let name = request.name();
        let error = handle(request, &mut vault.open, &[]).unwrap_err();
        assert_eq!(error.code, ErrorCode::PersonalLocked, "{name}");
    }
    let export = collect_export(&vault.open, export_to(file)).err().map(|error| error.code);
    assert_eq!(export, Some(ErrorCode::PersonalLocked));

    let counts = counts(&vault.open).unwrap();
    assert_eq!((counts.projects, counts.items, counts.weak, counts.reused), (1, 1, None, None));
    assert_eq!(vault.fail(Lock {}), ErrorCode::BadRequest);
}

#[test]
fn answers_that_reveal_nothing_hold_no_secret() {
    const MARK: &str = "ZZMARK";
    let mut vault = fixture();
    vault.project("demo", &["dev", "qa"]);
    vault.key("demo", "dev", "API_KEY", "sk_test_ZZMARK-env-value");
    let totp = "ZZMARKJBSWY3DPEHPK3PXPJBSWY3DPEH";
    let fields = || {
        vec![
            input("username", FieldKind::Text, Some("demo@example.com")),
            input("password", FieldKind::Password, Some("ZZMARK-pw")),
            input("number", FieldKind::Number, Some("ZZMARK 4000 0000 0000 0002")),
            input("totp", FieldKind::Totp, Some(totp)),
            input("notes", FieldKind::Note, Some("ZZMARK-note")),
            input("url", FieldKind::Url, Some("example.com")),
        ]
    };
    let id = vault.save(None, ItemKind::Login, "Site", fields());
    vault.save(None, ItemKind::Card, "Card", fields());
    let mut changed = fields();
    changed[1] = input("password", FieldKind::Password, Some("ZZMARK-pw-new"));
    vault.save(Some(id), ItemKind::Login, "Site", changed);
    let env_file = vault.file("env", "API_KEY=ZZMARK-other\nNEW=ZZMARK-new\nZZMARK line\n");
    let csv = vault.file("items.csv", "Title,Username,Password,Url\nNew,demo,ZZMARK-csv,a.com\n");
    let out = vault.folder.path().display().to_string();
    let key = vault.keys("demo")[0].id;
    let source = || EnvSource::File(env_file.clone());

    let requests: Vec<Request> = vec![
        ListProjects {}.into(),
        GetProject { id: "demo".into() }.into(),
        AddProject {
            id: "two".into(),
            name: "Two".into(),
            origin: None,
            stages: vec!["dev".into()],
        }
        .into(),
        UpdateProject {
            id: "two".into(),
            name: "Two".into(),
            origin: None,
            stages: vec![Stage::new("dev")],
        }
        .into(),
        DeleteProject { id: "two".into() }.into(),
        SaveKey { note: "n".into(), ..save_key("demo", "dev", "API_KEY", None) }.into(),
        PreviewEnvImport { project: "demo".into(), stage: "dev".into(), source: source() }.into(),
        ImportEnv {
            project: "demo".into(),
            stage: "qa".into(),
            source: source(),
            keys: BTreeSet::from(["NEW".into()]),
        }
        .into(),
        ListItems {}.into(),
        GetItem { id }.into(),
        item(Some(id), ItemKind::Login, "Site", vec![input("password", FieldKind::Password, None)])
            .into(),
        SetFavorite { id, favorite: true }.into(),
        GetReport {}.into(),
        PreviewItemImport { path: csv.clone() }.into(),
        ImportItems { path: csv, shred: false }.into(),
        DeleteKey { id: key }.into(),
        DeleteItem { id }.into(),
    ];
    for request in requests {
        let name = request.name();
        let handled = handle(request, &mut vault.open, &[]).unwrap();
        let sent = serde_json::to_string(&handled.response).unwrap();
        assert!(!sent.contains(MARK), "{name}: {sent}");
        assert!(!format!("{handled:?}").contains(MARK), "{name}");
    }

    let exported = write_export(&collect_export(&vault.open, export_to(out)).unwrap()).unwrap();
    assert!(!serde_json::to_string(&exported).unwrap().contains(MARK));
    let listed = list_keys(&vault.open, ListKeys { project: None, stage: None }).unwrap();
    assert!(!serde_json::to_string(&listed).unwrap().contains(MARK));
}

#[test]
fn an_env_file_is_previewed_and_only_chosen_keys_are_stored() {
    let mut vault = fixture();
    vault.project("demo", &["dev"]);
    vault.key("demo", "dev", "SAME", "invented-same-value");
    vault.key("demo", "dev", "OLD", "invented-old-value");
    let path = vault.file(
        "env",
        "SAME=invented-same-value\nOLD=invented-new-value\nPATH=/tmp\nADD=first\nADD=last\n",
    );
    let preview = |source| PreviewEnvImport { project: "demo".into(), stage: "dev".into(), source };

    let Response::PreviewEnvImport(found) =
        vault.run(preview(EnvSource::File(path.clone()))).response
    else {
        unreachable!()
    };
    let seen: Vec<_> = found
        .keys
        .iter()
        .map(|key| (key.name.as_str(), key.change, key.problem.is_some()))
        .collect();
    assert_eq!(
        seen,
        [
            ("SAME", EnvChange::Unchanged, false),
            ("OLD", EnvChange::Changed, false),
            ("PATH", EnvChange::Added, true),
            ("ADD", EnvChange::Added, false),
        ]
    );
    assert_ne!(found.keys[1].fingerprint, found.keys[1].current_fingerprint);

    let relative = preview(EnvSource::File("env".into()));
    assert_eq!(vault.fail(relative), ErrorCode::Invalid);
    let huge = preview(EnvSource::Text("#".repeat((1 << 20) + 1).into()));
    assert_eq!(vault.fail(huge), ErrorCode::Invalid);

    let import = |keys: &[&str]| ImportEnv {
        project: "demo".into(),
        stage: "dev".into(),
        source: EnvSource::File(path.clone()),
        keys: keys.iter().map(|key| (*key).into()).collect(),
    };
    assert_eq!(vault.fail(import(&["ADD", "PATH"])), ErrorCode::Invalid);
    assert_eq!(vault.fail(import(&["ADD", "GONE"])), ErrorCode::Invalid);
    assert_eq!(vault.keys("demo").len(), 2);

    let handled = vault.run(import(&["ADD", "SAME"]));
    let Response::ImportEnv(result) = handled.response else { unreachable!() };
    assert_eq!((result.added, result.changed, result.unchanged), (1, 0, 1));
    assert_eq!(handled.activity.unwrap().keys, BTreeSet::from(["ADD".to_owned()]));
    let add = vault.keys("demo").remove(0);
    assert_eq!(vault.value(add.id), "last");
}

#[test]
fn offered_values_create_what_is_missing_or_store_nothing() {
    let mut vault = fixture();
    let values = [named("A", "invented-a"), named("B", "invented-b")];
    let approval = compare_values(&vault.open, "demo", "prod", &values).unwrap();
    assert!(approval.new_project);
    assert_eq!(approval.added.len(), 2);

    let bad = [named("A", "invented-a"), named("LD_PRELOAD", "x")];
    assert!(compare_values(&vault.open, "demo", "prod", &bad).is_err());
    let refused = store_values(&mut vault.open, "demo", "Demo", None, "prod", &bad);
    assert_eq!(refused.unwrap_err().code, ErrorCode::Invalid);
    assert_eq!(vault.open.vault().count(Namespace::Env), 0);

    let origin = Some("git@example.com:demo/app");
    store_values(&mut vault.open, "demo", "Demo", origin, "prod", &values).unwrap();
    let more = [named("A", "invented-a2"), named("B", "invented-b")];
    let result = store_values(&mut vault.open, "demo", "Ignored", None, "dev", &more[..1]).unwrap();
    assert_eq!(result.added, 1);
    let result = store_values(&mut vault.open, "demo", "Demo", None, "prod", &more).unwrap();
    assert_eq!((result.added, result.changed, result.unchanged), (0, 1, 1));
    store_values(&mut vault.open, "fork", "Fork", origin, "dev", &values).unwrap();

    let found =
        |id: &str| find_project(&vault.open, &ProjectRef::Id(id.into())).unwrap().unwrap().1;
    let project = found("demo");
    assert_eq!(project.name, "Demo");
    let stages: Vec<_> = project.stages.iter().map(|s| (s.name.as_str(), s.protected)).collect();
    assert_eq!(stages, [("prod", true), ("dev", false)]);
    assert_eq!(found("fork").origin, None);

    let values = stage_values(&vault.open, "demo", "prod").unwrap();
    let names: Vec<_> = values.iter().map(|(_, secret)| secret.name.as_str()).collect();
    assert_eq!(names, ["A", "B"]);
    assert!(stage_values(&vault.open, "demo", "qa").is_err());
}

#[test]
fn an_item_import_skips_duplicates_and_shreds_after_writing() {
    let mut vault = fixture();
    let mut fields = login("invented-password");
    fields.push(input("url", FieldKind::Url, Some("a.example.com")));
    fields.push(input("notes", FieldKind::Note, Some("")));
    vault.save(None, ItemKind::Login, "Known", fields);
    let path = vault.file(
        "items.csv",
        "Title,Username,Password,Url\n\
         Known,demo@example.com,invented-password,a.example.com\n\
         Known,demo@example.com,invented-other,a.example.com\n\
         New,demo,invented-new,b.example.com\n\
         New,demo,invented-new,b.example.com\n",
    );

    let Response::PreviewItemImport(preview) =
        vault.run(PreviewItemImport { path: path.clone() }).response
    else {
        unreachable!()
    };
    assert_eq!((preview.logins, preview.duplicates), (4, 2));

    let Response::ImportItems(result) =
        vault.run(ImportItems { path: path.clone(), shred: true }).response
    else {
        unreachable!()
    };
    assert_eq!((result.added, result.duplicates, result.shredded), (2, 2, true));
    assert!(!std::path::Path::new(&path).exists());
    assert_eq!(vault.items().len(), 3);
}

#[test]
fn a_duplicate_hands_over_its_tags_star_and_old_passwords() {
    let mut vault = fixture();
    let id = vault.save(None, ItemKind::Login, "Known", login("invented-password"));
    let mut twin = vault.stored(id);
    assert!(!merge(&mut twin.clone(), &twin));

    twin.tags.insert("work".into());
    twin.favorite = true;
    twin.history.push(PastValue {
        field: "password".into(),
        value: "invented-older".into(),
        replaced_at: 5,
    });
    let mut item = vault.stored(id);
    assert!(merge(&mut item, &twin));
    assert!(item.favorite && item.tags.contains("work"));
    assert_eq!(item.history.len(), 1);
    assert!(!merge(&mut item, &twin));
}

/// Comparing every pair would take minutes here, and nothing could lock the vault meanwhile.
#[test]
fn many_items_with_one_title_do_not_hold_up_the_agent() {
    let mut vault = fixture();
    let rows: String = (0..20_000).map(|number| format!("Same,demo,invented-{number}\n")).collect();
    let path = vault.file("many.csv", &format!("Title,Username,Password\n{rows}"));

    let start = std::time::Instant::now();
    let Response::PreviewItemImport(preview) = vault.run(PreviewItemImport { path }).response
    else {
        unreachable!()
    };
    assert_eq!((preview.logins, preview.duplicates), (20_000, 0));
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}

/// `cargo test --release -p sspd -- --ignored --nocapture speed`
#[test]
#[ignore = "a measurement, not a check"]
fn speed_with_five_thousand_items() {
    use ssp_core::model::Field;
    use std::time::Instant;

    let mut vault = fixture();
    let field = |id: &str, kind, value: String| Field {
        id: id.into(),
        label: id.into(),
        kind,
        value: value.into(),
    };
    vault
        .open
        .change(|draft| {
            let keys = draft.personal()?;
            for number in 0..5_000u32 {
                let password =
                    format!("invented-{:x}-Pw!{number}", number.wrapping_mul(2_654_435_761));
                let item = PersonalItem {
                    kind: ItemKind::Login,
                    title: format!("Site {number}"),
                    fields: vec![
                        field("username", FieldKind::Text, format!("user{number}@example.com")),
                        field("password", FieldKind::Password, password),
                        field(
                            "url",
                            FieldKind::Url,
                            format!("https://www.site{number}.example.com/in"),
                        ),
                    ],
                    tags: BTreeSet::new(),
                    favorite: false,
                    history: Vec::new(),
                    created_at: 0,
                    updated_at: 0,
                };
                draft.vault.put_personal(keys, Id::random()?, &item)?;
            }
            Ok::<_, ProtoError>(())
        })
        .unwrap();

    for _ in 0..3 {
        let start = Instant::now();
        assert_eq!(vault.items().len(), 5_000);
        println!("Items: {:?}", start.elapsed());
        let start = Instant::now();
        vault.run(GetReport {});
        println!("Report: {:?}", start.elapsed());
    }
}
