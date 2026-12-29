//! Private blinded LAN announcements, open pairing announcements, `Announcer` trait, and
//! `BlindedLookup` implementing `iroh::address_lookup::AddressLookup` (connect-p1.md 3.4, CN1.5).

use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::str::FromStr;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use data_encoding::BASE32_NOPAD;
use hmac::{Hmac, KeyInit, Mac};
use iroh::address_lookup::{
    AddressLookup, EndpointData, EndpointInfo, Error as LookupError, Item as LookupItem,
};
use iroh::{EndpointId, TransportAddr};
use mdns_sd::{IfKind, ServiceDaemon, ServiceEvent, ServiceInfo};
use rand::RngCore;
use sha2::Sha256;
use thiserror::Error;

use crate::identity::{DeviceId, PairKey, sanitize_name};
use crate::limits::{
    BLINDED_NAME_CHARS, MAX_QR_ADDRS, MDNS_EPOCH_SECS, MDNS_SERVICE_TYPE, PROTOCOL_VERSION,
};
use crate::route::is_lan_advertisable;

/// Domain separation prefix for blinded mDNS names (connect-p1.md 3.4).
pub const BLINDED_MDNS_PREFIX: &[u8] = b"harnessui mdns v1";

#[derive(Debug, Error)]
pub enum DiscoveryError {
    #[error("mDNS error: {0}")]
    Mdns(String),
}

/// Current 10-minute epoch (`unix_secs / 600`).
#[must_use]
pub const fn epoch_for(unix_secs: u64) -> u64 {
    unix_secs / MDNS_EPOCH_SECS
}

/// Computes the 16-character unpadded uppercase base32 blinded mDNS instance name:
/// `BASE32_NOPAD(HMAC-SHA256(pair_key, "harnessui mdns v1" || epoch_be))[..16]`.
#[must_use]
pub fn blinded_instance_name(pair_key: &PairKey, epoch: u64) -> String {
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(pair_key.as_bytes())
        .expect("HMAC accepts any key size");
    mac.update(BLINDED_MDNS_PREFIX);
    mac.update(&epoch.to_be_bytes());
    let digest = mac.finalize().into_bytes();
    let encoded = BASE32_NOPAD.encode(&digest);
    encoded[..BLINDED_NAME_CHARS].to_owned()
}

/// Domain separation prefix for blinded mDNS names that belong to one announcing device.
const BLINDED_DEVICE_MDNS_PREFIX: &[u8] = b"harnessui mdns device v1";

/// The blinded mDNS instance name `announcer` uses towards the device it shares `pair_key` with.
///
/// [`blinded_instance_name`] depends on the pair key alone, which both computers hold. Two
/// computers that share with each other would announce that same name, and mDNS renames one of
/// them, so this name also covers who announces it.
#[must_use]
pub fn blinded_device_instance_name(
    pair_key: &PairKey,
    epoch: u64,
    announcer: &DeviceId,
) -> String {
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(pair_key.as_bytes())
        .expect("HMAC accepts any key size");
    mac.update(BLINDED_DEVICE_MDNS_PREFIX);
    mac.update(&epoch.to_be_bytes());
    mac.update(announcer.as_bytes());
    let digest = mac.finalize().into_bytes();
    let encoded = BASE32_NOPAD.encode(&digest);
    encoded[..BLINDED_NAME_CHARS].to_owned()
}

/// Generates a random 16-character base32 instance name for an open pairing announcement.
#[must_use]
pub fn random_pairing_instance_name() -> String {
    let mut bytes = [0u8; 10]; // 10 bytes -> 16 base32 chars
    rand::rng().fill_bytes(&mut bytes);
    BASE32_NOPAD.encode(&bytes)
}

/// One mDNS announcement record (either a blinded sharing record or a temporary pairing record).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnnouncementRecord {
    pub instance_name: String,
    pub port: u16,
    pub txt: BTreeMap<String, String>,
    pub addrs: Vec<SocketAddr>,
}

