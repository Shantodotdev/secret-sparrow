//! The activity log: an encrypted file of what happened.
//!
//! Each record is a length, a sequence number, a nonce and the sealed entry. The sequence number
//! and the vault are bound into the seal, so records cannot be moved, repeated or taken from
//! another vault. A record that does not open is skipped.

use crate::{clock, content::ProjectRun, open::OpenVault};
use serde::{Deserialize, Serialize};
use ssp_core::{
    Error, Id, Result,
    crypto::{Key, NONCE_LEN, Sealed},
    files,
    secret::to_secret_json,
};
use ssp_proto::types::{ActivityEntry, ActivityEvent, RunRecord};
use std::{
    collections::{BTreeSet, VecDeque},
    fs::OpenOptions,
    io::{ErrorKind, Write},
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
};

const FILE: &str = "activity.log";
const MAX_ENTRIES: usize = 2_000;
/// What a full log is cut back to, so it is not rewritten for every new entry.
const KEPT_ENTRIES: usize = 1_800;
const MAX_FILE_LEN: u64 = 128 * 1024 * 1024;
const MAX_RECORD_LEN: usize = 128 * 1024;
const MAX_COMMAND_LEN: usize = 4 * 1024;
const MAX_WORDS: usize = 200;
const MAX_PATH_LEN: usize = 4 * 1024;
const MAX_KEYS: usize = 200;
const CUT: &str = "… (cut)";
/// How many events are held while the vault is locked.
const MAX_PENDING: usize = 200;

/// An entry as the part that did something describes it.
#[derive(Debug)]
pub struct NewActivity {
    /// What happened.
    pub event: ActivityEvent,
    /// The project it concerns.
    pub project: Option<String>,
    /// The stage it concerns.
    pub stage: Option<String>,
    /// Names of the keys involved.
    pub keys: BTreeSet<String>,
    /// What failed or changed. Never a value.
    pub detail: Option<String>,
}

impl NewActivity {
    /// An entry about nothing in particular.
    pub const fn new(event: ActivityEvent) -> Self {
        Self { event, project: None, stage: None, keys: BTreeSet::new(), detail: None }
    }
}

/// What only an entry about a command has.
#[derive(Default)]
pub(crate) struct RunDetail {
    pub command: Vec<String>,
    pub folder: Option<String>,
    pub program: Option<String>,
    /// The rule that allowed it.
    pub rule: Option<Id>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    entry: ActivityEntry,
    rule: Option<Id>,
}

/// Events that happen while the log cannot be written.
#[derive(Default)]
pub(crate) struct Pending(VecDeque<Stored>);

impl Pending {
    pub fn push(&mut self, at: i64, new: NewActivity, run: RunDetail) {
        if self.0.len() == MAX_PENDING {
            self.0.pop_front();
        }
        if let Ok(stored) = stored(at, new, run) {
            self.0.push_back(stored);
        }
    }
}

/// The open log, oldest entry first.
pub(crate) struct ActivityLog {
    path: PathBuf,
    vault: Id,
    entries: VecDeque<(u64, Stored)>,
    next: u64,
}

impl ActivityLog {
    /// Reads the log of this vault. A missing or unreadable file gives an empty log, because it
    /// must never stop an unlock. Damaged and foreign records are dropped.
    pub fn load(open: &OpenVault) -> Self {
        let path = open.store().folder().join(FILE);
        let vault = open.vault().id();
        let mut log = Self { path, vault, entries: VecDeque::new(), next: 0 };
        let data = match files::read_limited(&log.path, MAX_FILE_LEN) {
            Ok(data) => data,
            Err(Error::Io { source, .. }) if source.kind() == ErrorKind::NotFound => return log,
            Err(error) => {
                tracing::warn!("the activity log could not be read: {error}");
                return log;
            }
        };

        let mut rest = data.as_slice();
        let mut skipped = false;
        while !rest.is_empty() {
            let Some((frame, after)) = split_frame(rest) else {
                skipped = true;
                break;
            };
            rest = after;
            match log.read_record(open.env().activity(), frame) {
                Some((sequence, stored)) if sequence >= log.next => {
                    log.next = sequence + 1;
                    log.entries.push_back((sequence, stored));
                }
                _ => skipped = true,
            }
        }
        if log.entries.is_empty() && !data.is_empty() {
            log.set_aside();
        } else if skipped || log.entries.len() > MAX_ENTRIES {
            log.compact(open.env().activity());
        }

        log
    }

