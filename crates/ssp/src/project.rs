//! Which project a folder belongs to: `.ssp.toml`, or else the URL of the `origin` remote.
//!
//! The file and git's answer are untrusted. The file holds names only, never a value, and no error
//! quotes anything that could be one.

use crate::{
    agent::absolute_path_list,
    output::{Failure, clip, escape},
};
use ssp_core::model::env::{check_key_name, check_project_id, check_stage, is_production};
use ssp_proto::types::ProjectRef;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    io::{Read, Write},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use toml_edit::{Array, DocumentMut, Item, Table, TableLike, Value};

/// The project file's name.
pub const FILE_NAME: &str = ".ssp.toml";

const MAX_FILE_LEN: u64 = 256 * 1024;
const MAX_STAGES: usize = 20;
const MAX_KEYS: usize = 2_000;

/// What `.ssp.toml` says.
#[derive(Debug, Default)]
pub struct ProjectFile {
    pub path: PathBuf,
    pub project: String,
    pub default_stage: Option<String>,
    /// Key names by stage.
    pub stages: BTreeMap<String, BTreeSet<String>>,
}

/// Where a folder stands: its repository and its project file.
pub struct Place {
    pub folder: PathBuf,
    /// The nearest folder with `.git`, which is a worktree's own folder.
    pub root: Option<PathBuf>,
    pub file: Option<ProjectFile>,
}

/// Looks for `.ssp.toml` from `start` upwards, never above the repository or `$HOME`.
///
/// Fails when the file exists but cannot be trusted or understood.
pub fn locate(start: &Path) -> Result<Place, Failure> {
    let folder = fs::canonicalize(start)
        .map_err(|_| Failure::new(format!("{} cannot be read", shown(start))))?;
    let home = env::var_os("HOME").and_then(|home| fs::canonicalize(home).ok());

    let mut place = Place { folder: folder.clone(), root: None, file: None };
    for dir in folder.ancestors() {
        let path = dir.join(FILE_NAME);
        if place.file.is_none() && fs::symlink_metadata(&path).is_ok() {
            place.file = Some(load(&path)?);
        }
        if fs::symlink_metadata(dir.join(".git")).is_ok() {
            place.root = Some(dir.to_owned());
            break;
        }
        if home.as_deref() == Some(dir) {
            break;
        }
    }

    Ok(place)
}

impl Place {
    /// How the agent is told which project is meant.
    pub fn reference(&self) -> Result<ProjectRef, Failure> {
        if let Some(file) = &self.file {
            return Ok(ProjectRef::Id(file.project.clone()));
        }

        self.origin().map(ProjectRef::Origin).ok_or_else(|| {
            Failure::new(
                "this folder has no .ssp.toml and no origin remote. Run `ssp init` to add the file.",
            )
        })
    }

    /// The normalized URL of the `origin` remote.
    pub fn origin(&self) -> Option<String> {
        let answer = git(&self.folder, &["config", "--local", "--get", "remote.origin.url"])?;
        normalize_origin(answer.strip_suffix('\n').unwrap_or(&answer))
    }

    /// The stage asked for, else the file's default, else `dev`.
    pub fn stage(&self, asked: Option<&str>) -> Result<String, Failure> {
        let default = self.file.as_ref().and_then(|file| file.default_stage.as_deref());
        let stage = asked.or(default).unwrap_or("dev");
        check_stage(stage)?;

        Ok(stage.to_owned())
    }
}

/// A path as it may be printed.
pub fn shown(path: &Path) -> String {
    escape(&path.to_string_lossy())
}

/// The answer of a git command run in `dir`, without prompts, hooks or the user's global setup.
pub fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let mut child = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env_clear()
        .env("PATH", absolute_path_list())
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    let mut answer = String::new();
    let read = child.stdout.take()?.take(64 * 1024).read_to_string(&mut answer);
    let succeeded = child.wait().is_ok_and(|status| status.success());

    (read.is_ok() && succeeded).then_some(answer)
}

