//! Public token prefixes, which may be shown next to a masked value.

use crate::SecretText;

/// Prefixes that services publish to say what kind of token follows. None of them is secret.
const PREFIXES: &[&str] = &[
    // Payments and webhooks.
    "sk_live_",
    "sk_test_",
    "pk_live_",
    "pk_test_",
    "rk_live_",
    "rk_test_",
    "whsec_",
    // Code hosts and package registries.
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "github_pat_",
    "glpat-",
    "gldt-",
    "npm_",
    "pypi-",
    "dckr_pat_",
    // Cloud and hosting.
    "AKIA",
    "ASIA",
    "AIza",
    "GOCSPX-",
    "ya29.",
    "dop_v1_",
    "doo_v1_",
    "sbp_",
    "sb_secret_",
    "sb_publishable_",
    // AI services.
    "sk-",
    "sk-ant-",
    "sk-proj-",
    "sk-svcacct-",
    "hf_",
    "gsk_",
    "r8_",
    // Chat, mail and other services.
    "xoxb-",
    "xoxp-",
    "xapp-",
    "re_",
    "SG.",
    "shpat_",
    "shpss_",
    "lin_api_",
    "figd_",
    "ntn_",
    "sntrys_",
];

/// Fewer characters than this after a prefix would make up too much of the whole value.
const MIN_REST_CHARS: usize = 12;

/// The longest known prefix of the value, when at least 12 characters follow it.
pub fn known_prefix(value: &SecretText) -> Option<&'static str> {
    let value = value.expose();

    PREFIXES
        .iter()
        .copied()
        .filter(|prefix| {
            value
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.chars().nth(MIN_REST_CHARS - 1).is_some())
        })
        .max_by_key(|prefix| prefix.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(prefix: &str, rest: &str) -> Option<&'static str> {
        known_prefix(&SecretText::new(format!("{prefix}{rest}")))
    }

    #[test]
    fn the_longest_prefix_wins() {
        assert_eq!(found("sk-ant-", "invented-value"), Some("sk-ant-"));
        assert_eq!(found("sk-", "invented-value"), Some("sk-"));
        assert_eq!(found("github_pat_", "invented-value"), Some("github_pat_"));
    }

    #[test]
    fn a_short_rest_shows_nothing() {
        assert_eq!(found("ghp_", "elevenchars"), None);
        assert_eq!(found("ghp_", "twelve-chars"), Some("ghp_"));
        // The shorter prefix still leaves enough behind it.
        assert_eq!(found("sk-ant-", "invented"), Some("sk-"));
    }

    #[test]
    fn other_starts_are_not_shown() {
        for value in [
            "postgres://demo:invented-password@localhost/app",
            "https://example.invalid/invented",
            "invented ghp_ in the middle of a value",
            "",
        ] {
            assert_eq!(known_prefix(&value.into()), None);
        }
    }
}