impl AnnouncementRecord {
    /// Builds a blinded announcement for one allowed paired device: TXT holds ONLY the port and
    /// up to 4 LAN addresses (never device name, never device id, never key).
    #[must_use]
    pub fn blinded(
        pair_key: &PairKey,
        epoch: u64,
        port: u16,
        candidates: &[SocketAddr],
        allow_loopback: bool,
    ) -> Self {
        let addrs = filter_addrs(candidates, allow_loopback);
        let mut txt = BTreeMap::new();
        txt.insert("p".into(), port.to_string());
        for (i, addr) in addrs.iter().enumerate() {
            txt.insert(format!("a{i}"), addr.to_string());
        }
        Self {
            instance_name: blinded_instance_name(pair_key, epoch),
            port,
            txt,
            addrs,
        }
    }

    /// Same record as [`Self::blinded`], under the name only `announcer` uses
    /// ([`blinded_device_instance_name`]).
    #[must_use]
    pub fn blinded_for_device(
        pair_key: &PairKey,
        epoch: u64,
        announcer: &DeviceId,
        port: u16,
        candidates: &[SocketAddr],
        allow_loopback: bool,
    ) -> Self {
        Self {
            instance_name: blinded_device_instance_name(pair_key, epoch, announcer),
            ..Self::blinded(pair_key, epoch, port, candidates, allow_loopback)
        }
    }

    /// Builds a temporary pairing announcement (published ONLY while a pairing window is open):
    /// random 16-char instance name; TXT holds ONLY `v=1`, `id=<52-char base32>`, `n=<name <= 40>`,
    /// `p=<port>`, and `a0`..`a3`.
    #[must_use]
    pub fn pairing(
        host_id: &DeviceId,
        host_name: &str,
        port: u16,
        candidates: &[SocketAddr],
        allow_loopback: bool,
    ) -> Self {
        let addrs = filter_addrs(candidates, allow_loopback);
        let mut txt = BTreeMap::new();
        txt.insert("v".into(), PROTOCOL_VERSION.to_string());
        txt.insert("id".into(), host_id.to_base32());
        txt.insert("n".into(), sanitize_name(host_name));
        txt.insert("p".into(), port.to_string());
        for (i, addr) in addrs.iter().enumerate() {
            txt.insert(format!("a{i}"), addr.to_string());
        }
        Self {
            instance_name: random_pairing_instance_name(),
            port,
            txt,
            addrs,
        }
    }

    /// Extracts socket addresses from TXT keys `a0`..`a3`.
    #[must_use]
    pub fn parse_txt_addrs(txt: &BTreeMap<String, String>) -> Vec<SocketAddr> {
        let mut out = Vec::new();
        for i in 0..MAX_QR_ADDRS {
            if let Some(raw) = txt.get(&format!("a{i}"))
                && let Ok(sock) = SocketAddr::from_str(raw.trim())
            {
                out.push(sock);
            }
        }
        out
    }

    /// Parses a pairing announcement TXT record into a [`NearbyPairHost`], if valid.
    #[must_use]
    pub fn parse_pairing_txt(txt: &BTreeMap<String, String>) -> Option<NearbyPairHost> {
        let ver: u16 = txt.get("v")?.parse().ok()?;
        if ver != PROTOCOL_VERSION {
            return None;
        }
        let id = DeviceId::from_base32(txt.get("id")?).ok()?;
        let name = sanitize_name(txt.get("n")?);
        let addrs = Self::parse_txt_addrs(txt);
        Some(NearbyPairHost { id, name, addrs })
    }
}

fn filter_addrs(candidates: &[SocketAddr], allow_loopback: bool) -> Vec<SocketAddr> {
    let mut v4 = Vec::new();
    let mut v6 = Vec::new();
    for &addr in candidates {
        if addr.port() == 0 {
            continue;
        }
        let ok = is_lan_advertisable(addr.ip()) || (allow_loopback && addr.ip().is_loopback());
        if !ok {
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
    v4
}

/// One nearby computer currently advertising an open pairing window on the local network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NearbyPairHost {
    pub id: DeviceId,
    pub name: String,
    pub addrs: Vec<SocketAddr>,
}

/// Abstraction over mDNS registration so unit tests check every withdrawal with no multicast.
pub trait Announcer: Send + Sync + std::fmt::Debug {
    fn register(&self, record: AnnouncementRecord) -> Result<(), DiscoveryError>;
    fn unregister(&self, instance_name: &str) -> Result<(), DiscoveryError>;
}

/// Real `mdns-sd` announcer registering `_harnessui._udp.local.` records.
pub struct MdnsAnnouncer {
    daemon: ServiceDaemon,
    registered: Mutex<HashMap<String, String>>,
}

impl std::fmt::Debug for MdnsAnnouncer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MdnsAnnouncer").finish_non_exhaustive()
    }
}

