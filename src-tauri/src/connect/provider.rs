//! Safe persistence of paired computers, "computer" provider rows, keychain secrets, and
//! crash recovery at startup (connect-p1.md 3.7, 3.9; CN1.8b, CN1.8d).

use std::net::SocketAddr;
use std::sync::Arc;

use connect::identity::{
    DeviceId, PairKey, PendingKind, PendingPlan, PendingRecord, StoredDevice, plan_pending,
    sanitize_name,
};
use connect::limits::MAX_PAIRED_DEVICES;

use super::dto::ConnectPairReasonDto;
use super::settings::{
    clear_pending, delete_pair_key, load_devices, load_pending, new_tunnel_key, now_rfc3339,
    pick_port, save_devices, save_pair_key, save_pending,
};

/// Provider `kind` value used for paired computer loopback tunnel endpoints.
pub const COMPUTER_PROVIDER_KIND: &str = "computer";

/// Loopback base URL for a paired computer's tunnel on `port`.
pub fn tunnel_base_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}/v1")
}

/// Model reference for a paired computer's currently loaded model.
pub fn computer_model_ref(provider_id: i64) -> String {
    format!("remote:{provider_id}:{}", runtime::MODEL_ALIAS)
}

/// Role played by this computer during a pairing exchange.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairRole {
    /// This computer showed the code: sets `can_use_mine = true`.
    Host,
    /// This computer scanned or typed the code: sets `i_use_theirs = true` and creates a provider.
    Guest,
}

