//! How hard a password is to guess, estimated with zxcvbn.

use crate::SecretText;

/// Only the start of a password is looked at, so an unusual long input cannot use up time. A
/// password whose first 48 characters are strong is strong.
const MAX_CHARS: usize = 48;
/// Limit on the words from the caller that count as easy guesses.
const MAX_CONTEXT: usize = 32;

/// The estimate for one password.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Strength {
    /// 0 (guessed at once) to 4 (very hard to guess). Below 3 is weak.
    pub score: u8,
    /// Time to guess it from a stolen, slowly hashed copy, in plain words.
    pub crack_time: String,
    /// One sentence on what to improve. None for a strong password.
    pub advice: Option<String>,
}

/// Estimates a password. `context` holds words an attacker would try first, such as the user
/// name or the site. Only the first 48 characters count.
pub fn estimate(password: &SecretText, context: &[&str]) -> Strength {
    let context: Vec<&str> = context.iter().take(MAX_CONTEXT).map(|word| start_of(word)).collect();
    let entropy = zxcvbn::zxcvbn(start_of(password.expose()), &context);

    // The fixed texts of zxcvbn never quote the password.
    let advice = entropy.feedback().and_then(|feedback| {
        let warning = feedback.warning().map(|warning| warning.to_string());
        let text = warning.or_else(|| feedback.suggestions().first().map(ToString::to_string))?;

        Some(text.split_inclusive(". ").next()?.trim_end().to_owned())
    });

    Strength {
        score: u8::from(entropy.score()),
        crack_time: entropy.crack_times().offline_slow_hashing_1e4_per_second().to_string(),
        advice,
    }
}

fn start_of(text: &str) -> &str {
    let end = text.char_indices().nth(MAX_CHARS).map_or(text.len(), |(index, _)| index);

    text.get(..end).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weak_and_strong_passwords_are_told_apart() {
        let weak = estimate(&"password1".into(), &[]);
        assert_eq!(weak.score, 0);
        assert!(weak.advice.is_some());

        let strong = estimate(&"vQ7#mz!Lr2@pXw9$Tk4&".into(), &[]);
        assert_eq!(strong.score, 4);
        assert_eq!(strong.crack_time, "centuries");
        assert_eq!(strong.advice, None);
    }

    #[test]
    fn words_from_the_context_count_as_guesses() {
        let password = SecretText::from("quillfeatherstone");
        let alone = estimate(&password, &[]);
        let known = estimate(&password, &["QuillFeatherstone"]);

        assert!(known.score < alone.score);
    }

    #[test]
    fn only_the_start_counts() {
        let start = "a".repeat(MAX_CHARS);
        let long = SecretText::new(format!("{start}{}", "Zq8!é".repeat(20_000)));

        assert_eq!(estimate(&long, &[]), estimate(&start.into(), &[]));
    }
}
