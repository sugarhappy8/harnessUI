//! Pairing QR payload format `HUI1-<BASE32_NOPAD>` (connect-p1.md 3.3, CN1.3).

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use data_encoding::BASE32_NOPAD;
use thiserror::Error;
use zeroize::Zeroizing;

use crate::identity::DeviceId;
use crate::limits::{MAX_QR_ADDRS, MAX_QR_TEXT_CHARS};
use crate::route::is_lan_advertisable;

/// Version 1 QR text prefix.
pub const QR_PREFIX_V1: &str = "HUI1-";
/// Payload binary format version.
pub const QR_VERSION: u8 = 1;
/// Relay flag bit (bit 0); must be 0 in Phase 1 (OD-11b).
pub const FLAG_RELAY: u8 = 0x01;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PayloadError {
    #[error("not a harnessUI pairing code")]
    WrongPrefix,
    #[error("this code comes from a newer harnessUI (version {0})")]
    NewerVersion(u8),
    #[error("unsupported pairing code flags ({0:#x})")]
    UnsupportedFlags(u8),
    #[error("too many addresses in pairing code ({0})")]
    TooManyAddresses(usize),
    #[error("invalid address family ({0})")]
    InvalidFamily(u8),
    #[error("pairing code is truncated")]
    Truncated,
    #[error("pairing code has unexpected trailing bytes")]
    TrailingBytes,
    #[error("pairing code is not valid base32")]
    BadEncoding,
    #[error("pairing code is too long")]
    TooLong,
    #[error("pairing code contains an invalid device id")]
    InvalidDeviceId,
}

/// Decoded version-1 QR pairing payload.
#[derive(Clone, PartialEq, Eq)]
pub struct QrPayload {
    pub host_id: DeviceId,
    pub secret: Zeroizing<[u8; 16]>,
    pub expires_at: u32,
    pub addrs: Vec<SocketAddr>,
}

impl fmt::Debug for QrPayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("QrPayload")
            .field("host_id", &self.host_id)
            .field("secret", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .field("addrs", &self.addrs)
            .finish()
    }
}

impl QrPayload {
    /// Builds a payload keeping only private, CGNAT, IPv6 ULA and IPv6 link-local addresses,
    /// IPv4 first, at most [`MAX_QR_ADDRS`] (4). Never embeds public addresses or names.
    #[must_use]
    pub fn new(
        host_id: DeviceId,
        secret: [u8; 16],
        expires_at: u32,
        candidates: Vec<SocketAddr>,
    ) -> Self {
        Self::build(host_id, secret, expires_at, candidates, false)
    }

    /// Same as [`Self::new`], optionally allowing loopback addresses (`127.0.0.1` / `::1`) for
    /// in-process / loopback integration tests. Public addresses are still never included.
    #[must_use]
    pub fn new_with_loopback(
        host_id: DeviceId,
        secret: [u8; 16],
        expires_at: u32,
        candidates: Vec<SocketAddr>,
    ) -> Self {
        Self::build(host_id, secret, expires_at, candidates, true)
    }

    fn build(
        host_id: DeviceId,
        secret: [u8; 16],
        expires_at: u32,
        candidates: Vec<SocketAddr>,
        allow_loopback: bool,
    ) -> Self {
        let allowed = |addr: &SocketAddr| {
            addr.port() != 0
                && (is_lan_advertisable(addr.ip()) || (allow_loopback && addr.ip().is_loopback()))
        };
        let mut v4 = Vec::new();
        let mut v6 = Vec::new();
        for addr in candidates {
            if !allowed(&addr) {
                continue;
            }
            match addr {
                SocketAddr::V4(_) if !v4.contains(&addr) => v4.push(addr),
                SocketAddr::V6(_) if !v6.contains(&addr) => v6.push(addr),
                _ => {}
            }
        }
        v4.extend(v6);
        v4.truncate(MAX_QR_ADDRS);
        Self {
            host_id,
            secret: Zeroizing::new(secret),
            expires_at,
            addrs: v4,
        }
    }

    /// Encodes as `HUI1-<RFC 4648 uppercase base32 without padding>` (alphanumeric QR mode).
    #[must_use]
    pub fn encode(&self) -> String {
        let mut bytes = Vec::with_capacity(55 + self.addrs.len() * 19);
        bytes.push(QR_VERSION);
        bytes.extend_from_slice(self.host_id.as_bytes());
        bytes.extend_from_slice(&*self.secret);
        bytes.extend_from_slice(&self.expires_at.to_be_bytes());
        bytes.push(0); // flags: bit 0 (relay) and all reserved bits are 0
        let count = self.addrs.len().min(MAX_QR_ADDRS);
        bytes.push(count as u8);
        for addr in self.addrs.iter().take(count) {
            match addr.ip() {
                IpAddr::V4(ip) => {
                    bytes.push(4);
                    bytes.extend_from_slice(&ip.octets());
                }
                IpAddr::V6(ip) => {
                    bytes.push(6);
                    bytes.extend_from_slice(&ip.octets());
                }
            }
            bytes.extend_from_slice(&addr.port().to_be_bytes());
        }
        format!("{QR_PREFIX_V1}{}", BASE32_NOPAD.encode(&bytes))
    }