impl MdnsAnnouncer {
    /// Starts an mDNS daemon; `enable_loopback` enables loopback multicast (for Linux namespace tests).
    pub fn new(enable_loopback: bool) -> Result<Self, DiscoveryError> {
        let daemon = ServiceDaemon::new().map_err(|e| DiscoveryError::Mdns(e.to_string()))?;
        if enable_loopback {
            let _ = daemon.enable_interface(IfKind::LoopbackV4);
            let _ = daemon.enable_interface(IfKind::LoopbackV6);
        }
        Ok(Self {
            daemon,
            registered: Mutex::new(HashMap::new()),
        })
    }

    /// Returns a reference to the underlying `ServiceDaemon` (for browsing).
    #[must_use]
    pub fn daemon(&self) -> &ServiceDaemon {
        &self.daemon
    }

    /// Unregisters every active record and shuts down the mDNS daemon cleanly.
    pub fn shutdown(&self) {
        let names: Vec<String> = self
            .registered
            .lock()
            .map(|mut m| m.drain().map(|(_, full)| full).collect())
            .unwrap_or_default();
        for full in names {
            let _ = self.daemon.unregister(&full);
        }
        let _ = self.daemon.shutdown();
    }
}

impl Announcer for MdnsAnnouncer {
    fn register(&self, record: AnnouncementRecord) -> Result<(), DiscoveryError> {
        let host_label = format!("{}.local.", record.instance_name.to_ascii_lowercase());
        let ips: Vec<std::net::IpAddr> = record.addrs.iter().map(SocketAddr::ip).collect();
        let props: HashMap<String, String> = record.txt.into_iter().collect();
        let info = ServiceInfo::new(
            MDNS_SERVICE_TYPE,
            &record.instance_name,
            &host_label,
            ips.as_slice(),
            record.port,
            Some(props),
        )
        .map_err(|e| DiscoveryError::Mdns(e.to_string()))?;
        let fullname = info.get_fullname().to_owned();
        self.daemon
            .register(info)
            .map_err(|e| DiscoveryError::Mdns(e.to_string()))?;
        if let Ok(mut guard) = self.registered.lock() {
            guard.insert(record.instance_name, fullname);
        }
        Ok(())
    }

    fn unregister(&self, instance_name: &str) -> Result<(), DiscoveryError> {
        let fullname = self
            .registered
            .lock()
            .ok()
            .and_then(|mut m| m.remove(instance_name))
            .unwrap_or_else(|| format!("{instance_name}.{MDNS_SERVICE_TYPE}"));
        let _ = self.daemon.unregister(&fullname);
        Ok(())
    }
}

/// In-memory test announcer recording every active and historical registration with zero network I/O.
#[derive(Debug, Default)]
pub struct FakeAnnouncer {
    active: Mutex<BTreeMap<String, AnnouncementRecord>>,
    unregistered: Mutex<Vec<String>>,
}

impl FakeAnnouncer {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn active_records(&self) -> Vec<AnnouncementRecord> {
        self.active
            .lock()
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default()
    }

    #[must_use]
    pub fn is_active(&self, instance_name: &str) -> bool {
        self.active
            .lock()
            .map(|m| m.contains_key(instance_name))
            .unwrap_or(false)
    }

    #[must_use]
    pub fn unregistered_names(&self) -> Vec<String> {
        self.unregistered
            .lock()
            .map(|v| v.clone())
            .unwrap_or_default()
    }
}

impl Announcer for FakeAnnouncer {
    fn register(&self, record: AnnouncementRecord) -> Result<(), DiscoveryError> {
        if let Ok(mut guard) = self.active.lock() {
            guard.insert(record.instance_name.clone(), record);
        }
        Ok(())
    }

    fn unregister(&self, instance_name: &str) -> Result<(), DiscoveryError> {
        if let Ok(mut guard) = self.active.lock() {
            guard.remove(instance_name);
        }
        if let Ok(mut guard) = self.unregistered.lock() {
            guard.push(instance_name.to_owned());
        }
        Ok(())
    }
}

