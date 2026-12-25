//! Device identity, zeroised keys, name sanitisation, and pure storage/pending models (CN1.2).

use std::fmt;
use std::net::SocketAddr;
use std::str::FromStr;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STD;
use data_encoding::BASE32_NOPAD;
use iroh::{EndpointId, SecretKey};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use zeroize::Zeroizing;

use crate::limits::{
    DEFAULT_AUTO_STOP_MINUTES, MAX_DEVICE_NAME_CHARS, MAX_PAIRED_DEVICES, MAX_SAVED_ADDRS,
};

/// Fallback name when a received or configured computer name is empty after cleaning.
pub const FALLBACK_COMPUTER_NAME: &str = "Your other computer";

/// Valid choices for host auto-stop minutes (1 hour, 1 day, or never).
pub const ALLOWED_AUTO_STOP_MINUTES: [u32; 3] = [60, 1440, 0];

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum IdentityError {
    #[error("invalid device id")]
    InvalidDeviceId,
    #[error("invalid secret key")]
    InvalidSecretKey,
    #[error("invalid pair key")]
    InvalidPairKey,
}

/// 32-byte Ed25519 public key identifying one harnessUI installation.
///
/// Stored as 64 lowercase hex characters (`to_hex`) and announced in pairing TXT records as
/// 52 unpadded uppercase RFC 4648 base32 characters (`to_base32`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeviceId([u8; 32]);

impl DeviceId {
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// 64 lowercase hexadecimal characters (for settings storage and keychain lookup).
    #[must_use]
    pub fn to_hex(&self) -> String {
        let mut out = String::with_capacity(64);
        for b in &self.0 {
            use fmt::Write as _;
            let _ = write!(&mut out, "{b:02x}");
        }
        out
    }

    /// First 8 lowercase hex characters (used in audit rows and non-secret logs).
    #[must_use]
    pub fn short_hex(&self) -> String {
        let mut out = String::with_capacity(8);
        for b in &self.0[..4] {
            use fmt::Write as _;
            let _ = write!(&mut out, "{b:02x}");
        }
        out
    }

    /// Parses 64 hexadecimal characters (case-insensitive) and validates it as an iroh `EndpointId`.
    pub fn from_hex(s: &str) -> Result<Self, IdentityError> {
        let s = s.trim();
        if s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(IdentityError::InvalidDeviceId);
        }
        let mut bytes = [0u8; 32];
        for (i, slot) in bytes.iter_mut().enumerate() {
            *slot = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16)
                .map_err(|_| IdentityError::InvalidDeviceId)?;
        }
        EndpointId::from_bytes(&bytes).map_err(|_| IdentityError::InvalidDeviceId)?;
        Ok(Self(bytes))
    }

    /// 52 uppercase RFC 4648 base32 characters without padding (used in pairing mDNS TXT).
    #[must_use]
    pub fn to_base32(&self) -> String {
        BASE32_NOPAD.encode(&self.0)
    }

    /// Parses 52 unpadded RFC 4648 base32 characters (case-insensitive) and validates it.
    pub fn from_base32(s: &str) -> Result<Self, IdentityError> {
        let upper = s.trim().to_ascii_uppercase();
        if upper.len() != 52 {
            return Err(IdentityError::InvalidDeviceId);
        }
        let decoded = BASE32_NOPAD
            .decode(upper.as_bytes())
            .map_err(|_| IdentityError::InvalidDeviceId)?;
        let bytes: [u8; 32] = decoded
            .try_into()
            .map_err(|_| IdentityError::InvalidDeviceId)?;
        EndpointId::from_bytes(&bytes).map_err(|_| IdentityError::InvalidDeviceId)?;
        Ok(Self(bytes))
    }

    /// Converts to `iroh::EndpointId`.
    #[must_use]
    pub fn to_endpoint_id(&self) -> EndpointId {
        EndpointId::from_bytes(&self.0).expect("DeviceId always holds a valid Ed25519 key")
    }

    /// Constructs from `iroh::EndpointId`.
    #[must_use]
    pub fn from_endpoint_id(id: EndpointId) -> Self {
        Self(*id.as_bytes())
    }
}

impl fmt::Debug for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DeviceId({}…)", self.short_hex())
    }
}

impl fmt::Display for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl From<EndpointId> for DeviceId {
    fn from(id: EndpointId) -> Self {
        Self::from_endpoint_id(id)
    }
}

