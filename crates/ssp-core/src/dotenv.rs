//! Reads `.env` files for import.
//!
//! The file is untrusted input. Values are taken as written: no variable is expanded and no
//! command runs. Which key names are allowed is the caller's policy, see
//! [`crate::model::env::check_key_name`].

use crate::{Error, Result, SecretText};
use std::collections::HashMap;
use zeroize::Zeroizing;

const MAX_INPUT_LEN: usize = 1024 * 1024;
const MAX_VALUES: usize = 2_000;

/// What a file held.
#[derive(Debug)]
pub struct Parsed {
    /// Keys and values in the order the keys first appear. A repeated key has its last value.
    pub values: Vec<(String, SecretText)>,
    /// Lines that were not understood, counted from 1.
    pub skipped_lines: Vec<u32>,
}

/// Reads the text of a `.env` file.
///
/// Understands `export`, comments, single quotes (literal), double quotes with `\n`, `\r`, `\t`,
/// `\"`, `\\` and `\$`, quoted values over several lines, unquoted PEM blocks and CRLF. A line it
/// does not understand is reported in [`Parsed::skipped_lines`], and so is a line that looks like
/// a stray piece of base64. Fails when the file is over 1 MiB or holds more than 2000 keys.
pub fn parse(text: &SecretText) -> Result<Parsed> {
    let text = text.expose();
    if text.len() > MAX_INPUT_LEN {
        return Err(Error::invalid("the env file is larger than 1 MiB"));
    }

    let mut rest = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut line = 0;
    let mut values: Vec<(String, SecretText)> = Vec::new();
    let mut positions = HashMap::new();
    let mut skipped_lines = Vec::new();

    while !rest.is_empty() {
        line += 1;
        let (first, after_first) = split_line(rest);
        let content = first.trim_start();
        if content.is_empty() || content.starts_with('#') {
            rest = after_first;
            continue;
        }

        let entry = read_key(content).and_then(|(key, start)| {
            let plain = unquoted(start);
            if is_stray_base64(key, plain) {
                return None;
            }
            let (value, after) = if plain.starts_with(PEM_BEGIN) && !plain.contains(PEM_END) {
                read_pem(plain, after_first)?
            } else {
                // A quoted value may run past this line, so it is read from the rest of the file.
                let start_offset = first.len() - start.len();
                read_value(rest.get(start_offset..).unwrap_or_default())?
            };
            Some((key, value, after))
        });
        let Some((key, value, after)) = entry else {
            skipped_lines.push(line);
            rest = after_first;
            // What is left of a broken PEM block must not turn into keys.
            if content.contains(PEM_BEGIN) {
                rest = skip_pem(rest, &mut line, &mut skipped_lines);
            }
            continue;
        };

        let consumed = rest.get(..rest.len() - after.len()).unwrap_or_default();
        let lines = consumed.bytes().filter(|byte| *byte == b'\n').count();
        // The first of these lines is already counted. The input limit keeps this far from
        // overflowing.
        line += u32::try_from(lines.saturating_sub(1)).unwrap_or_default();
        rest = after;

        if let Some(&position) = positions.get(key) {
            if let Some(entry) = values.get_mut(position) {
                let entry: &mut (String, SecretText) = entry;
                entry.1 = value;
            }
        } else {
            if values.len() == MAX_VALUES {
                return Err(Error::invalid("the env file has more than 2000 keys"));
            }
            positions.insert(key, values.len());
            values.push((key.to_owned(), value));
        }
    }

    Ok(Parsed { values, skipped_lines })
}

/// The first line without its ending, and what follows it.
fn split_line(text: &str) -> (&str, &str) {
    let (line, rest) = text.split_once('\n').unwrap_or((text, ""));

    (line.strip_suffix('\r').unwrap_or(line), rest)
}

const PEM_BEGIN: &str = "-----BEGIN ";
const PEM_END: &str = "-----END ";

/// Whether a line is the padded last line of some base64 text, read as `name=`.
fn is_stray_base64(key: &str, value: &str) -> bool {
    matches!(value, "" | "=")
        && key.len() > 20
        && key.bytes().any(|c| c.is_ascii_lowercase())
        && key.bytes().any(|c| c.is_ascii_uppercase())
        && key.bytes().any(|c| c.is_ascii_digit())
}

fn is_pem_end(line: &str) -> bool {
    line.starts_with(PEM_END) && line.ends_with("-----")
}

/// Whether a line can stand inside a PEM block: base64, a header such as `Proc-Type: ...`, or
/// nothing.
fn is_pem_body(line: &str) -> bool {
    let base64 = line.bytes().all(|c| c.is_ascii_alphanumeric() || b"+/=".contains(&c));
    // Padding ends a line. A PGP checksum starts with `=`.
    let padded =
        !line.trim_end_matches('=').contains('=') || (line.len() == 5 && line.starts_with('='));
    let header = line.split_once(": ").is_some_and(|(name, _)| {
        !name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
    });

    (base64 && padded) || header
}