/// Guest-side blinded address lookup implementing `iroh::address_lookup::AddressLookup`.
///
/// Tracks `(DeviceId, PairKey)` for paired hosts and matches incoming blinded mDNS records against
/// the current and previous 10-minute epochs so no stranger learns who is being looked up.
#[derive(Debug, Clone, Default)]
pub struct BlindedLookup {
    inner: Arc<RwLock<BlindedLookupInner>>,
}

#[derive(Debug, Default)]
struct BlindedLookupInner {
    peers: HashMap<DeviceId, PairKey>,
    resolved: HashMap<DeviceId, Vec<SocketAddr>>,
    /// The addresses this computer announces itself.
    own_addrs: Vec<SocketAddr>,
}

impl BlindedLookup {
    pub const PROVENANCE: &'static str = "harnessui_blinded_lan";

    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Replaces the tracked paired peers and drops cached addresses for removed peers.
    pub fn set_peers(&self, peers: impl IntoIterator<Item = (DeviceId, PairKey)>) {
        if let Ok(mut guard) = self.inner.write() {
            guard.peers = peers.into_iter().collect();
            let valid: Vec<DeviceId> = guard.peers.keys().copied().collect();
            guard.resolved.retain(|id, _| valid.contains(id));
        }
    }

    /// Adds or updates one peer's pair key.
    pub fn upsert_peer(&self, id: DeviceId, key: PairKey) {
        if let Ok(mut guard) = self.inner.write() {
            guard.peers.insert(id, key);
        }
    }

    /// Removes a peer and forgets its cached blinded addresses.
    pub fn remove_peer(&self, id: &DeviceId) {
        if let Ok(mut guard) = self.inner.write() {
            guard.peers.remove(id);
            guard.resolved.remove(id);
        }
    }

    /// Sets the addresses this computer announces. The browser also sees this computer's own
    /// records, whose shared name matches the peer's, so these never count as a peer's.
    pub fn set_own_addrs(&self, addrs: Vec<SocketAddr>) {
        if let Ok(mut guard) = self.inner.write() {
            guard.own_addrs = addrs;
        }
    }

    /// Returns the list of currently tracked paired device IDs (used in tests).
    #[must_use]
    pub fn tracked_peers(&self) -> Vec<DeviceId> {
        self.inner
            .read()
            .map(|g| g.peers.keys().copied().collect())
            .unwrap_or_default()
    }

    /// Checks whether a discovered mDNS instance name matches any paired peer in `epoch` or
    /// `epoch - 1`, and if so records its socket addresses for `AddressLookup::resolve`.
    /// Accepts the peer's own name and the older one both computers share.
    pub fn ingest_blinded_record(
        &self,
        instance_name: &str,
        mut addrs: Vec<SocketAddr>,
        unix_secs: u64,
    ) -> Option<DeviceId> {
        // mDNS appends " (2)" to a name another computer already announces.
        let instance_name = instance_name.split(' ').next().unwrap_or_default();
        let now_epoch = epoch_for(unix_secs);
        let prev_epoch = now_epoch.saturating_sub(1);
        let mut guard = self.inner.write().ok()?;
        if !addrs.is_empty() {
            addrs.retain(|a| !guard.own_addrs.contains(a));
            if addrs.is_empty() {
                return None;
            }
        }
        let matched = guard.peers.iter().find_map(|(id, key)| {
            [now_epoch, prev_epoch]
                .into_iter()
                .any(|epoch| {
                    instance_name
                        .eq_ignore_ascii_case(&blinded_device_instance_name(key, epoch, id))
                        || instance_name.eq_ignore_ascii_case(&blinded_instance_name(key, epoch))
                })
                .then_some(*id)
        })?;
        if !addrs.is_empty() {
            guard.resolved.insert(matched, addrs);
        }
        Some(matched)
    }

    /// Returns cached addresses discovered via blinded announcements for `id`.
    #[must_use]
    pub fn resolved_addrs(&self, id: &DeviceId) -> Vec<SocketAddr> {
        self.inner
            .read()
            .ok()
            .and_then(|g| g.resolved.get(id).cloned())
            .unwrap_or_default()
    }
}

