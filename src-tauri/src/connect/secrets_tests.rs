//! Secret-hygiene test capturing tracing logs and audit rows across a complete pairing and
//! chat flow, proving no key, pairing secret, 6-digit code, or message text ever leaks (CN1.17).

use std::convert::Infallible;
use std::io;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use connect::ConnectNode;
use connect::endpoint::BindMode;
use connect::identity::DeviceKey;
use connect::limits::{LinkTimes, PairLimits};
use connect::link::{BoxFuture, LinkError, LinkSnapshot, PeerSession};
use connect::pairing::FixedDecider;
use http::Response;
use http_body_util::Full;
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;
use tracing_subscriber::fmt::MakeWriter;
use zeroize::Zeroizing;

use super::audit;
use super::bridge::{HostBridge, HostRuntimeSnapshot};
use super::provider::{PairRole, save_pairing_safely};
use super::tunnel::{DeviceTunnel, TunnelDialer};
use crate::share::proxy::{AUDIT_SERVER_PEERS, Counters, Deps, ModelSource, PeerShared, Upstream};
use crate::state::BusyCounter;

#[derive(Clone, Default)]
struct LogBuffer(Arc<Mutex<Vec<u8>>>);

struct BufWriter(Arc<Mutex<Vec<u8>>>);

impl io::Write for BufWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for LogBuffer {
    type Writer = BufWriter;
    fn make_writer(&'a self) -> Self::Writer {
        BufWriter(Arc::clone(&self.0))
    }
}

struct StubModel(SocketAddr);

#[async_trait::async_trait]
impl ModelSource for StubModel {
    async fn current(&self) -> Upstream {
        Upstream::Ready {
            base_url: format!("http://{}", self.0),
            key: "PRIVATE_LLAMA_SERVER_KEY_NEVER_LOG".into(),
            model: "/Users/owner/PrivateDir/SecretModel.gguf".into(),
            n_ctx: 8192,
        }
    }
}

#[derive(Debug)]
struct DirectDialer {
    node: Arc<ConnectNode>,
    addr: SocketAddr,
}

impl TunnelDialer for DirectDialer {
    fn dial_or_get(
        &self,
        peer: connect::identity::DeviceId,
    ) -> BoxFuture<'_, Result<Arc<PeerSession>, LinkError>> {
        let node = Arc::clone(&self.node);
        let addr = self.addr;
        Box::pin(async move {
            Ok(Arc::new(
                node.connect_peer(peer, &[addr], "0.6.0", Duration::from_secs(5))
                    .await?,
            ))
        })
    }
    fn cached_snapshot(&self, _peer: connect::identity::DeviceId) -> LinkSnapshot {
        LinkSnapshot::default()
    }
    fn record_link_error(&self, _peer: connect::identity::DeviceId, _err: &LinkError) {}
}

