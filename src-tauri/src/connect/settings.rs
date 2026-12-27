//! Settings table persistence and OS keychain helpers for Connect Part 1 (CN1.2, CN1.7b, CN1.8d).

use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use connect::identity::{
    DeviceId, DeviceKey, PairKey, PendingRecord, StoredConnectSettings, StoredDevice,
    sanitize_user_name,
};
use rand::Rng as _;
use rand::RngCore as _;
use store::secrets::SecretError;
use zeroize::Zeroizing;

/// Settings table keys (no schema migration required).
pub const SETTINGS_KEY: &str = "connectSettings";
pub const DEVICES_KEY: &str = "connectDevices";
pub const PENDING_KEY: &str = "connectPending";
pub const FIRST_NOTICE_KEY: &str = "connectFirstNoticeSeen";
pub const RELAY_NOTICE_KEY: &str = "connectRelayNoticeSeen";

/// Keychain entry holding this computer's Ed25519 device secret key (44-char base64).
pub const DEVICE_KEY_SECRET: &str = "connect.device-key";

/// Keychain entry prefix for per-device pair keys (`connect.pair:<64-hex>`).
pub fn pair_secret_key(device_id_hex: &str) -> String {
    format!("connect.pair:{}", device_id_hex.to_ascii_lowercase())
}

/// Default name for this computer read via `gethostname` (no child process), stripping a
/// trailing `.local`, cleaning control characters, and truncating to 40 chars.
pub fn default_host_name() -> String {
    let raw = gethostname::gethostname().to_string_lossy().into_owned();
    let stripped = strip_dot_local(&raw);
    sanitize_user_name(stripped).unwrap_or_else(|| "This computer".to_owned())
}

fn strip_dot_local(name: &str) -> &str {
    let trimmed = name.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 6 && bytes[bytes.len() - 6..].eq_ignore_ascii_case(b".local") {
        &trimmed[..trimmed.len() - 6]
    } else {
        trimmed
    }
}

/// Picks a random dynamic/private port from `share::PORT_RANGE` (49152..=65535).
pub fn pick_port() -> u16 {
    rand::rng().random_range(crate::share::PORT_RANGE)
}

/// Generates a fresh 32-byte random tunnel key encoded as unpadded base64url.
pub fn new_tunnel_key() -> Zeroizing<String> {
    let mut raw = Zeroizing::new([0u8; 32]);
    rand::rng().fill_bytes(&mut *raw);
    Zeroizing::new(URL_SAFE_NO_PAD.encode(*raw))
}

/// Loads `connectSettings`, clamping malformed values and saving the picked port once if missing.
pub async fn load_settings(store: &store::Store) -> StoredConnectSettings {
    let raw: Option<serde_json::Value> = store.get_setting(SETTINGS_KEY).await.ok().flatten();
    let fallback_name = default_host_name();
    let fallback_port = pick_port();
    let settings =
        StoredConnectSettings::from_json_clamped(raw.as_ref(), &fallback_name, fallback_port);
    if raw.is_none() {
        let _ = store.set_setting(SETTINGS_KEY, &settings).await;
    }
    settings
}

pub async fn save_settings(
    store: &store::Store,
    settings: &StoredConnectSettings,
) -> Result<(), store::StoreError> {
    store.set_setting(SETTINGS_KEY, settings).await
}

/// Loads `connectDevices`, clamping invalid rows and capping to 16 devices and 8 addresses each.
pub async fn load_devices(store: &store::Store) -> Vec<StoredDevice> {
    let raw: Option<serde_json::Value> = store.get_setting(DEVICES_KEY).await.ok().flatten();
    StoredDevice::list_from_json_clamped(raw.as_ref())
}

pub async fn save_devices(
    store: &store::Store,
    devices: &[StoredDevice],
) -> Result<(), store::StoreError> {
    store.set_setting(DEVICES_KEY, &devices).await
}

pub async fn load_pending(store: &store::Store) -> Option<PendingRecord> {
    store.get_setting(PENDING_KEY).await.ok().flatten()
}

pub async fn save_pending(
    store: &store::Store,
    record: &PendingRecord,
) -> Result<(), store::StoreError> {
    store.set_setting(PENDING_KEY, record).await
}

pub async fn clear_pending(store: &store::Store) -> Result<(), store::StoreError> {
    let _ = store.delete_setting(PENDING_KEY).await?;
    Ok(())
}

pub async fn first_notice_seen(store: &store::Store) -> bool {
    store
        .get_setting::<bool>(FIRST_NOTICE_KEY)
        .await
        .ok()
        .flatten()
        .unwrap_or(false)
}

pub async fn mark_first_notice_seen(store: &store::Store) {
    let _ = store.set_setting(FIRST_NOTICE_KEY, &true).await;
}

pub async fn relay_notice_seen(store: &store::Store) -> bool {
    store
        .get_setting::<bool>(RELAY_NOTICE_KEY)
        .await
        .ok()
        .flatten()
        .unwrap_or(false)
}