impl From<DeviceId> for EndpointId {
    fn from(id: DeviceId) -> Self {
        id.to_endpoint_id()
    }
}

impl Serialize for DeviceId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for DeviceId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Self::from_hex(&s).map_err(serde::de::Error::custom)
    }
}

/// 32-byte Ed25519 device secret key held in zeroised memory; `Debug` never prints key bytes.
#[derive(Clone)]
pub struct DeviceKey {
    bytes: Zeroizing<[u8; 32]>,
}

impl DeviceKey {
    /// Generates a fresh random Ed25519 device key.
    #[must_use]
    pub fn generate() -> Self {
        let mut bytes = Zeroizing::new([0u8; 32]);
        rand::rng().fill_bytes(&mut *bytes);
        Self { bytes }
    }

    /// Wraps 32 raw secret key bytes.
    #[must_use]
    pub fn from_bytes(raw: [u8; 32]) -> Self {
        Self {
            bytes: Zeroizing::new(raw),
        }
    }

    /// Encodes as 44-character standard base64 for OS keychain storage (`connect.device-key`).
    #[must_use]
    pub fn to_base64(&self) -> Zeroizing<String> {
        Zeroizing::new(BASE64_STD.encode(*self.bytes))
    }

    /// Decodes from 44-character standard base64 read from the OS keychain.
    pub fn from_base64(text: &str) -> Result<Self, IdentityError> {
        let trimmed = text.trim();
        if trimmed.len() != 44 {
            return Err(IdentityError::InvalidSecretKey);
        }
        let raw = BASE64_STD
            .decode(trimmed.as_bytes())
            .map_err(|_| IdentityError::InvalidSecretKey)?;
        let arr: [u8; 32] = raw
            .try_into()
            .map_err(|_| IdentityError::InvalidSecretKey)?;
        Ok(Self::from_bytes(arr))
    }

    /// Converts to `iroh::SecretKey`.
    #[must_use]
    pub fn to_iroh_secret_key(&self) -> SecretKey {
        SecretKey::from_bytes(&self.bytes)
    }

    /// Public `DeviceId` corresponding to this secret key.
    #[must_use]
    pub fn device_id(&self) -> DeviceId {
        DeviceId::from_endpoint_id(self.to_iroh_secret_key().public())
    }
}

impl fmt::Debug for DeviceKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceKey")
            .field("id", &self.device_id().short_hex())
            .field("secret", &"<redacted>")
            .finish()
    }
}

/// 32-byte shared secret derived at pairing, used exclusively to compute blinded mDNS names.
#[derive(Clone, PartialEq, Eq)]
pub struct PairKey(Zeroizing<[u8; 32]>);

impl PairKey {
    #[must_use]
    pub fn from_bytes(raw: [u8; 32]) -> Self {
        Self(Zeroizing::new(raw))
    }

    #[must_use]
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    #[must_use]
    pub fn to_base64(&self) -> Zeroizing<String> {
        Zeroizing::new(BASE64_STD.encode(*self.0))
    }

    pub fn from_base64(text: &str) -> Result<Self, IdentityError> {
        let trimmed = text.trim();
        let raw = BASE64_STD
            .decode(trimmed.as_bytes())
            .map_err(|_| IdentityError::InvalidPairKey)?;
        let arr: [u8; 32] = raw.try_into().map_err(|_| IdentityError::InvalidPairKey)?;
        Ok(Self::from_bytes(arr))
    }
}

impl fmt::Debug for PairKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PairKey(<redacted>)")
    }
}

/// Cleans a computer display name: trims surrounding whitespace, strips control characters
/// (including newlines, tabs, bidi/zero-width control characters), truncates to 40 Unicode
/// scalar values, and replaces an empty result with [`FALLBACK_COMPUTER_NAME`].
#[must_use]
pub fn sanitize_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control() && !is_invisible_or_bidi(*c))
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return FALLBACK_COMPUTER_NAME.to_owned();
    }
    trimmed.chars().take(MAX_DEVICE_NAME_CHARS).collect()
}

/// Cleans a user-typed computer name without substituting a fallback (empty means invalid).
#[must_use]
pub fn sanitize_user_name(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control() && !is_invisible_or_bidi(*c))
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.chars().take(MAX_DEVICE_NAME_CHARS).collect())
    }
}

