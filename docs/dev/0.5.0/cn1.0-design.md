# CN1.0: Connect Part 1 — Pinned Crates & Verified APIs

Verified against the resolved `Cargo.lock` and crate source trees on 2026-12-15 (`crates/connect`, `src-tauri`).

## 1. Pinned Crates and Feature Flags

| Crate | Workspace spec | Resolved | License | Features enabled | Why |
|---|---|---|---|---|---|
| `iroh` | `version = "1.7", default-features = false, features = ["tls-ring"]` | `1.7.0` | `MIT OR Apache-2.0` | `tls-ring` only | QUIC with pinned Ed25519 raw public keys. No `metrics` feature, no `portmapper` feature (OD-11e), no `aws-lc-rs`. |
| `mdns-sd` | `"0.23"` | `0.23.0` | `Apache-2.0 OR MIT` | `async, default, log, logging` | Private blinded LAN announcements and open pairing window announcements (`_harnessui._udp.local.`). |
| `spake2` | `"0.4"` | `0.4.0` | `MIT OR Apache-2.0` | `default, getrandom` | Symmetric SPAKE2 over `Ed25519Group` for 6-digit typed pairing. |
| `hkdf` | `"0.13"` | `0.13.0` | `MIT OR Apache-2.0` | none | Key derivation on `digest 0.11` matching workspace `sha2 0.11`. |
| `hmac` | `"0.13"` | `0.13.0` | `MIT OR Apache-2.0` | none | Confirmation MACs, blinded mDNS names, and per-session `load_key`s on `digest 0.11`. |
| `qrcode` | `version = "0.15", default-features = false` | `0.15.0` | `MIT OR Apache-2.0` | none | QR matrix cell generation (`EcLevel::M`) only; no image/SVG/EPS backends. |
| `rqrr` | `version = "0.11", default-features = false` | `0.11.0` | `(MIT OR Apache-2.0) AND ISC` | none | Decodes greyscale camera frames directly via `PreparedImage::prepare_from_greyscale`. |
| `data-encoding` | `"2"` | `2.11.1` | `MIT` | default | RFC 4648 unpadded upper-case base32 (`BASE32_NOPAD`) for `HUI1-` QR payloads, `DeviceId::to_base32`, and blinded names. |
| `zeroize` | `version = "1", features = ["derive"]` | `1.9.1` | `Apache-2.0 OR MIT` | `derive` | `Zeroizing<T>` wrappers for device keys, pair keys, tunnel keys, and SPAKE2 secrets in memory. |
| `keepawake` | `"0.6"` | `0.6.1` | `MIT` | default | Keeps the host awake while serving a paired request or while *Keep awake while sharing* is on (no child processes). |
| `gethostname` | `"1.1"` | `1.1.0` | `Apache-2.0` | default | Reads the computer's default display name without spawning `hostname`. |
| `hyper` (`src-tauri`) | `version = "1.12", default-features = false, features = ["server", "client", "http1"]` | `1.12.0` | `MIT` | `server, client, http1` | Added `"client"` for the guest loopback tunnel forwarding HTTP/1.1 over QUIC streams. |
| `windows` (`src-tauri`) | `version = "0.62"` | `0.62.x` | `MIT OR Apache-2.0` | added `Win32_Networking_NetworkListManager`, `Win32_System_Com` | Checks whether the active Windows network profile is Public in `src-tauri/src/connect/platform.rs`. |

## 2. Dependency Tree & Duplicate Digest Notes (`CN1.1`)

- **No `portmapper` (OD-11e):** `iroh` has `default-features = false, features = ["tls-ring"]`; `portmapper` does not appear anywhere in `cargo tree -p connect`.
- **No `aws-lc-rs`:** `iroh` uses `rustls` with `ring 0.17.14` (`tls-ring`). `aws-lc-rs` does not appear anywhere in `Cargo.lock`.
- **No `iroh` metrics feature:** `iroh` is built without its `metrics` feature (only `tls-ring`).
- **Digest duplicates:** Workspace `sha2 = "0.11"` (`digest 0.11.3`) is shared by our direct `hkdf 0.13.0` and `hmac 0.13.0`. `spake2 0.4.0` internally pulls `hkdf 0.12.4` / `hmac 0.12.1` / `sha2 0.10.9` (`digest 0.10.7`), which was already present in `Cargo.lock` and is permitted by `deny.toml` (`multiple-versions = "allow"`).

