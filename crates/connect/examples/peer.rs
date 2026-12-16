//! Two-process manual test binary for Connect Part 1 (connect-p1.md 6.1, CN1.17).
//!
//! Run in two terminals with zero child spawning:
//!   Terminal 1 (host):  cargo run -p connect --example peer -- host
//!   Terminal 2 (guest): cargo run -p connect --example peer -- guest <HUI1-... QR text>

use std::sync::Arc;
use std::time::Duration;

use connect::ConnectNode;
use connect::endpoint::BindMode;
use connect::identity::{DeviceId, DeviceKey};
use connect::limits::{LinkTimes, PairLimits};
use connect::link::{BoxFuture, HostLinkCallbacks};
use connect::pairing::FixedDecider;
use connect::protocol::{HostStatus, LoadedModelInfo};
use connect::route::Route;
use iroh::endpoint::{RecvStream, SendStream};
use tokio::sync::watch;

#[derive(Debug)]
struct ExampleHost {
    status_tx: watch::Sender<HostStatus>,
    stop_tx: watch::Sender<u64>,
}

impl HostLinkCallbacks for ExampleHost {
    fn host_name(&self) -> String {
        "Example Host".into()
    }
    fn is_sharing(&self) -> bool {
        true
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
        _peer: DeviceId,
        _key: String,
    ) -> BoxFuture<'_, (bool, Option<String>)> {
        Box::pin(async { (false, Some("example host".into())) })
    }
    fn handle_http_stream(
        &self,
        _peer: DeviceId,
        _route: Route,
        mut send: SendStream,
        mut recv: RecvStream,
    ) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            let body = recv.read_to_end(64 * 1024).await.unwrap_or_default();
            let _ = send.write_all(b"OK:").await;
            let _ = send.write_all(&body).await;
            let _ = send.finish();
        })
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map(String::as_str).unwrap_or("help");
    let (status_tx, _) = watch::channel(HostStatus {
        model: Some(LoadedModelInfo {
            name: "Example Model".into(),
            ctx: 8192,
        }),
        ..HostStatus::default()
    });
    let (stop_tx, _) = watch::channel(0u64);
    let cb = Arc::new(ExampleHost { status_tx, stop_tx });

    match mode {
        "host" => {
            let key = DeviceKey::generate();
            let node = Arc::new(
                ConnectNode::start(
                    &key,
                    BindMode::Loopback(0),
                    cb,
                    Arc::new(FixedDecider(true)),
                    Arc::new(|res| {
                        eprintln!("pair outcome: {res:?}");
                    }),
                    None,
                    PairLimits::default(),
                    LinkTimes::default(),
                )
                .await
                .expect("start host"),
            );
            let addrs = node.bound_sockets();
            let opened = node
                .open_pair_window("Example Host", addrs)
                .expect("open window");
            println!("QR_TEXT={}", opened.qr_text);
            println!("CODE={}", opened.code.formatted());
            std::future::pending::<()>().await;
        }
        "guest" => {
            let qr = args.get(2).expect("pass QR text as second argument");
            let key = DeviceKey::generate();
            let node = ConnectNode::start(
                &key,
                BindMode::Loopback(0),
                cb,
                Arc::new(FixedDecider(false)),
                Arc::new(|_| {}),
                None,
                PairLimits::default(),
                LinkTimes::default(),
            )
            .await
            .expect("start guest");
            let outcome = node
                .pair_with_qr("Example Guest", "0.6.0", qr, |check| {
                    eprintln!("Check code: {check}");
                })
                .await
                .expect("pair with host");
            println!(
                "PAIRED peer={} name={}",
                outcome.peer.short_hex(),
                outcome.name
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
            node.shutdown().await;
        }
        _ => {
            eprintln!("Usage:\n  peer host\n  peer guest <HUI1-...>");
        }
    }
}
