//! One-time codes (RFC 6238) from a stored `otpauth` URL or base32 secret.
//!
//! Errors never quote the input, because all of it is secret.

use crate::{Error, Result, SecretText};
use totp_rs::{Algorithm, Builder, Secret, Totp};
use url::form_urlencoded;
use zeroize::Zeroizing;

const URL_START: &str = "otpauth://totp/";
const MAX_INPUT_LEN: usize = 4 * 1024;
/// 80 bits, the shortest secret real services hand out.
const MIN_SECRET_BYTES: usize = 10;
const MAX_SECRET_BYTES: usize = 128;

/// The code for one moment.
#[derive(Clone, Debug)]
pub struct Code {
    /// The digits to type.
    pub code: SecretText,
    /// When the next code takes over, in milliseconds since 1970.
    pub valid_until: i64,
    /// How long each code lasts, in seconds.
    pub period: u32,
}

/// The code at `now_ms`, in milliseconds since 1970.
///
/// Fails when the secret is not one [`check`] accepts or the time is before 1970.
pub fn current(secret: &SecretText, now_ms: i64) -> Result<Code> {
    let totp = read(secret)?;
    let seconds = u64::try_from(now_ms / 1000)
        .ok()
        .filter(|_| now_ms >= 0)
        .ok_or_else(|| Error::invalid("the time is before 1970"))?;

    let period = u32::try_from(totp.step()).map_err(|_| invalid())?;
    let valid_until = i64::try_from(totp.next_step(seconds))
        .ok()
        .and_then(|next| next.checked_mul(1000))
        .ok_or_else(|| Error::invalid("the time is out of range"))?;

    Ok(Code { code: SecretText::new(totp.generate(seconds).to_string()), valid_until, period })
}

/// Checks that codes can be made from this secret.
///
/// Accepts an `otpauth://totp/` URL (SHA1, SHA256 or SHA512, 6 to 8 digits, period 10 to 300
/// seconds) or a bare base32 secret, which gives 6 digits, 30 seconds and SHA1. Spaces, dashes,
/// lowercase and missing padding are fine.
pub fn check(secret: &SecretText) -> Result<()> {
    read(secret).map(drop)
}

fn read(secret: &SecretText) -> Result<Totp> {
    let text = secret.expose().trim();
    if text.len() > MAX_INPUT_LEN {
        return Err(invalid());
    }

    let is_url =
        text.get(..URL_START.len()).is_some_and(|start| start.eq_ignore_ascii_case(URL_START));
    if is_url { read_url(text) } else { Ok(build(decode(text)?, Algorithm::SHA1, 6, 30)) }
}

/// Reads the parameters that change the code. The label and issuer do not, so real-world URLs
/// that disagree about them still work.
fn read_url(url: &str) -> Result<Totp> {
    let without_fragment = url.split('#').next().unwrap_or_default();
    let (_, query) = without_fragment.split_once('?').ok_or_else(invalid)?;

    let mut secret = None;
    let mut algorithm = Algorithm::SHA1;
    let mut digits = 6;
    let mut period = 30;
    for (name, value) in form_urlencoded::parse(query.as_bytes()) {
        // A decoded value is a new copy, which is wiped too.
        let value = Zeroizing::new(value.into_owned());
        match name.as_ref() {
            "secret" if secret.is_none() => secret = Some(decode(&value)?),
            "secret" => return Err(invalid()),
            "algorithm" => {
                algorithm = match value.to_ascii_uppercase().as_str() {
                    "SHA1" => Algorithm::SHA1,
                    "SHA256" => Algorithm::SHA256,
                    "SHA512" => Algorithm::SHA512,
                    _ => return Err(Error::invalid("the code algorithm is not supported")),
                }
            }
            "digits" => {
                digits = value
                    .parse()
                    .ok()
                    .filter(|digits| (6..=8).contains(digits))
                    .ok_or_else(|| Error::invalid("a code has 6 to 8 digits"))?;
            }
            "period" => {
                period = value
                    .parse()
                    .ok()
                    .filter(|period| (10..=300).contains(period))
                    .ok_or_else(|| Error::invalid("a code lasts 10 to 300 seconds"))?;
            }
            _ => {}
        }
    }

    Ok(build(secret.ok_or_else(invalid)?, algorithm, digits, period))
}