/// `host/owner/repo` for a remote URL, or nothing for local paths and anything doubtful.
///
/// User names and passwords in the URL are dropped, so they are never sent or shown.
pub fn normalize_origin(url: &str) -> Option<String> {
    let url = url.trim();
    if url.len() > 2_000 || url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }

    let (authority, path) = if let Some((scheme, rest)) = url.split_once("://") {
        if !["ssh", "git", "http", "https", "ssh+git", "git+ssh"].contains(&scheme) {
            return None;
        }
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (authority, path) = rest.split_at(end);
        (authority, path.split(['?', '#']).next()?)
    } else {
        // The short form of ssh: `user@host:path`. A slash before the colon means a local path.
        let (authority, path) = url.split_once(':')?;
        if authority.contains('/') {
            return None;
        }
        (authority, path)
    };
    // A password with an unescaped slash would end up in the path. Refuse instead of guessing.
    if path.contains('@') {
        return None;
    }

    let host_port = authority.rsplit('@').next()?;
    let host = match host_port.rsplit_once(':') {
        Some((host, port)) if !port.ends_with(']') => {
            if !port.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            if matches!(port, "" | "22" | "443") { host } else { host_port }
        }
        _ => host_port,
    };
    let host_ok = |c: char| c.is_ascii_alphanumeric() || ".-_:[]".contains(c);
    if host.len() < 2 || !host.chars().all(host_ok) {
        return None;
    }

    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path).trim_end_matches('/');
    let origin = format!("{}/{path}", host.to_ascii_lowercase());

    (!path.is_empty() && origin.len() <= 500).then_some(origin)
}

/// A project id made from a repository or folder name, or nothing when nothing usable is left.
pub fn slug(text: &str) -> Option<String> {
    let cleaned: String = text
        .chars()
        .map(|c| c.to_ascii_lowercase())
        .map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '-' })
        .take(64)
        .collect();
    let id = cleaned.trim_matches(['-', '_', '.']).to_owned();

    check_project_id(&id).is_ok().then_some(id)
}

/// Reads and checks a project file.
pub fn load(path: &Path) -> Result<ProjectFile, Failure> {
    let text = read(path)?;
    parse(&text, path).map_err(|why| Failure::new(format!("{}: {why}", shown(path))))
}

fn read(path: &Path) -> Result<String, Failure> {
    let file = ssp_core::files::open_regular(path)
        .map_err(|_| Failure::new(format!("{} is not a plain readable file", shown(path))))?;
    let owner = file.metadata().map(|info| info.uid()).ok();
    if !owner.is_some_and(|uid| uid == ssp_core::files::own_uid() || uid == 0) {
        return Err(Failure::new(format!("{} belongs to another user", shown(path))));
    }

    let mut data = Vec::new();
    file.take(MAX_FILE_LEN + 1)
        .read_to_end(&mut data)
        .map_err(|_| Failure::new(format!("{} could not be read", shown(path))))?;
    if data.len() as u64 > MAX_FILE_LEN {
        return Err(Failure::new(format!("{} is larger than 256 KiB", shown(path))));
    }

    String::from_utf8(data).map_err(|_| Failure::new(format!("{} is not text", shown(path))))
}

const NO_VALUES: &str = "Values never belong in this file: it lists key names only. Remove the \
    line and store the value with `ssp import`.";

fn parse(text: &str, path: &Path) -> Result<ProjectFile, String> {
    // The parser's own message quotes the line, which may hold a value, so only the number is used.
    let table: toml::Table = toml::from_str(text).map_err(|error| {
        let start = error.span().map_or(0, |span| span.start);
        let line = text.bytes().take(start).filter(|&byte| byte == b'\n').count() + 1;
        format!("line {line} is not valid TOML")
    })?;

    let mut file = ProjectFile { path: path.to_owned(), ..ProjectFile::default() };
    for (name, value) in &table {
        match name.as_str() {
            "project" => {
                let id = value.as_str().filter(|id| check_project_id(id).is_ok());
                id.ok_or("`project` is not a valid project id")?.clone_into(&mut file.project);
            }
            "default_stage" => {
                let stage = value.as_str().filter(|stage| check_stage(stage).is_ok());
                let stage = stage.ok_or("`default_stage` is not a valid stage name")?;
                file.default_stage = Some(stage.to_owned());
            }
            "stages" => {
                file.stages = parse_stages(value)?;
            }
            _ => return Err(format!("`{}` is not a setting. {NO_VALUES}", clip(name, 40))),
        }
    }
    if file.project.is_empty() {
        return Err("`project` is missing".to_owned());
    }

    Ok(file)
}

