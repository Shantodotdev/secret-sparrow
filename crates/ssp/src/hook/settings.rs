//! Claude Code's `settings.json`: adding and removing the hook without disturbing the rest.

use super::{EVENT, words};
use crate::{output::Failure, project::shown};
use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{MapAccess, SeqAccess, Visitor},
};
use std::{
    env, fmt, fs,
    io::{Read, Write},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
};

const MATCHER: &str = "Bash|Read";
const MAX_LEN: u64 = 1024 * 1024;
const BACKUP_SUFFIX: &str = ".ssp-backup";
/// Where `ssp` is copied when it runs from an `AppImage`, below the home folder.
const COPY: &str = ".local/share/secret-sparrow/bin/ssp";

/// JSON that keeps the order of its members, which `serde_json::Value` does not.
enum Json {
    Null,
    Bool(bool),
    Number(serde_json::Number),
    Text(String),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    fn text(text: &str) -> Self {
        Self::Text(text.to_owned())
    }

    fn object<const N: usize>(members: [(&str, Self); N]) -> Self {
        Self::Object(members.map(|(name, value)| (name.to_owned(), value)).into())
    }

    fn get(&self, name: &str) -> Option<&Self> {
        match self {
            Self::Object(members) => members.iter().rfind(|(key, _)| key == name).map(|m| &m.1),
            _ => None,
        }
    }

    fn get_mut(&mut self, name: &str) -> Option<&mut Self> {
        match self {
            Self::Object(members) => {
                members.iter_mut().rfind(|(key, _)| key == name).map(|m| &mut m.1)
            }
            _ => None,
        }
    }

    fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    fn list_mut(&mut self) -> Option<&mut Vec<Self>> {
        match self {
            Self::List(items) => Some(items),
            _ => None,
        }
    }

    /// The member, added with `empty` when it is missing. None when `self` is not an object.
    fn entry(&mut self, name: &str, empty: Self) -> Option<&mut Self> {
        let Self::Object(members) = self else { return None };
        if !members.iter().any(|(key, _)| key == name) {
            members.push((name.to_owned(), empty));
        }

        self.get_mut(name)
    }
}

impl Serialize for Json {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Null => serializer.serialize_unit(),
            Self::Bool(value) => serializer.serialize_bool(*value),
            Self::Number(value) => value.serialize(serializer),
            Self::Text(value) => serializer.serialize_str(value),
            Self::List(items) => serializer.collect_seq(items),
            Self::Object(members) => {
                serializer.collect_map(members.iter().map(|(name, value)| (name, value)))
            }
        }
    }
}

impl<'de> Deserialize<'de> for Json {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct AnyJson;

        impl<'de> Visitor<'de> for AnyJson {
            type Value = Json;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("JSON")
            }

            fn visit_unit<E>(self) -> Result<Json, E> {
                Ok(Json::Null)
            }

            fn visit_bool<E>(self, value: bool) -> Result<Json, E> {
                Ok(Json::Bool(value))
            }

            fn visit_i64<E>(self, value: i64) -> Result<Json, E> {
                Ok(Json::Number(value.into()))
            }

            fn visit_u64<E>(self, value: u64) -> Result<Json, E> {
                Ok(Json::Number(value.into()))
            }

            fn visit_f64<E>(self, value: f64) -> Result<Json, E> {
                Ok(serde_json::Number::from_f64(value).map_or(Json::Null, Json::Number))
            }

            fn visit_str<E>(self, value: &str) -> Result<Json, E> {
                Ok(Json::text(value))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Json, A::Error> {
                let mut items = Vec::new();
                while let Some(item) = seq.next_element()? {
                    items.push(item);
                }

                Ok(Json::List(items))
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Json, A::Error> {
                let mut members = Vec::new();
                while let Some(member) = map.next_entry()? {
                    members.push(member);
                }

                Ok(Json::Object(members))
            }
        }

        deserializer.deserialize_any(AnyJson)
    }
}

/// Whether the hook is in the settings.
pub enum State {
    /// With the command that runs.
    Installed(String),
    Missing,
}

/// The user's settings file, in `$CLAUDE_CONFIG_DIR` or `~/.claude`, with symlinks followed to the
/// file that is really written.
pub fn path() -> Result<PathBuf, Failure> {
    let folder = env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|folder| !folder.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".claude")))
        .ok_or_else(|| Failure::new("neither HOME nor CLAUDE_CONFIG_DIR is set"))?;

    follow(folder.join("settings.json"))
}

/// Follows links, also to a target that does not exist yet.
fn follow(mut path: PathBuf) -> Result<PathBuf, Failure> {
    for _ in 0..16 {
        let Ok(target) = fs::read_link(&path) else { return Ok(path) };
        let folder = path.parent().map(Path::to_owned).unwrap_or_default();
        path = folder.join(target);
    }

    Err(Failure::new(format!("{} is a loop of links", shown(&path))))
}

