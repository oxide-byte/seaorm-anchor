use serde::{Deserialize, Serialize};
use std::fmt;

/// Why a mnemonic or descriptor was rejected.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum IdentError {
    /// Mnemonics are 2 to 5 characters.
    #[error("a mnemonic must be 2 to 5 characters, found {0}")]
    MnemonicLength(usize),
    /// Mnemonics are ASCII letters and digits, starting with a letter.
    #[error("a mnemonic may only contain ASCII letters and digits and must start with a letter")]
    MnemonicChars,
    /// Descriptors cannot be empty.
    #[error("a descriptor cannot be empty")]
    DescriptorEmpty,
    /// Descriptors are at most 48 characters, so generated names stay within Postgres limits.
    #[error("a descriptor may be at most 48 characters, found {0}")]
    DescriptorTooLong(usize),
    /// Descriptors start with an ASCII letter.
    #[error("a descriptor must start with an ASCII letter")]
    DescriptorStart,
    /// Descriptors are ASCII letters, digits and single underscores, not ending in one.
    #[error(
        "a descriptor may only contain ASCII letters, digits and single underscores, and cannot end with an underscore"
    )]
    DescriptorChars,
}

/// A short, explicit identifier that is part of every physical name (`VS`, `NAM`).
///
/// 2 to 5 ASCII letters or digits, starting with a letter. Stored upper case, so `vs` and
/// `VS` are the same mnemonic.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Mnemonic(String);

impl Mnemonic {
    /// Validate and normalise a mnemonic.
    pub fn new(s: &str) -> Result<Self, IdentError> {
        if !(2..=5).contains(&s.len()) {
            return Err(IdentError::MnemonicLength(s.chars().count()));
        }
        let mut chars = s.chars();
        let first_ok = chars.next().is_some_and(|c| c.is_ascii_alphabetic());
        if !first_ok || !s.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(IdentError::MnemonicChars);
        }
        Ok(Self(s.to_ascii_uppercase()))
    }

    /// The upper-case text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The lower-case form used in physical names.
    pub fn lower(&self) -> String {
        self.0.to_ascii_lowercase()
    }
}

impl TryFrom<String> for Mnemonic {
    type Error = IdentError;
    fn try_from(s: String) -> Result<Self, IdentError> {
        Self::new(&s)
    }
}

impl From<Mnemonic> for String {
    fn from(m: Mnemonic) -> String {
        m.0
    }
}

impl fmt::Display for Mnemonic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A human-readable name (`Vessel`, `isHomePortOf`, `year_built`), kept as written.
///
/// Rule: starts with an ASCII letter, then ASCII letters, digits and single underscores,
/// up to 48 characters. Two descriptors are the same name if their
/// [`snake_case`](Descriptor::snake_case) forms are equal.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Descriptor(String);

impl Descriptor {
    /// Validate a descriptor.
    pub fn new(s: &str) -> Result<Self, IdentError> {
        if s.is_empty() {
            return Err(IdentError::DescriptorEmpty);
        }
        if s.len() > 48 {
            return Err(IdentError::DescriptorTooLong(s.len()));
        }
        if !s.starts_with(|c: char| c.is_ascii_alphabetic()) {
            return Err(IdentError::DescriptorStart);
        }
        if !s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            || s.contains("__")
            || s.ends_with('_')
        {
            return Err(IdentError::DescriptorChars);
        }
        Ok(Self(s.to_owned()))
    }

    /// The descriptor as written.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Lower `snake_case` form (`isHomePortOf` becomes `is_home_port_of`, `HTTPServer`
    /// becomes `http_server`). Used for physical names and to detect collisions.
    pub fn snake_case(&self) -> String {
        let chars: Vec<char> = self.0.chars().collect();
        let mut out = String::with_capacity(chars.len() + 4);
        for (i, &c) in chars.iter().enumerate() {
            if c == '_' {
                out.push('_');
                continue;
            }
            if c.is_ascii_uppercase() && i > 0 {
                let prev = chars[i - 1];
                let next_lower = chars.get(i + 1).is_some_and(|n| n.is_ascii_lowercase());
                let boundary = prev.is_ascii_lowercase()
                    || prev.is_ascii_digit()
                    || (prev.is_ascii_uppercase() && next_lower);
                if boundary {
                    out.push('_');
                }
            }
            out.push(c.to_ascii_lowercase());
        }
        out
    }
}

impl TryFrom<String> for Descriptor {
    type Error = IdentError;
    fn try_from(s: String) -> Result<Self, IdentError> {
        Self::new(&s)
    }
}

impl From<Descriptor> for String {
    fn from(d: Descriptor) -> String {
        d.0
    }
}

impl fmt::Display for Descriptor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mnemonic_rules() {
        assert_eq!(Mnemonic::new("vs").unwrap().as_str(), "VS");
        assert_eq!(Mnemonic::new("NAM").unwrap().lower(), "nam");
        assert_eq!(
            Mnemonic::new("A").unwrap_err(),
            IdentError::MnemonicLength(1)
        );
        assert_eq!(
            Mnemonic::new("ABCDEF").unwrap_err(),
            IdentError::MnemonicLength(6)
        );
        assert_eq!(Mnemonic::new("1AB").unwrap_err(), IdentError::MnemonicChars);
        assert_eq!(Mnemonic::new("A_B").unwrap_err(), IdentError::MnemonicChars);
        assert!(Mnemonic::new("A1").is_ok());
    }

    #[test]
    fn descriptor_rules() {
        for ok in ["Vessel", "isHomePortOf", "year_built", "A", "v2"] {
            assert!(Descriptor::new(ok).is_ok(), "{ok}");
        }
        assert_eq!(
            Descriptor::new("").unwrap_err(),
            IdentError::DescriptorEmpty
        );
        assert_eq!(
            Descriptor::new("1a").unwrap_err(),
            IdentError::DescriptorStart
        );
        assert_eq!(
            Descriptor::new("_a").unwrap_err(),
            IdentError::DescriptorStart
        );
        assert_eq!(
            Descriptor::new("a b").unwrap_err(),
            IdentError::DescriptorChars
        );
        assert_eq!(
            Descriptor::new("a__b").unwrap_err(),
            IdentError::DescriptorChars
        );
        assert_eq!(
            Descriptor::new("a_").unwrap_err(),
            IdentError::DescriptorChars
        );
        assert_eq!(
            Descriptor::new("é").unwrap_err(),
            IdentError::DescriptorStart
        );
        assert_eq!(
            Descriptor::new(&"a".repeat(49)).unwrap_err(),
            IdentError::DescriptorTooLong(49)
        );
    }

    #[test]
    fn snake_case_conversion() {
        let s = |x: &str| Descriptor::new(x).unwrap().snake_case();
        assert_eq!(s("Vessel"), "vessel");
        assert_eq!(s("VesselType"), "vessel_type");
        assert_eq!(s("isHomePortOf"), "is_home_port_of");
        assert_eq!(s("year_built"), "year_built");
        assert_eq!(s("HTTPServer"), "http_server");
        assert_eq!(s("imo2Number"), "imo2_number");
        assert_eq!(s("GBGRY"), "gbgry");
    }

    #[test]
    fn serde_validates() {
        assert!(serde_json::from_str::<Mnemonic>("\"vs\"").is_ok());
        assert!(serde_json::from_str::<Mnemonic>("\"v\"").is_err());
        assert!(serde_json::from_str::<Descriptor>("\"a b\"").is_err());
    }
}
