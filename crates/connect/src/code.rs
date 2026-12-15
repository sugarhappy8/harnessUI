//! Six-digit pairing codes (CN1.3).

use std::fmt;

use rand::Rng;
use thiserror::Error;
use zeroize::Zeroizing;

/// Maximum input length accepted when a user types a 6-digit code (with spaces or dashes).
pub const MAX_CODE_INPUT_CHARS: usize = 16;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CodeError {
    #[error("pairing code input is too long")]
    TooLong,
    #[error("pairing code must contain six digits")]
    InvalidFormat,
}

/// Six ASCII digits (`"000000"`..`"999999"`), redacted in `Debug` and zeroised on drop.
#[derive(Clone, PartialEq, Eq)]
pub struct PairCode(Zeroizing<String>);

impl PairCode {
    /// Generates a cryptographically random 6-digit code.
    #[must_use]
    pub fn generate() -> Self {
        let n: u32 = rand::rng().random_range(0..1_000_000);
        Self(Zeroizing::new(format!("{n:06}")))
    }

    /// Parses user input allowing spaces and dashes (at most 16 chars, exactly 6 ASCII digits).
    pub fn parse(raw: &str) -> Result<Self, CodeError> {
        if raw.chars().count() > MAX_CODE_INPUT_CHARS {
            return Err(CodeError::TooLong);
        }
        let mut digits = String::with_capacity(6);
        for ch in raw.chars() {
            if ch.is_ascii_digit() {
                digits.push(ch);
            } else if ch == ' ' || ch == '-' {
                continue;
            } else {
                return Err(CodeError::InvalidFormat);
            }
        }
        if digits.len() != 6 {
            return Err(CodeError::InvalidFormat);
        }
        Ok(Self(Zeroizing::new(digits)))
    }

    /// The 6 raw digits without spaces (used as the SPAKE2 password).
    #[must_use]
    pub fn as_digits(&self) -> &str {
        &self.0
    }

    /// Display form `"123 456"`.
    #[must_use]
    pub fn formatted(&self) -> String {
        format!("{} {}", &self.0[..3], &self.0[3..])
    }
}

impl fmt::Debug for PairCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PairCode(<redacted>)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn six_digit_code_parses_spaces_and_dashes_and_rejects_junk() {
        let c = PairCode::parse("482 910").unwrap();
        assert_eq!(c.as_digits(), "482910");
        assert_eq!(c.formatted(), "482 910");
        assert_eq!(PairCode::parse("482-910").unwrap().as_digits(), "482910");
        assert!(PairCode::parse("12345").is_err());
        assert!(PairCode::parse("1234567").is_err());
        assert!(PairCode::parse("12345a").is_err());
        assert!(PairCode::parse("1 2 3 4 5 6 7 8 9").is_err());
        assert_eq!(format!("{c:?}"), "PairCode(<redacted>)");
    }

    #[test]
    fn generated_code_is_always_six_digits() {
        for _ in 0..32 {
            let c = PairCode::generate();
            assert_eq!(c.as_digits().len(), 6);
            assert!(c.as_digits().bytes().all(|b| b.is_ascii_digit()));
        }
    }
}
