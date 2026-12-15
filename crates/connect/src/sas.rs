//! Four-digit pairing check code (`NN NN`) derived from the TLS connection exporter (CN1.3).

use std::fmt;

use iroh::endpoint::Connection;
use thiserror::Error;

use crate::identity::DeviceId;

/// TLS exporter label for the 4-digit pairing check code (connect-p1.md 3.3).
pub const CHECK_CODE_LABEL: &[u8] = b"harnessui pair check v1";

#[derive(Debug, Error)]
#[error("failed to export TLS keying material for check code")]
pub struct CheckCodeError;

/// Four-digit check code shown on both computers during pairing (`"47 19"`).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct CheckCode(u16);

impl CheckCode {
    /// Computes the check code from 4 TLS exporter bytes (`big-endian u32 % 10_000`).
    #[must_use]
    pub fn from_exporter_bytes(bytes: [u8; 4]) -> Self {
        let value = (u32::from_be_bytes(bytes) % 10_000) as u16;
        Self(value)
    }

    /// Derives the check code directly from a completed QUIC/TLS 1.3 connection.
    pub fn from_connection(
        conn: &Connection,
        host_id: &DeviceId,
        guest_id: &DeviceId,
    ) -> Result<Self, CheckCodeError> {
        let mut ctx = [0u8; 64];
        ctx[..32].copy_from_slice(host_id.as_bytes());
        ctx[32..].copy_from_slice(guest_id.as_bytes());
        let mut out = [0u8; 4];
        conn.export_keying_material(&mut out, CHECK_CODE_LABEL, &ctx)
            .map_err(|_| CheckCodeError)?;
        Ok(Self::from_exporter_bytes(out))
    }

    /// Formats as `"NN NN"` (for example `"47 19"` or `"00 05"`).
    #[must_use]
    pub fn formatted(self) -> String {
        format!("{:02} {:02}", self.0 / 100, self.0 % 100)
    }
}

impl fmt::Debug for CheckCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CheckCode({})", self.formatted())
    }
}

impl fmt::Display for CheckCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.formatted())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_code_formats_with_leading_zeros() {
        assert_eq!(
            CheckCode::from_exporter_bytes([0, 0, 0, 5]).formatted(),
            "00 05"
        );
        assert_eq!(
            CheckCode::from_exporter_bytes(4719u32.to_be_bytes()).formatted(),
            "47 19"
        );
        assert_eq!(
            CheckCode::from_exporter_bytes(14_719u32.to_be_bytes()).formatted(),
            "47 19"
        );
    }
}