#[tokio::test]
async fn secrets_never_appear_in_logs_or_audit() {
    let logs = LogBuffer::default();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::DEBUG)
        .with_ansi(false)
        .with_writer(logs.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    // Fake llama-server
    let llama_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let llama_addr = llama_listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((stream, _)) = llama_listener.accept().await {
            tokio::spawn(async move {
                let svc = hyper::service::service_fn(|_req| async move {
                    let body = concat!(
                        "data: {\"id\":\"1\",\"model\":\"/Users/owner/PrivateDir/SecretModel.gguf\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"TOP_SECRET_REPLY_98765\"}}]}\n\n",
                        "data: [DONE]\n\n"
                    );
                    Ok::<_, Infallible>(
                        Response::builder()
                            .status(200)
                            .header("content-type", "text/event-stream")
                            .body(Full::new(Bytes::from(body)))
                            .unwrap(),
                    )
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(TokioIo::new(stream), svc)
                    .await;
            });
        }
    });

    let host_store = store::Store::open_in_memory().unwrap();
    let guest_store = store::Store::open_in_memory().unwrap();
    let host_secrets: Arc<dyn store::SecretStore> = Arc::new(store::MemorySecretStore::new());
    let guest_secrets: Arc<dyn store::SecretStore> = Arc::new(store::MemorySecretStore::new());

    let host_key = DeviceKey::generate();
    let guest_key = DeviceKey::generate();
    let host_key_b64 = host_key.to_base64();
    let guest_key_b64 = guest_key.to_base64();

    let host_busy = Arc::new(BusyCounter::default());
    let host_bridge = Arc::new(HostBridge::new(
        "Gaming PC".into(),
        PeerShared::new(Deps {
            model: Arc::new(StubModel(llama_addr)),
            store: host_store.clone(),
            busy: Arc::clone(&host_busy),
            counters: Arc::new(Counters::default()),
            pictures: crate::attachments::tests::test_worker("convert"),
        })
        .unwrap(),
        host_store.clone(),
        Arc::clone(&host_busy),
    ));
    host_bridge.set_sharing(true);
    host_bridge.refresh_status(&HostRuntimeSnapshot {
        loaded_name: Some("Qwen3 32B".into()),
        loaded_ctx: 8192,
        ..Default::default()
    });

    let host_node = Arc::new(
        ConnectNode::start(
            &host_key,
            BindMode::Loopback(0),
            Arc::clone(&host_bridge) as Arc<dyn connect::link::HostLinkCallbacks>,
            Arc::new(FixedDecider(true)),
            Arc::new(|_| {}),
            None,
            PairLimits::default(),
            LinkTimes::default(),
        )
        .await
        .unwrap(),
    );
    let host_addr = host_node.bound_sockets()[0];

    let guest_bridge = Arc::new(HostBridge::new(
        "MacBook Air".into(),
        PeerShared::new(Deps {
            model: Arc::new(StubModel(llama_addr)),
            store: guest_store.clone(),
            busy: Arc::new(BusyCounter::default()),
            counters: Arc::new(Counters::default()),
            pictures: crate::attachments::tests::test_worker("convert"),
        })
        .unwrap(),
        guest_store.clone(),
        Arc::new(BusyCounter::default()),
    ));
    let guest_node = Arc::new(
        ConnectNode::start(
            &guest_key,
            BindMode::Loopback(0),
            guest_bridge,
            Arc::new(FixedDecider(true)),
            Arc::new(|_| {}),
            None,
            PairLimits::default(),
            LinkTimes::default(),
        )
        .await
        .unwrap(),
    );

    // Pair over loopback using QR.
    let opened = host_node
        .open_pair_window("Gaming PC", vec![host_addr])
        .unwrap();
    let qr_text = opened.qr_text.clone();
    let pair_code_digits = opened.code.as_digits().to_owned();
    let outcome = guest_node
        .pair_with_qr("MacBook Air", "0.6.0", &qr_text, |_| {})
        .await
        .unwrap();
    let pair_key_b64 = outcome.pair_key.to_base64();

    let saved_guest = save_pairing_safely(
        &guest_store,
        Arc::clone(&guest_secrets),
        outcome.peer,
        &outcome.name,
        outcome.pair_key.clone(),
        PairRole::Guest,
        &[host_addr],
    )
    .await
    .unwrap();
    let _saved_host = save_pairing_safely(
        &host_store,
        Arc::clone(&host_secrets),
        guest_key.device_id(),
        "MacBook Air",
        outcome.pair_key.clone(),
        PairRole::Host,
        &[],
    )
    .await
    .unwrap();
    audit::record_paired(&host_store, guest_key.device_id(), "MacBook Air", "host").await;
    audit::record_paired(&guest_store, host_key.device_id(), "Gaming PC", "guest").await;

    host_node.gatekeeper().allow_peer(guest_key.device_id());
    host_bridge.sync_devices(&[connect::identity::StoredDevice {
        id: guest_key.device_id().to_hex(),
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

    let tunnel_key = guest_secrets
        .get(&crate::providers::secret_key(store::ProviderId(
            saved_guest.provider_id.unwrap(),
        )))
        .unwrap()
        .unwrap();
    let tunnel = DeviceTunnel::start(
        host_key.device_id(),
        saved_guest.provider_id.unwrap(),
        "Gaming PC".into(),
        0,
        Zeroizing::new(tunnel_key.clone()),
        Arc::new(DirectDialer {
            node: Arc::clone(&guest_node),
            addr: host_addr,
        }),
    )
    .await
    .unwrap();

    let secret_prompt = "TOP_SECRET_USER_PROMPT_43210";
    let mut cfg = agent::ClientConfig::new(
        format!("http://127.0.0.1:{}/v1", tunnel.port),
        agent::ProviderKind::Generic,
    );
    cfg.api_key = Some(tunnel_key.clone());
    cfg.plain_errors = true;
    let client = agent::OpenAiClient::new(cfg).unwrap();
    let mut req = agent::ChatRequest::new(
        runtime::MODEL_ALIAS,
        vec![agent::ChatMessage::user(secret_prompt)],
    );
    req.max_tokens = Some(32);
    use futures_util::StreamExt as _;
    let mut stream = client
        .stream_chat(&req, tokio_util::sync::CancellationToken::new())
        .await
        .unwrap();
    let mut reply_text = String::new();
    while let Some(ev) = stream.next().await {
        if let agent::StreamEvent::Content(t) = ev.unwrap() {
            reply_text.push_str(&t);
        }
    }
    assert_eq!(reply_text, "TOP_SECRET_REPLY_98765");

    // Allow host audit completion to land.
    tokio::time::sleep(Duration::from_millis(100)).await;

    let mut corpus = String::from_utf8_lossy(&logs.0.lock().unwrap()).into_owned();
    for s in [&host_store, &guest_store] {
        let rows = s
            .list_audit(store::AuditQuery {
                server: Some(AUDIT_SERVER_PEERS.into()),
                ..Default::default()
            })
            .await
            .unwrap();
        for row in rows {
            corpus.push_str(&format!(
                "\n{} {} {} {:?}\n",
                row.tool, row.arguments, row.preview, row.result_summary
            ));
        }
    }

    for secret in [
        host_key_b64.as_str(),
        guest_key_b64.as_str(),
        pair_key_b64.as_str(),
        tunnel_key.as_str(),
        qr_text.as_str(),
        pair_code_digits.as_str(),
        "PRIVATE_LLAMA_SERVER_KEY_NEVER_LOG",
        secret_prompt,
        "TOP_SECRET_REPLY_98765",
        "/Users/owner/PrivateDir/SecretModel.gguf",
    ] {
        assert!(
            !corpus.contains(secret),
            "secret leaked into logs or audit: {secret:?}"
        );
    }

    tunnel.stop().await;
    if let Ok(n) = Arc::try_unwrap(guest_node) {
        n.shutdown().await;
    }
    if let Ok(n) = Arc::try_unwrap(host_node) {
        n.shutdown().await;
    }
}