    /// Adds an entry. A failed write is logged and does not fail what was done.
    pub fn add(&mut self, open: &OpenVault, at: i64, new: NewActivity, run: RunDetail) {
        match stored(at, new, run) {
            Ok(stored) => self.append(open.env().activity(), stored),
            Err(error) => tracing::warn!("an activity entry was lost: {error}"),
        }
    }

    /// Adds what happened while the log was closed.
    pub fn add_pending(&mut self, open: &OpenVault, pending: &mut Pending) {
        for stored in pending.0.drain(..) {
            self.append(open.env().activity(), stored);
        }
    }

    /// Entries before a time, newest first.
    pub fn list(&self, before: Option<i64>, limit: usize) -> Vec<ActivityEntry> {
        self.newest()
            .filter(|stored| before.is_none_or(|time| stored.entry.at < time))
            .take(limit)
            .map(|stored| stored.entry.clone())
            .collect()
    }

    /// The latest runs of a project.
    pub fn runs(&self, project: &str, limit: usize) -> Vec<ProjectRun> {
        self.newest()
            .map(|stored| &stored.entry)
            .filter(|entry| entry.event == ActivityEvent::RunAllowed)
            .filter(|entry| entry.project.as_deref() == Some(project))
            .take(limit)
            .map(|entry| {
                let record = RunRecord {
                    at: entry.at,
                    stage: entry.stage.clone().unwrap_or_default(),
                    command: entry.command.clone(),
                    folder: entry.folder.clone().unwrap_or_default(),
                    keys: entry.keys.clone(),
                };
                ProjectRun { project: project.to_owned(), run: record }
            })
            .collect()
    }

    /// When a rule last allowed a run.
    pub fn last_used(&self, rule: Id) -> Option<i64> {
        self.newest().find(|stored| stored.rule == Some(rule)).map(|stored| stored.entry.at)
    }

    fn newest(&self) -> impl Iterator<Item = &Stored> {
        self.entries.iter().rev().map(|(_, stored)| stored)
    }