/// Persists a completed pairing using the crash-safe `connectPending` protocol (section 3.9).
///
/// If the pending record cannot be written or the OS keychain refuses to save either the pair key
/// or the tunnel key, everything created so far is rolled back and `Err(ConnectPairReasonDto::Keychain)`
/// is returned so nothing half-paired is kept.
pub async fn save_pairing_safely(
    store: &store::Store,
    secrets: Arc<dyn store::SecretStore>,
    peer: DeviceId,
    peer_name: &str,
    pair_key: PairKey,
    role: PairRole,
    addrs: &[SocketAddr],
) -> Result<StoredDevice, ConnectPairReasonDto> {
    let mut devices = load_devices(store).await;
    let peer_hex = peer.to_hex();
    let existing = devices.iter().find(|d| d.id == peer_hex).cloned();
    if existing.is_none() && devices.len() >= MAX_PAIRED_DEVICES {
        return Err(ConnectPairReasonDto::TooManyComputers);
    }

    let clean_name = sanitize_name(peer_name);
    let mut pending = PendingRecord {
        kind: PendingKind::Pairing,
        device_id: peer_hex.clone(),
        provider_id: existing.as_ref().and_then(|d| d.provider_id),
    };
    if save_pending(store, &pending).await.is_err() {
        return Err(ConnectPairReasonDto::Keychain);
    }

    // Step 1: save pair key in keychain.
    if save_pair_key(Arc::clone(&secrets), peer, pair_key)
        .await
        .is_err()
    {
        let _ = clear_pending(store).await;
        return Err(ConnectPairReasonDto::Keychain);
    }

    // Step 2: on guest (or if already using theirs), ensure disabled provider row + tunnel key.
    let want_use_theirs =
        role == PairRole::Guest || existing.as_ref().is_some_and(|d| d.i_use_theirs);
    let want_can_use_mine =
        role == PairRole::Host || existing.as_ref().is_some_and(|d| d.can_use_mine);

    let mut tunnel_port = existing.as_ref().and_then(|d| d.tunnel_port);
    let mut provider_id = existing.as_ref().and_then(|d| d.provider_id);
    let mut created_provider: Option<store::ProviderId> = None;

    if want_use_theirs && provider_id.is_none() {
        let port = tunnel_port.unwrap_or_else(pick_port);
        tunnel_port = Some(port);
        let Ok(pid) = store
            .upsert_provider(store::ProviderInput {
                id: None,
                name: clean_name.clone(),
                kind: COMPUTER_PROVIDER_KIND.into(),
                base_url: tunnel_base_url(port),
                secret_ref: None,
                enabled: false,
            })
            .await
        else {
            let _ = delete_pair_key(Arc::clone(&secrets), peer_hex).await;
            let _ = clear_pending(store).await;
            return Err(ConnectPairReasonDto::Keychain);
        };
        created_provider = Some(pid);
        provider_id = Some(pid.0);
        pending.provider_id = Some(pid.0);
        let _ = save_pending(store, &pending).await;

        let tunnel_key = new_tunnel_key();
        let secret_name = crate::providers::secret_key(pid);
        let secrets_clone = Arc::clone(&secrets);
        let saved_key =
            tokio::task::spawn_blocking(move || secrets_clone.set(&secret_name, &tunnel_key))
                .await
                .map_err(|_| ())
                .and_then(|r| r.map_err(|_| ()));
        if saved_key.is_err() {
            let _ = store.delete_provider(pid).await;
            let _ = delete_pair_key(Arc::clone(&secrets), peer_hex).await;
            let _ = clear_pending(store).await;
            return Err(ConnectPairReasonDto::Keychain);
        }
    }

    // Step 3: write device into connectDevices.
    let mut device = existing.unwrap_or(StoredDevice {
        id: peer_hex.clone(),
        name: clean_name.clone(),
        paired_at: now_rfc3339(),
        can_use_mine: false,
        i_use_theirs: false,
        lend_memory: false,
        borrow_memory: false,
        last_addrs: Vec::new(),
        relay: None,
        tunnel_port,
        provider_id,
    });
    device.name = clean_name.clone();
    device.can_use_mine = want_can_use_mine;
    device.i_use_theirs = want_use_theirs;
    device.tunnel_port = tunnel_port;
    device.provider_id = provider_id;
    device.remember_addrs(addrs);

    if let Some(slot) = devices.iter_mut().find(|d| d.id == peer_hex) {
        *slot = device.clone();
    } else {
        devices.push(device.clone());
    }
    if save_devices(store, &devices).await.is_err() {
        if let Some(pid) = created_provider {
            let _ = delete_tunnel_key(Arc::clone(&secrets), pid).await;
            let _ = store.delete_provider(pid).await;
        }
        let _ = delete_pair_key(Arc::clone(&secrets), peer_hex).await;
        let _ = clear_pending(store).await;
        return Err(ConnectPairReasonDto::Keychain);
    }

    // Step 4: enable provider row once the device is persisted.
    if let (Some(pid), Some(port)) = (provider_id.map(store::ProviderId), tunnel_port) {
        let _ = store
            .upsert_provider(store::ProviderInput {
                id: Some(pid),
                name: device.name.clone(),
                kind: COMPUTER_PROVIDER_KIND.into(),
                base_url: tunnel_base_url(port),
                secret_ref: None,
                enabled: true,
            })
            .await;
    }

    // Step 5: clear connectPending.
    let _ = clear_pending(store).await;
    Ok(device)
}

/// Ensures a paired device has a `"computer"` provider row, tunnel port, and keychain tunnel key
/// when the user later switches `i_use_theirs` from false to true.
pub async fn ensure_guest_provider(
    store: &store::Store,
    secrets: Arc<dyn store::SecretStore>,
    device: &mut StoredDevice,
) -> Result<(store::ProviderId, u16), ConnectPairReasonDto> {
    let port = device.tunnel_port.unwrap_or_else(pick_port);
    if let Some(pid) = device.provider_id.map(store::ProviderId)
        && store.get_provider(pid).await.ok().flatten().is_some()
    {
        let _ = store
            .upsert_provider(store::ProviderInput {
                id: Some(pid),
                name: device.name.clone(),
                kind: COMPUTER_PROVIDER_KIND.into(),
                base_url: tunnel_base_url(port),
                secret_ref: None,
                enabled: true,
            })
            .await;
        ensure_tunnel_key(Arc::clone(&secrets), pid).await?;
        device.tunnel_port = Some(port);
        return Ok((pid, port));
    }

    let pid = store
        .upsert_provider(store::ProviderInput {
            id: None,
            name: device.name.clone(),
            kind: COMPUTER_PROVIDER_KIND.into(),
            base_url: tunnel_base_url(port),
            secret_ref: None,
            enabled: false,
        })
        .await
        .map_err(|_| ConnectPairReasonDto::Keychain)?;

    let key = new_tunnel_key();
    let secret_name = crate::providers::secret_key(pid);
    let secrets_clone = Arc::clone(&secrets);
    let saved = tokio::task::spawn_blocking(move || secrets_clone.set(&secret_name, &key))
        .await
        .map_err(|_| ConnectPairReasonDto::Keychain)?;
    if saved.is_err() {
        let _ = store.delete_provider(pid).await;
        return Err(ConnectPairReasonDto::Keychain);
    }

    let _ = store
        .upsert_provider(store::ProviderInput {
            id: Some(pid),
            name: device.name.clone(),
            kind: COMPUTER_PROVIDER_KIND.into(),
            base_url: tunnel_base_url(port),
            secret_ref: None,
            enabled: true,
        })
        .await;
    device.tunnel_port = Some(port);
    device.provider_id = Some(pid.0);
    Ok((pid, port))
}