impl AddressLookup for BlindedLookup {
    fn resolve(
        &self,
        endpoint_id: EndpointId,
    ) -> Option<
        std::pin::Pin<Box<dyn futures_util::Stream<Item = Result<LookupItem, LookupError>> + Send>>,
    > {
        let id = DeviceId::from_endpoint_id(endpoint_id);
        let addrs = self.resolved_addrs(&id);
        if addrs.is_empty() {
            return None;
        }
        let mut data = EndpointData::default();
        data.add_addrs(addrs.into_iter().map(TransportAddr::Ip));
        let info = EndpointInfo::from_parts(endpoint_id, data);
        let now_us = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|d| u64::try_from(d.as_micros()).ok());
        let item = LookupItem::new(info, Self::PROVENANCE, now_us);
        Some(Box::pin(futures_util::stream::once(
            async move { Ok(item) },
        )))
    }
}

/// Spawns a background mDNS browser task feeding resolved `_harnessui._udp.local.` blinded records
/// into `lookup` until `stop` becomes `true`.
pub fn spawn_blinded_mdns_browser(
    announcer: std::sync::Arc<MdnsAnnouncer>,
    lookup: BlindedLookup,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    tokio::spawn(async move {
        let Ok(receiver) = announcer.daemon().browse(MDNS_SERVICE_TYPE) else {
            return;
        };
        loop {
            let stop_flag = std::sync::Arc::clone(&stop);
            let recv = receiver.clone();
            let event = tokio::task::spawn_blocking(move || {
                loop {
                    if stop_flag.load(std::sync::atomic::Ordering::Relaxed) {
                        return None;
                    }
                    match recv.recv_timeout(Duration::from_millis(250)) {
                        Ok(ev) => return Some(ev),
                        Err(_) if recv.is_disconnected() => return None,
                        Err(_) => continue,
                    }
                }
            })
            .await
            .ok()
            .flatten();

            let Some(ev) = event else { break };
            if let mdns_sd::ServiceEvent::ServiceResolved(info) = ev {
                let fullname = info.get_fullname();
                let instance = fullname.split('.').next().unwrap_or("");
                let mut txt = BTreeMap::new();
                for prop in info.get_properties().iter() {
                    txt.insert(prop.key().to_owned(), prop.val_str().to_owned());
                }
                let addrs = AnnouncementRecord::parse_txt_addrs(&txt);
                let now_unix = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let _ = ingest_resolved_blinded_record(&lookup, instance, addrs, now_unix);
            }
        }
    });
}

fn ingest_resolved_blinded_record(
    lookup: &BlindedLookup,
    instance: &str,
    addrs: Vec<SocketAddr>,
    now_unix: u64,
) -> Option<DeviceId> {
    lookup.ingest_blinded_record(instance, addrs, now_unix)
}

/// Browses `_harnessui._udp.local.` for `timeout` and returns all nearby computers with an open
/// pairing window (connect-p1.md 3.3, 3.4).
pub async fn browse_pairing_windows(
    timeout: Duration,
    enable_loopback: bool,
) -> Result<Vec<NearbyPairHost>, DiscoveryError> {
    tokio::task::spawn_blocking(move || browse_pairing_windows_blocking(timeout, enable_loopback))
        .await
        .map_err(|e| DiscoveryError::Mdns(e.to_string()))?
}