    fn append(&mut self, key: &Key, mut stored: Stored) {
        // Strictly increasing times, so paging by time never skips an entry.
        if let Some((_, last)) = self.entries.back() {
            stored.entry.at = stored.entry.at.max(last.entry.at.saturating_add(1));
        }
        let sequence = self.next;
        self.next += 1;
        let record = self.seal(key, sequence, &stored);
        self.entries.push_back((sequence, stored));

        if self.entries.len() > MAX_ENTRIES {
            self.compact(key);
            return;
        }
        let written = record.and_then(|record| {
            OpenOptions::new()
                .append(true)
                .create(true)
                .mode(0o600)
                .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK | nix::libc::O_CLOEXEC)
                .open(&self.path)
                .and_then(|mut file| file.write_all(&record))
                .map_err(|error| Error::io("write the activity log", error))
        });
        if let Err(error) = written {
            tracing::warn!("an activity entry was not saved: {error}");
        }
    }

    /// Keeps a log that this vault cannot read, which is most likely the one of another vault.
    fn set_aside(&self) {
        let aside = self.path.with_extension(format!("log.replaced-{}", clock::wall_ms()));
        if let Err(error) = std::fs::rename(&self.path, aside) {
            tracing::warn!("the unreadable activity log could not be kept: {error}");
        }
    }

    /// Writes the log again with only the newest entries that are kept.
    fn compact(&mut self, key: &Key) {
        if self.entries.len() > MAX_ENTRIES {
            let extra = self.entries.len() - KEPT_ENTRIES;
            self.entries.drain(..extra);
        }

        let mut data = Vec::new();
        for (sequence, stored) in &self.entries {
            match self.seal(key, *sequence, stored) {
                Ok(record) => data.extend_from_slice(&record),
                Err(error) => tracing::warn!("an activity entry was lost: {error}"),
            }
        }
        if let Err(error) = files::write_atomic(&self.path, &data) {
            tracing::warn!("the activity log was not saved: {error}");
        }
    }

    fn seal(&self, key: &Key, sequence: u64, stored: &Stored) -> Result<Vec<u8>> {
        let plain = to_secret_json(stored)?;
        let sealed = key.seal(&self.context(sequence), &plain)?;
        let length = 8 + NONCE_LEN + sealed.data.len();
        if length > MAX_RECORD_LEN {
            return Err(Error::invalid("the entry is too large"));
        }

        let mut record = Vec::with_capacity(4 + length);
        record.extend_from_slice(
            &u32::try_from(length)
                .map_err(|_| Error::invalid("the entry is too large"))?
                .to_be_bytes(),
        );
        record.extend_from_slice(&sequence.to_be_bytes());
        record.extend_from_slice(&sealed.nonce);
        record.extend_from_slice(&sealed.data);

        Ok(record)
    }

    fn read_record(&self, key: &Key, frame: &[u8]) -> Option<(u64, Stored)> {
        let (sequence, rest) = frame.split_first_chunk::<8>()?;
        let (nonce, data) = rest.split_first_chunk::<NONCE_LEN>()?;
        let sequence = u64::from_be_bytes(*sequence);
        let sealed = Sealed { nonce: *nonce, data: data.to_vec() };
        let plain = key.open(&self.context(sequence), &sealed).ok()?;

        serde_json::from_slice(&plain).ok().map(|stored| (sequence, stored))
    }

    fn context(&self, sequence: u64) -> Vec<u8> {
        let mut context = b"secret-sparrow activity v1".to_vec();
        context.extend_from_slice(self.vault.as_bytes());
        context.extend_from_slice(&sequence.to_be_bytes());

        context
    }
}

/// The next record and what follows it, or nothing when the file ends early or lies about a
/// length.
fn split_frame(data: &[u8]) -> Option<(&[u8], &[u8])> {
    let (length, rest) = data.split_first_chunk::<4>()?;
    let length = usize::try_from(u32::from_be_bytes(*length)).ok()?;

    if length > MAX_RECORD_LEN { None } else { rest.split_at_checked(length) }
}

/// Builds the entry and cuts what could grow without limit.
fn stored(at: i64, new: NewActivity, run: RunDetail) -> Result<Stored> {
    let mut detail = new.detail.map(|text| cut(text, MAX_PATH_LEN));
    let total = new.keys.len();
    let mut keys = new.keys;
    if total > MAX_KEYS {
        keys = keys.into_iter().take(MAX_KEYS).collect();
        detail = Some(format!("{} more keys are not listed", total - MAX_KEYS));
    }

    let entry = ActivityEntry {
        id: Id::random()?,
        at,
        event: new.event,
        project: new.project,
        stage: new.stage,
        command: cut_command(run.command),
        folder: run.folder.map(|folder| cut(folder, MAX_PATH_LEN)),
        keys,
        program: run.program.map(|program| cut(program, MAX_PATH_LEN)),
        detail,
    };

    Ok(Stored { entry, rule: run.rule })
}

fn cut(mut text: String, limit: usize) -> String {
    if text.len() > limit {
        text.truncate(text.floor_char_boundary(limit));
        text.push_str(CUT);
    }

    text
}