## 3. Verified `iroh 1.7.0` APIs

- **Builder & offline/LAN guarantees (`iroh::endpoint`):**
  - `Endpoint::builder(presets::Minimal)` sets only the `ring` crypto provider — never `presets::N0` (no pkarr publisher, no n0 DNS lookup, no n0 relays).
  - `.relay_mode(RelayMode::Disabled)` and `.clear_relay_transports()` ensure no relay transport is configured (OD-11b).
  - `.secret_key(SecretKey)` sets the Ed25519 device key.
  - `.alpns(vec![ALPN_LINK.to_vec(), ALPN_PAIR_QR.to_vec(), ALPN_PAIR_CODE.to_vec()])` registers the three ALPNs.
  - `.transport_config(QuicTransportConfig::builder().max_concurrent_bidi_streams(VarInt::from_u32(4)).max_idle_timeout(Some(IdleTimeout::try_from(Duration::from_secs(30))?)).keep_alive_interval(Duration::from_secs(10)).build())`.
  - `.hooks(gatekeeper)` installs an `EndpointHooks` implementation whose `after_handshake(&self, conn: &Connection) -> AfterHandshakeOutcome` inspects `conn.remote_id()`, `conn.alpn()`, and `conn.side()`, returning `AfterHandshakeOutcome::Reject { error_code: VarInt::from_u32(403), reason }` for unauthorized peers.
  - `.address_lookup(memory_lookup)` and `.address_lookup(blinded_lookup)` install the in-memory book (`iroh::address_lookup::MemoryLookup`) and our `BlindedLookup` implementing `iroh::address_lookup::AddressLookup`.
  - **Loopback test isolation:** Calling `.clear_ip_transports().bind_addr_with_opts(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port), BindOpts::default().set_prefix_len(8))` binds exclusively to `127.0.0.1` so tests never touch LAN interfaces or trigger macOS Local Network prompts.
  - **App listen binding:** `.clear_ip_transports().bind_addr(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port))` plus optional `[::]:port` with `BindOpts::default().set_is_required(false)`.
- **Connection helpers (`iroh::endpoint::Connection`):**
  - `conn.remote_id() -> EndpointId`, `conn.alpn() -> &[u8]`, `conn.side() -> Side`.
  - `conn.export_keying_material(&mut out, label, context)` (RFC 5705 TLS exporter used for SAS check code, SPAKE2 confirmation key, and `pair_key`).
  - `conn.paths().iter()` yields `Path<'_>` with `is_selected()` and `remote_addr() -> &TransportAddr` (`TransportAddr::Ip(SocketAddr)`).
  - `conn.close(VarInt, &[u8])` and `conn.weak_handle()` for immediate revocation when a device is removed or disallowed.
- **Router (`iroh::protocol::Router`):**
  - `Router::builder(endpoint).accept(ALPN_LINK, ...).accept(ALPN_PAIR_QR, ...).accept(ALPN_PAIR_CODE, ...).spawn()` and `router.shutdown().await`.

## 4. Verified Discovery, PAKE, QR & Keep-Awake APIs

- **`mdns-sd 0.23.0`:** `ServiceDaemon::new()`, `register(ServiceInfo)`, `unregister(fullname)`, `browse(service_type)`, `stop_browse(service_type)`, `shutdown()`. Loopback interfaces are controlled via `daemon.enable_interface(IfKind::LoopbackV4)` / `IfKind::LoopbackV6` (used in `#[ignore]` namespace multicast tests).
- **`spake2 0.4.0`:** `Spake2::<Ed25519Group>::start_symmetric(&Password::new(code.as_bytes()), &Identity::new(b"harnessui pair-code v1"))` and `state.finish(&peer_msg)`.
- **`qrcode 0.15.0`:** `QrCode::with_error_correction_level(text.as_bytes(), EcLevel::M)`, `code.width()`, `code.to_colors()` (`Color::Dark` → `1`, `Color::Light` → `0`).
- **`rqrr 0.11.0`:** `PreparedImage::prepare_from_greyscale(w, h, |x, y| grey[y * w + x])`, `img.detect_grids()`, `grid.decode()`.
- **`keepawake 0.6.1`:** `keepawake::Builder::default().idle(true).reason("Serving a paired harnessUI computer").app_name("harnessUI").app_reverse_domain("dev.harnessui.app").create()`.
