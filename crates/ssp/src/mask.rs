//! Replaces secret values in a stream of output with `‹KEY_NAME›`.
//!
//! A value of at least [`MIN_VALUE_CHARS`] characters is found as written, with CRLF line ends,
//! line by line when it has several, escaped for JSON or a shell, percent-encoded, in base64 (also
//! inside a longer encoded string) and in hex. A value may arrive split over any number of reads.
//!
//! Limits. Masking reduces accidents, it does not stop a program that wants to show a value:
//! - A value with anything between its characters, such as terminal colour codes or a line wrap
//!   the program added, is not found.
//! - Other transformations, such as reversing or compressing, are not found.
//! - When the end of one value is the start of another and both are printed as one run, the rest
//!   of the second one stays visible.
//! - [`Masker::idle`] can show at most the first 3 bytes of a value.
//! - The search automaton keeps copies of the patterns that are not wiped when it is dropped.

use aho_corasick::{AhoCorasick, AhoCorasickKind, Input, MatchKind};
use base64::{Engine, engine::general_purpose as base64_engines};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_encode};
use ssp_proto::types::NamedValue;
use std::sync::Arc;
use zeroize::Zeroizing;

/// Shorter values are never masked, because they would hit ordinary text all the time.
pub const MIN_VALUE_CHARS: usize = 6;

/// The shortest line of a value, or middle part of a base64 string, that is searched on its own.
const MIN_PART_LEN: usize = 12;

/// A held start of a value shorter than this is shown when the output pauses.
const IDLE_RELEASE_BELOW: usize = 4;

/// Up to this many bytes of patterns, the search uses a full table of a few megabytes.
const MAX_TABLE_PATTERNS: usize = 32 * 1024;

/// Line width of the `base64` command and of MIME.
const WRAP: usize = 76;

type Bytes = Zeroizing<Vec<u8>>;

/// What is searched for. Shared by the maskers of the output streams.
struct Patterns {
    /// Sorted and without duplicates, so the patterns with a given start are next to each other.
    list: Vec<Bytes>,
    /// For each pattern, what replaces it.
    labels: Vec<Arc<str>>,
    /// `None` without patterns, or when they are too large to search.
    automaton: Option<AhoCorasick>,
    /// Which first two bytes any pattern has, one bit each.
    starts: Vec<u64>,
    /// Which first byte any pattern has.
    first: [bool; 256],
    longest: usize,
}

/// A position in the held text from which a pattern may still be completed.
#[derive(Clone, Copy)]
struct Candidate {
    start: usize,
    /// How many bytes matched so far.
    depth: usize,
    /// The range of patterns that start with those bytes.
    low: usize,
    high: usize,
}

/// Masks one stream.
#[derive(Clone)]
pub struct Masker {
    patterns: Arc<Patterns>,
    /// Text that is held back because a value may continue in the next read.
    held: Bytes,
    /// In order of `start`.
    candidates: Vec<Candidate>,
    /// How many held bytes [`Masker::idle`] has already shown.
    shown: usize,
}

impl Masker {
    /// Builds the search for these values. Of two names with the same value, the first is used.
    ///
    /// Values too large to search for make the masker drop all output, never show it.
    pub fn new(values: &[NamedValue]) -> Self {
        Self {
            patterns: Arc::new(Patterns::new(values)),
            held: Bytes::default(),
            candidates: Vec::new(),
            shown: 0,
        }
    }

    /// Takes the next bytes of the stream and appends what is safe to show to `output`.
    pub fn push(&mut self, input: &[u8], output: &mut Vec<u8>) {
        if self.patterns.list.is_empty() {
            output.extend_from_slice(input);
            return;
        }
        if self.patterns.automaton.is_none() {
            return;
        }

        let old_len = self.held.len();
        grow(&mut self.held, input);
        self.track(old_len);
        self.drain(output, false);
    }

    /// Whether [`Masker::idle`] would show something.
    pub fn pending(&self) -> bool {
        self.held.len() < IDLE_RELEASE_BELOW && self.held.len() > self.shown
    }