/// Reads an unquoted PEM block whose first line is `begin`, up to its END line. None when that
/// line does not follow.
fn read_pem<'a>(begin: &str, mut rest: &'a str) -> Option<(SecretText, &'a str)> {
    // Never longer than what is read, so it is not moved while it grows.
    let mut value = Zeroizing::new(String::with_capacity(begin.len() + rest.len()));
    value.push_str(begin);
    while !rest.is_empty() {
        let (line, after) = split_line(rest);
        let line = unquoted(line);
        value.push('\n');
        value.push_str(line);
        rest = after;
        if is_pem_end(line) {
            return Some((SecretText::new(std::mem::take(&mut *value)), rest));
        }
        if !is_pem_body(line) {
            break;
        }
    }

    None
}

/// Passes over the rest of a PEM block that could not be read, and reports its lines.
fn skip_pem<'a>(mut rest: &'a str, line: &mut u32, skipped: &mut Vec<u32>) -> &'a str {
    while !rest.is_empty() {
        let (text, after) = split_line(rest);
        let text = unquoted(text).trim_end_matches(['"', '\'']);
        let ends = is_pem_end(text);
        if !ends && !is_pem_body(text) {
            break;
        }
        *line += 1;
        if !text.is_empty() {
            skipped.push(*line);
        }
        rest = after;
        if ends {
            break;
        }
    }

    rest
}

/// Splits a line into its key and what follows the `=`.
fn read_key(content: &str) -> Option<(&str, &str)> {
    let content = content
        .strip_prefix("export")
        .filter(|after| after.starts_with([' ', '\t']))
        .map_or(content, str::trim_start);
    let (key, value) = content.split_once('=')?;
    let key = key.trim_end();

    let well_formed = key.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_');

    well_formed.then_some((key, value))
}

/// Reads the value that starts `text`, and returns it with the text after its last line. None
/// when a quote is not closed or something other than a comment follows it.
fn read_value(text: &str) -> Option<(SecretText, &str)> {
    let trimmed = text.trim_start_matches([' ', '\t']);
    let Some(quote @ ('"' | '\'')) = trimmed.chars().next() else {
        let (line, rest) = split_line(text);
        return Some((SecretText::from(unquoted(line)), rest));
    };

    let body = trimmed.get(1..)?;
    let end = closing_quote(body, quote)?;
    let (tail, rest) = split_line(body.get(end + 1..)?);
    let tail = tail.trim_start();
    if !tail.is_empty() && !tail.starts_with('#') {
        return None;
    }

    Some((unescape(body.get(..end)?, quote == '"'), rest))
}

/// An unquoted value ends at a `#` that follows a space.
fn unquoted(line: &str) -> &str {
    let mut after_space = false;
    let comment = line.char_indices().find(|(_, c)| {
        let found = *c == '#' && after_space;
        after_space = matches!(c, ' ' | '\t');
        found
    });
    let end = comment.map_or(line.len(), |(index, _)| index);

    line.get(..end).unwrap_or_default().trim_matches([' ', '\t'])
}

/// Where the quoted text ends. Only double quotes can be escaped.
fn closing_quote(body: &str, quote: char) -> Option<usize> {
    let mut escaped = false;

    body.char_indices()
        .find(|(_, c)| {
            let closes = *c == quote && !escaped;
            escaped = quote == '"' && *c == '\\' && !escaped;
            closes
        })
        .map(|(index, _)| index)
}

