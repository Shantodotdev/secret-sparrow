//! New random passwords and word passphrases.
//!
//! Every choice comes from the operating system's random source and is uniform. Generating needs
//! no vault and no session.

use crate::{Error, Result, SecretText, crypto::random_bytes};
use zeroize::Zeroizing;

/// The EFF large word list, one word per line.
///
/// "EFF Large Wordlist for Passphrases" by the Electronic Frontier Foundation, used under the
/// Creative Commons Attribution license. The dice numbers are removed and the words are
/// unchanged. Source: <https://www.eff.org/dice>.
const WORD_LIST: &str = include_str!("generator/wordlist.txt");

const LOWERCASE: &str = "abcdefghijklmnopqrstuvwxyz";
const UPPERCASE: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGITS: &str = "0123456789";
/// No quotes, backslash, backtick or space, which many forms and shells mishandle.
const SYMBOLS: &str = "!#$%&*+-.:;=?@^_()[]{},";
/// Characters that look like one another in many fonts.
const AMBIGUOUS: &str = "0Oo1lI";

const LENGTHS: std::ops::RangeInclusive<usize> = 8..=128;
const WORD_COUNTS: std::ops::RangeInclusive<usize> = 3..=12;
const MAX_SEPARATOR_CHARS: usize = 3;

/// What a random password is made of.
#[derive(Clone, Copy, Debug)]
pub struct Characters {
    /// Number of characters, 8 to 128.
    pub length: usize,
    /// Use `a` to `z`.
    pub lowercase: bool,
    /// Use `A` to `Z`.
    pub uppercase: bool,
    /// Use `0` to `9`.
    pub digits: bool,
    /// Use punctuation.
    pub symbols: bool,
    /// Leave out characters that are easy to confuse, such as `0` and `O`.
    pub avoid_ambiguous: bool,
}

/// What a passphrase is made of.
#[derive(Clone, Debug)]
pub struct Words {
    /// Number of words, 3 to 12.
    pub words: usize,
    /// Put between words: up to 3 characters, none of them control characters.
    pub separator: String,
    /// Start every word with a capital letter.
    pub capitalize: bool,
    /// Add one random digit to the end of one random word.
    pub add_digit: bool,
}

/// A random password with at least one character of every chosen set.
///
/// Fails when the length is out of range, no set is chosen or no randomness is available.
pub fn characters(options: &Characters) -> Result<SecretText> {
    if !LENGTHS.contains(&options.length) {
        return Err(Error::invalid("a password has 8 to 128 characters"));
    }

    let sets: Vec<Vec<u8>> = [
        (options.lowercase, LOWERCASE),
        (options.uppercase, UPPERCASE),
        (options.digits, DIGITS),
        (options.symbols, SYMBOLS),
    ]
    .into_iter()
    .filter(|(chosen, _)| *chosen)
    .map(|(_, set)| {
        set.bytes()
            .filter(|byte| !options.avoid_ambiguous || !AMBIGUOUS.as_bytes().contains(byte))
            .collect()
    })
    .collect();
    if sets.is_empty() {
        return Err(Error::invalid("choose at least one kind of character"));
    }

    let alphabet = sets.concat();
    let mut random = Random::new()?;

    // Drawing the whole password again, rather than patching it, keeps every password that has
    // all the sets equally likely.
    loop {
        let mut password = Zeroizing::new(String::with_capacity(options.length));
        for _ in 0..options.length {
            let index = random.below(alphabet.len())?;
            password.extend(alphabet.get(index).copied().map(char::from));
        }

        if sets.iter().all(|set| password.bytes().any(|byte| set.contains(&byte))) {
            return Ok(SecretText::new(std::mem::take(&mut *password)));
        }
    }
}

/// A passphrase of random words from the EFF large list.
///
/// Fails when the word count or separator is out of range or no randomness is available.
pub fn words(options: &Words) -> Result<SecretText> {
    if !WORD_COUNTS.contains(&options.words) {
        return Err(Error::invalid("a passphrase has 3 to 12 words"));
    }
    let separator = options.separator.as_str();
    if separator.chars().count() > MAX_SEPARATOR_CHARS || separator.chars().any(char::is_control) {
        return Err(Error::invalid("the separator is up to 3 printable characters"));
    }

    let list: Vec<&str> = WORD_LIST.lines().collect();
    let mut random = Random::new()?;
    let digit_after = if options.add_digit { Some(random.below(options.words)?) } else { None };

    // Room for the longest possible result, so the text is never moved while it grows.
    let longest = list.iter().map(|word| word.len()).max().unwrap_or_default();
    let capacity = options.words * (longest + separator.len()) + 1;
    let mut phrase = Zeroizing::new(String::with_capacity(capacity));

    for position in 0..options.words {
        if position > 0 {
            phrase.push_str(separator);
        }

        let word = list.get(random.below(list.len())?).copied().unwrap_or_default();
        let mut letters = word.chars();
        if options.capitalize {
            phrase.extend(letters.next().map(|first| first.to_ascii_uppercase()));
        }
        phrase.extend(letters);

        if digit_after == Some(position) {
            let digit = random.below(DIGITS.len())?;
            phrase.extend(DIGITS.chars().nth(digit));
        }
    }

    Ok(SecretText::new(std::mem::take(&mut *phrase)))
}