fn is_invisible_or_bidi(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

/// Stored under settings key `connectSettings`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredConnectSettings {
    #[serde(default)]
    pub sharing: bool,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub allow_remote_load: bool,
    #[serde(default = "default_auto_stop")]
    pub auto_stop_minutes: u32,
    #[serde(default)]
    pub keep_awake: bool,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub relay: crate::relay::RelayChoice,
}

const fn default_auto_stop() -> u32 {
    DEFAULT_AUTO_STOP_MINUTES
}

impl StoredConnectSettings {
    /// Clamps malformed saved settings instead of failing startup (`CN1.2`, `CN2.1`).
    #[must_use]
    pub fn clamp(mut self, fallback_name: &str, fallback_port: u16) -> Self {
        self.name = sanitize_user_name(&self.name).unwrap_or_else(|| sanitize_name(fallback_name));
        if !ALLOWED_AUTO_STOP_MINUTES.contains(&self.auto_stop_minutes) {
            self.auto_stop_minutes = DEFAULT_AUTO_STOP_MINUTES;
        }
        if self.port < 1024 {
            self.port = fallback_port;
        }
        self.relay = self.relay.clamp();
        self
    }

    /// Parses settings JSON, clamping or falling back to safe defaults on bad shapes.
    #[must_use]
    pub fn from_json_clamped(
        value: Option<&serde_json::Value>,
        fallback_name: &str,
        fallback_port: u16,
    ) -> Self {
        let raw = value
            .and_then(|v| serde_json::from_value::<Self>(v.clone()).ok())
            .unwrap_or(Self {
                sharing: false,
                name: fallback_name.to_owned(),
                allow_remote_load: false,
                auto_stop_minutes: DEFAULT_AUTO_STOP_MINUTES,
                keep_awake: false,
                port: fallback_port,
                relay: crate::relay::RelayChoice::off(),
            });
        raw.clamp(fallback_name, fallback_port)
    }
}

/// One paired computer stored under settings key `connectDevices`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredDevice {
    pub id: String,
    pub name: String,
    pub paired_at: String,
    #[serde(default)]
    pub can_use_mine: bool,
    #[serde(default)]
    pub i_use_theirs: bool,
    /// CN4: this computer lends its spare graphics memory to that one (needs `can_use_mine`).
    #[serde(default)]
    pub lend_memory: bool,
    /// CN4: big models loaded here may also use that computer's memory (LAN only).
    #[serde(default)]
    pub borrow_memory: bool,
    #[serde(default)]
    pub last_addrs: Vec<String>,
    #[serde(default)]
    pub tunnel_port: Option<u16>,
    #[serde(default)]
    pub provider_id: Option<i64>,
    #[serde(default)]
    pub relay: Option<String>,
}

impl StoredDevice {
    /// Clamps one device entry: validates the 64-hex id, cleans its name, deduplicates & caps
    /// `last_addrs` to [`MAX_SAVED_ADDRS`] valid `ip:port` entries, drops invalid tunnel ports,
    /// and validates any remembered peer relay URL.
    #[must_use]
    pub fn clamp(mut self) -> Option<Self> {
        let id = DeviceId::from_hex(&self.id).ok()?;
        self.id = id.to_hex();
        self.name = sanitize_name(&self.name);
        if self.paired_at.trim().is_empty() {
            self.paired_at = "1970-01-01T00:00:00Z".to_owned();
        }
        let mut kept = Vec::new();
        for addr in self.last_addrs {
            if let Ok(sock) = SocketAddr::from_str(addr.trim()) {
                let text = sock.to_string();
                if !kept.contains(&text) {
                    kept.push(text);
                    if kept.len() >= MAX_SAVED_ADDRS {
                        break;
                    }
                }
            }
        }
        self.last_addrs = kept;
        if let Some(p) = self.tunnel_port
            && p < 1024
        {
            self.tunnel_port = None;
        }
        self.relay = self
            .relay
            .as_deref()
            .and_then(|u| crate::relay::validate_advertised_relay_url(u).ok());
        Some(self)
    }

    /// Parses and clamps a saved device list JSON, dropping invalid rows and capping to
    /// [`MAX_PAIRED_DEVICES`].
    #[must_use]
    pub fn list_from_json_clamped(value: Option<&serde_json::Value>) -> Vec<Self> {
        let Some(arr) = value.and_then(|v| v.as_array()) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for item in arr {
            if let Ok(dev) = serde_json::from_value::<Self>(item.clone())
                && let Some(clean) = dev.clamp()
                && !out.iter().any(|d: &Self| d.id == clean.id)
            {
                out.push(clean);
                if out.len() >= MAX_PAIRED_DEVICES {
                    break;
                }
            }
        }
        out
    }