/// Copies quoted text, turning CRLF into LF and, in double quotes, resolving escapes.
fn unescape(body: &str, escapes: bool) -> SecretText {
    // The result is never longer than the input, so it is not moved while it grows.
    let mut value = Zeroizing::new(String::with_capacity(body.len()));
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' if chars.peek() == Some(&'\n') => {}
            '\\' if escapes => match chars.next() {
                Some('n') => value.push('\n'),
                Some('r') => value.push('\r'),
                Some('t') => value.push('\t'),
                Some(literal @ ('"' | '\\' | '$')) => value.push(literal),
                // Anything else stays as written.
                other => {
                    value.push('\\');
                    value.extend(other);
                }
            },
            other => value.push(other),
        }
    }

    SecretText::new(std::mem::take(&mut *value))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> (Vec<(String, String)>, Vec<u32>) {
        let parsed = parse(&text.into()).unwrap();
        let values = parsed.values.into_iter().map(|(key, value)| (key, value.expose().to_owned()));

        (values.collect(), parsed.skipped_lines)
    }

    fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
        expected.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())).collect()
    }

    #[test]
    fn unquoted_values_and_comments() {
        let text = "\u{feff}# head\r\n\r\nexport A=one # note\r\n B = two#not a note \r\n\
                    C= # only a note\r\nD=#kept\r\nE=$HOME/${A}\r\nexporter=x\r\nF=a=b";
        let expected = [
            ("A", "one"),
            ("B", "two#not a note"),
            ("C", ""),
            ("D", "#kept"),
            ("E", "$HOME/${A}"),
            ("exporter", "x"),
            ("F", "a=b"),
        ];

        assert_eq!(read(text), (pairs(&expected), vec![]));
    }

    #[test]
    fn quoted_values() {
        let text = r##"A='lit \n $X "q" # no' # note
B="a\nb\tc\"d\\e\$f\qg # no"
C="" #note
D="ends with a backslash\\"
"##;
        let expected = [
            ("A", r##"lit \n $X "q" # no"##),
            ("B", "a\nb\tc\"d\\e$f\\qg # no"),
            ("C", ""),
            ("D", "ends with a backslash\\"),
        ];

        assert_eq!(read(text), (pairs(&expected), vec![]));
    }

    #[test]
    fn values_over_several_lines_keep_the_line_numbers_right() {
        let text = "KEY=\"begin\r\ninvented\r\nend\"\r\nB='x\ny'\nbroken line\nC=1\n";
        let expected = [("KEY", "begin\ninvented\nend"), ("B", "x\ny"), ("C", "1")];

        assert_eq!(read(text), (pairs(&expected), vec![6]));
    }

    #[test]
    fn a_missing_quote_loses_only_its_own_line() {
        let text = "A=\"open\nB=\"fine\"\nC='open\nD=2\nE=\"x\" junk\nF=\"end\\\"";
        let expected = [("B", "fine"), ("D", "2")];

        assert_eq!(read(text), (pairs(&expected), vec![1, 3, 5, 6]));
    }

    #[test]
    fn bad_key_names_are_skipped_and_later_values_win() {
        let text = "1A=x\nA-B=x\n=x\nA B=x\nPATH=1\nK=old\nK=new";
        let expected = [("PATH", "1"), ("K", "new")];

        assert_eq!(read(text), (pairs(&expected), vec![1, 2, 3, 4]));
    }

    #[test]
    fn an_unquoted_pem_block_is_one_value() {
        let pem = "-----BEGIN INVENTED KEY-----\nProc-Type: 4,ENCRYPTED\n\n\
                   aW52ZW50ZWQgYm9keSBvZiBhIGtleQ\nQ29udGVudEludmVudGVkRm9yVGVzdA=\n\
                   -----END INVENTED KEY-----";
        let text = format!("KEY={pem}\nNEXT=1\nbroken\n").replace('\n', "\r\n");

        assert_eq!(read(&text), (pairs(&[("KEY", pem), ("NEXT", "1")]), vec![8]));
    }

    #[test]
    fn a_broken_pem_block_makes_no_keys() {
        let body = "aW52ZW50ZWQ\nQ29udGVudEludmVudGVkRm9yVGVzdA=\ndGVzdA==\n";
        for head in ["K=-----BEGIN A KEY-----", "-----BEGIN A KEY-----", "K=\"-----BEGIN A-----"] {
            let text = format!("{head}\n{body}NEXT=1\n");
            assert_eq!(read(&text), (pairs(&[("NEXT", "1")]), vec![1, 2, 3, 4]), "{head}");
        }
        // The END line of a later block is not borrowed.
        let text = "A=-----BEGIN A-----\nB=2\n-----END A-----\n";
        assert_eq!(read(text), (pairs(&[("B", "2")]), vec![1, 3]));
    }

    #[test]
    fn a_stray_padded_base64_line_is_not_a_key() {
        let text = "Q29udGVudEludmVudGVkRm9yVGVzdA=\nQ29udGVudEludmVudGVkRm9yVGVzdA==\n\
                    MY_LONG_SETTING_NAME_2=\nshortName1=\naVeryLongCamelCaseName2=set";
        let expected = [
            ("MY_LONG_SETTING_NAME_2", ""),
            ("shortName1", ""),
            ("aVeryLongCamelCaseName2", "set"),
        ];

        assert_eq!(read(text), (pairs(&expected), vec![1, 2]));
    }

    #[test]
    fn oversized_files_are_refused() {
        let keys = |count: usize| {
            SecretText::new((0..count).map(|number| format!("K{number}=v\n")).collect())
        };
        assert_eq!(parse(&keys(MAX_VALUES)).unwrap().values.len(), MAX_VALUES);
        assert!(parse(&keys(MAX_VALUES + 1)).is_err());
        assert!(parse(&SecretText::new("#".repeat(MAX_INPUT_LEN + 1))).is_err());
    }
}