fn parse_stages(value: &toml::Value) -> Result<BTreeMap<String, BTreeSet<String>>, String> {
    let table = value.as_table().ok_or("`stages` must be a table")?;
    if table.len() > MAX_STAGES {
        return Err(format!("there are more than {MAX_STAGES} stages"));
    }

    let mut stages = BTreeMap::new();
    let mut total = 0;
    for (stage, settings) in table {
        check_stage(stage).map_err(|_| format!("`{}` is not a stage name", clip(stage, 40)))?;
        let settings = settings
            .as_table()
            .ok_or_else(|| format!("`stages.{stage}` must be a table. {NO_VALUES}"))?;

        let mut keys = BTreeSet::new();
        for (name, value) in settings {
            if name != "keys" {
                return Err(format!("`stages.{stage}` has more than `keys`. {NO_VALUES}"));
            }
            let entries = value.as_array().ok_or("`keys` must be a list of names")?;
            total += entries.len();
            if total > MAX_KEYS {
                return Err(format!("there are more than {MAX_KEYS} keys"));
            }
            for (index, entry) in entries.iter().enumerate() {
                let key = entry.as_str().filter(|key| check_key_name(key).is_ok());
                let key = key.ok_or_else(|| {
                    format!("entry {} of `stages.{stage}.keys` is not a key name", index + 1)
                })?;
                keys.insert(key.to_owned());
            }
        }
        stages.insert(stage.clone(), keys);
    }

    Ok(stages)
}

/// Writes a new project file. Fails when one is there already.
///
/// Without a stage `dev`, the first stage of `order` that is not production becomes the default.
pub fn create(
    path: &Path,
    project: &str,
    order: &[String],
    stages: &BTreeMap<String, BTreeSet<String>>,
) -> Result<(), Failure> {
    let mut document = DocumentMut::new();
    document.insert("project", toml_edit::value(project));
    let default = order.iter().find(|stage| !is_production(stage) && stages.contains_key(*stage));
    if let Some(default) = default
        && !stages.contains_key("dev")
    {
        document.insert("default_stage", toml_edit::value(default.as_str()));
    }

    let mut table = Table::new();
    table.set_implicit(true);
    for (stage, keys) in stages {
        let mut entry = Table::new();
        entry.insert("keys", Item::Value(Value::Array(new_array(keys))));
        table.insert(stage, Item::Table(entry));
    }
    document.insert("stages", Item::Table(table));

    let text = format!(
        "# Secret Sparrow project file. It lists key names only, never values.\n{document}"
    );
    write(path, &text, None)
}

/// Adds key names to a stage, keeping comments and order, or creates the file.
pub fn add_keys(
    path: &Path,
    project: &str,
    stage: &str,
    names: &BTreeSet<String>,
) -> Result<(), Failure> {
    if fs::symlink_metadata(path).is_err() {
        let stages = BTreeMap::from([(stage.to_owned(), names.clone())]);
        return create(path, project, &[stage.to_owned()], &stages);
    }

    let text = read(path)?;
    let known = load(path)?;
    let empty = BTreeSet::new();
    let present = known.stages.get(stage).unwrap_or(&empty);
    let missing: Vec<&String> = names.difference(present).collect();
    if missing.is_empty() {
        return Ok(());
    }

    let unreadable = || Failure::new(format!("{} could not be changed", shown(path)));
    let mut document: DocumentMut = text.parse().map_err(|_| unreadable())?;
    let stages = document.entry("stages").or_insert_with(|| {
        let mut table = Table::new();
        table.set_implicit(true);
        Item::Table(table)
    });
    let stages: &mut dyn TableLike = stages.as_table_like_mut().ok_or_else(unreadable)?;
    if !stages.contains_key(stage) {
        stages.insert(stage, Item::Table(Table::new()));
    }
    let entry = stages.get_mut(stage).and_then(Item::as_table_like_mut).ok_or_else(unreadable)?;

    match entry.get_mut("keys").and_then(Item::as_array_mut) {
        Some(array) => missing.iter().for_each(|name| insert_sorted(array, name)),
        None => {
            entry.insert("keys", Item::Value(Value::Array(new_array(names))));
        }
    }

    let mode = fs::metadata(path).map(|info| info.permissions().mode()).ok();
    write(path, &document.to_string(), mode)
}

/// A list on one line, or one name per line when it is long.
fn new_array(keys: &BTreeSet<String>) -> Array {
    let mut array: Array = keys.iter().map(String::as_str).collect();
    if keys.len() > 4 {
        for value in array.iter_mut() {
            value.decor_mut().set_prefix("\n    ");
        }
        array.set_trailing("\n");
        array.set_trailing_comma(true);
    }

    array
}

