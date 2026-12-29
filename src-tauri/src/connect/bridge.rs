//! Host-side bridge from incoming authenticated Connect QUIC streams to the share proxy,
//! live `HostStatus` publishing, active peer tracking, and remote model load handling (CN1.7b, CN1.13).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use connect::identity::{DeviceId, StoredDevice};
use connect::link::{BoxFuture, HostLinkCallbacks, RecvStream, SendStream};
use connect::protocol::{HostStatus, LoadableModel, LoadedModelInfo, load_key};
use connect::route::Route;
use rand::RngCore as _;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use super::audit;
use super::dto::UsingNowDto;
use super::words;
use crate::share::proxy::{PeerCaller, PeerLimiter, PeerShared, serve_peer};
use crate::state::BusyCounter;

/// One installed chat model eligible for remote loading (path never leaves the host).
#[derive(Debug, Clone)]
pub struct LocalChatModelCandidate {
    pub path: String,
    pub display_name: String,
    pub size_bytes: u64,
}

/// Callback invoked when a paired guest sends `LoadRequest { key }` and the key matches an
/// installed chat model while the host is not busy writing its own reply.
pub trait RemoteModelLoader: Send + Sync + std::fmt::Debug + 'static {
    fn load_model(&self, path: String) -> BoxFuture<'_, Result<(), String>>;
}

/// Snapshot of the host runtime & installed chat models fed into `HostBridge::refresh_status`.
#[derive(Debug, Clone, Default)]
pub struct HostRuntimeSnapshot {
    pub loaded_name: Option<String>,
    pub loaded_ctx: u32,
    pub loading: bool,
    pub advertisable_addrs: Vec<String>,
    pub relay: Option<String>,
    pub free_memory_bytes: Option<u64>,
    pub loadable_models: Vec<LocalChatModelCandidate>,
}

/// Host bridge implementing `connect::link::HostLinkCallbacks`.
pub struct HostBridge {
    host_name: RwLock<String>,
    sharing: AtomicBool,
    allow_remote_load: AtomicBool,
    peer_names: RwLock<HashMap<DeviceId, String>>,
    limiters: Mutex<HashMap<DeviceId, Arc<PeerLimiter>>>,
    active_peers: Mutex<HashMap<DeviceId, usize>>,
    peer_shared: PeerShared,
    store: store::Store,
    busy: Arc<BusyCounter>,
    status_tx: watch::Sender<HostStatus>,
    stop_tx: watch::Sender<u64>,
    session_key: RwLock<[u8; 32]>,
    load_keys: RwLock<HashMap<String, LocalChatModelCandidate>>,
    cancel_all: RwLock<CancellationToken>,
    loader: RwLock<Option<Arc<dyn RemoteModelLoader>>>,
    on_activity: RwLock<Option<Arc<dyn Fn() + Send + Sync>>>,
    on_peer_reached: RwLock<Option<Arc<dyn Fn() + Send + Sync>>>,
    on_notice: RwLock<Option<NoticeCallback>>,
    on_using_changed: RwLock<Option<Arc<dyn Fn() + Send + Sync>>>,
}

type NoticeCallback = Arc<dyn Fn(String) + Send + Sync>;