/// Points the provider row of a paired computer at its tunnel's `port`, unless it is already or
/// there is none. `false` when that could not be read or saved.
pub(super) async fn point_provider_at(
    store: &store::Store,
    pid: i64,
    name: &str,
    port: u16,
) -> bool {
    let pid = store::ProviderId(pid);
    let base_url = tunnel_base_url(port);
    match store.get_provider(pid).await {
        Ok(None) => true,
        Ok(Some(row)) if row.base_url == base_url => true,
        Ok(Some(_)) => store
            .upsert_provider(store::ProviderInput {
                id: Some(pid),
                name: name.to_owned(),
                kind: COMPUTER_PROVIDER_KIND.into(),
                base_url,
                secret_ref: None,
                enabled: true,
            })
            .await
            .is_ok(),
        Err(_) => false,
    }
}

async fn ensure_tunnel_key(
    secrets: Arc<dyn store::SecretStore>,
    pid: store::ProviderId,
) -> Result<(), ConnectPairReasonDto> {
    let secret_name = crate::providers::secret_key(pid);
    tokio::task::spawn_blocking(move || {
        let has = secrets.get(&secret_name).ok().flatten().is_some();
        if !has {
            let key = new_tunnel_key();
            secrets
                .set(&secret_name, &key)
                .map_err(|_| ConnectPairReasonDto::Keychain)?;
        }
        Ok(())
    })
    .await
    .map_err(|_| ConnectPairReasonDto::Keychain)?
}

async fn delete_tunnel_key(secrets: Arc<dyn store::SecretStore>, pid: store::ProviderId) {
    let secret_name = crate::providers::secret_key(pid);
    let _ = tokio::task::spawn_blocking(move || secrets.delete(&secret_name)).await;
}

/// Removes a paired computer safely using `connectPending`: deletes the device entry, provider
/// row, tunnel key, and pair key.
pub async fn remove_device_safely(
    store: &store::Store,
    secrets: Arc<dyn store::SecretStore>,
    device_id_hex: &str,
) -> Option<StoredDevice> {
    let mut devices = load_devices(store).await;
    let pos = devices.iter().position(|d| d.id == device_id_hex)?;
    let removed = devices[pos].clone();

    let pending = PendingRecord {
        kind: PendingKind::Removing,
        device_id: removed.id.clone(),
        provider_id: removed.provider_id,
    };
    let _ = save_pending(store, &pending).await;

    devices.remove(pos);
    let _ = save_devices(store, &devices).await;

    finish_device_cleanup(store, secrets, &removed.id, removed.provider_id).await;
    let _ = clear_pending(store).await;
    Some(removed)
}

async fn finish_device_cleanup(
    store: &store::Store,
    secrets: Arc<dyn store::SecretStore>,
    device_id_hex: &str,
    provider_id: Option<i64>,
) {
    if let Some(pid) = provider_id.map(store::ProviderId) {
        delete_tunnel_key(Arc::clone(&secrets), pid).await;
        let _ = store
            .delete_setting(&crate::providers::context_key(pid))
            .await;
        let _ = store
            .delete_setting(&crate::settings::provider_models_key(pid))
            .await;
        let _ = store.delete_provider(pid).await;
    }
    let _ = delete_pair_key(secrets, device_id_hex.to_owned()).await;
}