fn decode(text: &str) -> Result<Secret> {
    let mut compact = Zeroizing::new(String::with_capacity(text.len()));
    compact.extend(
        text.chars().filter(|c| !c.is_whitespace() && *c != '-').map(|c| c.to_ascii_uppercase()),
    );
    let digits = compact.trim_end_matches('=');

    // A last block of 1, 3 or 6 characters cannot come from whole bytes, so something is missing.
    if !digits.bytes().all(|c| c.is_ascii_uppercase() || (b'2'..=b'7').contains(&c))
        || matches!(digits.len() % 8, 1 | 3 | 6)
    {
        return Err(invalid());
    }

    let secret = Secret::try_from_base32(digits).map_err(|_| invalid())?;
    if !(MIN_SECRET_BYTES..=MAX_SECRET_BYTES).contains(&secret.as_bytes().len()) {
        return Err(invalid());
    }

    Ok(secret)
}

/// The unchecked build, because the checked one refuses the 80 bit secrets many services use.
/// Every parameter is validated before it gets here.
fn build(secret: Secret, algorithm: Algorithm, digits: u8, period: u64) -> Totp {
    Builder::new()
        .with_algorithm(algorithm)
        .with_digits(digits)
        .with_step_duration(period)
        .with_secret(secret)
        .build_noncompliant()
}

fn invalid() -> Error {
    Error::invalid("this is not a usable one-time code secret")
}

#[cfg(test)]
mod tests {
    use super::*;

    // The secrets of RFC 6238, appendix B: "1234567890" repeated to the length of the hash.
    const SHA1: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
    const SHA256: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZA====";
    const SHA512: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ\
                          GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNA=";

    fn url(secret: &str, rest: &str) -> SecretText {
        SecretText::new(format!("otpauth://totp/Invented:demo?secret={secret}{rest}"))
    }

    fn code(secret: &SecretText, seconds: i64) -> String {
        current(secret, seconds * 1000).unwrap().code.expose().to_owned()
    }

    #[test]
    fn codes_match_rfc_6238() {
        let sha1 = url(SHA1, "&digits=8&issuer=Another");
        let sha256 = url(SHA256, "&digits=8&algorithm=SHA256");
        let sha512 = url(SHA512, "&digits=8&algorithm=sha512");

        for (seconds, expected) in [
            (59, ["94287082", "46119246", "90693936"]),
            (1_111_111_109, ["07081804", "68084774", "25091201"]),
            (20_000_000_000, ["65353130", "77737706", "47863826"]),
        ] {
            let codes = [&sha1, &sha256, &sha512].map(|secret| code(secret, seconds));
            assert_eq!(codes, expected);
        }
    }

    #[test]
    fn a_loosely_typed_bare_secret_works() {
        let loose = SecretText::from(" gezd gnbv-gy3t qojq gezd gnbv gy3t qojq ");
        assert_eq!(code(&loose, 59), "287082");
    }

    #[test]
    fn a_short_secret_and_another_period_work() {
        let short = url("GEZDGNBVGY3TQOJQ", "&period=60");
        let now = current(&short, 119_999).unwrap();
        assert_eq!((now.valid_until, now.period), (120_000, 60));
        assert_eq!(now.code.expose().len(), 6);
        assert_ne!(current(&short, 120_000).unwrap().code, now.code);
    }

    #[test]
    fn unusable_secrets_are_refused_without_quoting_them() {
        let refused = [
            SecretText::from(""),
            SecretText::from("GEZDGNBV"),
            SecretText::from("not-base32-0189!"),
            SecretText::from("GEZDGNBVGY3TQOJQG"),
            SecretText::new("A".repeat(5_000)),
            SecretText::from("otpauth://totp/demo"),
            SecretText::from("otpauth://hotp/demo?secret=GEZDGNBVGY3TQOJQ"),
            url(SHA1, "&digits=10"),
            url(SHA1, "&digits=5"),
            url(SHA1, "&period=0"),
            url(SHA1, "&period=301"),
            url(SHA1, "&algorithm=MD5"),
            url(SHA1, "&secret=GEZDGNBVGY3TQOJQ"),
        ];
        for secret in refused {
            let error = check(&secret).unwrap_err().to_string();
            assert!(!error.contains("GEZD") && !error.contains("base32-0189"), "{error}");
        }

        assert!(current(&SecretText::from(SHA1), -1).is_err());
    }
}