    /// Updates `last_addrs` with freshly observed addresses, keeping newest first and at most
    /// [`MAX_SAVED_ADDRS`].
    pub fn remember_addrs(&mut self, addrs: &[SocketAddr]) {
        let mut merged = Vec::new();
        for sock in addrs {
            let s = sock.to_string();
            if !merged.contains(&s) {
                merged.push(s);
            }
        }
        for existing in &self.last_addrs {
            if !merged.contains(existing) {
                merged.push(existing.clone());
            }
        }
        merged.truncate(MAX_SAVED_ADDRS);
        self.last_addrs = merged;
    }

    /// Parses valid `SocketAddr` values from `last_addrs`.
    #[must_use]
    pub fn parsed_addrs(&self) -> Vec<SocketAddr> {
        self.last_addrs
            .iter()
            .filter_map(|s| SocketAddr::from_str(s).ok())
            .collect()
    }
}

/// Kind of in-flight pairing or removal recorded under `connectPending` (connect-p1.md 3.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PendingKind {
    Pairing,
    Removing,
}

/// Crash-recovery record written under `connectPending` before mutating keychain or provider rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingRecord {
    pub kind: PendingKind,
    pub device_id: String,
    #[serde(default)]
    pub provider_id: Option<i64>,
}

/// Pure recovery plan computed at startup from `connectPending` and `connectDevices`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingPlan {
    /// Crash happened during pairing before the device reached `connectDevices`: undo by
    /// deleting the pair key, optional provider row, and its tunnel key.
    UndoPairing {
        device_id: String,
        provider_id: Option<i64>,
    },
    /// Crash happened during pairing after the device reached `connectDevices`: finish by
    /// enabling the provider row and clearing `connectPending`.
    FinishPairing {
        device_id: String,
        provider_id: Option<i64>,
    },
    /// Crash happened during removal: always finish removing device, provider, tunnel key, and
    /// pair key.
    FinishRemoval {
        device_id: String,
        provider_id: Option<i64>,
    },
}