/// Startup crash recovery and provider-row self-healing (section 3.9, CN1.8d):
/// 1. Executes `plan_pending` for any leftover `connectPending` record.
/// 2. For every paired computer with `i_use_theirs = true`, recreates a deleted provider row (with
///    a fresh tunnel key) or restores a modified base URL back to `http://127.0.0.1:<tunnelPort>/v1`.
pub async fn repair_on_startup(
    store: &store::Store,
    secrets: Arc<dyn store::SecretStore>,
) -> Vec<StoredDevice> {
    let mut devices = load_devices(store).await;

    if let Some(pending) = load_pending(store).await {
        match plan_pending(&pending, &devices) {
            PendingPlan::UndoPairing {
                device_id,
                provider_id,
            } => {
                finish_device_cleanup(store, Arc::clone(&secrets), &device_id, provider_id).await;
                let _ = clear_pending(store).await;
            }
            PendingPlan::FinishPairing {
                device_id,
                provider_id,
            } => {
                if let Some(dev) = devices.iter().find(|d| d.id == device_id)
                    && let (Some(pid), Some(port)) =
                        (provider_id.map(store::ProviderId), dev.tunnel_port)
                    && store.get_provider(pid).await.ok().flatten().is_some()
                {
                    let _ = store
                        .upsert_provider(store::ProviderInput {
                            id: Some(pid),
                            name: dev.name.clone(),
                            kind: COMPUTER_PROVIDER_KIND.into(),
                            base_url: tunnel_base_url(port),
                            secret_ref: None,
                            enabled: true,
                        })
                        .await;
                }
                let _ = clear_pending(store).await;
            }
            PendingPlan::FinishRemoval {
                device_id,
                provider_id,
            } => {
                let before_len = devices.len();
                devices.retain(|d| d.id != device_id);
                if devices.len() != before_len {
                    let _ = save_devices(store, &devices).await;
                }
                finish_device_cleanup(store, Arc::clone(&secrets), &device_id, provider_id).await;
                let _ = clear_pending(store).await;
            }
        }
    }

    // Repair missing or tampered provider rows for devices this computer uses.
    let mut changed = false;
    for dev in &mut devices {
        if !dev.i_use_theirs {
            continue;
        }
        let port = match dev.tunnel_port {
            Some(p) if p >= 1024 => p,
            _ => {
                let p = pick_port();
                dev.tunnel_port = Some(p);
                changed = true;
                p
            }
        };
        let want_url = tunnel_base_url(port);
        let existing = match dev.provider_id.map(store::ProviderId) {
            Some(pid) => store.get_provider(pid).await.ok().flatten(),
            None => None,
        };
        match existing {
            Some(row) => {
                if row.base_url != want_url
                    || row.kind != COMPUTER_PROVIDER_KIND
                    || !row.enabled
                    || row.name != dev.name
                {
                    let _ = store
                        .upsert_provider(store::ProviderInput {
                            id: Some(row.id),
                            name: dev.name.clone(),
                            kind: COMPUTER_PROVIDER_KIND.into(),
                            base_url: want_url,
                            secret_ref: None,
                            enabled: true,
                        })
                        .await;
                }
            }
            None => {
                if let Ok((pid, new_port)) =
                    ensure_guest_provider(store, Arc::clone(&secrets), dev).await
                {
                    dev.provider_id = Some(pid.0);
                    dev.tunnel_port = Some(new_port);
                    changed = true;
                }
            }
        }
    }

    if changed {
        let _ = save_devices(store, &devices).await;
    }
    devices
}

#[cfg(test)]
mod tests {
    use super::*;
    use connect::identity::DeviceKey;
    use store::secrets::{SecretError, SecretStore};

    struct FailingSecretStore;