/// Uniform numbers from blocks of random bytes.
struct Random {
    block: Zeroizing<[u8; 256]>,
    used: usize,
}

impl Random {
    fn new() -> Result<Self> {
        Ok(Self { block: Zeroizing::new(random_bytes()?), used: 0 })
    }

    fn next(&mut self) -> Result<u32> {
        if self.used + 4 > self.block.len() {
            *self = Self::new()?;
        }

        let mut bytes = [0; 4];
        bytes.iter_mut().zip(self.block.iter().skip(self.used)).for_each(|(to, from)| *to = *from);
        self.used += 4;

        Ok(u32::from_le_bytes(bytes))
    }

    /// A number from 0 up to, not including, `limit`.
    fn below(&mut self, limit: usize) -> Result<usize> {
        let limit = u32::try_from(limit)
            .ok()
            .filter(|limit| *limit > 0)
            .ok_or(Error::Crypto("an impossible random range"))?;

        loop {
            if let Some(number) = reduce(self.next()?, limit) {
                return Ok(number as usize);
            }
        }
    }
}

/// Maps a random `u32` into `0..limit` without modulo bias: a draw from the incomplete last
/// stretch of the range is refused. `limit` must not be zero.
fn reduce(draw: u32, limit: u32) -> Option<u32> {
    let whole_stretches = (1_u64 << 32) / u64::from(limit);

    (u64::from(draw) < whole_stretches * u64::from(limit)).then(|| draw % limit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const ALL: Characters = Characters {
        length: 8,
        lowercase: true,
        uppercase: true,
        digits: true,
        symbols: true,
        avoid_ambiguous: false,
    };

    fn phrase(words: usize, separator: &str) -> Words {
        Words { words, separator: separator.into(), capitalize: false, add_digit: false }
    }

    #[test]
    fn every_chosen_set_is_present_and_no_other() {
        for _ in 0..500 {
            let password = characters(&ALL).unwrap();
            let text = password.expose();
            assert_eq!(text.len(), 8);
            for set in [LOWERCASE, UPPERCASE, DIGITS, SYMBOLS] {
                assert!(text.chars().any(|c| set.contains(c)));
            }
        }

        let digits_only = Characters {
            lowercase: false,
            uppercase: false,
            symbols: false,
            avoid_ambiguous: true,
            length: 128,
            ..ALL
        };
        let password = characters(&digits_only).unwrap();
        assert!(password.expose().chars().all(|c| "23456789".contains(c)));
    }

    #[test]
    fn every_character_of_the_alphabet_can_appear() {
        let long = Characters { length: 128, ..ALL };
        let seen: HashSet<char> = (0..100)
            .flat_map(|_| characters(&long).unwrap().expose().chars().collect::<Vec<_>>())
            .collect();

        let expected = LOWERCASE.len() + UPPERCASE.len() + DIGITS.len() + SYMBOLS.len();
        assert_eq!(seen.len(), expected);
    }

    #[test]
    fn the_uneven_end_of_the_random_range_is_refused() {
        // 2^32 is 4 more than a whole number of stretches of 6.
        assert_eq!(reduce(u32::MAX - 4, 6), Some(5));
        assert_eq!(reduce(u32::MAX - 3, 6), None);
        assert_eq!(reduce(u32::MAX, 6), None);
        assert_eq!(reduce(u32::MAX, 8), Some(7));
    }

    #[test]
    fn options_out_of_range_are_refused() {
        let none =
            Characters { lowercase: false, uppercase: false, digits: false, symbols: false, ..ALL };
        for options in [none, Characters { length: 7, ..ALL }, Characters { length: 129, ..ALL }] {
            assert!(characters(&options).is_err());
        }

        for options in [phrase(2, "-"), phrase(13, "-"), phrase(4, "----"), phrase(4, "\n")] {
            assert!(words(&options).is_err());
        }
    }

    #[test]
    fn the_word_list_is_complete() {
        let list: Vec<&str> = WORD_LIST.lines().collect();
        assert_eq!(list.len(), 7776);
        assert_eq!(list.iter().collect::<HashSet<_>>().len(), 7776);
        assert!(list.iter().all(|word| {
            !word.is_empty() && word.bytes().all(|c| c.is_ascii_lowercase() || c == b'-')
        }));
    }

    #[test]
    fn a_passphrase_follows_its_options() {
        let options =
            Words { words: 12, separator: " . ".into(), capitalize: true, add_digit: true };
        let phrase = words(&options).unwrap();
        let parts: Vec<&str> = phrase.expose().split(" . ").collect();

        assert_eq!(parts.len(), 12);
        assert!(parts.iter().all(|part| part.starts_with(|c: char| c.is_ascii_uppercase())));
        assert_eq!(phrase.expose().chars().filter(char::is_ascii_digit).count(), 1);
    }
}
