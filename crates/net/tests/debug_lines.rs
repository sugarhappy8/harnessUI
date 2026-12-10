//! What the net crate writes to the debug log: the reason and the host, never the user name,
//! password, path, query or fragment of an address, which can hold keys.
//!
//! This binary holds a single test because it sets the process's global log subscriber: a
//! subscriber set for one thread misses events at a callsite another test's thread reached
//! first (tracing caches that callsite's interest from the other thread's view).

use std::io::Write;
use std::sync::{Arc, Mutex};

use net::{ContactLog, Reason};

/// Collects what the subscriber writes.
struct Sink(Arc<Mutex<Vec<u8>>>);

impl Write for Sink {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn debug_lines_carry_the_reason_and_host_only() {
    let written = Arc::new(Mutex::new(Vec::new()));
    let sink = written.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::DEBUG)
        .with_ansi(false)
        .with_writer(move || Sink(sink.clone()))
        .finish();
    tracing::subscriber::set_global_default(subscriber).expect("the only subscriber");

    // A noted request, a contact noted for a client the app does not own, and a loopback
    // refusal.
    let log = Arc::new(ContactLog::new());
    let client = net::client_with_log(Reason::RemoteMcpServer, log.clone())
        .build()
        .expect("client");
    drop(client.get(
        "https://someone:hunter2@mcp.example.test:8443/private/path?token=sk-live-123#fragment",
    ));
    net::note_outside_to(
        &log,
        Reason::UpdateCheck,
        &url::Url::parse(
            "https://someone:hunter2@updates.example.test/private/latest.json?token=sk-live-123",
        )
        .expect("url"),
    );
    let loopback = net::loopback().build().expect("client");
    drop(loopback.get(
        "http://someone:hunter2@refused.example.test/private/path?token=sk-live-123#fragment",
    ));

    let text = String::from_utf8(written.lock().unwrap().clone()).expect("text");
    for words in [
        "RemoteMcpServer",
        "mcp.example.test",
        "UpdateCheck",
        "updates.example.test",
        "refused.example.test",
    ] {
        assert!(text.contains(words), "{words:?} missing from {text}");
    }
    for word in [
        "someone",
        "hunter2",
        "private",
        "latest.json",
        "sk-live-123",
        "fragment",
        "token",
    ] {
        assert!(!text.contains(word), "{word:?} in {text}");
    }
}
