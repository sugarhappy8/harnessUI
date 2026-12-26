//! Pairing QR payload format `HUI1-<BASE32_NOPAD>` (connect-p1.md 3.3, CN1.3).

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use data_encoding::BASE32_NOPAD;
use thiserror::Error;
use zeroize::Zeroizing;

use crate::identity::DeviceId;
use crate::limits::{MAX_QR_ADDRS, QR_TEXT_MAX, RELAY_URL_MAX};
use crate::relay::validate_advertised_relay_url;
use crate::route::is_lan_advertisable;

/// Version 1 QR text prefix.
pub const QR_PREFIX_V1: &str = "HUI1-";
/// Payload binary format version.
pub const QR_VERSION: u8 = 1;
/// Relay flag bit (bit 0); set when a relay URL follows the address list (CN2.2).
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
    #[error("invalid relay address in pairing code")]
    InvalidRelayUrl,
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
    pub relay: Option<String>,
}

impl fmt::Debug for QrPayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("QrPayload")
            .field("host_id", &self.host_id)
            .field("secret", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .field("addrs", &self.addrs)
            .field("relay", &self.relay)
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
        Self::build(host_id, secret, expires_at, candidates, None, false)
    }

    /// Same as [`Self::new`] with an optional validated relay URL (`CN2.2`).
    #[must_use]
    pub fn new_with_relay(
        host_id: DeviceId,
        secret: [u8; 16],
        expires_at: u32,
        candidates: Vec<SocketAddr>,
        relay: Option<String>,
    ) -> Self {
        Self::build(host_id, secret, expires_at, candidates, relay, false)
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
        Self::build(host_id, secret, expires_at, candidates, None, true)
    }

    /// Same as [`Self::new_with_loopback`] with an optional relay URL (used in test-relay suites).
    #[must_use]
    pub fn new_with_loopback_and_relay(
        host_id: DeviceId,
        secret: [u8; 16],
        expires_at: u32,
        candidates: Vec<SocketAddr>,
        relay: Option<String>,
    ) -> Self {
        Self::build(host_id, secret, expires_at, candidates, relay, true)
    }

    fn build(
        host_id: DeviceId,
        secret: [u8; 16],
        expires_at: u32,
        candidates: Vec<SocketAddr>,
        relay: Option<String>,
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

        // Keep only relay URLs fitting the 100-byte limit; trim addresses (v6 dropped first)
        // so the encoded `HUI1-...` text stays within QR_TEXT_MAX (311 chars, QR v10 level M).
        let clean_relay = relay.filter(|u| !u.is_empty() && u.len() <= RELAY_URL_MAX);
        let mut payload = Self {
            host_id,
            secret: Zeroizing::new(secret),
            expires_at,
            addrs: v4,
            relay: clean_relay,
        };
        while payload.encoded_len() > QR_TEXT_MAX && !payload.addrs.is_empty() {
            payload.addrs.pop();
        }
        payload
    }

    fn encoded_len(&self) -> usize {
        self.encode_bytes().len().div_ceil(5) * 8
            - match self.encode_bytes().len() % 5 {
                0 => 0,
                1 => 6,
                2 => 4,
                3 => 3,
                4 => 1,
                _ => 0,
            }
            + QR_PREFIX_V1.len()
    }

    fn encode_bytes(&self) -> Vec<u8> {
        let relay_bytes = self
            .relay
            .as_deref()
            .filter(|u| !u.is_empty() && u.len() <= RELAY_URL_MAX)
            .map(str::as_bytes);
        let mut bytes =
            Vec::with_capacity(55 + self.addrs.len() * 19 + relay_bytes.map_or(0, |r| 1 + r.len()));
        bytes.push(QR_VERSION);
        bytes.extend_from_slice(self.host_id.as_bytes());
        bytes.extend_from_slice(&*self.secret);
        bytes.extend_from_slice(&self.expires_at.to_be_bytes());
        bytes.push(if relay_bytes.is_some() { FLAG_RELAY } else { 0 });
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
        if let Some(rb) = relay_bytes {
            bytes.push(rb.len() as u8);
            bytes.extend_from_slice(rb);
        }
        bytes
    }

    /// Encodes as `HUI1-<RFC 4648 uppercase base32 without padding>` (alphanumeric QR mode).
    #[must_use]
    pub fn encode(&self) -> String {
        let bytes = self.encode_bytes();
        format!("{QR_PREFIX_V1}{}", BASE32_NOPAD.encode(&bytes))
    }

    /// Decodes a QR string, distinguishing a newer `HUI<n>-` version from unrelated text.
    /// Rejects non-LAN-advertisable addresses (public, unspecified, loopback, multicast) and port 0.
    pub fn decode(text: &str) -> Result<Self, PayloadError> {
        Self::decode_inner(text, false, false)
    }

    /// Decodes a QR string for a node explicitly bound to `BindMode::Loopback`, permitting
    /// loopback socket addresses while still rejecting public/unspecified/multicast/port-0
    /// addresses and enforcing production relay URL rules.
    pub(crate) fn decode_with_loopback(text: &str) -> Result<Self, PayloadError> {
        Self::decode_inner(text, true, false)
    }

    /// Test-only decoder allowing loopback IP relay URLs from `iroh::test_utils::run_relay_server()`.
    #[cfg(test)]
    pub fn decode_allowing_test_relay(text: &str) -> Result<Self, PayloadError> {
        Self::decode_inner(text, true, true)
    }

    fn decode_inner(
        text: &str,
        allow_loopback: bool,
        allow_test_relay: bool,
    ) -> Result<Self, PayloadError> {
        let text = text.trim();
        if text.len() > QR_TEXT_MAX {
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
                allow_loopback,
                allow_test_relay,
            );
        }
        Err(PayloadError::WrongPrefix)
    }

    fn decode_bytes(
        bytes: &[u8],
        allow_loopback: bool,
        allow_test_relay: bool,
    ) -> Result<Self, PayloadError> {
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
        if (flags & !FLAG_RELAY) != 0 {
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
            let addr = SocketAddr::new(ip, port);
            if addr.port() != 0
                && (is_lan_advertisable(addr.ip()) || (allow_loopback && addr.ip().is_loopback()))
            {
                addrs.push(addr);
            }
        }

        let relay = if (flags & FLAG_RELAY) != 0 {
            if cursor >= bytes.len() {
                return Err(PayloadError::Truncated);
            }
            let len = usize::from(bytes[cursor]);
            cursor += 1;
            if len == 0 || len > RELAY_URL_MAX {
                return Err(PayloadError::InvalidRelayUrl);
            }
            if cursor + len > bytes.len() {
                return Err(PayloadError::Truncated);
            }
            let raw = std::str::from_utf8(&bytes[cursor..cursor + len])
                .map_err(|_| PayloadError::InvalidRelayUrl)?;
            cursor += len;
            let clean = if allow_test_relay {
                #[cfg(test)]
                {
                    crate::relay::validate_test_relay_url(raw)
                        .map_err(|_| PayloadError::InvalidRelayUrl)?
                }
                #[cfg(not(test))]
                {
                    validate_advertised_relay_url(raw).map_err(|_| PayloadError::InvalidRelayUrl)?
                }
            } else {
                validate_advertised_relay_url(raw).map_err(|_| PayloadError::InvalidRelayUrl)?
            };
            Some(clean)
        } else {
            None
        };

        if cursor != bytes.len() {
            return Err(PayloadError::TrailingBytes);
        }

        Ok(Self {
            host_id,
            secret: Zeroizing::new(secret),
            expires_at,
            addrs,
            relay,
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
        // Longest case fits comfortably under 225 alphanumeric chars (QR v10 level M).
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
    fn qr_payload_with_a_relay_url_round_trips() {
        let host_id = DeviceKey::generate().device_id();
        let secret = [0x42; 16];
        let relay = "https://use1-1.relay.n0.iroh.link".to_owned();
        let payload = QrPayload::new_with_relay(
            host_id,
            secret,
            1_800_000_300,
            vec!["192.168.1.42:50000".parse().unwrap()],
            Some(relay.clone()),
        );
        let text = payload.encode();
        assert!(text.len() <= QR_TEXT_MAX, "got {} chars", text.len());
        let decoded = QrPayload::decode(&text).unwrap();
        assert_eq!(decoded.relay.as_deref(), Some(relay.as_str()));
        assert_eq!(decoded.addrs, payload.addrs);
        assert_eq!(decoded, payload);
    }

    #[test]
    fn the_qr_text_with_a_relay_url_fits_version_10() {
        let host_id = DeviceKey::generate().device_id();
        // Maximum-length 100-byte own-relay URL + 4 wide IPv6 addresses: addresses are trimmed
        // so the QR text always stays <= 311 chars (QR version 10 level M alphanumeric).
        let long_relay = format!("https://{}.example.com", "r".repeat(80));
        assert_eq!(long_relay.len(), RELAY_URL_MAX);
        let addrs: Vec<SocketAddr> = vec![
            "192.168.1.10:50000".parse().unwrap(),
            "[fd00::1]:50001".parse().unwrap(),
            "[fd00::2]:50002".parse().unwrap(),
            "[fe80::3]:50003".parse().unwrap(),
        ];
        let payload = QrPayload::new_with_relay(
            host_id,
            [9u8; 16],
            1_800_000_300,
            addrs,
            Some(long_relay.clone()),
        );
        let text = payload.encode();
        assert!(
            text.len() <= QR_TEXT_MAX,
            "QR text must fit version 10 (<= {QR_TEXT_MAX}), got {}",
            text.len()
        );
        let decoded = QrPayload::decode(&text).unwrap();
        assert_eq!(decoded.relay.as_deref(), Some(long_relay.as_str()));
        // QR matrix encodes cleanly within version 10 (57x57 modules).
        let qr = crate::qr::encode_qr(&text).unwrap();
        assert!(
            qr.size <= 57,
            "expected QR <= version 10 (57), got {}",
            qr.size
        );
    }

    #[test]
    fn the_code_never_holds_a_public_address() {
        let host_id = DeviceKey::generate().device_id();
        let candidates: Vec<SocketAddr> = vec![
            "8.8.8.8:50000".parse().unwrap(),
            "[2606:4700:4700::1111]:50001".parse().unwrap(),
            "192.168.1.10:50002".parse().unwrap(),
        ];
        let payload = QrPayload::new_with_relay(
            host_id,
            [7u8; 16],
            1_800_000_000,
            candidates,
            Some("https://euc1-1.relay.n0.iroh.link".into()),
        );
        assert_eq!(payload.addrs, vec!["192.168.1.10:50002".parse().unwrap()]);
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
    fn unknown_flag_bits_are_refused_and_a_relay_needs_an_https_address() {
        assert_eq!(
            QrPayload::decode("HUI2-ABCDEF"),
            Err(PayloadError::NewerVersion(2))
        );
        let host_id = DeviceKey::generate().device_id();
        // Unknown flag bit 1 -> refused.
        for bit in 1u8..8 {
            let mut raw = vec![QR_VERSION];
            raw.extend_from_slice(host_id.as_bytes());
            raw.extend_from_slice(&[2u8; 16]);
            raw.extend_from_slice(&1_800_000_000u32.to_be_bytes());
            raw.push(1u8 << bit);
            raw.push(0);
            let text = format!("{QR_PREFIX_V1}{}", BASE32_NOPAD.encode(&raw));
            assert_eq!(
                QrPayload::decode(&text),
                Err(PayloadError::UnsupportedFlags(1u8 << bit))
            );
        }

        // FLAG_RELAY with missing relay bytes -> truncated.
        let mut trunc = vec![QR_VERSION];
        trunc.extend_from_slice(host_id.as_bytes());
        trunc.extend_from_slice(&[2u8; 16]);
        trunc.extend_from_slice(&1_800_000_000u32.to_be_bytes());
        trunc.push(FLAG_RELAY);
        trunc.push(0);
        let trunc_text = format!("{QR_PREFIX_V1}{}", BASE32_NOPAD.encode(&trunc));
        assert_eq!(QrPayload::decode(&trunc_text), Err(PayloadError::Truncated));

        // FLAG_RELAY with http:// URL -> InvalidRelayUrl.
        let mut bad = trunc.clone();
        let http = b"http://relay.example.com";
        bad.push(http.len() as u8);
        bad.extend_from_slice(http);
        let bad_text = format!("{QR_PREFIX_V1}{}", BASE32_NOPAD.encode(&bad));
        assert_eq!(
            QrPayload::decode(&bad_text),
            Err(PayloadError::InvalidRelayUrl)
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

    #[test]
    fn decode_filters_disallowed_addresses() {
        let host_id = DeviceKey::generate().device_id();
        let mut raw = vec![QR_VERSION];
        raw.extend_from_slice(host_id.as_bytes());
        raw.extend_from_slice(&[5u8; 16]);
        raw.extend_from_slice(&1_800_000_000u32.to_be_bytes());
        raw.push(0); // flags
        raw.push(4); // 4 crafted addresses
        // 1. Public IP -> dropped
        raw.push(4);
        raw.extend_from_slice(&[198, 51, 100, 1]);
        raw.extend_from_slice(&443u16.to_be_bytes());
        // 2. Port 0 private IP -> dropped
        raw.push(4);
        raw.extend_from_slice(&[192, 168, 1, 10]);
        raw.extend_from_slice(&0u16.to_be_bytes());
        // 3. Loopback -> dropped by QrPayload::decode
        raw.push(4);
        raw.extend_from_slice(&[127, 0, 0, 1]);
        raw.extend_from_slice(&50000u16.to_be_bytes());
        // 4. Valid private LAN IP -> kept
        raw.push(4);
        raw.extend_from_slice(&[192, 168, 1, 20]);
        raw.extend_from_slice(&51234u16.to_be_bytes());
        let text = format!("{QR_PREFIX_V1}{}", BASE32_NOPAD.encode(&raw));
        let decoded = QrPayload::decode(&text).unwrap();
        assert_eq!(decoded.addrs, vec!["192.168.1.20:51234".parse().unwrap()]);
        let decoded_test = QrPayload::decode_allowing_test_relay(&text).unwrap();
        assert_eq!(
            decoded_test.addrs,
            vec![
                "127.0.0.1:50000".parse().unwrap(),
                "192.168.1.20:51234".parse().unwrap(),
            ]
        );
    }

    proptest! {
        #[test]
        fn payload_decode_never_panics(input in ".{0,350}") {
            let _ = QrPayload::decode(&input);
        }
    }
}