/// The file's text and its JSON. A missing or empty file is an empty object.
fn load(path: &Path) -> Result<(Option<String>, Json), Failure> {
    let refused = |why: &str| Failure::new(format!("{} {why}. It was not changed.", shown(path)));
    match fs::metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok((None, Json::Object(Vec::new())));
        }
        Ok(info) if info.is_file() => {}
        _ => return Err(refused("is not a readable file")),
    }

    let mut text = String::new();
    fs::File::open(path)
        .and_then(|file| file.take(MAX_LEN + 1).read_to_string(&mut text))
        .map_err(|_| refused("is not a readable text file"))?;
    if text.len() as u64 > MAX_LEN {
        return Err(refused("is larger than 1 MiB"));
    }
    if text.trim().is_empty() {
        return Ok((Some(text), Json::Object(Vec::new())));
    }
    let json: Json = serde_json::from_str(&text).map_err(|_| refused("is not valid JSON"))?;
    if !matches!(json, Json::Object(_)) {
        return Err(refused("does not hold a JSON object"));
    }

    Ok((Some(text), json))
}

/// Whether a hook command is this one, whatever path `ssp` had.
fn is_ours(command: &str) -> bool {
    let Some(commands) = words::split(command) else { return false };
    let [only] = commands.as_slice() else { return false };
    let [program, hook, event] = only.words.as_slice() else { return false };

    Path::new(program).file_name().is_some_and(|name| name == "ssp")
        && hook == "hook"
        && event == EVENT
}

/// Every command of ours under `hooks.PreToolUse`, with its entry's matcher.
fn installed(json: &Json) -> Vec<(&str, &str)> {
    let Some(Json::List(entries)) = json.get("hooks").and_then(|hooks| hooks.get("PreToolUse"))
    else {
        return Vec::new();
    };

    entries
        .iter()
        .filter_map(|entry| match entry.get("hooks") {
            Some(Json::List(hooks)) => Some((entry, hooks)),
            _ => None,
        })
        .flat_map(|(entry, hooks)| {
            let matcher = entry.get("matcher").and_then(Json::as_text).unwrap_or_default();
            hooks
                .iter()
                .filter_map(|hook| hook.get("command").and_then(Json::as_text))
                .filter(|command| is_ours(command))
                .map(move |command| (matcher, command))
        })
        .collect()
}

/// Whether the hook is in the settings and the program it names can be run safely.
pub fn status(path: &Path) -> Result<State, Failure> {
    let (_, json) = load(path)?;

    Ok(installed(&json)
        .into_iter()
        .find(|(_, command)| program_is_there(command))
        .map_or(State::Missing, |(_, command)| State::Installed(command.to_owned())))
}

/// Whether the program of a hook command is a plain file of this user or of root.
fn program_is_there(command: &str) -> bool {
    let commands = words::split(command).unwrap_or_default();
    let program = commands.first().and_then(|command| command.words.first()).map(Path::new);
    let info = program.filter(|path| path.is_absolute()).and_then(|path| fs::metadata(path).ok());

    info.is_some_and(|info| {
        info.is_file() && (info.uid() == ssp_core::files::own_uid() || info.uid() == 0)
    })
}

/// The path of `ssp` that the hook can rely on. An `AppImage` is mounted at a path that is gone
/// after it quits, so from there the program is copied to the home folder first.
fn lasting_program() -> Result<PathBuf, Failure> {
    let current = env::current_exe().map_err(|_| Failure::new("the path of ssp cannot be read"))?;
    let mounted = env::var_os("APPDIR")
        .map(PathBuf::from)
        .is_some_and(|folder| folder.is_absolute() && current.starts_with(folder))
        || current.to_string_lossy().contains("/.mount_");
    if !mounted {
        return Ok(current);
    }

    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
        .ok_or_else(|| Failure::new("HOME is not set, so ssp has no place to copy itself to"))?;
    let copy = home.join(COPY);
    copy_program(&current, &copy)
        .ok_or_else(|| Failure::new(format!("ssp could not be copied to {}", shown(&copy))))?;

    Ok(copy)
}

/// Puts a program at `to` in one step, unless the same one is there already.
fn copy_program(from: &Path, to: &Path) -> Option<()> {
    ssp_core::files::private_dir(to.parent()?).ok()?;
    let program = fs::read(from).ok()?;
    let same = fs::symlink_metadata(to)
        .is_ok_and(|info| info.is_file() && info.permissions().mode() & 0o777 == 0o755)
        && fs::read(to).is_ok_and(|old| old == program);
    if same {
        return Some(());
    }

    write(to, &program, 0o755)
}