impl std::fmt::Debug for HostBridge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HostBridge")
            .field("sharing", &self.sharing.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

impl HostBridge {
    pub fn new(
        host_name: String,
        peer_shared: PeerShared,
        store: store::Store,
        busy: Arc<BusyCounter>,
    ) -> Self {
        let mut session_key = [0u8; 32];
        rand::rng().fill_bytes(&mut session_key);
        let (status_tx, _) = watch::channel(HostStatus::default());
        let (stop_tx, _) = watch::channel(0u64);
        Self {
            host_name: RwLock::new(host_name),
            sharing: AtomicBool::new(false),
            allow_remote_load: AtomicBool::new(false),
            peer_names: RwLock::new(HashMap::new()),
            limiters: Mutex::new(HashMap::new()),
            active_peers: Mutex::new(HashMap::new()),
            peer_shared,
            store,
            busy,
            status_tx,
            stop_tx,
            session_key: RwLock::new(session_key),
            load_keys: RwLock::new(HashMap::new()),
            cancel_all: RwLock::new(CancellationToken::new()),
            loader: RwLock::new(None),
            on_activity: RwLock::new(None),
            on_peer_reached: RwLock::new(None),
            on_notice: RwLock::new(None),
            on_using_changed: RwLock::new(None),
        }
    }

    pub fn set_loader(&self, loader: Arc<dyn RemoteModelLoader>) {
        *self.loader.write().unwrap_or_else(|e| e.into_inner()) = Some(loader);
    }

    pub fn set_hooks(
        &self,
        on_activity: Arc<dyn Fn() + Send + Sync>,
        on_peer_reached: Arc<dyn Fn() + Send + Sync>,
        on_notice: Arc<dyn Fn(String) + Send + Sync>,
        on_using_changed: Arc<dyn Fn() + Send + Sync>,
    ) {
        *self.on_activity.write().unwrap_or_else(|e| e.into_inner()) = Some(on_activity);
        *self
            .on_peer_reached
            .write()
            .unwrap_or_else(|e| e.into_inner()) = Some(on_peer_reached);
        *self.on_notice.write().unwrap_or_else(|e| e.into_inner()) = Some(on_notice);
        *self
            .on_using_changed
            .write()
            .unwrap_or_else(|e| e.into_inner()) = Some(on_using_changed);
    }

    pub fn set_host_name(&self, name: String) {
        *self.host_name.write().unwrap_or_else(|e| e.into_inner()) = name;
    }

    pub fn set_allow_remote_load(&self, allow: bool) {
        self.allow_remote_load.store(allow, Ordering::SeqCst);
    }

    /// Updates sharing state. Rotates the remote-load HMAC session key whenever sharing starts,
    /// invalidating any keys handed out during a previous session (connect-p1.md 3.13).
    pub fn set_sharing(&self, on: bool) {
        let was = self.sharing.swap(on, Ordering::SeqCst);
        if on && !was {
            let mut next = [0u8; 32];
            rand::rng().fill_bytes(&mut next);
            *self.session_key.write().unwrap_or_else(|e| e.into_inner()) = next;
            *self.cancel_all.write().unwrap_or_else(|e| e.into_inner()) = CancellationToken::new();
        } else if !on && was {
            self.load_keys
                .write()
                .unwrap_or_else(|e| e.into_inner())
                .clear();
        }
    }

    /// Signals *Stop* to every connected guest (`ControlMessage::Stopped`) and cancels all
    /// in-flight paired HTTP streams immediately.
    pub fn stop_all_peers(&self) {
        self.sharing.store(false, Ordering::SeqCst);
        self.stop_tx.send_modify(|stops| *stops += 1);
        let old = std::mem::replace(
            &mut *self.cancel_all.write().unwrap_or_else(|e| e.into_inner()),
            CancellationToken::new(),
        );
        old.cancel();
        self.load_keys
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }

    /// Syncs the known display names of paired computers so audit rows and the using bar show
    /// up-to-date names.
    pub fn sync_devices(&self, devices: &[StoredDevice]) {
        let mut names = self.peer_names.write().unwrap_or_else(|e| e.into_inner());
        names.clear();
        for d in devices {
            if let Ok(id) = DeviceId::from_hex(&d.id) {
                names.insert(id, d.name.clone());
            }
        }
        let mut limiters = self.limiters.lock().unwrap_or_else(|e| e.into_inner());
        limiters.retain(|id, _| names.contains_key(id));
    }

    /// Computes and broadcasts the latest `HostStatus` to all connected guests.
    pub fn refresh_status(&self, snap: &HostRuntimeSnapshot) -> HostStatus {
        let busy = self.busy.snapshot();
        let busy_here = busy.chat_turns > 0 || busy.model_checks > 0;
        let peer_queue: u32 = self
            .limiters
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .map(|l| l.queued_count() as u32)
            .sum();
        let queue = peer_queue + u32::from(busy_here);

        let can_load = if self.allow_remote_load.load(Ordering::SeqCst) {
            let key = *self.session_key.read().unwrap_or_else(|e| e.into_inner());
            let mut map = HashMap::new();
            let mut list = Vec::with_capacity(snap.loadable_models.len());
            for m in &snap.loadable_models {
                let k = load_key(&key, &m.path);
                let size_gb = (m.size_bytes as f64) / (1024.0 * 1024.0 * 1024.0);
                let rounded = (size_gb * 10.0).round() / 10.0;
                list.push(LoadableModel {
                    key: k.clone(),
                    name: m.display_name.clone(),
                    size_gb: rounded,
                });
                map.insert(k, m.clone());
            }
            *self.load_keys.write().unwrap_or_else(|e| e.into_inner()) = map;
            Some(list)
        } else {
            self.load_keys
                .write()
                .unwrap_or_else(|e| e.into_inner())
                .clear();
            None
        };

        let status = HostStatus {
            model: snap.loaded_name.as_ref().map(|name| LoadedModelInfo {
                name: name.clone(),
                ctx: snap.loaded_ctx,
            }),
            loading: snap.loading,
            busy_here,
            queue,
            can_load,
            addrs: snap.advertisable_addrs.clone(),
            relay: snap.relay.clone(),
            free_memory_bytes: snap.free_memory_bytes,
        };
        // `send` drops the value while nobody is connected, and the next guest would be welcomed
        // with an older one.
        self.status_tx.send_replace(status.clone());
        status
    }

    /// List of paired computers actively executing an HTTP request on this host right now.
    pub fn using_now(&self) -> Vec<UsingNowDto> {
        let active = self.active_peers.lock().unwrap_or_else(|e| e.into_inner());
        let names = self.peer_names.read().unwrap_or_else(|e| e.into_inner());
        let mut out: Vec<UsingNowDto> = active
            .iter()
            .filter(|(_, count)| **count > 0)
            .map(|(id, _)| UsingNowDto {
                name: names
                    .get(id)
                    .cloned()
                    .unwrap_or_else(|| connect::identity::FALLBACK_COMPUTER_NAME.to_owned()),
            })
            .collect();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    /// Total number of paired-computer streams currently running on this host.
    pub fn active_stream_count(&self) -> usize {
        self.active_peers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .sum()
    }

    /// Counts one running stream of `peer` until the returned guard is dropped.
    fn stream_started(&self, peer: DeviceId) -> ActiveStream<'_> {
        *self
            .active_peers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(peer)
            .or_insert(0) += 1;
        self.fire_using_changed();
        ActiveStream { bridge: self, peer }
    }

    fn peer_name(&self, peer: DeviceId) -> String {
        self.peer_names
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&peer)
            .cloned()
            .unwrap_or_else(|| connect::identity::FALLBACK_COMPUTER_NAME.to_owned())
    }

    fn limiter_for(&self, peer: DeviceId) -> Arc<PeerLimiter> {
        let mut map = self.limiters.lock().unwrap_or_else(|e| e.into_inner());
        Arc::clone(
            map.entry(peer)
                .or_insert_with(|| Arc::new(PeerLimiter::new())),
        )
    }

    fn fire_activity(&self) {
        if let Some(cb) = self
            .on_activity
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        {
            cb();
        }
    }

    fn fire_using_changed(&self) {
        if let Some(cb) = self
            .on_using_changed
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        {
            cb();
        }
    }
}