/// Cuts a command to its limit in bytes and words, with a mark where something is missing.
fn cut_command(command: Vec<String>) -> Vec<String> {
    let mut left = MAX_COMMAND_LEN;
    let mut words = Vec::new();
    for word in command {
        if left == 0 || words.len() == MAX_WORDS {
            words.push(CUT.to_owned());
            break;
        }
        let length = word.len();
        words.push(cut(word, left));
        left = left.saturating_sub(length);
    }

    words
}

#[cfg(test)]
mod tests {
    use super::*;
    use ssp_core::{crypto::KdfParams, recovery::SecretKey, store::Store};
    use std::fs;

    fn vault(folder: &std::path::Path) -> OpenVault {
        let store = Store::open(folder).unwrap();
        let secret_key = SecretKey::random().unwrap();
        OpenVault::create(&store, &"invented password".into(), &secret_key, KdfParams::MINIMUM)
            .unwrap()
            .0
    }

    fn entry(detail: &str) -> NewActivity {
        NewActivity { detail: Some(detail.into()), ..NewActivity::new(ActivityEvent::Unlocked) }
    }

    fn details(log: &ActivityLog) -> Vec<String> {
        log.list(None, 10).into_iter().filter_map(|entry| entry.detail).collect()
    }

    #[test]
    fn entries_are_sealed_and_damage_only_loses_the_damaged_record() {
        let folder = tempfile::tempdir().unwrap();
        let open = vault(&folder.path().join("data"));
        let mut log = ActivityLog::load(&open);
        for detail in ["first-invented", "second-invented", "third-invented"] {
            log.add(&open, 5, entry(detail), RunDetail::default());
        }
        let path = open.store().folder().join(FILE);
        let data = fs::read(&path).unwrap();
        assert!(!data.windows(8).any(|window| window == b"invented"));

        // A changed byte in the second record, then a copy of the first one and half a record.
        let first = 4 + u32::from_be_bytes(data[..4].try_into().unwrap()) as usize;
        let mut changed = data.clone();
        changed[first + 40] ^= 1;
        changed.extend_from_slice(&data[..first]);
        changed.extend_from_slice(&data[..first / 2]);
        fs::write(&path, changed).unwrap();

        let mut log = ActivityLog::load(&open);
        assert_eq!(details(&log), ["third-invented", "first-invented"]);
        log.add(&open, 6, entry("fourth-invented"), RunDetail::default());
        assert_eq!(details(&ActivityLog::load(&open))[0], "fourth-invented");

        let other = vault(&folder.path().join("other"));
        fs::copy(&path, other.store().folder().join(FILE)).unwrap();
        assert!(ActivityLog::load(&other).list(None, 10).is_empty());
        // It is the only copy of another vault's history, so it is put aside.
        assert!(fs::read_dir(other.store().folder()).unwrap().any(|file| {
            file.unwrap().file_name().to_string_lossy().starts_with("activity.log.replaced-")
        }));
    }

    #[test]
    fn a_full_log_keeps_the_newest_entries() {
        let folder = tempfile::tempdir().unwrap();
        let open = vault(&folder.path().join("data"));
        let mut log = ActivityLog::load(&open);
        for number in 0..=MAX_ENTRIES {
            log.add(&open, 1, entry(&number.to_string()), RunDetail::default());
        }

        let log = ActivityLog::load(&open);
        assert_eq!(log.entries.len(), KEPT_ENTRIES);
        assert_eq!(details(&log)[0], MAX_ENTRIES.to_string());
        let times: Vec<i64> = log.list(None, 3).iter().map(|entry| entry.at).collect();
        assert!(times[0] > times[1] && times[1] > times[2]);
        assert!(log.list(Some(times[1]), 1)[0].at == times[2]);
    }

    #[test]
    fn a_long_command_is_cut_and_says_so() {
        let command = cut_command(vec!["/bin/echo".into(), "é".repeat(5_000), "tail".into()]);

        assert_eq!(command.len(), 3);
        assert!(command[1].ends_with(CUT) && command[1].len() < MAX_COMMAND_LEN + CUT.len());
        assert_eq!(command[2], CUT);
    }
}