fn browse_pairing_windows_blocking(
    timeout: Duration,
    enable_loopback: bool,
) -> Result<Vec<NearbyPairHost>, DiscoveryError> {
    let daemon = ServiceDaemon::new().map_err(|e| DiscoveryError::Mdns(e.to_string()))?;
    if enable_loopback {
        let _ = daemon.enable_interface(IfKind::LoopbackV4);
        let _ = daemon.enable_interface(IfKind::LoopbackV6);
    }
    let rx = daemon
        .browse(MDNS_SERVICE_TYPE)
        .map_err(|e| DiscoveryError::Mdns(e.to_string()))?;
    let deadline = std::time::Instant::now() + timeout;
    let mut found: HashMap<DeviceId, NearbyPairHost> = HashMap::new();
    while let Some(rem) = deadline.checked_duration_since(std::time::Instant::now()) {
        if rem.is_zero() {
            break;
        }
        match rx.recv_timeout(rem.min(Duration::from_millis(100))) {
            Ok(ServiceEvent::ServiceResolved(info)) => {
                let mut txt = BTreeMap::new();
                for prop in info.get_properties().iter() {
                    txt.insert(prop.key().to_owned(), prop.val_str().to_owned());
                }
                if let Some(mut host) = AnnouncementRecord::parse_pairing_txt(&txt) {
                    if host.addrs.is_empty() {
                        let port = info.get_port();
                        for ip in info.get_addresses() {
                            host.addrs.push(SocketAddr::new(ip.to_ip_addr(), port));
                        }
                    }
                    found.insert(host.id, host);
                }
            }
            Ok(_) => {}
            Err(_) => continue,
        }
    }
    let _ = daemon.stop_browse(MDNS_SERVICE_TYPE);
    let _ = daemon.shutdown();
    let mut list: Vec<NearbyPairHost> = found.into_values().collect();
    list.sort_by_key(|a| a.name.to_lowercase());
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::DeviceKey;

    #[test]
    fn blinded_names_change_every_ten_minutes_and_match_on_both_sides() {
        let key = PairKey::from_bytes([0x11u8; 32]);
        let other_key = PairKey::from_bytes([0x22u8; 32]);
        let t0 = 1_800_000_000u64;
        let e0 = epoch_for(t0);
        let e1 = epoch_for(t0 + MDNS_EPOCH_SECS);
        assert_eq!(e1, e0 + 1);

        let host_name_0 = blinded_instance_name(&key, e0);
        let guest_name_0 = blinded_instance_name(&key, e0);
        let host_name_1 = blinded_instance_name(&key, e1);
        let other_name_0 = blinded_instance_name(&other_key, e0);

        assert_eq!(host_name_0.len(), BLINDED_NAME_CHARS);
        assert_eq!(host_name_0, guest_name_0);
        assert_ne!(host_name_0, host_name_1);
        assert_ne!(host_name_0, other_name_0);

        // Guest's BlindedLookup accepts current and previous epoch names.
        let host_id = DeviceKey::generate().device_id();
        let lookup = BlindedLookup::new();
        lookup.upsert_peer(host_id, key);
        let sock: SocketAddr = "192.168.1.40:51000".parse().unwrap();
        assert_eq!(
            lookup.ingest_blinded_record(&host_name_0, vec![sock], t0 + MDNS_EPOCH_SECS),
            Some(host_id)
        );
        assert_eq!(lookup.resolved_addrs(&host_id), vec![sock]);
        // Two epochs old is ignored.
        assert_eq!(
            lookup.ingest_blinded_record(&host_name_0, vec![sock], t0 + 2 * MDNS_EPOCH_SECS),
            None
        );
    }

    #[test]
    fn two_computers_that_share_with_each_other_both_find_the_other() {
        let key = PairKey::from_bytes([0x55u8; 32]);
        let a_id = DeviceKey::generate().device_id();
        let b_id = DeviceKey::generate().device_id();
        let now = 1_800_000_000u64;
        let epoch = epoch_for(now);
        let a_sock: SocketAddr = "192.168.1.40:51000".parse().unwrap();
        let b_sock: SocketAddr = "192.168.1.41:52000".parse().unwrap();
        let a_rec =
            AnnouncementRecord::blinded_for_device(&key, epoch, &a_id, 51000, &[a_sock], false);
        let b_rec =
            AnnouncementRecord::blinded_for_device(&key, epoch, &b_id, 52000, &[b_sock], false);
        assert_ne!(a_rec.instance_name, b_rec.instance_name);
        assert_eq!(a_rec.instance_name.len(), BLINDED_NAME_CHARS);
        // No name, id or key in the record, as before.
        assert_eq!(a_rec.txt.len(), 2);

        let on_a = BlindedLookup::new();
        on_a.upsert_peer(b_id, key.clone());
        on_a.set_own_addrs(vec![a_sock]);
        // A's browser sees A's own records too: neither may become B's address.
        let shared = blinded_instance_name(&key, epoch);
        for own in [&a_rec.instance_name, &shared] {
            assert_eq!(on_a.ingest_blinded_record(own, vec![a_sock], now), None);
        }
        assert!(on_a.resolved_addrs(&b_id).is_empty());
        assert_eq!(
            on_a.ingest_blinded_record(&b_rec.instance_name, vec![b_sock], now),
            Some(b_id)
        );
        assert_eq!(on_a.resolved_addrs(&b_id), vec![b_sock]);

        // An older peer announces only the shared name, which mDNS may have renamed.
        let on_b = BlindedLookup::new();
        on_b.upsert_peer(a_id, key);
        on_b.set_own_addrs(vec![b_sock]);
        assert_eq!(
            on_b.ingest_blinded_record(&format!("{shared} (2)"), vec![a_sock], now),
            Some(a_id)
        );
    }

    #[test]
    fn browser_event_handler_does_not_double_divide_epoch() {
        let key = PairKey::from_bytes([0x44u8; 32]);
        let host_id = DeviceKey::generate().device_id();
        let now_unix = 1_800_000_123u64;
        let rec = AnnouncementRecord::blinded(
            &key,
            epoch_for(now_unix),
            51234,
            &["192.168.1.40:51234".parse().unwrap()],
            false,
        );
        let lookup = BlindedLookup::new();
        lookup.upsert_peer(host_id, key);
        let addrs = AnnouncementRecord::parse_txt_addrs(&rec.txt);
        assert_eq!(
            ingest_resolved_blinded_record(&lookup, &rec.instance_name, addrs.clone(), now_unix),
            Some(host_id)
        );
        assert_eq!(lookup.resolved_addrs(&host_id), addrs);
    }

    #[test]
    fn blinded_txt_records_hold_no_name_or_key() {
        let key = PairKey::from_bytes([0x33u8; 32]);
        let addrs = vec![
            "192.168.1.20:51234".parse().unwrap(),
            "8.8.8.8:51234".parse().unwrap(), // public -> excluded
        ];
        let rec = AnnouncementRecord::blinded(&key, 3_000_000, 51234, &addrs, false);
        assert_eq!(rec.txt.get("p").map(String::as_str), Some("51234"));
        assert_eq!(
            rec.txt.get("a0").map(String::as_str),
            Some("192.168.1.20:51234")
        );
        assert!(!rec.txt.contains_key("n"));
        assert!(!rec.txt.contains_key("id"));
        assert!(!rec.txt.contains_key("v"));
        assert!(!rec.txt.contains_key("a1"));
        assert_eq!(rec.txt.len(), 2);
    }

    #[test]
    fn the_pairing_announcement_holds_only_version_id_name_port_and_addresses() {
        let host_id = DeviceKey::generate().device_id();
        let rec = AnnouncementRecord::pairing(
            &host_id,
            "Gaming PC\n\t",
            51234,
            &["192.168.1.50:51234".parse().unwrap()],
            false,
        );
        assert_eq!(rec.instance_name.len(), BLINDED_NAME_CHARS);
        let keys: Vec<&str> = rec.txt.keys().map(String::as_str).collect();
        assert_eq!(keys, vec!["a0", "id", "n", "p", "v"]);
        assert_eq!(rec.txt.get("v").map(String::as_str), Some("1"));
        assert_eq!(
            rec.txt.get("id").map(String::as_str),
            Some(host_id.to_base32().as_str())
        );
        assert_eq!(rec.txt.get("n").map(String::as_str), Some("Gaming PC"));
        assert_eq!(rec.txt.get("p").map(String::as_str), Some("51234"));

        let parsed = AnnouncementRecord::parse_pairing_txt(&rec.txt).unwrap();
        assert_eq!(parsed.id, host_id);
        assert_eq!(parsed.name, "Gaming PC");
        assert_eq!(parsed.addrs, vec!["192.168.1.50:51234".parse().unwrap()]);
    }

    #[tokio::test]
    #[ignore = "uses real multicast mDNS on loopback (runs in Linux network namespace CI step)"]
    async fn real_mdns_pairing_announcement_is_browsable_on_loopback() {
        let host_id = DeviceKey::generate().device_id();
        let announcer = MdnsAnnouncer::new(true).expect("mdns daemon");
        let rec = AnnouncementRecord::pairing(
            &host_id,
            "Loopback Host",
            52001,
            &["127.0.0.1:52001".parse().unwrap()],
            true,
        );
        let name = rec.instance_name.clone();
        announcer.register(rec).expect("register");
        let found = browse_pairing_windows(Duration::from_secs(2), true)
            .await
            .expect("browse");
        announcer.unregister(&name).expect("unregister");
        announcer.shutdown();
        assert!(
            found
                .iter()
                .any(|h| h.id == host_id && h.name == "Loopback Host"),
            "expected to discover loopback pairing host, got {found:?}"
        );
    }
}