/// Computes the exact crash-recovery action for a `PendingRecord` against the saved device list.
#[must_use]
pub fn plan_pending(pending: &PendingRecord, devices: &[StoredDevice]) -> PendingPlan {
    let found = devices.iter().find(|d| d.id == pending.device_id);
    match pending.kind {
        PendingKind::Pairing => match found {
            None => PendingPlan::UndoPairing {
                device_id: pending.device_id.clone(),
                provider_id: pending.provider_id,
            },
            Some(dev) => PendingPlan::FinishPairing {
                device_id: pending.device_id.clone(),
                provider_id: dev.provider_id.or(pending.provider_id),
            },
        },
        PendingKind::Removing => PendingPlan::FinishRemoval {
            device_id: pending.device_id.clone(),
            provider_id: pending
                .provider_id
                .or_else(|| found.and_then(|d| d.provider_id)),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn device_id_hex_and_base32_round_trip() {
        let key = DeviceKey::generate();
        let id = key.device_id();
        let hex = id.to_hex();
        let b32 = id.to_base32();
        assert_eq!(hex.len(), 64);
        assert_eq!(b32.len(), 52);
        assert_eq!(DeviceId::from_hex(&hex).unwrap(), id);
        assert_eq!(DeviceId::from_hex(&hex.to_uppercase()).unwrap(), id);
        assert_eq!(DeviceId::from_base32(&b32).unwrap(), id);
        assert_eq!(DeviceId::from_base32(&b32.to_lowercase()).unwrap(), id);
        assert!(DeviceId::from_hex("not-hex").is_err());
        assert!(DeviceId::from_base32("short").is_err());
    }

    #[test]
    fn device_key_base64_round_trips_and_redacts_debug() {
        let key = DeviceKey::generate();
        let encoded = key.to_base64();
        assert_eq!(encoded.len(), 44);
        let decoded = DeviceKey::from_base64(&encoded).unwrap();
        assert_eq!(decoded.device_id(), key.device_id());
        let dbg = format!("{key:?}");
        assert!(!dbg.contains(encoded.as_str()));
        assert!(dbg.contains("<redacted>"));
    }

    #[test]
    fn bad_saved_values_are_clamped_not_fatal() {
        let bad = json!({
            "sharing": false,
            "name": "   \n\t  ",
            "allowRemoteLoad": false,
            "autoStopMinutes": 999,
            "keepAwake": false,
            "port": 80
        });
        let clamped = StoredConnectSettings::from_json_clamped(Some(&bad), "Work Laptop", 51234);
        assert_eq!(clamped.name, "Work Laptop");
        assert_eq!(clamped.auto_stop_minutes, DEFAULT_AUTO_STOP_MINUTES);
        assert_eq!(clamped.port, 51234);

        // Totally corrupt JSON type falls back cleanly.
        let wrong_type = json!("not an object");
        let fallback =
            StoredConnectSettings::from_json_clamped(Some(&wrong_type), "Studio Mac", 52000);
        assert!(!fallback.sharing);
        assert_eq!(fallback.name, "Studio Mac");
        assert_eq!(fallback.port, 52000);
    }

    #[test]
    fn devices_list_keeps_at_most_eight_addresses_each() {
        let id = DeviceKey::generate().device_id().to_hex();
        let addrs: Vec<String> = (1..=12).map(|i| format!("192.168.1.{i}:50000")).collect();
        let raw = json!([
            {
                "id": id,
                "name": "Gaming PC",
                "pairedAt": "2026-12-15T00:00:00Z",
                "canUseMine": true,
                "iUseTheirs": true,
                "lastAddrs": addrs,
                "tunnelPort": 51000,
                "providerId": 7
            },
            {
                "id": "bad-id",
                "name": "Dropped",
                "pairedAt": "2026-12-15T00:00:00Z"
            }
        ]);
        let list = StoredDevice::list_from_json_clamped(Some(&raw));
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].last_addrs.len(), MAX_SAVED_ADDRS);
        assert_eq!(list[0].last_addrs[0], "192.168.1.1:50000");
        assert_eq!(list[0].last_addrs[7], "192.168.1.8:50000");
    }

    #[test]
    fn pending_plan_handles_all_crash_points() {
        let dev_id = DeviceKey::generate().device_id();
        let id = dev_id.to_hex();
        assert_eq!(id, dev_id.to_endpoint_id().to_string());
        let dev = StoredDevice {
            id: id.clone(),
            name: "PC".into(),
            paired_at: "2026-12-15T00:00:00Z".into(),
            can_use_mine: false,
            i_use_theirs: true,
            lend_memory: false,
            borrow_memory: false,
            last_addrs: vec![],
            tunnel_port: Some(50001),
            provider_id: Some(42),
            relay: None,
        };
        assert_eq!(
            plan_pending(
                &PendingRecord {
                    kind: PendingKind::Pairing,
                    device_id: id.clone(),
                    provider_id: Some(42),
                },
                &[]
            ),
            PendingPlan::UndoPairing {
                device_id: id.clone(),
                provider_id: Some(42),
            }
        );
        assert_eq!(
            plan_pending(
                &PendingRecord {
                    kind: PendingKind::Pairing,
                    device_id: id.clone(),
                    provider_id: None,
                },
                std::slice::from_ref(&dev)
            ),
            PendingPlan::FinishPairing {
                device_id: id.clone(),
                provider_id: Some(42),
            }
        );
        assert_eq!(
            plan_pending(
                &PendingRecord {
                    kind: PendingKind::Removing,
                    device_id: id.clone(),
                    provider_id: None,
                },
                &[dev]
            ),
            PendingPlan::FinishRemoval {
                device_id: id,
                provider_id: Some(42),
            }
        );
    }

    #[test]
    fn sanitize_strips_zero_width_and_directional_marks() {
        assert_eq!(sanitize_name("\u{200B}\u{200E}"), FALLBACK_COMPUTER_NAME);
        assert_eq!(sanitize_user_name("\u{FEFF}\u{200B}"), None);
        assert_eq!(
            sanitize_name("Home\u{200F}Mac\u{00AD}\u{061C}\u{2060}\u{202E}"),
            "HomeMac"
        );
        assert_eq!(
            sanitize_user_name("\u{200C}Studio\u{200D}\u{2066}\u{2069}PC\u{FEFF}"),
            Some("StudioPC".to_owned())
        );
    }
}