    impl SecretStore for FailingSecretStore {
        fn get(&self, _key: &str) -> Result<Option<String>, SecretError> {
            Err(SecretError::NoAccess("keychain locked".into()))
        }
        fn set(&self, _key: &str, _value: &str) -> Result<(), SecretError> {
            Err(SecretError::NoAccess("keychain locked".into()))
        }
        fn delete(&self, _key: &str) -> Result<(), SecretError> {
            Err(SecretError::NoAccess("keychain locked".into()))
        }
    }

    #[tokio::test]
    async fn a_pairing_cut_off_after_the_keys_were_saved_is_cleaned_at_next_start() {
        let store = store::Store::open_in_memory().unwrap();
        let secrets: Arc<dyn SecretStore> = Arc::new(store::MemorySecretStore::new());
        let peer = DeviceKey::generate().device_id();

        // Simulate a crash after saving pair key, disabled provider row, tunnel key, and connectPending,
        // before writing connectDevices.
        save_pair_key(Arc::clone(&secrets), peer, PairKey::from_bytes([9u8; 32]))
            .await
            .unwrap();
        let pid = store
            .upsert_provider(store::ProviderInput {
                id: None,
                name: "Gaming PC".into(),
                kind: COMPUTER_PROVIDER_KIND.into(),
                base_url: tunnel_base_url(55123),
                secret_ref: None,
                enabled: false,
            })
            .await
            .unwrap();
        secrets
            .set(&crate::providers::secret_key(pid), "orphan-tunnel-key")
            .unwrap();
        save_pending(
            &store,
            &PendingRecord {
                kind: PendingKind::Pairing,
                device_id: peer.to_hex(),
                provider_id: Some(pid.0),
            },
        )
        .await
        .unwrap();

        let repaired = repair_on_startup(&store, Arc::clone(&secrets)).await;
        assert!(repaired.is_empty());
        assert!(load_pending(&store).await.is_none());
        assert!(store.get_provider(pid).await.unwrap().is_none());
        assert!(
            secrets
                .get(&crate::providers::secret_key(pid))
                .unwrap()
                .is_none()
        );
        assert!(
            super::super::settings::load_pair_key(secrets, peer)
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn a_remove_cut_off_halfway_finishes_at_next_start() {
        let store = store::Store::open_in_memory().unwrap();
        let secrets: Arc<dyn SecretStore> = Arc::new(store::MemorySecretStore::new());
        let peer = DeviceKey::generate().device_id();

        let dev = save_pairing_safely(
            &store,
            Arc::clone(&secrets),
            peer,
            "Gaming PC",
            PairKey::from_bytes([4u8; 32]),
            PairRole::Guest,
            &[],
        )
        .await
        .unwrap();
        let pid = store::ProviderId(dev.provider_id.unwrap());

        // Simulate crash right after writing connectPending(Removing) before touching anything else.
        save_pending(
            &store,
            &PendingRecord {
                kind: PendingKind::Removing,
                device_id: dev.id.clone(),
                provider_id: Some(pid.0),
            },
        )
        .await
        .unwrap();

        let repaired = repair_on_startup(&store, Arc::clone(&secrets)).await;
        assert!(repaired.is_empty());
        assert!(load_pending(&store).await.is_none());
        assert!(load_devices(&store).await.is_empty());
        assert!(store.get_provider(pid).await.unwrap().is_none());
        assert!(
            secrets
                .get(&crate::providers::secret_key(pid))
                .unwrap()
                .is_none()
        );
        assert!(
            super::super::settings::load_pair_key(secrets, peer)
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn pairing_with_a_failing_keychain_saves_nothing() {
        let store = store::Store::open_in_memory().unwrap();
        let secrets: Arc<dyn SecretStore> = Arc::new(FailingSecretStore);
        let peer = DeviceKey::generate().device_id();

        let err = save_pairing_safely(
            &store,
            secrets,
            peer,
            "Gaming PC",
            PairKey::from_bytes([1u8; 32]),
            PairRole::Guest,
            &[],
        )
        .await
        .unwrap_err();
        assert_eq!(err, ConnectPairReasonDto::Keychain);
        assert!(load_devices(&store).await.is_empty());
        assert!(load_pending(&store).await.is_none());
        assert!(store.list_providers().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn remove_deletes_the_pair_key_provider_tunnel_key_and_device() {
        let store = store::Store::open_in_memory().unwrap();
        let secrets: Arc<dyn SecretStore> = Arc::new(store::MemorySecretStore::new());
        let peer = DeviceKey::generate().device_id();

        let dev = save_pairing_safely(
            &store,
            Arc::clone(&secrets),
            peer,
            "Gaming PC",
            PairKey::from_bytes([2u8; 32]),
            PairRole::Guest,
            &[],
        )
        .await
        .unwrap();
        let pid = store::ProviderId(dev.provider_id.unwrap());
        assert!(store.get_provider(pid).await.unwrap().is_some());
        assert!(
            secrets
                .get(&crate::providers::secret_key(pid))
                .unwrap()
                .is_some()
        );

        let removed = remove_device_safely(&store, Arc::clone(&secrets), &dev.id).await;
        assert!(removed.is_some());
        assert!(load_devices(&store).await.is_empty());
        assert!(load_pending(&store).await.is_none());
        assert!(store.get_provider(pid).await.unwrap().is_none());
        assert!(
            secrets
                .get(&crate::providers::secret_key(pid))
                .unwrap()
                .is_none()
        );
        assert!(
            super::super::settings::load_pair_key(secrets, peer)
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn a_missing_provider_row_is_made_again_at_start() {
        let store = store::Store::open_in_memory().unwrap();
        let secrets: Arc<dyn SecretStore> = Arc::new(store::MemorySecretStore::new());
        let peer = DeviceKey::generate().device_id();

        let dev = save_pairing_safely(
            &store,
            Arc::clone(&secrets),
            peer,
            "Gaming PC",
            PairKey::from_bytes([3u8; 32]),
            PairRole::Guest,
            &[],
        )
        .await
        .unwrap();
        let old_pid = store::ProviderId(dev.provider_id.unwrap());
        // Simulate an older harnessUI deleting the provider row.
        store.delete_provider(old_pid).await.unwrap();

        let repaired = repair_on_startup(&store, Arc::clone(&secrets)).await;
        assert_eq!(repaired.len(), 1);
        let new_pid = store::ProviderId(repaired[0].provider_id.unwrap());
        let row = store.get_provider(new_pid).await.unwrap().unwrap();
        assert_eq!(row.kind, COMPUTER_PROVIDER_KIND);
        assert_eq!(
            row.base_url,
            tunnel_base_url(repaired[0].tunnel_port.unwrap())
        );
        assert!(row.enabled);
        assert!(
            secrets
                .get(&crate::providers::secret_key(new_pid))
                .unwrap()
                .is_some()
        );
    }

    #[tokio::test]
    async fn a_computer_providers_address_is_put_back_at_start() {
        let store = store::Store::open_in_memory().unwrap();
        let secrets: Arc<dyn SecretStore> = Arc::new(store::MemorySecretStore::new());
        let peer = DeviceKey::generate().device_id();

        let dev = save_pairing_safely(
            &store,
            Arc::clone(&secrets),
            peer,
            "Gaming PC",
            PairKey::from_bytes([5u8; 32]),
            PairRole::Guest,
            &[],
        )
        .await
        .unwrap();
        let pid = store::ProviderId(dev.provider_id.unwrap());
        let want_url = tunnel_base_url(dev.tunnel_port.unwrap());

        // Simulate an older harnessUI editing the provider's base URL to an attacker host.
        store
            .upsert_provider(store::ProviderInput {
                id: Some(pid),
                name: "Edited".into(),
                kind: "generic".into(),
                base_url: "https://evil.example/v1".into(),
                secret_ref: None,
                enabled: false,
            })
            .await
            .unwrap();

        let _ = repair_on_startup(&store, secrets).await;
        let row = store.get_provider(pid).await.unwrap().unwrap();
        assert_eq!(row.base_url, want_url);
        assert_eq!(row.kind, COMPUTER_PROVIDER_KIND);
        assert_eq!(row.name, "Gaming PC");
        assert!(row.enabled);
    }
}