/// Takes our commands out, with the entries and lists that become empty. Says whether any was there.
fn strip(json: &mut Json) -> bool {
    let Some(hooks) = json.get_mut("hooks") else { return false };
    let Some(entries) = hooks.get_mut("PreToolUse").and_then(Json::list_mut) else { return false };

    let mut removed = false;
    entries.retain_mut(|entry| {
        let Some(commands) = entry.get_mut("hooks").and_then(Json::list_mut) else { return true };
        let before = commands.len();
        commands.retain(|hook| !hook.get("command").and_then(Json::as_text).is_some_and(is_ours));
        let touched = commands.len() != before;
        removed |= touched;

        !(touched && commands.is_empty())
    });

    if removed && entries.is_empty() {
        if let Json::Object(members) = hooks {
            members.retain(|(name, _)| name != "PreToolUse");
        }
        if let Json::Object(members) = json {
            members.retain(|(name, value)| {
                name != "hooks" || !matches!(value, Json::Object(inner) if inner.is_empty())
            });
        }
    }

    removed
}

/// Adds the hook. Returns its command and whether the file changed.
pub fn install(path: &Path) -> Result<(String, bool), Failure> {
    // Settings that will be refused are refused before anything is copied.
    let (text, mut json) = load(path)?;
    let program = lasting_program()?
        .into_os_string()
        .into_string()
        .map_err(|_| Failure::new("the path of ssp is not text"))?;
    let plain = program.bytes().all(|c| c.is_ascii_alphanumeric() || b"/._-".contains(&c));
    let program = if plain { program } else { format!("'{}'", program.replace('\'', r"'\''")) };
    let command = format!("{program} hook {EVENT}");

    if installed(&json) == [(MATCHER, command.as_str())] {
        return Ok((command, false));
    }
    strip(&mut json);

    let entry = Json::object([
        ("matcher", Json::text(MATCHER)),
        (
            "hooks",
            Json::List(vec![Json::object([
                ("type", Json::text("command")),
                ("command", Json::text(&command)),
            ])]),
        ),
    ]);
    let unexpected = || {
        Failure::new(format!(
            "{}: `hooks` is not in the expected form. It was not changed.",
            shown(path)
        ))
    };
    json.entry("hooks", Json::Object(Vec::new()))
        .and_then(|hooks| hooks.entry("PreToolUse", Json::List(Vec::new())))
        .and_then(Json::list_mut)
        .ok_or_else(unexpected)?
        .push(entry);

    save(path, text.as_deref(), &json)?;

    Ok((command, true))
}

/// Removes the hook. Says whether it was there.
pub fn remove(path: &Path) -> Result<bool, Failure> {
    let (text, mut json) = load(path)?;
    let removed = strip(&mut json);
    if removed {
        save(path, text.as_deref(), &json)?;
    }

    Ok(removed)
}

/// Writes the file in one step with its old indentation and mode, after keeping a first backup.
fn save(path: &Path, old: Option<&str>, json: &Json) -> Result<(), Failure> {
    let failed = || Failure::new(format!("{} could not be written", shown(path)));
    let folder = path.parent().ok_or_else(failed)?;
    fs::create_dir_all(folder).map_err(|_| failed())?;
    let mode = fs::metadata(path).map_or(0o600, |info| info.permissions().mode() & 0o777);

    if let Some(old) = old {
        let mut name = path.as_os_str().to_owned();
        name.push(BACKUP_SUFFIX);
        // Only the first backup is kept: it is the file as it was before Secret Sparrow.
        if fs::symlink_metadata(&name).is_err() {
            write(Path::new(&name), old.as_bytes(), mode).ok_or_else(failed)?;
        }
    }

    let indent = old
        .and_then(|old| old.lines().nth(1))
        .map(|line| &line[..line.len() - line.trim_start_matches([' ', '\t']).len()])
        .filter(|indent| !indent.is_empty())
        .unwrap_or("  ");
    let mut data = Vec::new();
    let format = serde_json::ser::PrettyFormatter::with_indent(indent.as_bytes());
    json.serialize(&mut serde_json::Serializer::with_formatter(&mut data, format))
        .map_err(|_| failed())?;
    if old.is_none_or(|old| old.ends_with('\n')) {
        data.push(b'\n');
    }

    write(path, &data, mode).ok_or_else(failed)
}

fn write(path: &Path, data: &[u8], mode: u32) -> Option<()> {
    let mut file = tempfile::Builder::new().prefix(".ssp-").tempfile_in(path.parent()?).ok()?;
    file.write_all(data).ok()?;
    file.as_file().set_permissions(fs::Permissions::from_mode(mode)).ok()?;
    file.as_file().sync_all().ok()?;
    file.persist(path).ok()?;

    Some(())
}