/// One running stream of a paired computer. A guest that disconnects has its streams' tasks
/// aborted, so the count goes down in `Drop` and not after the reply.
struct ActiveStream<'a> {
    bridge: &'a HostBridge,
    peer: DeviceId,
}

impl Drop for ActiveStream<'_> {
    fn drop(&mut self) {
        {
            let mut active = self
                .bridge
                .active_peers
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if let Some(count) = active.get_mut(&self.peer) {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    active.remove(&self.peer);
                }
            }
        }
        self.bridge.fire_using_changed();
        self.bridge.fire_activity();
    }
}

impl HostLinkCallbacks for HostBridge {
    fn host_name(&self) -> String {
        self.host_name
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn is_sharing(&self) -> bool {
        self.sharing.load(Ordering::SeqCst)
    }

    fn current_status(&self) -> HostStatus {
        self.status_tx.borrow().clone()
    }

    fn subscribe_status(&self) -> watch::Receiver<HostStatus> {
        self.status_tx.subscribe()
    }

    fn subscribe_stop(&self) -> watch::Receiver<u64> {
        self.stop_tx.subscribe()
    }

    fn handle_load_request(
        &self,
        peer: DeviceId,
        key: String,
    ) -> BoxFuture<'_, (bool, Option<String>)> {
        Box::pin(async move {
            if !self.is_sharing() || !self.allow_remote_load.load(Ordering::SeqCst) {
                return (false, Some("not_allowed".into()));
            }
            let candidate = self
                .load_keys
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .get(&key)
                .cloned();
            let Some(candidate) = candidate else {
                return (false, Some("unknown_key".into()));
            };

            let busy = self.busy.snapshot();
            if busy.chat_turns > 0 || busy.model_checks > 0 {
                let host = self.host_name();
                return (false, Some(words::err_busy_here(&host)));
            }

            let Some(loader) = self
                .loader
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
            else {
                return (false, Some("not_available".into()));
            };

            self.fire_activity();
            match loader.load_model(candidate.path.clone()).await {
                Ok(()) => {
                    let guest_name = self.peer_name(peer);
                    audit::record_remote_load(
                        &self.store,
                        peer,
                        &guest_name,
                        &candidate.display_name,
                    )
                    .await;
                    if let Some(cb) = self
                        .on_notice
                        .read()
                        .unwrap_or_else(|e| e.into_inner())
                        .clone()
                    {
                        cb(words::loaded_notice(&guest_name, &candidate.display_name));
                    }
                    (true, None)
                }
                Err(reason) => (false, Some(reason)),
            }
        })
    }