/// Puts a name before the first larger one. Comments stay with the line they are on.
fn insert_sorted(array: &mut Array, name: &str) {
    let text = |value: Option<&toml_edit::RawString>| {
        value.and_then(toml_edit::RawString::as_str).unwrap_or_default().to_owned()
    };
    // What stands on the same line as the previous entry, and what follows it.
    let split = |decor: &str| match decor.find('\n') {
        Some(end) => (decor[..end].to_owned(), decor[end..].to_owned()),
        None => (String::new(), decor.to_owned()),
    };

    let index = array
        .iter()
        .position(|value| value.as_str().is_some_and(|other| other > name))
        .unwrap_or(array.len());
    let multiline = array.iter().any(|value| text(value.decor().prefix()).contains('\n'));
    let indent: String = array
        .iter()
        .next()
        .map(|value| text(value.decor().prefix()))
        .and_then(|prefix| prefix.rsplit_once('\n').map(|(_, indent)| indent.to_owned()))
        .unwrap_or_else(|| "    ".to_owned());

    let mut value = Value::from(name);
    if multiline {
        let same_line = if let Some(next) = array.get_mut(index) {
            let (same_line, rest) = split(&text(next.decor().prefix()));
            next.decor_mut().set_prefix(rest);
            same_line
        } else if array.trailing_comma() {
            let (same_line, rest) = split(&text(array.trailing().into()));
            array.set_trailing(rest);
            same_line
        } else if let Some(last) = index.checked_sub(1).and_then(|last| array.get_mut(last)) {
            let (same_line, rest) = split(&text(last.decor().suffix()));
            last.decor_mut().set_suffix("");
            value.decor_mut().set_suffix(rest);
            same_line
        } else {
            String::new()
        };
        value.decor_mut().set_prefix(format!("{same_line}\n{indent}"));
    } else if index == 0 {
        value.decor_mut().set_prefix("");
        if let Some(next) = array.get_mut(0) {
            next.decor_mut().set_prefix(" ");
        }
    } else {
        value.decor_mut().set_prefix(" ");
    }
    array.insert_formatted(index, value);
}

