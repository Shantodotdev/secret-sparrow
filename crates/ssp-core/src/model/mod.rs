//! What a vault holds. Every type validates itself before it is sealed.

pub mod command;
pub mod env;
pub mod personal;

pub use command::CommandScope;
pub use env::{EnvRecord, EnvSecret, Project, Rule, Settings, Stage};
pub use personal::{Field, FieldKind, ItemKind, PastValue, PersonalItem};

use crate::{Error, Result};

/// Checks that visible text fits its limit and has no control characters.
pub(crate) fn check_text(what: &str, text: &str, max_chars: usize) -> Result<()> {
    if text.chars().count() > max_chars {
        return Err(Error::invalid(format!("the {what} is longer than {max_chars} characters")));
    }
    if text.chars().any(char::is_control) {
        return Err(Error::invalid(format!("the {what} contains control characters")));
    }

    Ok(())
}

/// Like [`check_text`], and refuses text that is empty or only spaces.
pub(crate) fn check_name(what: &str, text: &str, max_chars: usize) -> Result<()> {
    if text.trim().is_empty() {
        return Err(Error::invalid(format!("the {what} is empty")));
    }

    check_text(what, text, max_chars)
}