    /// Call when the stream pauses: shows a very short held start of a value, so that typed text
    /// does not seem stuck. If the rest of the value follows, it is still replaced.
    pub fn idle(&mut self, output: &mut Vec<u8>) {
        if !self.pending() {
            return;
        }
        output.extend_from_slice(self.held.get(self.shown..).unwrap_or_default());
        self.shown = self.held.len();
    }

    /// Call at the end of the stream: releases what never completed a value.
    pub fn finish(&mut self, output: &mut Vec<u8>) {
        self.drain(output, true);
    }

    /// Moves the candidates over the bytes after `old_len` and adds those that start there.
    fn track(&mut self, old_len: usize) {
        let patterns = &self.patterns;
        let new = self.held.get(old_len..).unwrap_or_default();
        self.candidates.retain_mut(|candidate| patterns.advance(candidate, new));

        // A start further back than the longest pattern cannot still be incomplete.
        let first = old_len.max((self.held.len() + 1).saturating_sub(patterns.longest));
        for start in first..self.held.len() {
            let rest = self.held.get(start..).unwrap_or_default();
            if !patterns.may_start(rest) {
                continue;
            }
            let mut candidate = Candidate { start, depth: 0, low: 0, high: patterns.list.len() };
            if patterns.advance(&mut candidate, rest) {
                self.candidates.push(candidate);
            }
        }
    }

    /// Emits everything up to the first place where a value may still be completed.
    fn drain(&mut self, output: &mut Vec<u8>, finishing: bool) {
        let mut done = 0;
        let mut next_candidate = 0;
        loop {
            while self.candidates.get(next_candidate).is_some_and(|c| c.start < done) {
                next_candidate += 1;
            }
            let hold = match self.candidates.get(next_candidate) {
                Some(candidate) if !finishing => candidate.start,
                _ => self.held.len(),
            };
            if done >= hold {
                break;
            }

            match self.find(done, hold) {
                Some((start, end, label)) => {
                    self.literal(done, start, output);
                    output.extend_from_slice(label.as_bytes());
                    done = end;
                }
                None => {
                    self.literal(done, hold, output);
                    done = hold;
                    break;
                }
            }
        }

        self.forget(done);
    }

    /// The first value that starts at or after `from` and before `before`.
    fn find(&self, from: usize, before: usize) -> Option<(usize, usize, Arc<str>)> {
        let automaton = self.patterns.automaton.as_ref()?;
        let end = self.held.len().min(before + self.patterns.longest);
        let found = automaton.find(Input::new(self.held.as_slice()).span(from..end))?;
        let label = self.patterns.labels.get(found.pattern().as_usize())?;

        (found.start() < before).then(|| (found.start(), found.end(), Arc::clone(label)))
    }

    /// Emits held text as it is, without what was already shown.
    fn literal(&self, from: usize, to: usize, output: &mut Vec<u8>) {
        output.extend_from_slice(self.held.get(from.max(self.shown)..to).unwrap_or_default());
    }

    /// Drops the first `count` held bytes.
    fn forget(&mut self, count: usize) {
        if count == 0 {
            return;
        }
        // Moves the rest to the front and wipes what stays behind it.
        let rest = self.held.len().saturating_sub(count);
        self.held.copy_within(count.., 0);
        self.held.get_mut(rest..).unwrap_or_default().fill(0);
        self.held.truncate(rest);

        self.shown = self.shown.saturating_sub(count);
        self.candidates.retain_mut(|candidate| {
            let kept = candidate.start >= count;
            candidate.start = candidate.start.saturating_sub(count);
            kept
        });
    }
}

/// Appends to a buffer of secret text, wiping the old allocation when it has to move.
fn grow(buffer: &mut Bytes, data: &[u8]) {
    let needed = buffer.len() + data.len();
    if needed > buffer.capacity() {
        let mut larger = Vec::with_capacity(needed.max(buffer.capacity() * 2));
        larger.extend_from_slice(buffer);
        *buffer = Zeroizing::new(larger);
    }
    buffer.extend_from_slice(data);
}