    fn handle_http_stream(
        &self,
        peer: DeviceId,
        route: Route,
        send: SendStream,
        recv: RecvStream,
    ) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            // Read before sharing is, so a Stop in between still cancels this stream.
            let cancel = self
                .cancel_all
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .child_token();
            if !self.is_sharing() {
                return;
            }
            self.fire_activity();
            if let Some(cb) = self
                .on_peer_reached
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
            {
                cb();
            }

            let _running = self.stream_started(peer);

            let host_name = self.host_name();
            let caller = Arc::new(PeerCaller {
                device: peer.short_hex(),
                name: self.peer_name(peer),
                route,
                limiter: self.limiter_for(peer),
                busy_message: words::err_busy(&host_name),
            });
            let io = tokio::io::join(recv, send);
            serve_peer(io, self.peer_shared.clone(), caller, cancel).await;
        })
    }

    fn on_peer_session(&self, peer: DeviceId, route: Route, connected: bool) {
        if connected
            && let Some(cb) = self
                .on_peer_reached
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
        {
            cb();
        }
        let store = self.store.clone();
        let name = self.peer_name(peer);
        tokio::spawn(async move {
            audit::record_session(&store, peer, &name, route, connected).await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::share::proxy::{Counters, Deps, ModelSource, Upstream};
    use crate::state::BusyKind;
    use connect::identity::DeviceKey;

    struct IdleModel;

    #[async_trait::async_trait]
    impl ModelSource for IdleModel {
        async fn current(&self) -> Upstream {
            Upstream::NotLoaded
        }
    }

    #[derive(Debug)]
    struct FakeLoader {
        loaded: Arc<Mutex<Vec<String>>>,
    }

    impl RemoteModelLoader for FakeLoader {
        fn load_model(&self, path: String) -> BoxFuture<'_, Result<(), String>> {
            let loaded = Arc::clone(&self.loaded);
            Box::pin(async move {
                loaded.lock().unwrap().push(path);
                Ok(())
            })
        }
    }

    fn make_bridge() -> (HostBridge, store::Store, Arc<BusyCounter>) {
        let store = store::Store::open_in_memory().unwrap();
        let busy = Arc::new(BusyCounter::default());
        let peer_shared = PeerShared::new(Deps {
            model: Arc::new(IdleModel),
            store: store.clone(),
            busy: Arc::clone(&busy),
            counters: Arc::new(Counters::default()),
            pictures: crate::attachments::tests::test_worker("convert"),
        })
        .unwrap();
        let bridge = HostBridge::new(
            "Gaming PC".into(),
            peer_shared,
            store.clone(),
            Arc::clone(&busy),
        );
        (bridge, store, busy)
    }

    #[test]
    fn a_status_set_while_nobody_is_connected_welcomes_the_next_guest() {
        let (bridge, _, _) = make_bridge();
        bridge.refresh_status(&HostRuntimeSnapshot {
            loaded_name: Some("Qwen3 32B".into()),
            loaded_ctx: 32768,
            ..Default::default()
        });
        let model = bridge.current_status().model.expect("the loaded model");
        assert_eq!(model.name, "Qwen3 32B");

        let before = *bridge.subscribe_stop().borrow();
        bridge.stop_all_peers();
        assert_ne!(*bridge.subscribe_stop().borrow(), before);
    }

    #[tokio::test]
    async fn a_stream_whose_guest_is_gone_is_not_counted_any_more() {
        let (bridge, _, _) = make_bridge();
        let bridge = Arc::new(bridge);
        let counts = Arc::new(Mutex::new(Vec::new()));
        let (seen, weak) = (Arc::clone(&counts), Arc::downgrade(&bridge));
        bridge.set_hooks(
            Arc::new(|| {}),
            Arc::new(|| {}),
            Arc::new(|_| {}),
            Arc::new(move || {
                if let Some(b) = weak.upgrade() {
                    seen.lock().unwrap().push(b.active_stream_count());
                }
            }),
        );
        let peer = DeviceKey::generate().device_id();
        let (started_tx, started) = tokio::sync::oneshot::channel();
        let serving = Arc::clone(&bridge);
        let task = tokio::spawn(async move {
            let _running = serving.stream_started(peer);
            let _ = started_tx.send(());
            std::future::pending::<()>().await;
        });
        started.await.unwrap();
        assert_eq!(bridge.using_now().len(), 1);

        // What the link does with every stream of a connection that closed.
        task.abort();
        let _ = task.await;
        assert_eq!(bridge.active_stream_count(), 0);
        assert!(bridge.using_now().is_empty());
        assert_eq!(*counts.lock().unwrap(), vec![1, 0]);
    }

    #[test]
    fn the_load_list_has_names_and_keys_but_no_paths() {
        let (bridge, _, _) = make_bridge();
        bridge.set_sharing(true);
        bridge.set_allow_remote_load(true);

        let snap = HostRuntimeSnapshot {
            loaded_name: Some("Qwen3 32B".into()),
            loaded_ctx: 32768,
            loading: false,
            advertisable_addrs: vec![],
            relay: None,
            free_memory_bytes: Some(12 * 1024 * 1024 * 1024),
            loadable_models: vec![LocalChatModelCandidate {
                path: "/Users/owner/PrivateModels/Secret-Qwen3-32B-Q4.gguf".into(),
                display_name: "Qwen3 32B".into(),
                size_bytes: 19_000_000_000,
            }],
        };
        let status = bridge.refresh_status(&snap);
        let list = status.can_load.expect("can_load populated when allowed");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Qwen3 32B");
        assert!(!list[0].key.is_empty());
        let json = serde_json::to_string(&list).unwrap();
        assert!(!json.contains("/Users/"));
        assert!(!json.contains("PrivateModels"));
        assert!(!json.contains("Secret-Qwen3"));

        // Turning off allow_remote_load hides can_load completely.
        bridge.set_allow_remote_load(false);
        let status2 = bridge.refresh_status(&snap);
        assert!(status2.can_load.is_none());
    }

    #[tokio::test]
    async fn an_unknown_key_is_refused() {
        let (bridge, _, _) = make_bridge();
        bridge.set_sharing(true);
        bridge.set_allow_remote_load(true);
        let loaded = Arc::new(Mutex::new(Vec::new()));
        bridge.set_loader(Arc::new(FakeLoader {
            loaded: Arc::clone(&loaded),
        }));
        let snap = HostRuntimeSnapshot {
            loadable_models: vec![LocalChatModelCandidate {
                path: "/models/a.gguf".into(),
                display_name: "Model A".into(),
                size_bytes: 4_000_000_000,
            }],
            ..Default::default()
        };
        let status = bridge.refresh_status(&snap);
        let old_key = status.can_load.unwrap()[0].key.clone();

        let peer = DeviceKey::generate().device_id();
        // Raw path or forged key is refused.
        let (ok, reason) = bridge
            .handle_load_request(peer, "/models/a.gguf".into())
            .await;
        assert!(!ok);
        assert_eq!(reason.as_deref(), Some("unknown_key"));

        // Rotating the session key on sharing restart invalidates the old key.
        bridge.set_sharing(false);
        bridge.set_sharing(true);
        let _ = bridge.refresh_status(&snap);
        let (ok2, reason2) = bridge.handle_load_request(peer, old_key).await;
        assert!(!ok2);
        assert_eq!(reason2.as_deref(), Some("unknown_key"));
        assert!(loaded.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_load_writes_an_audit_row_and_shows_a_notice() {
        let (bridge, store, busy) = make_bridge();
        let peer = DeviceKey::generate().device_id();
        bridge.sync_devices(&[StoredDevice {
            id: peer.to_hex(),
            name: "MacBook Air".into(),
            paired_at: "2026-12-15T00:00:00Z".into(),
            can_use_mine: true,
            i_use_theirs: false,
            lend_memory: false,
            borrow_memory: false,
            last_addrs: vec![],
            relay: None,
            tunnel_port: None,
            provider_id: None,
        }]);
        bridge.set_sharing(true);
        bridge.set_allow_remote_load(true);
        let loaded = Arc::new(Mutex::new(Vec::new()));
        bridge.set_loader(Arc::new(FakeLoader {
            loaded: Arc::clone(&loaded),
        }));
        let notices = Arc::new(Mutex::new(Vec::new()));
        let notices_cb = Arc::clone(&notices);
        bridge.set_hooks(
            Arc::new(|| {}),
            Arc::new(|| {}),
            Arc::new(move |msg| notices_cb.lock().unwrap().push(msg)),
            Arc::new(|| {}),
        );

        let snap = HostRuntimeSnapshot {
            loadable_models: vec![LocalChatModelCandidate {
                path: "/secret/folder/Qwen3-32B.gguf".into(),
                display_name: "Qwen3 32B".into(),
                size_bytes: 19_000_000_000,
            }],
            ..Default::default()
        };
        let key = bridge.refresh_status(&snap).can_load.unwrap()[0]
            .key
            .clone();

        // While host is writing its own reply, load is refused with errBusyHere.
        let guard = busy.hold(BusyKind::ChatTurn);
        let (ok_busy, reason_busy) = bridge.handle_load_request(peer, key.clone()).await;
        assert!(!ok_busy);
        assert_eq!(
            reason_busy.as_deref(),
            Some(words::err_busy_here("Gaming PC").as_str())
        );
        drop(guard);

        // Once idle, load succeeds, writes audit row (without path), and fires notice.
        let (ok, reason) = bridge.handle_load_request(peer, key).await;
        assert!(ok, "{reason:?}");
        assert!(reason.is_none());
        assert_eq!(
            loaded.lock().unwrap().as_slice(),
            &["/secret/folder/Qwen3-32B.gguf".to_owned()]
        );
        assert_eq!(
            notices.lock().unwrap().as_slice(),
            &["MacBook Air loaded Qwen3 32B on this computer.".to_owned()]
        );

        let rows = store
            .list_audit(store::AuditQuery {
                server: Some(crate::share::proxy::AUDIT_SERVER_PEERS.into()),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].tool, "load");
        let args = rows[0].arguments.to_string();
        assert!(args.contains("MacBook Air"));
        assert!(args.contains("Qwen3 32B"));
        assert!(!args.contains("/secret/"));
        assert!(!rows[0].preview.contains("/secret/"));
    }
}
