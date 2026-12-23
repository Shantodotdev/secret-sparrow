//! Memory that holds secret text and is wiped when dropped.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{fmt, io};
use subtle::ConstantTimeEq;
use zeroize::{Zeroize, Zeroizing};

/// A secret string: a password, an env value, a PIN. Wiped when dropped and never printed.
///
/// It serializes to its plain text, because the vault and the socket both carry it that way, so
/// only serialize it into a buffer that is wiped too ([`to_secret_json`]).
#[derive(Clone, Default)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(type = "string"))]
pub struct SecretText(Zeroizing<String>);

impl SecretText {
    /// Takes ownership of the text, so no other copy stays behind.
    pub fn new(text: String) -> Self {
        Self(Zeroizing::new(text))
    }

    /// The plain text. Name it at the call site, so every use of a value is easy to find.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Number of characters, which is what the interface shows as the length.
    pub fn chars(&self) -> usize {
        self.0.chars().count()
    }

    /// Whether there is no text at all.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl From<String> for SecretText {
    fn from(text: String) -> Self {
        Self::new(text)
    }
}

impl From<&str> for SecretText {
    fn from(text: &str) -> Self {
        Self::new(text.to_owned())
    }
}

impl PartialEq for SecretText {
    fn eq(&self, other: &Self) -> bool {
        self.0.as_bytes().ct_eq(other.0.as_bytes()).into()
    }
}

impl Eq for SecretText {}

/// Written by hand so a struct that holds a secret can be printed without it.
impl fmt::Debug for SecretText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretText(hidden)")
    }
}

impl Serialize for SecretText {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for SecretText {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Self::new)
    }
}

/// A growing buffer that wipes the old allocation each time it moves to a larger one.
#[derive(Default)]
struct SecretBuffer(Zeroizing<Vec<u8>>);

impl io::Write for SecretBuffer {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let needed = self.0.len() + data.len();
        if needed > self.0.capacity() {
            let mut larger = Vec::with_capacity(needed.max(self.0.capacity() * 2).max(256));
            larger.extend_from_slice(&self.0);
            // Assigning drops the old Zeroizing vector, which wipes it.
            self.0 = Zeroizing::new(larger);
        }
        self.0.extend_from_slice(data);

        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Serializes to JSON in memory that is wiped when dropped.
pub fn to_secret_json<T: Serialize + ?Sized>(value: &T) -> crate::Result<Zeroizing<Vec<u8>>> {
    let mut buffer = SecretBuffer::default();
    // The error text of serde_json could quote the value, so it is dropped.
    serde_json::to_writer(&mut buffer, value)
        .map_err(|_| crate::Error::invalid("the data could not be written as JSON"))?;

    Ok(buffer.0)
}

/// Wipes a string that briefly held a secret.
pub fn wipe(text: &mut String) {
    text.zeroize();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_output_hides_the_value() {
        let secret = SecretText::from("hunter2-invented");
        assert!(!format!("{secret:?}").contains("hunter2"));
    }

    #[test]
    fn json_survives_growth() {
        let long = SecretText::new("a\"b\n".repeat(5_000));
        let json = to_secret_json(&long).unwrap();
        let back: SecretText = serde_json::from_slice(&json).unwrap();
        assert!(back == long);
    }
}