impl Patterns {
    fn new(values: &[NamedValue]) -> Self {
        let mut found: Vec<(Bytes, usize)> = Vec::new();
        for (index, value) in values.iter().enumerate() {
            let text = value.value.expose();
            // Programs often strip the line end or spaces around a value before they print it.
            let trimmed = Some(text.trim()).filter(|trimmed| *trimmed != text);
            for form in [Some(text), trimmed].into_iter().flatten() {
                if form.chars().count() >= MIN_VALUE_CHARS {
                    found.extend(variants(form).into_iter().map(|pattern| (pattern, index)));
                }
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
        found.dedup_by(|later, first| later.0 == first.0);

        let names: Vec<Arc<str>> =
            values.iter().map(|value| format!("‹{}›", value.name).into()).collect();
        let labels =
            found.iter().filter_map(|(_, index)| names.get(*index).map(Arc::clone)).collect();
        let list: Vec<Bytes> = found.into_iter().map(|(pattern, _)| pattern).collect();

        let mut starts = vec![0u64; 1024];
        let mut first = [false; 256];
        for pattern in &list {
            if let [a, b, ..] = pattern.as_slice() {
                let pair = usize::from(u16::from_be_bytes([*a, *b]));
                if let Some(word) = starts.get_mut(pair / 64) {
                    *word |= 1 << (pair % 64);
                }
                if let Some(seen) = first.get_mut(usize::from(*a)) {
                    *seen = true;
                }
            }
        }

        let automaton = (!list.is_empty())
            .then(|| {
                // The full table is several times faster, and small enough for usual values.
                let size: usize = list.iter().map(|pattern| pattern.len()).sum();
                let kind = (size <= MAX_TABLE_PATTERNS).then_some(AhoCorasickKind::DFA);
                AhoCorasick::builder()
                    .match_kind(MatchKind::LeftmostLongest)
                    .kind(kind)
                    .build(list.iter().map(|pattern| pattern.as_slice()))
                    .ok()
            })
            .flatten();
        let longest = list.iter().map(|pattern| pattern.len()).max().unwrap_or(0);

        Self { list, labels, automaton, starts, first, longest }
    }

    /// A cheap test of whether any pattern can start this text.
    fn may_start(&self, text: &[u8]) -> bool {
        match text {
            [a, b, ..] => {
                let pair = usize::from(u16::from_be_bytes([*a, *b]));
                self.starts.get(pair / 64).is_some_and(|word| word & (1 << (pair % 64)) != 0)
            }
            [a] => self.first.get(usize::from(*a)).copied().unwrap_or(false),
            [] => false,
        }
    }

    /// Narrows the candidate by these bytes. False when no longer pattern starts that way.
    fn advance(&self, candidate: &mut Candidate, bytes: &[u8]) -> bool {
        for byte in bytes {
            let range = self.list.get(candidate.low..candidate.high).unwrap_or_default();
            let depth = candidate.depth;
            // A pattern that ends at `depth` gives `None`, which sorts before every byte.
            let below = range.partition_point(|pattern| pattern.get(depth) < Some(byte));
            let through = range.partition_point(|pattern| pattern.get(depth) <= Some(byte));
            candidate.high = candidate.low + through;
            candidate.low += below;
            candidate.depth += 1;

            // The longest of equal starts sorts last.
            let longer = candidate.low < candidate.high
                && self.list.get(candidate.high - 1).is_some_and(|p| p.len() > candidate.depth);
            if !longer {
                return false;
            }
        }

        true
    }
}

/// Every form in which one value is searched for.
fn variants(value: &str) -> Vec<Bytes> {
    let bytes = value.as_bytes();
    let mut all = vec![Zeroizing::new(bytes.to_vec())];

    if value.contains('\n') {
        for line in value.split('\n').map(|line| line.trim_end_matches('\r')) {
            if line.len() >= MIN_PART_LEN {
                all.push(Zeroizing::new(line.as_bytes().to_vec()));
            }
        }
    }
    escaped(value, &mut all);
    percent_encoded(bytes, &mut all);
    base64_encoded(bytes, &mut all);
    hex_encoded(bytes, &mut all);

    // A pseudo-terminal turns `\n` into `\r\n`.
    let crlf: Vec<Bytes> = all.iter().filter(|p| p.contains(&b'\n')).map(|p| to_crlf(p)).collect();
    all.extend(crlf);

    all
}

fn to_crlf(text: &[u8]) -> Bytes {
    let mut out = Zeroizing::new(Vec::with_capacity(text.len() * 2));
    for byte in text {
        if *byte == b'\n' {
            out.push(b'\r');
        }
        out.push(*byte);
    }

    out
}

/// The quoted forms that JSON writers and shells produce.
fn escaped(value: &str, all: &mut Vec<Bytes>) {
    let mut push = |text: Vec<u8>| all.push(Zeroizing::new(text));

    if let Ok(json) = serde_json::to_string(value).map(Zeroizing::new) {
        let inner = json.get(1..json.len().saturating_sub(1)).unwrap_or_default();
        push(inner.as_bytes().to_vec());
        // Some writers escape `/`, some write everything outside ASCII as `\uXXXX`, and some do
        // both.
        let slashed = Zeroizing::new(replace(inner, &[('/', "\\/")]));
        push(slashed.as_bytes().to_vec());
        push(ascii_json(inner).into_bytes());
        push(ascii_json(&slashed).into_bytes());
        // Go and other writers that are safe inside HTML escape `&`, `<` and `>`.
        for text in [inner, slashed.as_str()] {
            for html in [HTML_SAFE_LOWER, HTML_SAFE_UPPER] {
                let safe = Zeroizing::new(replace(text, &html));
                push(safe.as_bytes().to_vec());
                push(ascii_json(&safe).into_bytes());
            }
        }
    }

    // `$'…'`, as bash writes a value with control characters. In the C locale everything outside
    // ASCII is written in octal.
    push(ansi_c(value, false).into_bytes());
    push(ansi_c(value, true).into_bytes());
    // `a\ b\$c`, as `printf %q` writes it otherwise.
    push(backslashed(value).into_bytes());

    // `'…'`, as `set -x` writes it.
    push(replace(value, &[('\'', "'\\''")]).into_bytes());
    // `"…"`, as `declare -p` writes it.
    push(replace(value, &[('\\', "\\\\"), ('"', "\\\""), ('$', "\\$"), ('`', "\\`")]).into_bytes());
}

const HTML_SAFE_LOWER: [(char, &str); 3] = [('&', "\\u0026"), ('<', "\\u003c"), ('>', "\\u003e")];
const HTML_SAFE_UPPER: [(char, &str); 3] = [('&', "\\u0026"), ('<', "\\u003C"), ('>', "\\u003E")];

/// The inside of bash's `$'…'`.
fn ansi_c(value: &str, octal_non_ascii: bool) -> String {
    let mut out = String::with_capacity(value.len() * 4);
    for c in value.chars() {
        let named = match c {
            '\x07' => Some('a'),
            '\x08' => Some('b'),
            '\t' => Some('t'),
            '\n' => Some('n'),
            '\x0b' => Some('v'),
            '\x0c' => Some('f'),
            '\r' => Some('r'),
            '\x1b' => Some('E'),
            '\\' | '\'' => Some(c),
            _ => None,
        };
        if let Some(named) = named {
            out.extend(['\\', named]);
        } else if c.is_ascii_control() || (octal_non_ascii && !c.is_ascii()) {
            for byte in c.encode_utf8(&mut [0; 4]).bytes() {
                out.push_str(&format!("\\{byte:03o}"));
            }
        } else {
            out.push(c);
        }
    }

    out
}

/// Every character that means something to the shell with a backslash before it.
fn backslashed(value: &str) -> String {
    let mut out = String::with_capacity(value.len() * 2);
    let mut previous = None;
    for c in value.chars() {
        let special = " \t\n'\"\\|&;()<>!{}*[?]^$`,".contains(c)
            || (c == '#' && previous.is_none())
            || (c == '~' && matches!(previous, None | Some('=' | ':')));
        if special {
            out.push('\\');
        }
        out.push(c);
        previous = Some(c);
    }

    out
}

fn replace(text: &str, rules: &[(char, &str)]) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for c in text.chars() {
        match rules.iter().find(|(from, _)| *from == c) {
            Some((_, to)) => out.push_str(to),
            None => out.push(c),
        }
    }

    out
}

fn ascii_json(json: &str) -> String {
    let mut out = String::with_capacity(json.len() * 3);
    for c in json.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            for unit in c.encode_utf16(&mut [0; 2]) {
                out.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }

    out
}

fn percent_encoded(value: &[u8], all: &mut Vec<Bytes>) {
    const UNRESERVED: &AsciiSet =
        &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~');
    const PATH: &AsciiSet = &UNRESERVED.remove(b'/');
    const COMPONENT: &AsciiSet =
        &UNRESERVED.remove(b'!').remove(b'*').remove(b'\'').remove(b'(').remove(b')');
    // A space stays here and becomes `+` below.
    const FORM: &AsciiSet =
        &NON_ALPHANUMERIC.remove(b'*').remove(b'-').remove(b'.').remove(b'_').remove(b' ');

    for set in [UNRESERVED, PATH, COMPONENT, FORM] {
        let mut upper = Zeroizing::new(percent_encode(value, set).to_string().into_bytes());
        if std::ptr::eq(set, FORM) {
            upper.iter_mut().filter(|byte| **byte == b' ').for_each(|byte| *byte = b'+');
        }

        let mut lower = upper.clone();
        let mut digits = 0;
        for byte in lower.iter_mut() {
            if *byte == b'%' {
                digits = 2;
            } else if digits > 0 {
                byte.make_ascii_lowercase();
                digits -= 1;
            }
        }
        all.extend([upper, lower]);
    }
}

fn base64_encoded(value: &[u8], all: &mut Vec<Bytes>) {
    let mut whole = |text: String| {
        let text = Zeroizing::new(text.into_bytes());
        if text.len() > WRAP {
            let lines: Vec<&[u8]> = text.chunks(WRAP).collect();
            all.push(Zeroizing::new(lines.join(&b'\n')));
        }
        all.push(text);
    };
    whole(base64_engines::STANDARD.encode(value));
    whole(base64_engines::STANDARD_NO_PAD.encode(value));
    whole(base64_engines::URL_SAFE.encode(value));
    whole(base64_engines::URL_SAFE_NO_PAD.encode(value));

    // Inside a longer string the value can start at any of three offsets. The characters that
    // depend only on the value's own bytes are the same whatever surrounds it.
    for offset in 0..3 {
        let mut shifted = Zeroizing::new(vec![0; offset]);
        grow(&mut shifted, value);
        let first = (offset * 8).div_ceil(6);
        let end = (offset + value.len()) * 8 / 6;
        if end < first + MIN_PART_LEN {
            continue;
        }
        for engine in [base64_engines::STANDARD_NO_PAD, base64_engines::URL_SAFE_NO_PAD] {
            let encoded = Zeroizing::new(engine.encode(shifted.as_slice()));
            if let Some(middle) = encoded.get(first..end) {
                all.push(Zeroizing::new(middle.as_bytes().to_vec()));
            }
        }
    }
}

fn hex_encoded(value: &[u8], all: &mut Vec<Bytes>) {
    for digits in [b"0123456789abcdef", b"0123456789ABCDEF"] {
        let mut out = Zeroizing::new(Vec::with_capacity(value.len() * 2));
        for byte in value {
            out.extend(
                [byte >> 4, byte & 15].iter().filter_map(|nibble| digits.get(usize::from(*nibble))),
            );
        }
        all.push(out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(name: &str, text: &str) -> NamedValue {
        NamedValue { name: name.to_owned(), value: text.into() }
    }

    fn mask(values: &[NamedValue], chunks: &[&[u8]]) -> String {
        let mut masker = Masker::new(values);
        let mut out = Vec::new();
        for chunk in chunks {
            masker.push(chunk, &mut out);
        }
        masker.finish(&mut out);
        String::from_utf8_lossy(&out).into_owned()
    }

    fn one(values: &[NamedValue], text: &str) -> String {
        mask(values, &[text.as_bytes()])
    }

    /// A small repeatable random number source.
    struct Random(u64);

    impl Random {
        fn below(&mut self, limit: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % limit as u64) as usize
        }
    }

    const SECRET: &str = "invented p@ss/w'rd \"x\" $HOME é+=?>>";

    #[test]
    fn every_encoding_is_replaced() {
        let values = [value("API_KEY", SECRET)];
        let std = |text: &str| base64_engines::STANDARD.encode(text);
        let url = |text: &str| base64_engines::URL_SAFE_NO_PAD.encode(text);
        let hex: String = SECRET.bytes().map(|b| format!("{b:02x}")).collect();
        let json = serde_json::to_string(SECRET).unwrap();

        for form in [
            SECRET.to_owned(),
            std(SECRET),
            url(SECRET),
            base64_engines::STANDARD_NO_PAD.encode(SECRET),
            hex.clone(),
            hex.to_uppercase(),
            json.clone(),
            json.replace('é', "\\u00e9").replace('/', "\\/"),
            SECRET.replace('\'', "'\\''"),
            "invented%20p%40ss%2Fw'rd%20%22x%22%20%24HOME%20%C3%A9%2B%3D%3F%3E%3E".to_owned(),
            "invented%20p%40ss%2fw'rd%20%22x%22%20%24HOME%20%c3%a9%2b%3d%3f%3e%3e".to_owned(),
            "invented+p%40ss%2Fw%27rd+%22x%22+%24HOME+%C3%A9%2B%3D%3F%3E%3E".to_owned(),
        ] {
            let out = one(&values, &format!("a {form} b"));
            assert!(out.contains("‹API_KEY›"), "{form} gave {out}");
            assert!(!out.contains(&form), "{form}");
        }
    }

    #[test]
    fn a_value_is_found_without_the_space_around_it() {
        let values = [value("A", "  invented-padded\n"), value("B", "tiny5\n")];

        assert_eq!(one(&values, "[invented-padded]"), "[‹A›]");
        let encoded = base64_engines::STANDARD.encode("invented-padded");
        assert_eq!(one(&values, &encoded), "‹A›");
        assert_eq!(one(&values, "tiny5"), "tiny5");
    }

    #[test]
    fn json_that_is_safe_in_html_is_replaced() {
        let values = [value("A", "invented a&b <c> é/")];
        for form in [
            r"invented a\u0026b \u003cc\u003e é/",
            r"invented a\u0026b \u003Cc\u003E é/",
            r"invented a\u0026b \u003cc\u003e \u00e9\/",
        ] {
            assert_eq!(one(&values, form), "‹A›", "{form}");
        }
    }

    #[test]
    fn what_bash_writes_when_it_quotes_is_replaced() {
        let secrets = [
            "invented a b$c`d\"e'f\\g&h=<i>/é,{x}*?[y]!^|;() ~z",
            "#invented =~ :~ tail",
            "invented one\ninvented\ttwo\x01\x1b' \\ é \"q\"",
        ];
        for secret in secrets {
            let values = [value("A", secret)];
            for locale in ["C", "C.UTF-8"] {
                let output = std::process::Command::new("bash")
                    .args(["-c", r#"printf '[%q]\n' "$V"; printf '[%s]\n' "${V@Q}"; declare -p V"#])
                    .env_clear()
                    .env("LC_ALL", locale)
                    .env("V", secret)
                    .output()
                    .unwrap();
                let shown = one(&values, &String::from_utf8_lossy(&output.stdout));
                assert_eq!(shown.matches("‹A›").count(), 3, "{locale}: {shown}");
                assert!(!shown.contains("invented"), "{locale}: {shown}");
            }
        }
    }

    #[test]
    fn base64_inside_a_longer_string_is_found_at_every_offset() {
        let secret = "invented-token-0123456789";
        let values = [value("TOKEN", secret)];
        for prefix in ["", "u", "us", "use", "user:"] {
            for suffix in ["", "@host", "!"] {
                for engine in [base64_engines::STANDARD, base64_engines::URL_SAFE] {
                    let header = engine.encode(format!("{prefix}{secret}{suffix}"));
                    let out = one(&values, &format!("Authorization: Basic {header}\n"));
                    assert!(out.contains("‹TOKEN›"), "{prefix}|{suffix}: {out}");
                    // Only the characters shared with the neighbours may remain.
                    assert!(out.len() < header.len() + 30 - 20, "{out}");
                }
            }
        }
    }

    #[test]
    fn multi_line_values_are_masked_whole_and_line_by_line() {
        let pem = "-----BEGIN INVENTED KEY-----\nMIIinventedbody0123456789abcdef\nshort\n\
                   -----END INVENTED KEY-----";
        let values = [value("KEY", pem)];

        assert_eq!(one(&values, &format!("<{pem}>")), "<‹KEY›>");
        assert_eq!(one(&values, &format!("<{}>", pem.replace('\n', "\r\n"))), "<‹KEY›>");
        assert_eq!(one(&values, "got MIIinventedbody0123456789abcdef!"), "got ‹KEY›!");
        assert_eq!(one(&values, "a short line"), "a short line");
        let wrapped: Vec<String> = base64_engines::STANDARD
            .encode(pem)
            .as_bytes()
            .chunks(76)
            .map(|line| String::from_utf8(line.to_vec()).unwrap())
            .collect();
        assert_eq!(one(&values, &wrapped.join("\r\n")), "‹KEY›");
    }

    #[test]
    fn overlapping_and_equal_values() {
        let values = [
            value("SHORT", "invented-abc"),
            value("LONG", "invented-abcdef"),
            value("TWIN", "invented-abc"),
            value("TINY", "12345"),
        ];
        assert_eq!(one(&values, "invented-abcdef"), "‹LONG›");
        assert_eq!(one(&values, "invented-abcde."), "‹SHORT›de.");
        assert_eq!(one(&values, "invented-abc"), "‹SHORT›");
        assert_eq!(one(&values, "12345"), "12345");
        assert_eq!(one(&values, "xinvented-invented-abcx"), "xinvented-‹SHORT›x");
    }

    #[test]
    fn bytes_that_are_not_text_pass_unchanged() {
        let mut masker = Masker::new(&[value("A", "invented-abc")]);
        let mut out = Vec::new();
        masker.push(&[0xff, 0, 0xfe], &mut out);
        masker.push(b"invented-abc\xc3", &mut out);
        masker.finish(&mut out);
        assert_eq!(out, [&[0xff, 0, 0xfe][..], "‹A›".as_bytes(), &[0xc3]].concat());
    }

    #[test]
    fn any_split_gives_the_same_result_and_never_shows_a_value() {
        let secrets =
            ["invented-abcabc-1", "invented-abcabc-12345", "abcabcabc", "s3cr3t\nl1ne-two-ok"];
        let values: Vec<NamedValue> =
            secrets.iter().enumerate().map(|(i, s)| value(&format!("K{i}"), s)).collect();
        let mut random = Random(0x5eed);
        let pieces = [
            "invented-",
            "abc",
            "abcabc",
            "-1",
            "2345",
            " ",
            "s3cr3t\n",
            "l1ne-two-ok",
            "x",
            secrets[0],
            secrets[1],
            secrets[3],
        ];

        for round in 0..400 {
            let text: String = (0..30).map(|_| pieces[random.below(pieces.len())]).collect();
            let expected = one(&values, &text);
            let mut rest = text.as_bytes();
            let mut chunks = Vec::new();
            while !rest.is_empty() {
                let limit = if round % 2 == 0 { 3 } else { 40 };
                let take = (random.below(limit) + 1).min(rest.len());
                chunks.push(&rest[..take]);
                rest = &rest[take..];
            }

            assert_eq!(mask(&values, &chunks), expected, "{text:?}");
            for secret in secrets {
                assert!(!expected.contains(secret), "{expected:?} from {text:?}");
            }
        }
    }

    #[test]
    fn idle_shows_at_most_three_bytes_and_still_masks_the_rest() {
        let values = [value("A", "invented-secret")];
        let mut masker = Masker::new(&values);
        let mut out = Vec::new();
        for byte in b"$ invented-secret\n" {
            masker.push(&[*byte], &mut out);
            masker.idle(&mut out);
        }
        masker.finish(&mut out);
        assert_eq!(String::from_utf8(out).unwrap(), "$ inv‹A›\n");

        let mut masker = Masker::new(&values);
        let mut out = Vec::new();
        masker.push(b"in", &mut out);
        assert!(out.is_empty() && masker.pending());
        masker.idle(&mut out);
        assert_eq!(out, b"in");
        masker.push(b"put ok", &mut out);
        masker.finish(&mut out);
        assert_eq!(out, b"input ok");
    }

    #[test]
    fn a_longer_held_start_waits_for_the_end() {
        let mut masker = Masker::new(&[value("A", "invented-secret")]);
        let mut out = Vec::new();
        masker.push(b"see invented-sec", &mut out);
        masker.idle(&mut out);
        assert_eq!(out, b"see ");
        masker.finish(&mut out);
        assert_eq!(out, b"see invented-sec");
    }

    #[test]
    fn held_text_stays_as_small_as_the_longest_pattern() {
        let long = format!("invented-{}", "a".repeat(2_000));
        let values = [value("A", &long), value("B", "aaaaaaaa")];
        let mut masker = Masker::new(&values);
        let limit = masker.patterns.longest;
        let mut out = Vec::new();
        for _ in 0..2_000 {
            masker.push(b"invented-aaaaaaaaaaaaaaaaaaaaaaaaaaaaa", &mut out);
            assert!(masker.held.len() < limit);
            assert!(masker.candidates.len() < limit);
            out.clear();
        }
    }

    #[test]
    fn a_value_of_the_largest_size_split_in_small_reads() {
        let long: String = (0..8_000).map(|i| format!("{i:x}-")).collect();
        let values = [value("BIG", &long[..32_000])];
        let chunks: Vec<&[u8]> = long.as_bytes()[..32_000].chunks(7).collect();
        assert_eq!(mask(&values, &chunks), "‹BIG›");
    }

    #[test]
    #[ignore = "speed: cargo test --release -p ssp speed -- --ignored --nocapture"]
    fn speed() {
        let values: Vec<NamedValue> = (0..40)
            .map(|i| value(&format!("K{i}"), &format!("invented{i:02}-Zm9vYmFyYmF6cXV4-{i:04}")))
            .collect();
        let line = "2026-12-23T10:00:00Z INFO server: GET /api/items?page=2 200 in 14ms (cache)\n";
        let chunk = line.repeat(64 * 1024 / line.len()).into_bytes();
        let mut masker = Masker::new(&values);
        let mut out = Vec::with_capacity(chunk.len() * 2);

        let start = std::time::Instant::now();
        let rounds = 4_000;
        for _ in 0..rounds {
            out.clear();
            masker.push(&chunk, &mut out);
        }
        let speed = (chunk.len() * rounds) as f64 / 1e6 / start.elapsed().as_secs_f64();

        println!("{speed:.0} MB/s with {} patterns", masker.patterns.list.len());

        // The size of a 4096-bit private key in PEM form.
        let mut random = Random(7);
        let line = |random: &mut Random| -> String {
            (0..64).map(|_| char::from(b'A' + random.below(26) as u8)).collect()
        };
        let key: Vec<String> = (0..50).map(|_| line(&mut random)).collect();
        let large = value("PEM", &key.join("\n"));
        for values in [&values[..], std::slice::from_ref(&large)] {
            let start = std::time::Instant::now();
            Masker::new(values);
            println!("built for {} values in {:?}", values.len(), start.elapsed());
        }
        assert!(speed > 200.0);
    }
}
