//! What is printed: escaped text, tables, JSON, dates and failures.

use serde::Serialize;
use ssp_proto::{ErrorCode, ProtoError};
use std::{
    env,
    fmt::Write as _,
    io::{IsTerminal, Write},
};

/// A command that did not succeed: the exit code and one message for stderr.
#[derive(Debug)]
pub struct Failure {
    pub code: u8,
    pub message: String,
}

impl Failure {
    /// An ordinary error, exit code 1.
    pub fn new(message: impl Into<String>) -> Self {
        Self { code: 1, message: message.into() }
    }

    /// A wrong use of the command line, exit code 2.
    pub fn usage(message: impl Into<String>) -> Self {
        Self { code: 2, message: message.into() }
    }
}

impl From<ProtoError> for Failure {
    fn from(error: ProtoError) -> Self {
        match error.code {
            ErrorCode::Locked | ErrorCode::PersonalLocked | ErrorCode::NeedsSession => Self {
                code: 3,
                message: "Secret Sparrow is locked. Unlock it in the app, then try again."
                    .to_owned(),
            },
            ErrorCode::Denied | ErrorCode::TimedOut => {
                Self { code: 4, message: clip(&error.message, 300) }
            }
            ErrorCode::NoVault => Self::new("there is no vault yet. Create one in the app."),
            _ => Self::new(clip(&error.message, 300)),
        }
    }
}

impl From<ssp_core::Error> for Failure {
    fn from(error: ssp_core::Error) -> Self {
        Self::new(escape(&error.to_string()))
    }
}

/// Whether a character could move the cursor, hide text or reorder it on screen.
fn is_unsafe(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}')
}

/// Text from outside, made safe to print: control and direction characters are written out.
pub fn escape(text: &str) -> String {
    let mut safe = String::with_capacity(text.len());
    for c in text.chars() {
        if is_unsafe(c) {
            safe.extend(c.escape_unicode());
        } else {
            safe.push(c);
        }
    }

    safe
}

/// [`escape`], cut to `max` characters with a mark that says so.
pub fn clip(text: &str, max: usize) -> String {
    let safe = escape(text);
    if safe.chars().count() <= max {
        return safe;
    }

    safe.chars().take(max).chain("...".chars()).collect()
}

/// Writes a line to stdout. A closed pipe, as in `ssp ls | head`, is not an error.
pub fn say(line: &str) {
    let _ = writeln!(std::io::stdout(), "{line}");
}

/// Writes a line to stderr.
pub fn note(line: &str) {
    let _ = writeln!(std::io::stderr(), "{line}");
}

/// Prints a value as JSON. Direction characters are written as `\u` escapes, which mean the same.
pub fn json(value: &impl Serialize) -> Result<(), Failure> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|_| Failure::new("the answer could not be written as JSON"))?;

    let mut safe = String::with_capacity(text.len());
    for c in text.chars() {
        // Line breaks and indentation belong to the layout. Inside strings they are escaped.
        if c != '\n' && is_unsafe(c) {
            for unit in c.encode_utf16(&mut [0; 2]) {
                let _ = write!(safe, "\\u{unit:04x}");
            }
        } else {
            safe.push(c);
        }
    }
    say(&safe);

    Ok(())
}

/// Prints aligned columns. The header is bold only on a terminal without `NO_COLOR`.
pub fn table(headers: &[&str], rows: &[Vec<String>]) {
    let color = std::io::stdout().is_terminal()
        && env::var_os("NO_COLOR").is_none_or(|value| value.is_empty());
    let mut widths: Vec<usize> = headers.iter().map(|title| title.chars().count()).collect();
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }

    let line = |cells: &mut dyn Iterator<Item = &str>| {
        let mut text = String::new();
        for (cell, width) in cells.zip(&widths) {
            let _ = write!(text, "{cell:<width$}  ");
        }
        text.trim_end().to_owned()
    };

    let title = line(&mut headers.iter().copied());
    say(&if color { format!("\x1b[1m{title}\x1b[0m") } else { title });
    for row in rows {
        say(&line(&mut row.iter().map(String::as_str)));
    }
}

/// The UTC date of a time in milliseconds since 1970, as `2026-12-23`.
pub fn date(millis: i64) -> String {
    // Howard Hinnant's civil-from-days, with years that start in March.
    let days = millis.div_euclid(86_400_000).clamp(-700_000, 2_900_000) + 719_468;
    let era = days.div_euclid(146_097);
    let of_era = days.rem_euclid(146_097);
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);

    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_from_outside_cannot_drive_the_terminal() {
        let hostile = "a\x1b[2J\r\n\u{202e}b\u{9b}";
        let safe = escape(hostile);
        assert!(!safe.chars().any(is_unsafe), "{safe}");
        assert!(safe.starts_with("a\\u{1b}[2J"));
        assert_eq!(clip("abcdef", 3), "abc...");
    }

    #[test]
    fn dates_cross_leap_days_and_years() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(951_782_400_000), "2000-02-29");
        assert_eq!(date(1_798_761_599_000), "2026-12-31");
        assert_eq!(date(1_798_761_600_000), "2027-01-01");
    }
}