pub async fn mark_relay_notice_seen(store: &store::Store) {
    let _ = store.set_setting(RELAY_NOTICE_KEY, &true).await;
}

/// Reads this computer's device key from the OS keychain, or generates and saves one on first
/// Connect use (never called at fresh launch while Connect is idle — connect-p1.md 3.10).
pub async fn load_or_create_device_key(
    secrets: Arc<dyn store::SecretStore>,
) -> Result<DeviceKey, SecretError> {
    tokio::task::spawn_blocking(move || {
        if let Some(raw) = secrets.get(DEVICE_KEY_SECRET)? {
            let raw = Zeroizing::new(raw);
            if let Ok(key) = DeviceKey::from_base64(&raw) {
                return Ok(key);
            }
        }
        let key = DeviceKey::generate();
        let encoded = key.to_base64();
        secrets.set(DEVICE_KEY_SECRET, &encoded)?;
        Ok(key)
    })
    .await
    .map_err(|e| SecretError::Platform(e.to_string()))?
}

/// Saves a paired computer's 32-byte pair key in the OS keychain (`connect.pair:<64-hex>`).
pub async fn save_pair_key(
    secrets: Arc<dyn store::SecretStore>,
    device_id: DeviceId,
    pair_key: PairKey,
) -> Result<(), SecretError> {
    let key_name = pair_secret_key(&device_id.to_hex());
    tokio::task::spawn_blocking(move || {
        let encoded = pair_key.to_base64();
        secrets.set(&key_name, &encoded)
    })
    .await
    .map_err(|e| SecretError::Platform(e.to_string()))?
}

/// Loads a paired computer's pair key from the OS keychain, returning `None` if absent/corrupt.
pub async fn load_pair_key(
    secrets: Arc<dyn store::SecretStore>,
    device_id: DeviceId,
) -> Result<Option<PairKey>, SecretError> {
    let key_name = pair_secret_key(&device_id.to_hex());
    tokio::task::spawn_blocking(move || {
        let Some(raw) = secrets.get(&key_name)? else {
            return Ok(None);
        };
        let raw = Zeroizing::new(raw);
        Ok(PairKey::from_base64(&raw).ok())
    })
    .await
    .map_err(|e| SecretError::Platform(e.to_string()))?
}

/// Deletes a paired computer's pair key from the OS keychain.
pub async fn delete_pair_key(
    secrets: Arc<dyn store::SecretStore>,
    device_id_hex: String,
) -> Result<(), SecretError> {
    let key_name = pair_secret_key(&device_id_hex);
    tokio::task::spawn_blocking(move || secrets.delete(&key_name))
        .await
        .map_err(|e| SecretError::Platform(e.to_string()))?
}

/// Formats an RFC 3339 UTC timestamp for `pairedAt` (seconds precision).
pub fn now_rfc3339() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    format_unix_rfc3339(secs)
}

fn format_unix_rfc3339(unix_secs: i64) -> String {
    let days = unix_secs.div_euclid(86_400);
    let rem = unix_secs.rem_euclid(86_400);
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;
    let second = rem % 60;
    // Howard Hinnant civil-from-days algorithm
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if month <= 2 { 1 } else { 0 };
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_dot_local_handles_suffix_case_insensitively() {
        assert_eq!(strip_dot_local("MacBook-Air.local"), "MacBook-Air");
        assert_eq!(strip_dot_local("gaming-pc.LOCAL"), "gaming-pc");
        assert_eq!(strip_dot_local("Workstation"), "Workstation");
        assert_eq!(strip_dot_local("Saeed’s-Mac"), "Saeed’s-Mac");
        assert_eq!(strip_dot_local("Saeed’s-Mac.local"), "Saeed’s-Mac");
        assert_eq!(strip_dot_local("日本語PC.LOCAL"), "日本語PC");
        assert_eq!(strip_dot_local("éééé"), "éééé");
    }

    #[test]
    fn format_unix_rfc3339_matches_known_dates() {
        assert_eq!(format_unix_rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_unix_rfc3339(1_700_000_000), "2023-11-14T22:13:20Z");
    }

    #[tokio::test]
    async fn device_key_and_pair_key_round_trip_in_memory_secret_store() {
        let secrets: Arc<dyn store::SecretStore> = Arc::new(store::MemorySecretStore::new());
        let key1 = load_or_create_device_key(secrets.clone()).await.unwrap();
        let key2 = load_or_create_device_key(secrets.clone()).await.unwrap();
        assert_eq!(key1.device_id(), key2.device_id());

        let peer = DeviceKey::generate().device_id();
        let pk = PairKey::from_bytes([7u8; 32]);
        save_pair_key(secrets.clone(), peer, pk.clone())
            .await
            .unwrap();
        let loaded = load_pair_key(secrets.clone(), peer).await.unwrap().unwrap();
        assert_eq!(loaded, pk);
        delete_pair_key(secrets.clone(), peer.to_hex())
            .await
            .unwrap();
        assert!(load_pair_key(secrets, peer).await.unwrap().is_none());
    }
}
