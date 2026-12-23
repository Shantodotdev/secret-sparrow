//! What was imported from which file, so `ssp import --clean` can delete it later. No values.

use serde::{Deserialize, Serialize};
use std::{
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
    /// Whether an `ssp run` of the project has succeeded since.
    pub run_ok: bool,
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

/// Marks a project's imports as proven by a successful run.
pub fn record_run(project: &str) {
    let mut state = load();
    let mut changed = false;
    for file in state.files.iter_mut().filter(|file| file.project == project && !file.run_ok) {
        file.run_ok = true;
        changed = true;
    }
    if changed && save(&state).is_err() {
        crate::output::note("ssp: the successful run could not be recorded");
    }
}
