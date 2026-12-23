//! Projects, their env values, approval rules and settings.

use super::{CommandScope, check_name, check_text};
use crate::{Error, Result, SecretText};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The longest env value accepted, in bytes. Linux allows about 128 KiB for one variable.
pub const MAX_VALUE_LEN: usize = 64 * 1024;

const MAX_STAGES: usize = 20;
const MAX_NOTE_CHARS: usize = 2_000;

/// Anything stored in the `env` half of the vault.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum EnvRecord {
    /// One value of a project and stage.
    Secret(EnvSecret),
    /// A project with its stages.
    Project(Project),
    /// A saved "always allow" decision.
    Rule(Rule),
    /// The settings. A vault holds at most one.
    Settings(Settings),
}

impl EnvRecord {
    /// Checks every field against its limits.
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Secret(secret) => secret.validate(),
            Self::Project(project) => project.validate(),
            Self::Rule(rule) => rule.validate(),
            Self::Settings(settings) => settings.validate(),
        }
    }
}

/// One env value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvSecret {
    /// Id of the project it belongs to.
    pub project: String,
    /// Name of the stage it belongs to.
    pub stage: String,
    /// Name of the environment variable.
    pub name: String,
    /// The value.
    pub value: SecretText,
    /// Free text about the key.
    #[serde(default)]
    pub note: String,
    /// When the key was added, in milliseconds since 1970.
    pub created_at: i64,
    /// When the value last changed.
    pub rotated_at: i64,
    /// When anything about the key last changed.
    pub updated_at: i64,
}

impl EnvSecret {
    fn validate(&self) -> Result<()> {
        check_project_id(&self.project)?;
        check_stage(&self.stage)?;
        check_key_name(&self.name)?;
        check_value(&self.value)?;
        if self.note.chars().count() > MAX_NOTE_CHARS {
            return Err(Error::invalid("the note is too long"));
        }

        Ok(())
    }
}

/// A project: one repository, whatever number of worktrees it has.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    /// The id written in `.ssp.toml`, such as `super-sparrow`.
    pub id: String,
    /// The name shown in the app.
    pub name: String,
    /// Its stages, in display order.
    pub stages: Vec<Stage>,
    /// Normalized URL of the `origin` remote, which finds the project when there is no
    /// `.ssp.toml`.
    #[serde(default)]
    pub origin: Option<String>,
    /// When the project was added, in milliseconds since 1970.
    pub created_at: i64,
}

impl Project {
    /// The stage with this name.
    pub fn stage(&self, name: &str) -> Option<&Stage> {
        self.stages.iter().find(|stage| stage.name == name)
    }

    fn validate(&self) -> Result<()> {
        check_project_id(&self.id)?;
        check_name("project name", &self.name, 80)?;
        if let Some(origin) = &self.origin {
            check_text("origin", origin, 500)?;
        }

        let names: BTreeSet<_> = self.stages.iter().map(|stage| &stage.name).collect();
        if self.stages.is_empty() || self.stages.len() > MAX_STAGES {
            return Err(Error::invalid(format!("a project has 1 to {MAX_STAGES} stages")));
        }
        if names.len() != self.stages.len() {
            return Err(Error::invalid("two stages have the same name"));
        }

        self.stages.iter().try_for_each(|stage| check_stage(&stage.name))
    }
}

/// A set of values of a project, such as `dev` or `prod`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Stage {
    /// The stage's name.
    pub name: String,
    /// Every run needs a new approval, and rules cannot be saved.
    pub protected: bool,
}

impl Stage {
    /// A stage with the default protection: `prod` and `production` start protected.
    pub fn new(name: impl Into<String>) -> Self {
        let name = name.into();
        let protected = is_production(&name);

        Self { name, protected }
    }
}

/// Whether a stage name means production, which is approved every time whatever the vault says.
pub fn is_production(stage: &str) -> bool {
    matches!(stage, "prod" | "production" | "live")
}

/// A command that gets a project's values without asking again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    /// Id of the project.
    pub project: String,
    /// Name of the stage. Never a protected one.
    pub stage: String,
    /// Which commands the rule covers.
    pub command: CommandScope,
    /// The repository or folder the command must run in. A worktree counts as its repository.
    /// Without this, another repository could name the same project and use its rules.
    pub root: String,
    /// The keys the command gets. A run that wants another key asks again.
    pub keys: BTreeSet<String>,
    /// Whether the command may run with masking switched off.
    pub unmasked: bool,
    /// When the rule was saved, in milliseconds since 1970.
    pub created_at: i64,
}

impl Rule {
    fn validate(&self) -> Result<()> {
        check_project_id(&self.project)?;
        check_stage(&self.stage)?;
        if is_production(&self.stage) {
            return Err(Error::invalid("a production stage is approved every time"));
        }
        self.command.validate()?;
        if !self.root.starts_with('/') || self.root.len() > 4_096 {
            return Err(Error::invalid("the rule's folder is not an absolute path"));
        }

        self.keys.iter().try_for_each(|key| check_key_name(key))
    }
}

