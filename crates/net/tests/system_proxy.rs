//! A client with a reason uses the system proxy unless told not to, as reqwest does; a loopback
//! client never does, whatever the proxy variables say (a proxy would receive what the engines
//! are sent, and their keys). The app's contact list notes the host asked for, not the proxy,
//! and `system_proxy_applies` agrees with the clients. Nothing here leaves this computer: the
//! "proxy" is a server on 127.0.0.1 that answers by itself.
//!
//! This binary holds a single test because it sets proxy variables for the whole process.

use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use net::Reason;
use url::Url;

/// Answers every request on `listener` with `body`, and writes down each request line.
fn serve(listener: TcpListener, body: &'static str) -> Arc<Mutex<Vec<String>>> {
    let lines = Arc::new(Mutex::new(Vec::new()));
    let seen = lines.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            answer(stream, &seen, body);
        }
    });
    lines
}

fn answer(mut stream: TcpStream, seen: &Mutex<Vec<String>>, body: &str) {
    let mut reader = BufReader::new(stream.try_clone().expect("clone"));
    let mut first = String::new();
    if reader.read_line(&mut first).is_err() || first.is_empty() {
        return;
    }
    let mut line = String::new();
    while reader.read_line(&mut line).is_ok_and(|n| n > 0) {
        if line == "\r\n" || line == "\n" {
            break;
        }
        line.clear();
    }
    seen.lock().unwrap().push(first.trim_end().to_owned());
    let reply = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(reply.as_bytes());
}

/// Resolves every name to 127.0.0.1, so a client without a proxy reaches the test's server.
struct ToThisComputer;

impl reqwest::dns::Resolve for ToThisComputer {
    fn resolve(&self, _name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        Box::pin(async {
            let addrs: reqwest::dns::Addrs =
                Box::new(std::iter::once(SocketAddr::from(([127, 0, 0, 1], 0))));
            Ok(addrs)
        })
    }
}

#[test]
fn clients_use_the_system_proxy_unless_told_not_to_and_loopback_never() {
    let proxy_listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind");
    let direct_listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind");
    let proxy = format!(
        "http://127.0.0.1:{}",
        proxy_listener.local_addr().expect("address").port()
    );
    let port = direct_listener.local_addr().expect("address").port();
    // SAFETY: this is the only test in this binary and it sets the variables before it
    // starts any thread or runtime, so nothing reads the environment concurrently.
    unsafe {
        for name in [
            "HTTP_PROXY",
            "http_proxy",
            "HTTPS_PROXY",
            "https_proxy",
            "ALL_PROXY",
            "all_proxy",
        ] {
            std::env::set_var(name, &proxy);
        }
        for name in ["NO_PROXY", "no_proxy", "REQUEST_METHOD"] {
            std::env::remove_var(name);
        }
    }
    let proxied = serve(proxy_listener, "proxy");
    let direct = serve(direct_listener, "direct");

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    runtime.block_on(async {
        let text = |client: net::NetClient, address: String| async move {
            let response = client.get(&address).send().await.expect(&address);
            response.text().await.expect(&address)
        };
        // A client with a reason goes through the proxy, as reqwest's clients do.
        let client = net::client(Reason::WebSearch)
            .dns_resolver(Arc::new(ToThisComputer))
            .build()
            .expect("client");
        let address = format!("http://example.test:{port}/search?q=private");
        assert_eq!(text(client, address).await, "proxy");
        // Told not to, it does not.
        let client = net::client(Reason::WebSearch)
            .no_proxy()
            .dns_resolver(Arc::new(ToThisComputer))
            .build()
            .expect("client");
        let address = format!("http://direct.test:{port}/");
        assert_eq!(text(client, address).await, "direct");
        // A loopback client never does, even when nothing says no proxy.
        let client = net::loopback().build().expect("client");
        for host in ["127.0.0.1", "localhost"] {
            let address = format!("http://{host}:{port}/");
            assert_eq!(text(client.clone(), address).await, "direct", "{host}");
        }
    });

    let proxied = proxied.lock().unwrap().clone();
    assert_eq!(
        proxied,
        [format!(
            "GET http://example.test:{port}/search?q=private HTTP/1.1"
        )]
    );
    assert_eq!(direct.lock().unwrap().len(), 3);

    // The app's list holds the hosts asked for, proxied or not, and nothing of this computer.
    let rows: Vec<_> = net::contacts()
        .into_iter()
        .map(|c| (c.reason, c.host, c.port))
        .collect();
    assert_eq!(
        rows,
        [
            (Reason::WebSearch, "direct.test".to_owned(), port),
            (Reason::WebSearch, "example.test".to_owned(), port),
        ]
    );
    net::note_outside(
        Reason::UpdateCheck,
        &Url::parse("https://updates.example.test/latest.json?key=private").expect("url"),
    );
    let newest = &net::contacts()[0];
    assert_eq!(
        (newest.reason, newest.host.as_str(), newest.port),
        (Reason::UpdateCheck, "updates.example.test", 443)
    );

    // The proxy check reads the same settings.
    for address in ["http://example.test/", "https://example.test/x?q=1"] {
        let url = Url::parse(address).expect("url");
        assert!(net::system_proxy_applies(&url), "{address}");
    }
}
