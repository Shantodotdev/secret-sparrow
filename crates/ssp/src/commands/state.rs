//! What was imported from which file, so `ssp import --clean` can delete it later. No values.

use serde::{Deserialize, Serialize};
use ssp_core::Id;
use ssp_proto::types::MaskedKey;
use std::{
    collections::BTreeSet,
    env,
    fs::{self, Metadata},
    os::unix::fs::MetadataExt,
    path::PathBuf,
};

const MAX_LEN: u64 = 1024 * 1024;

#[derive(Default, Serialize, Deserialize)]
pub struct State {
    pub files: Vec<Imported>,
}

#[derive(Serialize, Deserialize)]
pub struct Imported {
    pub path: PathBuf,
    pub project: String,
    pub stage: String,
    /// The file as it was imported, to notice later edits.
    pub stamp: Stamp,
    /// Whether an `ssp run` of this stage with every key of the file has succeeded since.
    pub run_ok: bool,
    /// What the vault held for each key of the file right after the import. Empty when that is not
    /// known, and then the file is never deleted.
    #[serde(default)]
    pub keys: Vec<Proof>,
}

/// One stored key as the vault listed it. It changes when the value does.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proof {
    pub name: String,
    id: Id,
    fingerprint: Option<String>,
    rotated_at: i64,
}

impl Proof {
    pub fn of(key: &MaskedKey) -> Self {
        Self {
            name: key.name.clone(),
            id: key.id,
            fingerprint: key.fingerprint.clone(),
            rotated_at: key.rotated_at,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    length: u64,
    seconds: i64,
    nanos: i64,
}

impl Stamp {
    pub fn of(info: &Metadata) -> Self {
        Self { length: info.len(), seconds: info.mtime(), nanos: info.mtime_nsec() }
    }
}

/// `$XDG_STATE_HOME/secret-sparrow/imports.json`.
fn path() -> Option<PathBuf> {
    let absolute = |name| env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute());
    let base =
        absolute("XDG_STATE_HOME").or_else(|| Some(absolute("HOME")?.join(".local/state")))?;

    Some(base.join("secret-sparrow/imports.json"))
}

/// The recorded imports. A missing or unreadable record only means nothing gets deleted.
pub fn load() -> State {
    path()
        .and_then(|path| ssp_core::files::read_limited(&path, MAX_LEN).ok())
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or_default()
}

pub fn save(state: &State) -> Result<(), ssp_core::Error> {
    let path = path().ok_or_else(|| ssp_core::Error::invalid("HOME is not set"))?;
    if let Some(folder) = path.parent() {
        ssp_core::files::private_dir(folder)?;
    }
    let data = serde_json::to_vec(state)
        .map_err(|_| ssp_core::Error::invalid("the record could not be written"))?;

    ssp_core::files::write_atomic(&path, &data)
}

/// Adds or replaces the record of a file.
pub fn record_import(imported: Imported) -> Result<(), ssp_core::Error> {
    let mut state = load();
    state.files.retain(|file| file.path != imported.path || file.stage != imported.stage);
    state.files.retain(|file| fs::symlink_metadata(&file.path).is_ok());
    state.files.push(imported);

    save(&state)
}

/// Marks the imports of a stage as proven by a successful run that was given the keys `given`.
/// A file counts only when the run had every one of its keys. Returns how many files this run made
/// ready to delete.
pub fn record_run(project: &str, stage: &str, given: &BTreeSet<String>) -> usize {
    let mut state = load();
    let proven: Vec<usize> = state
        .files
        .iter()
        .enumerate()
        .filter(|(_, file)| {
            !file.run_ok
                && file.project == project
                && file.stage == stage
                && !file.keys.is_empty()
                && file.keys.iter().all(|key| given.contains(&key.name))
        })
        .map(|(index, _)| index)
        .collect();
    let deletable = proven.iter().filter(|&&index| is_current(&state.files, index)).count();

    for &index in &proven {
        if let Some(file) = state.files.get_mut(index) {
            file.run_ok = true;
        }
    }
    if !proven.is_empty() && save(&state).is_err() {
        crate::output::note("ssp: the successful run could not be recorded");
        return 0;
    }

    deletable
}

/// Whether a record still looks right without asking the vault: the file is unchanged, and no
/// later import stored something else under one of its keys.
fn is_current(files: &[Imported], index: usize) -> bool {
    let Some((file, later)) = files.get(index..).and_then(<[_]>::split_first) else { return false };
    let replaced = later
        .iter()
        .filter(|other| other.project == file.project && other.stage == file.stage)
        .flat_map(|other| &other.keys)
        .any(|new| file.keys.iter().any(|old| old.name == new.name && old != new));

    !replaced && fs::symlink_metadata(&file.path).is_ok_and(|info| Stamp::of(&info) == file.stamp)
}