/// Replaces the file in one step. `mode` is kept from the old file; a new one is public (0644),
/// because it is committed to the repository and holds no secret.
fn write(path: &Path, text: &str, mode: Option<u32>) -> Result<(), Failure> {
    let failed = || Failure::new(format!("{} could not be written", shown(path)));
    let folder = path.parent().ok_or_else(failed)?;

    let mut file =
        tempfile::Builder::new().prefix(".ssp-").tempfile_in(folder).map_err(|_| failed())?;
    file.write_all(text.as_bytes()).map_err(|_| failed())?;
    file.as_file()
        .set_permissions(fs::Permissions::from_mode(mode.unwrap_or(0o644) & 0o777))
        .map_err(|_| failed())?;
    file.as_file().sync_all().map_err(|_| failed())?;

    match mode {
        Some(_) => file.persist(path).map(drop).map_err(|_| failed()),
        None => file.persist_noclobber(path).map(drop).map_err(|_| failed()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn names(list: &[&str]) -> BTreeSet<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn remote_urls_of_one_repository_give_one_origin() {
        for url in [
            "git@GitHub.com:acme/lantern-shop.git",
            "https://github.com/acme/lantern-shop",
            "https://bot:invented-token@github.com:443/acme/lantern-shop.git/",
            "ssh://git@github.com:22/acme/lantern-shop.git",
            "github.com:acme/lantern-shop/",
        ] {
            let origin = normalize_origin(url);
            assert_eq!(origin.as_deref(), Some("github.com/acme/lantern-shop"), "{url}");
        }
        assert_eq!(
            normalize_origin("ssh://git@host.test:2222/a/b.git").as_deref(),
            Some("host.test:2222/a/b")
        );
    }

    #[test]
    fn credentials_never_reach_the_origin() {
        for url in [
            "https://user:invented/pass@host.test/a/b",
            "https://user:12/34@host.test/a/b",
            "https://user:in?vented@host.test/a/b",
            "user:invented@host.test:a/b",
            "/home/demo/repo",
            "../repo",
            "file:///home/demo/repo",
            "https://host.test/",
            "https://ho st/a",
        ] {
            let origin = normalize_origin(url);
            assert!(origin.as_deref().is_none_or(|o| !o.contains("invented")), "{url}: {origin:?}");
            assert!(origin.as_deref().is_none_or(|o| !o.contains("34")), "{url}: {origin:?}");
        }
    }

    #[test]
    fn a_hostile_file_is_refused_without_quoting_values() {
        let secret = "sk_live_invented_value_123";
        for text in [
            format!("project = \"demo\"\nAPI_KEY = \"{secret}\"\n"),
            format!("project = \"demo\"\n[stages.dev]\nAPI_KEY = \"{secret}\"\n"),
            format!("project = \"demo\"\n[stages]\nAPI_KEY = \"{secret}\"\n"),
            format!("project = \"demo\"\n[stages.dev]\nkeys = [\"API_KEY={secret}\"]\n"),
            format!("project = \"demo\"\nbroken = \"{secret}\n"),
            format!("project = \"{secret}!\"\n"),
            format!("project = \"demo\"\ndefault_stage = \"{secret}!\"\n"),
        ] {
            let why = parse(&text, Path::new("x")).unwrap_err();
            assert!(!why.contains(secret), "{why}");
        }

        let why = parse("\"a\\u001b[2J\" = 1", Path::new("x")).unwrap_err();
        assert!(!why.contains('\x1b'));
        assert!(
            parse("project = \"demo\"\n[stages.dev]\nkeys=[\"PATH\"]", Path::new("x")).is_err()
        );
    }

    #[test]
    fn size_stage_and_key_limits_hold() {
        let mut many = "project = \"demo\"\n".to_owned();
        for index in 0..21 {
            many.push_str(&format!("[stages.s{index}]\nkeys = []\n"));
        }
        assert!(parse(&many, Path::new("x")).is_err());

        let keys: Vec<String> = (0..2_001).map(|index| format!("\"K{index}\"")).collect();
        let text = format!("project = \"d\"\n[stages.dev]\nkeys = [{}]", keys.join(","));
        assert!(parse(&text, Path::new("x")).is_err());

        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        fs::write(&path, format!("project = \"d\"\n#{}", "x".repeat(300_000))).unwrap();
        assert!(load(&path).is_err());
    }

    #[test]
    fn a_symlinked_project_file_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("other"), "project = \"demo\"").unwrap();
        symlink(folder.path().join("other"), folder.path().join(FILE_NAME)).unwrap();

        assert!(locate(folder.path()).is_err());
    }

    #[test]
    fn the_search_stops_at_the_repository() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join(FILE_NAME), "project = \"outer\"").unwrap();
        let inner = folder.path().join("repo/src");
        fs::create_dir_all(&inner).unwrap();
        fs::write(folder.path().join("repo/.git"), "gitdir: elsewhere").unwrap();

        assert!(locate(&inner).unwrap().file.is_none());
    }

    #[test]
    fn added_keys_are_sorted_and_comments_stay() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        let before = "# top\nproject = \"demo\" # id\n\n[stages.dev]\nkeys = [\n    # db\n    \
            \"DATABASE_URL\", # main\n    \"PORT\",\n]\n\n[stages.prod]\nkeys = [\"B\"]\n";
        fs::write(&path, before).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();

        add_keys(&path, "demo", "dev", &names(&["HOST", "ZED"])).unwrap();
        add_keys(&path, "demo", "prod", &names(&["A", "C"])).unwrap();

        let after = fs::read_to_string(&path).unwrap();
        assert_eq!(
            after,
            "# top\nproject = \"demo\" # id\n\n[stages.dev]\nkeys = [\n    # db\n    \
            \"DATABASE_URL\", # main\n    \"HOST\",\n    \"PORT\",\n    \"ZED\",\n]\n\n\
            [stages.prod]\nkeys = [\"A\", \"B\", \"C\"]\n"
        );
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o640);
    }

    #[test]
    fn a_new_file_is_readable_by_others_and_reads_back() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        let stages = BTreeMap::from([("prod".to_owned(), names(&["A", "B", "C", "D", "E"]))]);

        create(&path, "demo", &["prod".to_owned()], &stages).unwrap();

        let file = load(&path).unwrap();
        assert_eq!(file.stages, stages);
        // Production is never picked as the default.
        assert_eq!(file.default_stage, None);
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o644);
        assert!(create(&path, "other", &[], &stages).is_err());
    }
}