    /// Decodes a QR string, distinguishing a newer `HUI<n>-` version from unrelated text.
    pub fn decode(text: &str) -> Result<Self, PayloadError> {
        let text = text.trim();
        if text.len() > MAX_QR_TEXT_CHARS {
            return Err(PayloadError::TooLong);
        }
        if let Some(rest) = text.strip_prefix("HUI") {
            let Some((ver_str, body)) = rest.split_once('-') else {
                return Err(PayloadError::WrongPrefix);
            };
            let ver: u8 = ver_str.parse().map_err(|_| PayloadError::WrongPrefix)?;
            if ver > QR_VERSION {
                return Err(PayloadError::NewerVersion(ver));
            }
            if ver != QR_VERSION {
                return Err(PayloadError::WrongPrefix);
            }
            return Self::decode_bytes(
                &BASE32_NOPAD
                    .decode(body.as_bytes())
                    .map_err(|_| PayloadError::BadEncoding)?,
            );
        }
        Err(PayloadError::WrongPrefix)
    }

    fn decode_bytes(bytes: &[u8]) -> Result<Self, PayloadError> {
        // Minimum header: 1 (ver) + 32 (id) + 16 (secret) + 4 (expiry) + 1 (flags) + 1 (count) = 55
        if bytes.len() < 55 {
            return Err(PayloadError::Truncated);
        }
        let ver = bytes[0];
        if ver > QR_VERSION {
            return Err(PayloadError::NewerVersion(ver));
        }
        if ver != QR_VERSION {
            return Err(PayloadError::WrongPrefix);
        }
        let mut id_bytes = [0u8; 32];
        id_bytes.copy_from_slice(&bytes[1..33]);
        iroh::EndpointId::from_bytes(&id_bytes).map_err(|_| PayloadError::InvalidDeviceId)?;
        let host_id = DeviceId::from_bytes(id_bytes);

        let mut secret = [0u8; 16];
        secret.copy_from_slice(&bytes[33..49]);

        let expires_at = u32::from_be_bytes([bytes[49], bytes[50], bytes[51], bytes[52]]);
        let flags = bytes[53];
        if flags != 0 {
            return Err(PayloadError::UnsupportedFlags(flags));
        }
        let addr_count = usize::from(bytes[54]);
        if addr_count > MAX_QR_ADDRS {
            return Err(PayloadError::TooManyAddresses(addr_count));
        }

        let mut cursor = 55usize;
        let mut addrs = Vec::with_capacity(addr_count);
        for _ in 0..addr_count {
            if cursor >= bytes.len() {
                return Err(PayloadError::Truncated);
            }
            let family = bytes[cursor];
            cursor += 1;
            let ip = match family {
                4 => {
                    if cursor + 6 > bytes.len() {
                        return Err(PayloadError::Truncated);
                    }
                    let ip = Ipv4Addr::new(
                        bytes[cursor],
                        bytes[cursor + 1],
                        bytes[cursor + 2],
                        bytes[cursor + 3],
                    );
                    cursor += 4;
                    IpAddr::V4(ip)
                }
                6 => {
                    if cursor + 18 > bytes.len() {
                        return Err(PayloadError::Truncated);
                    }
                    let mut octets = [0u8; 16];
                    octets.copy_from_slice(&bytes[cursor..cursor + 16]);
                    cursor += 16;
                    IpAddr::V6(Ipv6Addr::from(octets))
                }
                other => return Err(PayloadError::InvalidFamily(other)),
            };
            let port = u16::from_be_bytes([bytes[cursor], bytes[cursor + 1]]);
            cursor += 2;
            addrs.push(SocketAddr::new(ip, port));
        }

        if cursor != bytes.len() {
            return Err(PayloadError::TrailingBytes);
        }

        Ok(Self {
            host_id,
            secret: Zeroizing::new(secret),
            expires_at,
            addrs,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::DeviceKey;
    use proptest::prelude::*;

    #[test]
    fn qr_payload_round_trips_with_zero_and_four_addresses() {
        let host_id = DeviceKey::generate().device_id();
        let secret = [0xab; 16];
        let zero = QrPayload::new(host_id, secret, 1_800_000_000, vec![]);
        let zero_text = zero.encode();
        assert!(zero_text.starts_with(QR_PREFIX_V1));
        assert_eq!(QrPayload::decode(&zero_text).unwrap(), zero);

        let four_v6: Vec<SocketAddr> = vec![
            "[fd00::1]:50001".parse().unwrap(),
            "[fd00::2]:50002".parse().unwrap(),
            "[fe80::3]:50003".parse().unwrap(),
            "[fc12::4]:50004".parse().unwrap(),
        ];
        let full = QrPayload::new(host_id, secret, 1_800_000_300, four_v6.clone());
        let full_text = full.encode();
        // Longest case fits comfortably under 220 alphanumeric chars (QR v10 level M).
        assert!(
            full_text.len() <= 225,
            "expected <= 225 chars, got {}",
            full_text.len()
        );
        let decoded = QrPayload::decode(&full_text).unwrap();
        assert_eq!(decoded.addrs, four_v6);
        assert_eq!(decoded, full);
    }

    #[test]
    fn more_than_four_addresses_are_refused_and_encoding_keeps_four() {
        let host_id = DeviceKey::generate().device_id();
        let candidates: Vec<SocketAddr> = vec![
            "8.8.8.8:50000".parse().unwrap(),      // public -> dropped
            "[fd00::1]:50001".parse().unwrap(),    // ULA v6
            "192.168.1.10:50002".parse().unwrap(), // private v4 (kept first)
            "10.0.0.5:50003".parse().unwrap(),     // private v4
            "100.64.1.2:50004".parse().unwrap(),   // CGNAT v4
            "[fe80::2]:50005".parse().unwrap(),    // link-local v6
            "172.16.0.9:50006".parse().unwrap(),   // private v4 (4th v4)
        ];
        let payload = QrPayload::new(host_id, [1u8; 16], 1_800_000_000, candidates);
        assert_eq!(payload.addrs.len(), 4);
        assert!(payload.addrs.iter().all(|a| a.is_ipv4()));
        assert!(
            !payload
                .addrs
                .iter()
                .any(|a| a.ip().to_string() == "8.8.8.8")
        );

        // Craft raw payload claiming 5 addresses -> refused.
        let mut raw = vec![QR_VERSION];
        raw.extend_from_slice(host_id.as_bytes());
        raw.extend_from_slice(&[1u8; 16]);
        raw.extend_from_slice(&1_800_000_000u32.to_be_bytes());
        raw.push(0); // flags
        raw.push(5); // 5 addresses!
        for i in 1u8..=5 {
            raw.push(4);
            raw.extend_from_slice(&[192, 168, 1, i]);
            raw.extend_from_slice(&50000u16.to_be_bytes());
        }
        let text = format!("{QR_PREFIX_V1}{}", BASE32_NOPAD.encode(&raw));
        assert_eq!(
            QrPayload::decode(&text),
            Err(PayloadError::TooManyAddresses(5))
        );
    }

    #[test]
    fn a_qr_from_a_newer_app_says_so() {
        assert_eq!(
            QrPayload::decode("HUI2-ABCDEF"),
            Err(PayloadError::NewerVersion(2))
        );
        // Relay flag set -> refused.
        let host_id = DeviceKey::generate().device_id();
        let mut raw = vec![QR_VERSION];
        raw.extend_from_slice(host_id.as_bytes());
        raw.extend_from_slice(&[2u8; 16]);
        raw.extend_from_slice(&1_800_000_000u32.to_be_bytes());
        raw.push(FLAG_RELAY);
        raw.push(0);
        let text = format!("{QR_PREFIX_V1}{}", BASE32_NOPAD.encode(&raw));
        assert_eq!(
            QrPayload::decode(&text),
            Err(PayloadError::UnsupportedFlags(FLAG_RELAY))
        );
    }

    #[test]
    fn malformed_variants_are_refused() {
        assert_eq!(
            QrPayload::decode("https://example.com"),
            Err(PayloadError::WrongPrefix)
        );
        assert_eq!(
            QrPayload::decode("HUI1-!!!"),
            Err(PayloadError::BadEncoding)
        );
        assert_eq!(QrPayload::decode("HUI1-AA"), Err(PayloadError::Truncated));

        // Trailing bytes refused.
        let host_id = DeviceKey::generate().device_id();
        let mut raw = vec![QR_VERSION];
        raw.extend_from_slice(host_id.as_bytes());
        raw.extend_from_slice(&[3u8; 16]);
        raw.extend_from_slice(&1_800_000_000u32.to_be_bytes());
        raw.push(0);
        raw.push(0);
        raw.push(0x99); // trailing byte
        let text = format!("{QR_PREFIX_V1}{}", BASE32_NOPAD.encode(&raw));
        assert_eq!(QrPayload::decode(&text), Err(PayloadError::TrailingBytes));
    }

    proptest! {
        #[test]
        fn payload_decode_never_panics(input in ".{0,350}") {
            let _ = QrPayload::decode(&input);
        }
    }
}