/// What the user can change about locking and backups.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Settings {
    /// Minutes without use before everything locks.
    pub env_idle_minutes: u32,
    /// Minutes without use before personal items lock. Never longer than `env_idle_minutes`.
    pub personal_idle_minutes: u32,
    /// Hours after a full unlock in which a PIN or security key is enough.
    pub quick_unlock_hours: u32,
    /// Lock everything when the screen locks.
    pub lock_on_screen_lock: bool,
    /// Lock everything when the computer sleeps.
    pub lock_on_suspend: bool,
    /// Seconds before a copied value leaves the clipboard.
    pub clipboard_seconds: u32,
    /// Seconds before a revealed value is hidden again.
    pub reveal_seconds: u32,
    /// Where "Back up now" writes.
    pub backup_folder: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            env_idle_minutes: 8 * 60,
            personal_idle_minutes: 10,
            quick_unlock_hours: 24,
            lock_on_screen_lock: true,
            lock_on_suspend: true,
            clipboard_seconds: 30,
            reveal_seconds: 30,
            backup_folder: None,
        }
    }
}

impl Settings {
    /// Checks every setting against its range.
    pub fn validate(&self) -> Result<()> {
        let ranges = [
            ("idle time", self.env_idle_minutes, 1, 24 * 60),
            ("personal idle time", self.personal_idle_minutes, 1, 24 * 60),
            ("quick unlock window", self.quick_unlock_hours, 1, 72),
            ("clipboard time", self.clipboard_seconds, 5, 300),
            ("reveal time", self.reveal_seconds, 5, 300),
        ];
        for (what, value, low, high) in ranges {
            if !(low..=high).contains(&value) {
                return Err(Error::invalid(format!("the {what} must be {low} to {high}")));
            }
        }
        if self.personal_idle_minutes > self.env_idle_minutes {
            return Err(Error::invalid(
                "personal items cannot stay open longer than the rest of the vault",
            ));
        }
        if self.backup_folder.as_ref().is_some_and(|folder| !folder.starts_with('/')) {
            return Err(Error::invalid("the backup folder must be an absolute path"));
        }

        Ok(())
    }
}

/// Checks a project id: 1 to 64 lowercase letters, digits, `-`, `_` and `.`, starting with a
/// letter or digit.
pub fn check_project_id(id: &str) -> Result<()> {
    check_slug("project id", id)
}

/// Checks a stage name, which follows the rules of [`check_project_id`].
pub fn check_stage(name: &str) -> Result<()> {
    check_slug("stage name", name)
}

fn check_slug(what: &str, text: &str) -> Result<()> {
    let allowed = |c: u8| matches!(c, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.');
    let starts_well = text.bytes().next().is_some_and(|c| c.is_ascii_alphanumeric());
    if text.len() > 64 || !starts_well || !text.bytes().all(allowed) {
        return Err(Error::invalid(format!(
            "the {what} must be 1 to 64 lowercase letters, digits, dashes, dots or underscores"
        )));
    }

    Ok(())
}

/// Checks the name of an env key.
///
/// Refuses names with which any program loads other code or another program runs. Options of one
/// language, such as `NODE_OPTIONS`, are allowed, because projects set them. The approval of an
/// import names every key.
pub fn check_key_name(name: &str) -> Result<()> {
    const DANGEROUS: [&str; 9] = [
        "PATH",
        "BASH_ENV",
        "ENV",
        "SHELLOPTS",
        "BASHOPTS",
        "IFS",
        "PS4",
        "PROMPT_COMMAND",
        "HOME",
    ];

    let well_formed = name.len() <= 128
        && name.bytes().next().is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_');
    if !well_formed {
        return Err(Error::invalid(
            "a key name has only letters, digits and underscores, and does not start with a digit",
        ));
    }
    if name.starts_with("LD_") || name.starts_with("DYLD_") || DANGEROUS.contains(&name) {
        return Err(Error::invalid(format!("{name} is reserved by the system")));
    }

    Ok(())
}

/// Checks an env value: not too long, and no zero byte, which an environment cannot hold.
pub fn check_value(value: &SecretText) -> Result<()> {
    if value.expose().len() > MAX_VALUE_LEN {
        return Err(Error::invalid("the value is longer than 64 KiB"));
    }
    if value.expose().contains('\0') {
        return Err(Error::invalid("the value contains a zero byte"));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_names_that_change_what_runs_are_refused() {
        for name in ["DATABASE_URL", "_x", "NODE_ENV"] {
            check_key_name(name).unwrap();
        }
        for name in ["", "1A", "A-B", "A B", "A=B", "LD_PRELOAD", "PATH", "BASH_ENV", "É"] {
            assert!(check_key_name(name).is_err(), "{name}");
        }
    }

    #[test]
    fn a_rule_for_production_cannot_be_saved() {
        let rule = |stage: &str| {
            EnvRecord::Rule(Rule {
                project: "demo".into(),
                stage: stage.into(),
                command: CommandScope::of(&["/usr/bin/bun".into(), "dev".into()]),
                root: "/home/demo/app".into(),
                keys: BTreeSet::new(),
                unmasked: false,
                created_at: 0,
            })
        };
        rule("dev").validate().unwrap();
        assert!(rule("prod").validate().is_err());
        assert!(rule("production").validate().is_err());
    }

    #[test]
    fn personal_items_cannot_outlast_the_vault() {
        let settings =
            Settings { env_idle_minutes: 5, personal_idle_minutes: 10, ..Settings::default() };
        assert!(settings.validate().is_err());
        Settings::default().validate().unwrap();
    }
}
