//! Pairing windows, host/guest QR and 6-digit SPAKE2 pairing flows, and every refusal path (CN1.4).

use std::collections::VecDeque;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STD;
use iroh::endpoint::{Connection, ConnectionError, VarInt};
use iroh::{Endpoint, EndpointAddr, TransportAddr};
use rand::RngCore;
use tokio::sync::oneshot;
use zeroize::Zeroizing;

use crate::code::PairCode;
use crate::discovery::{AnnouncementRecord, Announcer};
use crate::identity::{DeviceId, PairKey, sanitize_name};
use crate::limits::{
    ALPN_PAIR_CODE, ALPN_PAIR_QR, CLOSE_CODE_OK, CLOSE_CODE_PROTOCOL_ERROR, PROTOCOL_VERSION,
    PairLimits,
};
use crate::pake::{
    ConfirmRole, PAIR_CODE_EXPORTER_LABEL, PAIR_KEY_EXPORTER_LABEL, PakeSession,
    compute_confirm_mac, constant_time_eq, derive_confirm_key, derive_pair_key, id_context,
    verify_confirm_mac,
};
use crate::payload::{PayloadError, QrPayload};
use crate::protocol::{PairMessage, ProtocolError, read_frame, write_frame};
use crate::qr::{QrMatrix, encode_qr};
use crate::sas::CheckCode;

/// Clock abstraction so pairing expiry and hourly window limits are tested deterministically
/// without touching real sockets or faking tokio time.
pub trait Clock: Send + Sync + std::fmt::Debug {
    fn now_unix_secs(&self) -> u64;
}

/// Real wall-clock implementation.
#[derive(Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_unix_secs(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
}

/// Test clock that can be advanced deterministically.
#[derive(Debug)]
pub struct FakeClock(AtomicU64);

impl FakeClock {
    #[must_use]
    pub fn new(start_unix_secs: u64) -> Self {
        Self(AtomicU64::new(start_unix_secs))
    }

    pub fn advance(&self, secs: u64) {
        self.0.fetch_add(secs, Ordering::SeqCst);
    }
}

impl Clock for FakeClock {
    fn now_unix_secs(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// Every pairing refusal defined in connect-p1.md 3.3 and connect-later.md 3.4 (CN2.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PairRefusal {
    Expired,
    Wrong,
    Used,
    Declined,
    TimedOut,
    TooManyTries,
    TooManyWindows,
    NotGenuine,
    Unreachable,
    NewerCode,
    /// The QR/pasted code carries a relay URL that differs from this computer's relay setting.
    RelayNeeded(String),
}

impl PairRefusal {
    /// Wire reason sent in `PairRefused { reason }`.
    #[must_use]
    pub fn wire_reason(&self) -> &'static str {
        match self {
            Self::Expired => "expired",
            Self::Wrong => "wrong",
            Self::Used => "used",
            Self::Declined => "declined",
            Self::TimedOut => "timed_out",
            Self::TooManyTries => "too_many_tries",
            Self::TooManyWindows => "too_many_windows",
            Self::NotGenuine => "not_genuine",
            Self::Unreachable => "unreachable",
            Self::NewerCode => "newer_code",
            Self::RelayNeeded(_) => "relay_needed",
        }
    }

    /// Parses a wire reason string from `PairRefused`.
    #[must_use]
    pub fn from_wire_reason(reason: &str) -> Self {
        match reason {
            "expired" => Self::Expired,
            "wrong" => Self::Wrong,
            "used" => Self::Used,
            "declined" => Self::Declined,
            "timed_out" | "timedOut" => Self::TimedOut,
            "too_many_tries" | "tooManyTries" => Self::TooManyTries,
            "too_many_windows" | "tooManyCodes" => Self::TooManyWindows,
            "not_genuine" | "notGenuine" => Self::NotGenuine,
            "newer_code" | "newerCode" => Self::NewerCode,
            _ => Self::Unreachable,
        }
    }

    /// Reason code sent to the webview in `PairResultDto.reason`.
    #[must_use]
    pub fn dto_reason(&self) -> &'static str {
        match self {
            Self::Expired => "expired",
            Self::Wrong => "wrong",
            Self::Used => "used",
            Self::Declined => "declined",
            Self::TimedOut => "timedOut",
            Self::TooManyTries => "tooManyTries",
            Self::TooManyWindows => "tooManyCodes",
            Self::NotGenuine => "notGenuine",
            Self::Unreachable => "unreachable",
            Self::NewerCode => "newerCode",
            Self::RelayNeeded(_) => "relay_needed",
        }
    }
}

/// Successful pairing outcome returned by `crates/connect`; the app persists keys and device rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairOutcome {
    pub peer: DeviceId,
    pub name: String,
    pub pair_key: PairKey,
}

/// Information shown to the user when opening a pairing window on the host.
#[derive(Debug, Clone)]
pub struct OpenedPairWindow {
    pub qr: QrMatrix,
    pub qr_text: String,
    pub code: PairCode,
    pub expires_at: u64,
}

/// Host-side prompt delivered to the UI once a guest passes QR secret or SPAKE2 verification.
#[derive(Debug)]
pub struct HostPairPrompt {
    pub guest_id: DeviceId,
    pub guest_name: String,
    pub check_code: CheckCode,
}

/// Callback interface the host app supplies for user confirmation during pairing.
pub trait HostPairDecider: Send + Sync {
    /// Called when a guest passed the secret or SPAKE2 check. The receiver resolves to `true`
    /// (*Pair*) or `false` (*Don't pair*).
    fn ask(&self, prompt: HostPairPrompt) -> oneshot::Receiver<bool>;
}

/// Simple test decider that immediately answers with a fixed decision.
pub struct FixedDecider(pub bool);

impl HostPairDecider for FixedDecider {
    fn ask(&self, _prompt: HostPairPrompt) -> oneshot::Receiver<bool> {
        let (tx, rx) = oneshot::channel();
        let _ = tx.send(self.0);
        rx
    }
}

struct ActiveWindow {
    id: u64,
    secret: Zeroizing<[u8; 16]>,
    code: PairCode,
    expires_at: u64,
    tries_left: u8,
    reserved: bool,
    used: bool,
    instance_name: Option<String>,
}

struct WindowState {
    next_id: u64,
    active: Option<ActiveWindow>,
    opened_history: VecDeque<u64>,
}

/// Manages the single open pairing window on the host, enforcing expiry, tries, reservation,
/// hourly cap, and mDNS pairing-announcement withdrawal.
pub struct PairWindowManager {
    limits: PairLimits,
    clock: Arc<dyn Clock>,
    announcer: Option<Arc<dyn Announcer>>,
    state: Mutex<WindowState>,
}

impl std::fmt::Debug for PairWindowManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairWindowManager")
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}

impl PairWindowManager {
    #[must_use]
    pub fn new(
        limits: PairLimits,
        clock: Arc<dyn Clock>,
        announcer: Option<Arc<dyn Announcer>>,
    ) -> Self {
        Self {
            limits,
            clock,
            announcer,
            state: Mutex::new(WindowState {
                next_id: 1,
                active: None,
                opened_history: VecDeque::new(),
            }),
        }
    }

    #[must_use]
    pub fn limits(&self) -> PairLimits {
        self.limits
    }

    /// True when a non-expired, unused pairing window is open right now.
    #[must_use]
    pub fn is_open(&self) -> bool {
        let now = self.clock.now_unix_secs();
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ref w) = guard.active
            && (now >= w.expires_at || w.used)
        {
            let name = guard.active.take().and_then(|a| a.instance_name);
            drop(guard);
            self.withdraw(name);
            return false;
        }
        guard.active.is_some()
    }

    /// Opens a fresh pairing window (closing any previous one and announcing via `Announcer` if
    /// provided). Returns `Err(PairRefusal::TooManyWindows)` once 10 windows opened in the last hour.
    pub fn open(
        &self,
        host_id: DeviceId,
        host_name: &str,
        port: u16,
        addrs: Vec<SocketAddr>,
        allow_loopback: bool,
    ) -> Result<OpenedPairWindow, PairRefusal> {
        self.open_with_relay(host_id, host_name, port, addrs, allow_loopback, None)
    }

    /// Same as [`Self::open`], embedding the host's configured `relay` URL in the QR payload when
    /// Use from anywhere is switched on (CN2.2).
    pub fn open_with_relay(
        &self,
        host_id: DeviceId,
        host_name: &str,
        port: u16,
        addrs: Vec<SocketAddr>,
        allow_loopback: bool,
        relay: Option<String>,
    ) -> Result<OpenedPairWindow, PairRefusal> {
        let now = self.clock.now_unix_secs();
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let hour_ago = now.saturating_sub(3600);
        while guard
            .opened_history
            .front()
            .is_some_and(|&ts| ts <= hour_ago)
        {
            guard.opened_history.pop_front();
        }
        if guard.opened_history.len() >= self.limits.max_windows_per_hour {
            return Err(PairRefusal::TooManyWindows);
        }

        let old_instance = guard.active.take().and_then(|w| w.instance_name);
        let mut secret = [0u8; 16];
        rand::rng().fill_bytes(&mut secret);
        let code = PairCode::generate();
        let expires_at = now.saturating_add(self.limits.window_secs);
        let expires_u32 = u32::try_from(expires_at).unwrap_or(u32::MAX);

        let payload = if allow_loopback {
            QrPayload::new_with_loopback_and_relay(
                host_id,
                secret,
                expires_u32,
                addrs.clone(),
                relay,
            )
        } else {
            QrPayload::new_with_relay(host_id, secret, expires_u32, addrs.clone(), relay)
        };
        let qr_text = payload.encode();
        let qr = encode_qr(&qr_text).map_err(|_| PairRefusal::Expired)?;

        let record = AnnouncementRecord::pairing(&host_id, host_name, port, &addrs, allow_loopback);
        let instance_name = if self.announcer.is_some() {
            Some(record.instance_name.clone())
        } else {
            None
        };

        let id = guard.next_id;
        guard.next_id += 1;
        guard.opened_history.push_back(now);
        guard.active = Some(ActiveWindow {
            id,
            secret: Zeroizing::new(secret),
            code: code.clone(),
            expires_at,
            tries_left: self.limits.max_wrong_tries,
            reserved: false,
            used: false,
            instance_name,
        });
        drop(guard);

        self.withdraw(old_instance);
        if let Some(ref announcer) = self.announcer {
            let _ = announcer.register(record);
        }

        Ok(OpenedPairWindow {
            qr,
            qr_text,
            code,
            expires_at,
        })
    }

    /// Cancels the active pairing window and withdraws its pairing announcement.
    pub fn cancel(&self) {
        let old = self
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .active
            .take()
            .and_then(|w| w.instance_name);
        self.withdraw(old);
    }

    /// Verifies a QR secret against the active window, reserving the window on match so a second
    /// guest gets `Used` while the host decides.
    pub fn check_qr_and_reserve(
        &self,
        candidate: &[u8],
    ) -> Result<(u64, Zeroizing<[u8; 16]>), PairRefusal> {
        let now = self.clock.now_unix_secs();
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let Some(win) = guard.active.as_mut() else {
            return Err(PairRefusal::Expired);
        };
        if now >= win.expires_at {
            let old = guard.active.take().and_then(|w| w.instance_name);
            drop(guard);
            self.withdraw(old);
            return Err(PairRefusal::Expired);
        }
        if win.used || win.reserved {
            return Err(PairRefusal::Used);
        }
        if !constant_time_eq(&*win.secret, candidate) {
            win.tries_left = win.tries_left.saturating_sub(1);
            if win.tries_left == 0 {
                let old = guard.active.take().and_then(|w| w.instance_name);
                drop(guard);
                self.withdraw(old);
                return Err(PairRefusal::TooManyTries);
            }
            return Err(PairRefusal::Wrong);
        }
        win.reserved = true;
        Ok((win.id, win.secret.clone()))
    }

    /// Snapshots the active 6-digit code for starting a SPAKE2 handshake (refusing expired/used).
    pub fn peek_code_for_spake(&self) -> Result<(u64, PairCode), PairRefusal> {
        let now = self.clock.now_unix_secs();
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let Some(win) = guard.active.as_ref() else {
            return Err(PairRefusal::Expired);
        };
        if now >= win.expires_at {
            let old = guard.active.take().and_then(|w| w.instance_name);
            drop(guard);
            self.withdraw(old);
            return Err(PairRefusal::Expired);
        }
        if win.used || win.reserved {
            return Err(PairRefusal::Used);
        }
        Ok((win.id, win.code.clone()))
    }

    /// Spends a wrong try on the given window (for a failed SPAKE2 confirmation MAC), closing
    /// the window when tries hit zero.
    pub fn record_wrong_try(&self, window_id: u64) -> PairRefusal {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let Some(win) = guard.active.as_mut() else {
            return PairRefusal::Expired;
        };
        if win.id != window_id {
            return PairRefusal::Expired;
        }
        win.tries_left = win.tries_left.saturating_sub(1);
        if win.tries_left == 0 {
            let old = guard.active.take().and_then(|w| w.instance_name);
            drop(guard);
            self.withdraw(old);
            return PairRefusal::TooManyTries;
        }
        PairRefusal::Wrong
    }

    /// Reserves the window once SPAKE2 confirmation succeeded, preventing concurrent guests.
    pub fn reserve_after_spake(&self, window_id: u64) -> Result<(), PairRefusal> {
        let now = self.clock.now_unix_secs();
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let Some(win) = guard.active.as_mut() else {
            return Err(PairRefusal::Expired);
        };
        if win.id != window_id || now >= win.expires_at {
            let old = guard.active.take().and_then(|w| w.instance_name);
            drop(guard);
            self.withdraw(old);
            return Err(PairRefusal::Expired);
        }
        if win.used || win.reserved {
            return Err(PairRefusal::Used);
        }
        win.reserved = true;
        Ok(())
    }

    /// Marks the window finished (accepted, declined, or timed out) and withdraws its mDNS record.
    pub fn finish_window(&self, window_id: u64) {
        let old = {
            let mut g = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if g.active.as_ref().is_some_and(|w| w.id == window_id) {
                g.active.take().and_then(|w| w.instance_name)
            } else {
                None
            }
        };
        self.withdraw(old);
    }

    fn withdraw(&self, instance_name: Option<String>) {
        if let (Some(announcer), Some(name)) = (&self.announcer, instance_name) {
            let _ = announcer.unregister(&name);
        }
    }
}

// ---- Pre-dial guest QR validation -----------------------------------------------------------

/// Validates a scanned QR string before dialling: refuses `HUI<n>-` from a newer app as
/// `PairRefusal::NewerCode`, and refuses a code expired more than 10 minutes ago by the guest's
/// own clock as `PairRefusal::Expired` — without touching the network.
pub fn validate_qr_before_dial(
    text: &str,
    now_unix_secs: u64,
    max_skew_secs: u64,
) -> Result<QrPayload, PairRefusal> {
    validate_qr_before_dial_inner(text, now_unix_secs, max_skew_secs, false, false)
}

fn validate_qr_before_dial_inner(
    text: &str,
    now_unix_secs: u64,
    max_skew_secs: u64,
    allow_loopback: bool,
    allow_test_relay: bool,
) -> Result<QrPayload, PairRefusal> {
    #[cfg(test)]
    let decoded = if allow_test_relay {
        QrPayload::decode_allowing_test_relay(text)
    } else if allow_loopback {
        QrPayload::decode_with_loopback(text)
    } else {
        QrPayload::decode(text)
    };
    #[cfg(not(test))]
    let decoded = {
        let _ = allow_test_relay;
        if allow_loopback {
            QrPayload::decode_with_loopback(text)
        } else {
            QrPayload::decode(text)
        }
    };
    let payload = match decoded {
        Ok(p) => p,
        Err(PayloadError::NewerVersion(_)) => return Err(PairRefusal::NewerCode),
        Err(_) => return Err(PairRefusal::Wrong),
    };
    let expires = u64::from(payload.expires_at);
    if now_unix_secs > expires.saturating_add(max_skew_secs) {
        return Err(PairRefusal::Expired);
    }
    Ok(payload)
}

// ---- Host-side protocol handlers ------------------------------------------------------------

const PAIR_FRAME_TIMEOUT: Duration = Duration::from_secs(10);

struct WindowReservation<'a> {
    windows: &'a PairWindowManager,
    id: u64,
    active: bool,
}

impl<'a> WindowReservation<'a> {
    fn new(windows: &'a PairWindowManager, id: u64) -> Self {
        Self {
            windows,
            id,
            active: true,
        }
    }

    fn finish(mut self) {
        if self.active {
            self.active = false;
            self.windows.finish_window(self.id);
        }
    }
}

impl Drop for WindowReservation<'_> {
    fn drop(&mut self) {
        if self.active {
            self.windows.finish_window(self.id);
        }
    }
}

/// Runs the host side of `ALPN_PAIR_QR` on an accepted QUIC connection.
pub async fn handle_host_pair_qr(
    conn: Connection,
    host_id: DeviceId,
    host_name: String,
    windows: Arc<PairWindowManager>,
    decider: Arc<dyn HostPairDecider>,
) -> Result<PairOutcome, PairRefusal> {
    let guest_id = DeviceId::from_endpoint_id(conn.remote_id());
    let (mut send, mut recv) = tokio::time::timeout(PAIR_FRAME_TIMEOUT, conn.accept_bi())
        .await
        .map_err(|_| PairRefusal::TimedOut)?
        .map_err(|_| PairRefusal::Unreachable)?;
    let msg: PairMessage =
        match tokio::time::timeout(PAIR_FRAME_TIMEOUT, read_frame(&mut recv)).await {
            Ok(Ok(m)) => m,
            Ok(Err(
                ProtocolError::Oversize(_) | ProtocolError::Malformed(_) | ProtocolError::Empty,
            )) => {
                conn.close(VarInt::from_u32(CLOSE_CODE_PROTOCOL_ERROR), b"bad frame");
                return Err(PairRefusal::Wrong);
            }
            Err(_) => {
                conn.close(VarInt::from_u32(CLOSE_CODE_PROTOCOL_ERROR), b"timeout");
                return Err(PairRefusal::TimedOut);
            }
            Ok(Err(_)) => return Err(PairRefusal::Unreachable),
        };
    let PairMessage::PairHello {
        v: _,
        secret: secret_b64,
        name: raw_guest_name,
        app: _,
    } = msg
    else {
        conn.close(VarInt::from_u32(CLOSE_CODE_PROTOCOL_ERROR), b"unexpected");
        return Err(PairRefusal::Wrong);
    };

    let candidate_secret = BASE64_STD.decode(secret_b64.trim()).unwrap_or_default();
    let (window_id, secret) = match windows.check_qr_and_reserve(&candidate_secret) {
        Ok(pair) => pair,
        Err(refusal) => {
            send_refusal(&conn, &mut send, &refusal).await;
            return Err(refusal);
        }
    };
    let reservation = WindowReservation::new(&windows, window_id);

    let guest_name = sanitize_name(&raw_guest_name);
    let check_code = CheckCode::from_connection(&conn, &host_id, &guest_id)
        .map_err(|_| PairRefusal::Unreachable)?;

    let accepted = await_host_decision(
        &conn,
        decider.as_ref(),
        HostPairPrompt {
            guest_id,
            guest_name: guest_name.clone(),
            check_code,
        },
        windows.limits().answer_timeout,
    )
    .await;

    reservation.finish();
    match accepted {
        Ok(()) => {
            let exporter = export_32(&conn, PAIR_KEY_EXPORTER_LABEL, &host_id, &guest_id)?;
            let pair_key = derive_pair_key(&*secret, &exporter);
            write_frame(
                &mut send,
                &PairMessage::PairAccepted {
                    name: sanitize_name(&host_name),
                },
            )
            .await
            .map_err(|_| PairRefusal::Unreachable)?;
            await_guest_done(&conn, &mut recv).await?;
            let _ = send.finish();
            conn.close(VarInt::from_u32(CLOSE_CODE_OK), b"done");
            Ok(PairOutcome {
                peer: guest_id,
                name: guest_name,
                pair_key,
            })
        }
        Err(refusal) => {
            send_refusal(&conn, &mut send, &refusal).await;
            Err(refusal)
        }
    }
}

/// Runs the host side of `ALPN_PAIR_CODE` (symmetric SPAKE2 + mutual TLS-bound MAC confirmation).
pub async fn handle_host_pair_code(
    conn: Connection,
    host_id: DeviceId,
    host_name: String,
    windows: Arc<PairWindowManager>,
    decider: Arc<dyn HostPairDecider>,
) -> Result<PairOutcome, PairRefusal> {
    let guest_id = DeviceId::from_endpoint_id(conn.remote_id());
    let (mut send, mut recv) = tokio::time::timeout(PAIR_FRAME_TIMEOUT, conn.accept_bi())
        .await
        .map_err(|_| PairRefusal::TimedOut)?
        .map_err(|_| PairRefusal::Unreachable)?;
    let msg: PairMessage =
        match tokio::time::timeout(PAIR_FRAME_TIMEOUT, read_frame(&mut recv)).await {
            Ok(Ok(m)) => m,
            Ok(Err(
                ProtocolError::Oversize(_) | ProtocolError::Malformed(_) | ProtocolError::Empty,
            )) => {
                conn.close(VarInt::from_u32(CLOSE_CODE_PROTOCOL_ERROR), b"bad frame");
                return Err(PairRefusal::Wrong);
            }
            Err(_) => {
                conn.close(VarInt::from_u32(CLOSE_CODE_PROTOCOL_ERROR), b"timeout");
                return Err(PairRefusal::TimedOut);
            }
            Ok(Err(_)) => return Err(PairRefusal::Unreachable),
        };
    let PairMessage::PairCodeInit {
        v: _,
        m_guest: m_guest_b64,
        name: raw_guest_name,
        app: _,
    } = msg
    else {
        conn.close(VarInt::from_u32(CLOSE_CODE_PROTOCOL_ERROR), b"unexpected");
        return Err(PairRefusal::Wrong);
    };

    let (window_id, code) = match windows.peek_code_for_spake() {
        Ok(v) => v,
        Err(refusal) => {
            send_refusal(&conn, &mut send, &refusal).await;
            return Err(refusal);
        }
    };

    let m_guest = BASE64_STD.decode(m_guest_b64.trim()).unwrap_or_default();
    let (pake, m_host) = PakeSession::start(&code);
    write_frame(
        &mut send,
        &PairMessage::PairCodeChallenge {
            v: PROTOCOL_VERSION,
            m_host: BASE64_STD.encode(&m_host),
        },
    )
    .await
    .map_err(|_| PairRefusal::Unreachable)?;

    let shared_k = match pake.finish(&m_guest) {
        Ok(k) => k,
        Err(_) => {
            let refusal = windows.record_wrong_try(window_id);
            send_refusal(&conn, &mut send, &refusal).await;
            return Err(refusal);
        }
    };

    let confirm_msg: PairMessage =
        match tokio::time::timeout(PAIR_FRAME_TIMEOUT, read_frame(&mut recv)).await {
            Ok(Ok(m)) => m,
            Ok(Err(
                ProtocolError::Oversize(_) | ProtocolError::Malformed(_) | ProtocolError::Empty,
            )) => {
                conn.close(VarInt::from_u32(CLOSE_CODE_PROTOCOL_ERROR), b"bad frame");
                return Err(PairRefusal::Wrong);
            }
            Err(_) => {
                conn.close(VarInt::from_u32(CLOSE_CODE_PROTOCOL_ERROR), b"timeout");
                return Err(PairRefusal::TimedOut);
            }
            Ok(Err(_)) => return Err(PairRefusal::Unreachable),
        };
    let PairMessage::PairCodeGuestConfirm { mac: guest_mac_b64 } = confirm_msg else {
        conn.close(VarInt::from_u32(CLOSE_CODE_PROTOCOL_ERROR), b"unexpected");
        return Err(PairRefusal::Wrong);
    };
    let guest_mac = BASE64_STD.decode(guest_mac_b64.trim()).unwrap_or_default();

    let confirm_exporter = export_32(&conn, PAIR_CODE_EXPORTER_LABEL, &host_id, &guest_id)?;
    let k_conf = derive_confirm_key(&confirm_exporter, &shared_k);

    if !verify_confirm_mac(
        &k_conf,
        ConfirmRole::Guest,
        &host_id,
        &guest_id,
        &m_host,
        &m_guest,
        &guest_mac,
    ) {
        let refusal = windows.record_wrong_try(window_id);
        send_refusal(&conn, &mut send, &refusal).await;
        return Err(refusal);
    }

    if let Err(refusal) = windows.reserve_after_spake(window_id) {
        send_refusal(&conn, &mut send, &refusal).await;
        return Err(refusal);
    }
    let reservation = WindowReservation::new(&windows, window_id);

    let host_mac = compute_confirm_mac(
        &k_conf,
        ConfirmRole::Host,
        &host_id,
        &guest_id,
        &m_host,
        &m_guest,
    );
    write_frame(
        &mut send,
        &PairMessage::PairCodeHostConfirm {
            mac: BASE64_STD.encode(host_mac),
        },
    )
    .await
    .map_err(|_| PairRefusal::Unreachable)?;

    let guest_name = sanitize_name(&raw_guest_name);
    let check_code = CheckCode::from_connection(&conn, &host_id, &guest_id)
        .map_err(|_| PairRefusal::Unreachable)?;

    let accepted = await_host_decision(
        &conn,
        decider.as_ref(),
        HostPairPrompt {
            guest_id,
            guest_name: guest_name.clone(),
            check_code,
        },
        windows.limits().answer_timeout,
    )
    .await;

    reservation.finish();
    match accepted {
        Ok(()) => {
            let exporter = export_32(&conn, PAIR_KEY_EXPORTER_LABEL, &host_id, &guest_id)?;
            let pair_key = derive_pair_key(&shared_k, &exporter);
            write_frame(
                &mut send,
                &PairMessage::PairAccepted {
                    name: sanitize_name(&host_name),
                },
            )
            .await
            .map_err(|_| PairRefusal::Unreachable)?;
            await_guest_done(&conn, &mut recv).await?;
            let _ = send.finish();
            conn.close(VarInt::from_u32(CLOSE_CODE_OK), b"done");
            Ok(PairOutcome {
                peer: guest_id,
                name: guest_name,
                pair_key,
            })
        }
        Err(refusal) => {
            send_refusal(&conn, &mut send, &refusal).await;
            Err(refusal)
        }
    }
}

async fn send_refusal(
    conn: &Connection,
    send: &mut iroh::endpoint::SendStream,
    refusal: &PairRefusal,
) {
    let _ = write_frame(
        send,
        &PairMessage::PairRefused {
            reason: refusal.wire_reason().to_owned(),
        },
    )
    .await;
    let _ = send.finish();
    // Keep the QUIC connection open briefly so the peer reads PairRefused before CONNECTION_CLOSE.
    let _ = tokio::time::timeout(Duration::from_millis(500), conn.closed()).await;
}

/// Waits for the host user's answer, or for the guest to leave before it is given.
async fn await_host_decision(
    conn: &Connection,
    decider: &dyn HostPairDecider,
    prompt: HostPairPrompt,
    timeout: Duration,
) -> Result<(), PairRefusal> {
    let rx = decider.ask(prompt);
    tokio::select! {
        answer = tokio::time::timeout(timeout, rx) => match answer {
            Ok(Ok(true)) => Ok(()),
            Ok(Ok(false)) | Ok(Err(_)) => Err(PairRefusal::Declined),
            Err(_) => Err(PairRefusal::TimedOut),
        },
        _ = conn.closed() => Err(PairRefusal::Unreachable),
    }
}

/// Waits until the guest shows it took `PairAccepted`, so the host never saves a pairing the
/// guest does not have. The guest sends `PairDone` and closes at once, which often overtakes the
/// frame, so its clean "done" close counts as well.
async fn await_guest_done(
    conn: &Connection,
    recv: &mut iroh::endpoint::RecvStream,
) -> Result<(), PairRefusal> {
    let frame =
        tokio::time::timeout(Duration::from_secs(5), read_frame::<_, PairMessage>(recv)).await;
    if matches!(frame, Ok(Ok(PairMessage::PairDone))) {
        return Ok(());
    }
    match conn.close_reason() {
        Some(ConnectionError::ApplicationClosed(app))
            if app.error_code == VarInt::from_u32(CLOSE_CODE_OK) && &app.reason[..] == b"done" =>
        {
            Ok(())
        }
        _ => Err(PairRefusal::Unreachable),
    }
}

// ---- Guest-side protocol runners ------------------------------------------------------------

/// Runs the guest side of QR pairing over an iroh `Endpoint` (relay off).
#[allow(clippy::too_many_arguments)]
pub async fn guest_pair_with_qr(
    endpoint: &Endpoint,
    guest_id: DeviceId,
    guest_name: &str,
    app_version: &str,
    qr_text: &str,
    clock: &dyn Clock,
    limits: PairLimits,
    on_check_code: impl FnOnce(CheckCode),
) -> Result<PairOutcome, PairRefusal> {
    guest_pair_with_qr_with_relay(
        endpoint,
        guest_id,
        guest_name,
        app_version,
        qr_text,
        None,
        clock,
        limits,
        on_check_code,
    )
    .await
}

/// Runs the guest side of QR or pasted-code pairing with an optional configured `our_relay`.
///
/// If the QR payload embeds a relay URL that does not match `our_relay`, returns
/// `Err(PairRefusal::RelayNeeded(code_relay))` *without* dialling so the UI asks the user first
/// (CN2.2).
#[allow(clippy::too_many_arguments)]
pub async fn guest_pair_with_qr_with_relay(
    endpoint: &Endpoint,
    guest_id: DeviceId,
    guest_name: &str,
    app_version: &str,
    qr_text: &str,
    our_relay: Option<&iroh::RelayUrl>,
    clock: &dyn Clock,
    limits: PairLimits,
    on_check_code: impl FnOnce(CheckCode),
) -> Result<PairOutcome, PairRefusal> {
    guest_pair_with_qr_inner(
        endpoint,
        guest_id,
        guest_name,
        app_version,
        qr_text,
        our_relay,
        clock,
        limits,
        false,
        false,
        on_check_code,
    )
    .await
}

/// Internal variant used by [`crate::ConnectNode::pair_with_qr`] so nodes explicitly bound to
/// `BindMode::Loopback` can pair in loopback integration tests while LAN nodes strictly reject
/// loopback QR addresses.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn guest_pair_with_qr_for_node(
    endpoint: &Endpoint,
    guest_id: DeviceId,
    guest_name: &str,
    app_version: &str,
    qr_text: &str,
    our_relay: Option<&iroh::RelayUrl>,
    clock: &dyn Clock,
    limits: PairLimits,
    allow_loopback: bool,
    on_check_code: impl FnOnce(CheckCode),
) -> Result<PairOutcome, PairRefusal> {
    guest_pair_with_qr_inner(
        endpoint,
        guest_id,
        guest_name,
        app_version,
        qr_text,
        our_relay,
        clock,
        limits,
        allow_loopback,
        false,
        on_check_code,
    )
    .await
}

/// Test-only variant allowing loopback relay URLs from `iroh::test_utils::run_relay_server()`.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub async fn guest_pair_with_qr_test_relay(
    endpoint: &Endpoint,
    guest_id: DeviceId,
    guest_name: &str,
    app_version: &str,
    qr_text: &str,
    our_relay: Option<&iroh::RelayUrl>,
    clock: &dyn Clock,
    limits: PairLimits,
    on_check_code: impl FnOnce(CheckCode),
) -> Result<PairOutcome, PairRefusal> {
    guest_pair_with_qr_inner(
        endpoint,
        guest_id,
        guest_name,
        app_version,
        qr_text,
        our_relay,
        clock,
        limits,
        true,
        true,
        on_check_code,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn guest_pair_with_qr_inner(
    endpoint: &Endpoint,
    guest_id: DeviceId,
    guest_name: &str,
    app_version: &str,
    qr_text: &str,
    our_relay: Option<&iroh::RelayUrl>,
    clock: &dyn Clock,
    limits: PairLimits,
    allow_loopback: bool,
    allow_test_relay: bool,
    on_check_code: impl FnOnce(CheckCode),
) -> Result<PairOutcome, PairRefusal> {
    let payload = validate_qr_before_dial_inner(
        qr_text,
        clock.now_unix_secs(),
        limits.qr_max_clock_skew_secs,
        allow_loopback,
        allow_test_relay,
    )?;

    let mut addrs: std::collections::BTreeSet<TransportAddr> = payload
        .addrs
        .iter()
        .copied()
        .filter(|addr| {
            addr.port() != 0
                && (crate::route::is_lan_advertisable(addr.ip())
                    || (allow_loopback && addr.ip().is_loopback()))
        })
        .map(TransportAddr::Ip)
        .collect();

    if let Some(code_relay) = payload.relay.as_deref() {
        let Some(allowed) =
            our_relay.filter(|u| crate::relay::relay_urls_match(u.as_str(), code_relay))
        else {
            return Err(PairRefusal::RelayNeeded(code_relay.to_owned()));
        };
        addrs.insert(TransportAddr::Relay(allowed.clone()));
    }

    let addr = crate::relay::strip_foreign_relays(
        EndpointAddr {
            id: payload.host_id.to_endpoint_id(),
            addrs,
        },
        our_relay,
    );
    let conn = tokio::time::timeout(limits.dial_timeout, endpoint.connect(addr, ALPN_PAIR_QR))
        .await
        .map_err(|_| PairRefusal::Unreachable)?
        .map_err(|_| PairRefusal::Unreachable)?;

    let check = CheckCode::from_connection(&conn, &payload.host_id, &guest_id)
        .map_err(|_| PairRefusal::Unreachable)?;
    on_check_code(check);

    let (mut send, mut recv) = conn.open_bi().await.map_err(|_| PairRefusal::Unreachable)?;
    write_frame(
        &mut send,
        &PairMessage::PairHello {
            v: PROTOCOL_VERSION,
            secret: BASE64_STD.encode(*payload.secret),
            name: sanitize_name(guest_name),
            app: app_version.to_owned(),
        },
    )
    .await
    .map_err(|_| PairRefusal::Unreachable)?;

    let reply: PairMessage = tokio::time::timeout(
        limits.answer_timeout + Duration::from_secs(10),
        read_frame(&mut recv),
    )
    .await
    .map_err(|_| PairRefusal::TimedOut)?
    .map_err(|_| PairRefusal::Unreachable)?;

    match reply {
        PairMessage::PairAccepted { name } => {
            let exporter = export_32(&conn, PAIR_KEY_EXPORTER_LABEL, &payload.host_id, &guest_id)?;
            let pair_key = derive_pair_key(&*payload.secret, &exporter);
            let _ = write_frame(&mut send, &PairMessage::PairDone).await;
            let _ = send.finish();
            conn.close(VarInt::from_u32(CLOSE_CODE_OK), b"done");
            Ok(PairOutcome {
                peer: payload.host_id,
                name: sanitize_name(&name),
                pair_key,
            })
        }
        PairMessage::PairRefused { reason } => {
            conn.close(VarInt::from_u32(CLOSE_CODE_OK), b"refused");
            Err(PairRefusal::from_wire_reason(&reason))
        }
        _ => Err(PairRefusal::Unreachable),
    }
}

/// Runs the guest side of 6-digit code pairing over an iroh `Endpoint`.
#[allow(clippy::too_many_arguments)]
pub async fn guest_pair_with_code(
    endpoint: &Endpoint,
    guest_id: DeviceId,
    guest_name: &str,
    app_version: &str,
    host_id: DeviceId,
    host_addrs: &[SocketAddr],
    code: &PairCode,
    limits: PairLimits,
    on_check_code: impl FnOnce(CheckCode),
) -> Result<PairOutcome, PairRefusal> {
    let addr = EndpointAddr {
        id: host_id.to_endpoint_id(),
        addrs: host_addrs.iter().copied().map(TransportAddr::Ip).collect(),
    };
    let conn = tokio::time::timeout(limits.dial_timeout, endpoint.connect(addr, ALPN_PAIR_CODE))
        .await
        .map_err(|_| PairRefusal::Unreachable)?
        .map_err(|_| PairRefusal::Unreachable)?;

    let (mut send, mut recv) = conn.open_bi().await.map_err(|_| PairRefusal::Unreachable)?;
    let (pake, m_guest) = PakeSession::start(code);
    write_frame(
        &mut send,
        &PairMessage::PairCodeInit {
            v: PROTOCOL_VERSION,
            m_guest: BASE64_STD.encode(&m_guest),
            name: sanitize_name(guest_name),
            app: app_version.to_owned(),
        },
    )
    .await
    .map_err(|_| PairRefusal::Unreachable)?;

    let challenge: PairMessage = tokio::time::timeout(limits.dial_timeout, read_frame(&mut recv))
        .await
        .map_err(|_| PairRefusal::Unreachable)?
        .map_err(|_| PairRefusal::Unreachable)?;
    let m_host = match challenge {
        PairMessage::PairCodeChallenge { m_host, .. } => BASE64_STD
            .decode(m_host.trim())
            .map_err(|_| PairRefusal::NotGenuine)?,
        PairMessage::PairRefused { reason } => return Err(PairRefusal::from_wire_reason(&reason)),
        _ => return Err(PairRefusal::NotGenuine),
    };

    let shared_k = pake.finish(&m_host).map_err(|_| PairRefusal::NotGenuine)?;
    let confirm_exporter = export_32(&conn, PAIR_CODE_EXPORTER_LABEL, &host_id, &guest_id)?;
    let k_conf = derive_confirm_key(&confirm_exporter, &shared_k);

    let guest_mac = compute_confirm_mac(
        &k_conf,
        ConfirmRole::Guest,
        &host_id,
        &guest_id,
        &m_host,
        &m_guest,
    );
    write_frame(
        &mut send,
        &PairMessage::PairCodeGuestConfirm {
            mac: BASE64_STD.encode(guest_mac),
        },
    )
    .await
    .map_err(|_| PairRefusal::Unreachable)?;

    let host_proof: PairMessage = tokio::time::timeout(limits.dial_timeout, read_frame(&mut recv))
        .await
        .map_err(|_| PairRefusal::Unreachable)?
        .map_err(|_| PairRefusal::Unreachable)?;
    match host_proof {
        PairMessage::PairCodeHostConfirm { mac } => {
            let bytes = BASE64_STD
                .decode(mac.trim())
                .map_err(|_| PairRefusal::NotGenuine)?;
            if !verify_confirm_mac(
                &k_conf,
                ConfirmRole::Host,
                &host_id,
                &guest_id,
                &m_host,
                &m_guest,
                &bytes,
            ) {
                conn.close(
                    VarInt::from_u32(CLOSE_CODE_PROTOCOL_ERROR),
                    b"bad host proof",
                );
                return Err(PairRefusal::NotGenuine);
            }
        }
        PairMessage::PairRefused { reason } => return Err(PairRefusal::from_wire_reason(&reason)),
        _ => return Err(PairRefusal::NotGenuine),
    }

    let check = CheckCode::from_connection(&conn, &host_id, &guest_id)
        .map_err(|_| PairRefusal::Unreachable)?;
    on_check_code(check);

    let reply: PairMessage = tokio::time::timeout(
        limits.answer_timeout + Duration::from_secs(10),
        read_frame(&mut recv),
    )
    .await
    .map_err(|_| PairRefusal::TimedOut)?
    .map_err(|_| PairRefusal::Unreachable)?;

    match reply {
        PairMessage::PairAccepted { name } => {
            let exporter = export_32(&conn, PAIR_KEY_EXPORTER_LABEL, &host_id, &guest_id)?;
            let pair_key = derive_pair_key(&shared_k, &exporter);
            let _ = write_frame(&mut send, &PairMessage::PairDone).await;
            let _ = send.finish();
            conn.close(VarInt::from_u32(CLOSE_CODE_OK), b"done");
            Ok(PairOutcome {
                peer: host_id,
                name: sanitize_name(&name),
                pair_key,
            })
        }
        PairMessage::PairRefused { reason } => Err(PairRefusal::from_wire_reason(&reason)),
        _ => Err(PairRefusal::Unreachable),
    }
}

fn export_32(
    conn: &Connection,
    label: &[u8],
    host_id: &DeviceId,
    guest_id: &DeviceId,
) -> Result<[u8; 32], PairRefusal> {
    let ctx = id_context(host_id, guest_id);
    let mut out = [0u8; 32];
    conn.export_keying_material(&mut out, label, &ctx)
        .map_err(|_| PairRefusal::Unreachable)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discovery::FakeAnnouncer;
    use crate::endpoint::{BindMode, build_endpoint};
    use crate::identity::DeviceKey;
    use crate::limits::LinkTimes;
    use iroh::address_lookup::MemoryLookup;

    #[test]
    fn a_pairing_window_expires_after_five_minutes() {
        let clock = Arc::new(FakeClock::new(1_800_000_000));
        let mgr = PairWindowManager::new(PairLimits::default(), clock.clone(), None);
        let host_id = DeviceKey::generate().device_id();
        let opened = mgr.open(host_id, "Host", 50000, vec![], false).unwrap();
        let payload = QrPayload::decode(&opened.qr_text).unwrap();
        assert!(mgr.is_open());

        clock.advance(299);
        assert!(mgr.is_open());

        clock.advance(1);
        assert!(!mgr.is_open());
        assert_eq!(
            mgr.check_qr_and_reserve(&*payload.secret),
            Err(PairRefusal::Expired)
        );
    }

    #[test]
    fn three_wrong_tries_close_the_window() {
        let clock = Arc::new(FakeClock::new(1_800_000_000));
        let mgr = PairWindowManager::new(PairLimits::default(), clock, None);
        let host_id = DeviceKey::generate().device_id();
        let _ = mgr.open(host_id, "Host", 50000, vec![], false).unwrap();

        let bad = [0u8; 16];
        assert_eq!(mgr.check_qr_and_reserve(&bad), Err(PairRefusal::Wrong));
        assert_eq!(mgr.check_qr_and_reserve(&bad), Err(PairRefusal::Wrong));
        assert_eq!(
            mgr.check_qr_and_reserve(&bad),
            Err(PairRefusal::TooManyTries)
        );
        assert!(!mgr.is_open());
        assert_eq!(mgr.check_qr_and_reserve(&bad), Err(PairRefusal::Expired));
    }

    #[test]
    fn a_pairing_secret_works_once() {
        let clock = Arc::new(FakeClock::new(1_800_000_000));
        let mgr = PairWindowManager::new(PairLimits::default(), clock, None);
        let host_id = DeviceKey::generate().device_id();
        let opened = mgr.open(host_id, "Host", 50000, vec![], false).unwrap();
        let payload = QrPayload::decode(&opened.qr_text).unwrap();

        let (wid, _) = mgr.check_qr_and_reserve(&*payload.secret).unwrap();
        mgr.finish_window(wid);
        assert!(!mgr.is_open());
        assert_eq!(
            mgr.check_qr_and_reserve(&*payload.secret),
            Err(PairRefusal::Expired)
        );
    }

    #[test]
    fn a_second_guest_gets_used_while_the_host_decides() {
        let clock = Arc::new(FakeClock::new(1_800_000_000));
        let mgr = PairWindowManager::new(PairLimits::default(), clock, None);
        let host_id = DeviceKey::generate().device_id();
        let opened = mgr.open(host_id, "Host", 50000, vec![], false).unwrap();
        let payload = QrPayload::decode(&opened.qr_text).unwrap();

        let (_wid, _) = mgr.check_qr_and_reserve(&*payload.secret).unwrap();
        assert_eq!(
            mgr.check_qr_and_reserve(&*payload.secret),
            Err(PairRefusal::Used)
        );
    }

    #[test]
    fn eleven_windows_in_an_hour_are_refused() {
        let clock = Arc::new(FakeClock::new(1_800_000_000));
        let mgr = PairWindowManager::new(PairLimits::default(), clock.clone(), None);
        let host_id = DeviceKey::generate().device_id();
        for _ in 0..10 {
            mgr.open(host_id, "Host", 50000, vec![], false).unwrap();
        }
        assert_eq!(
            mgr.open(host_id, "Host", 50000, vec![], false).unwrap_err(),
            PairRefusal::TooManyWindows
        );
        // After an hour passes, opening works again.
        clock.advance(3601);
        assert!(mgr.open(host_id, "Host", 50000, vec![], false).is_ok());
    }

    #[test]
    fn a_newer_qr_is_refused_as_newer_code_without_dialling() {
        assert_eq!(
            validate_qr_before_dial("HUI2-ABCDEFGH", 1_800_000_000, 600),
            Err(PairRefusal::NewerCode)
        );
    }

    #[test]
    fn a_qr_expired_more_than_ten_minutes_ago_is_refused_without_dialling() {
        let host_id = DeviceKey::generate().device_id();
        let payload = QrPayload::new(host_id, [9u8; 16], 1_800_000_000, vec![]);
        let text = payload.encode();
        // 10 minutes past expiry still allowed (clock skew tolerance).
        assert!(validate_qr_before_dial(&text, 1_800_000_600, 600).is_ok());
        // 10 minutes + 1 second past expiry refused without dialling.
        assert_eq!(
            validate_qr_before_dial(&text, 1_800_000_601, 600),
            Err(PairRefusal::Expired)
        );
    }

    #[test]
    fn a_name_is_trimmed_cleaned_and_cut_to_40() {
        assert_eq!(sanitize_name("  MacBook\nAir\t\x07 "), "MacBookAir");
        assert_eq!(sanitize_name("   \n\t  "), "Your other computer");
        let long = "a".repeat(60);
        assert_eq!(sanitize_name(&long).chars().count(), 40);
        // Bidi override stripped.
        assert_eq!(sanitize_name("PC\u{202E}evil"), "PCevil");
    }

    #[test]
    fn the_pairing_announcement_is_withdrawn_when_the_window_closes() {
        let clock = Arc::new(FakeClock::new(1_800_000_000));
        let announcer = Arc::new(FakeAnnouncer::new());
        let mgr = PairWindowManager::new(
            PairLimits::default(),
            clock.clone(),
            Some(announcer.clone()),
        );
        let host_id = DeviceKey::generate().device_id();

        // 1. Cancelled -> withdrawn.
        mgr.open(host_id, "Host", 50000, vec![], false).unwrap();
        assert_eq!(announcer.active_records().len(), 1);
        mgr.cancel();
        assert!(announcer.active_records().is_empty());

        // 2. Replaced -> previous withdrawn, new active.
        mgr.open(host_id, "Host", 50000, vec![], false).unwrap();
        let first_name = announcer.active_records()[0].instance_name.clone();
        mgr.open(host_id, "Host", 50000, vec![], false).unwrap();
        assert!(!announcer.is_active(&first_name));
        assert_eq!(announcer.active_records().len(), 1);

        // 3. Expired -> withdrawn on check.
        clock.advance(301);
        assert!(!mgr.is_open());
        assert!(announcer.active_records().is_empty());

        // 4. Finished after acceptance/decline -> withdrawn.
        let opened = mgr.open(host_id, "Host", 50000, vec![], false).unwrap();
        let payload = QrPayload::decode(&opened.qr_text).unwrap();
        let (wid, _) = mgr.check_qr_and_reserve(&*payload.secret).unwrap();
        mgr.finish_window(wid);
        assert!(announcer.active_records().is_empty());
    }

    #[tokio::test]
    async fn dont_pair_answers_declined_and_closes_the_window() {
        let (host_ep, guest_ep, host_id, guest_id, host_addr) = loopback_endpoints().await;
        let clock = Arc::new(SystemClock);
        let mgr = Arc::new(PairWindowManager::new(
            PairLimits::default(),
            clock.clone(),
            None,
        ));
        let opened = mgr
            .open(host_id, "Host", host_addr.port(), vec![host_addr], true)
            .unwrap();

        let mgr_h = mgr.clone();
        let host_task = tokio::spawn(async move {
            let incoming = host_ep.accept().await.unwrap();
            let conn = incoming.await.unwrap();
            handle_host_pair_qr(
                conn,
                host_id,
                "Host".into(),
                mgr_h,
                Arc::new(FixedDecider(false)),
            )
            .await
        });

        let res = guest_pair_with_qr_test_relay(
            &guest_ep,
            guest_id,
            "Guest",
            "0.6.0",
            &opened.qr_text,
            None,
            clock.as_ref(),
            PairLimits::default(),
            |_| {},
        )
        .await;
        assert_eq!(res, Err(PairRefusal::Declined));
        assert_eq!(host_task.await.unwrap(), Err(PairRefusal::Declined));
        assert!(!mgr.is_open());
        guest_ep.close().await;
    }

    /// Leaves the choice open and lets the test answer it.
    struct HeldDecider(
        Mutex<Option<oneshot::Receiver<bool>>>,
        Mutex<Option<oneshot::Sender<()>>>,
    );

    impl HostPairDecider for HeldDecider {
        fn ask(&self, _prompt: HostPairPrompt) -> oneshot::Receiver<bool> {
            if let Some(asked) = self.1.lock().unwrap().take() {
                let _ = asked.send(());
            }
            self.0.lock().unwrap().take().unwrap()
        }
    }

    /// The guest quits while the host user still looks at the question: nothing is paired.
    #[tokio::test]
    async fn a_guest_that_leaves_before_the_answer_is_not_paired() {
        for by_code in [false, true] {
            let (host_ep, guest_ep, host_id, guest_id, host_addr) = loopback_endpoints().await;
            let clock = Arc::new(SystemClock);
            let mgr = Arc::new(PairWindowManager::new(
                PairLimits::default(),
                clock.clone(),
                None,
            ));
            let opened = mgr
                .open(host_id, "Host", host_addr.port(), vec![host_addr], true)
                .unwrap();
            let (_answer, answer_rx) = oneshot::channel();
            let (asked_tx, asked) = oneshot::channel();
            let decider = Arc::new(HeldDecider(
                Mutex::new(Some(answer_rx)),
                Mutex::new(Some(asked_tx)),
            ));
            let mgr_h = mgr.clone();
            let host_task = tokio::spawn(async move {
                let conn = host_ep.accept().await.unwrap().await.unwrap();
                if by_code {
                    handle_host_pair_code(conn, host_id, "Host".into(), mgr_h, decider).await
                } else {
                    handle_host_pair_qr(conn, host_id, "Host".into(), mgr_h, decider).await
                }
            });
            let guest_task = tokio::spawn({
                let guest_ep = guest_ep.clone();
                async move {
                    if by_code {
                        guest_pair_with_code(
                            &guest_ep,
                            guest_id,
                            "Guest",
                            "0.6.0",
                            host_id,
                            &[host_addr],
                            &opened.code,
                            PairLimits::default(),
                            |_| {},
                        )
                        .await
                    } else {
                        guest_pair_with_qr_test_relay(
                            &guest_ep,
                            guest_id,
                            "Guest",
                            "0.6.0",
                            &opened.qr_text,
                            None,
                            clock.as_ref(),
                            PairLimits::default(),
                            |_| {},
                        )
                        .await
                    }
                }
            });
            asked.await.unwrap();
            guest_task.abort();
            guest_ep.close().await;
            let res = tokio::time::timeout(Duration::from_secs(5), host_task)
                .await
                .expect("the host kept waiting for an answer")
                .unwrap();
            assert_eq!(res, Err(PairRefusal::Unreachable));
            assert!(!mgr.is_open());
        }
    }

    /// The host said yes, but the guest closes without having taken it.
    #[tokio::test]
    async fn a_guest_that_does_not_confirm_is_not_paired() {
        for confirms in [false, true] {
            let (host_ep, guest_ep, host_id, _guest_id, host_addr) = loopback_endpoints().await;
            let host_task = tokio::spawn(async move {
                let conn = host_ep.accept().await.unwrap().await.unwrap();
                let (_send, mut recv) = conn.accept_bi().await.unwrap();
                await_guest_done(&conn, &mut recv).await
            });
            let target = EndpointAddr {
                id: host_id.to_endpoint_id(),
                addrs: [TransportAddr::Ip(host_addr)].into_iter().collect(),
            };
            let conn = guest_ep.connect(target, ALPN_PAIR_QR).await.unwrap();
            let (mut send, _recv) = conn.open_bi().await.unwrap();
            send.write_all(&[0]).await.unwrap();
            tokio::time::sleep(Duration::from_millis(100)).await;
            let reason: &[u8] = if confirms { b"done" } else { b"" };
            conn.close(VarInt::from_u32(CLOSE_CODE_OK), reason);
            let expected = if confirms {
                Ok(())
            } else {
                Err(PairRefusal::Unreachable)
            };
            assert_eq!(host_task.await.unwrap(), expected);
            guest_ep.close().await;
        }
    }

    #[tokio::test]
    async fn the_host_answer_times_out_after_120_seconds() {
        // Test real timeout path using short PairLimits::answer_timeout (connect-p1.md 6.1).
        struct NeverDecider;
        impl HostPairDecider for NeverDecider {
            fn ask(&self, _prompt: HostPairPrompt) -> oneshot::Receiver<bool> {
                let (tx, rx) = oneshot::channel();
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    let _ = tx.send(true);
                });
                rx
            }
        }
        assert_eq!(
            PairLimits::default().answer_timeout,
            Duration::from_secs(120)
        );

        let (host_ep, guest_ep, host_id, guest_id, host_addr) = loopback_endpoints().await;
        let clock = Arc::new(SystemClock);
        let short = PairLimits {
            answer_timeout: Duration::from_millis(120),
            ..PairLimits::default()
        };
        let mgr = Arc::new(PairWindowManager::new(short, clock.clone(), None));
        let opened = mgr
            .open(host_id, "Host", host_addr.port(), vec![host_addr], true)
            .unwrap();

        let mgr_h = mgr.clone();
        let host_task = tokio::spawn(async move {
            let incoming = host_ep.accept().await.unwrap();
            let conn = incoming.await.unwrap();
            handle_host_pair_qr(conn, host_id, "Host".into(), mgr_h, Arc::new(NeverDecider)).await
        });

        let res = guest_pair_with_qr_test_relay(
            &guest_ep,
            guest_id,
            "Guest",
            "0.6.0",
            &opened.qr_text,
            None,
            clock.as_ref(),
            PairLimits::default(),
            |_| {},
        )
        .await;
        assert_eq!(res, Err(PairRefusal::TimedOut));
        assert_eq!(host_task.await.unwrap(), Err(PairRefusal::TimedOut));
        guest_ep.close().await;
    }

    #[tokio::test]
    async fn no_pairing_is_saved_without_the_hosts_yes() {
        // Verifies both sides return Err(Declined) with no PairOutcome when host declines code pairing.
        let (host_ep, guest_ep, host_id, guest_id, host_addr) = loopback_endpoints().await;
        let clock = Arc::new(SystemClock);
        let mgr = Arc::new(PairWindowManager::new(PairLimits::default(), clock, None));
        let opened = mgr
            .open(host_id, "Host", host_addr.port(), vec![host_addr], true)
            .unwrap();
        let mgr_h = mgr.clone();
        let host_task = tokio::spawn(async move {
            let incoming = host_ep.accept().await.unwrap();
            let conn = incoming.await.unwrap();
            handle_host_pair_code(
                conn,
                host_id,
                "Host".into(),
                mgr_h,
                Arc::new(FixedDecider(false)),
            )
            .await
        });
        let res = guest_pair_with_code(
            &guest_ep,
            guest_id,
            "Guest",
            "0.6.0",
            host_id,
            &[host_addr],
            &opened.code,
            PairLimits::default(),
            |_| {},
        )
        .await;
        assert_eq!(res, Err(PairRefusal::Declined));
        assert_eq!(host_task.await.unwrap(), Err(PairRefusal::Declined));
        guest_ep.close().await;
    }

    #[tokio::test]
    async fn a_wrong_host_proof_is_not_genuine() {
        let (host_ep, guest_ep, host_id, guest_id, host_addr) = loopback_endpoints().await;
        let code = PairCode::parse("123456").unwrap();

        // Malicious host returns valid SPAKE2 challenge, ignores guest proof, and sends a forged host MAC.
        let host_code = code.clone();
        let fake_host = tokio::spawn(async move {
            let incoming = host_ep.accept().await.unwrap();
            let conn = incoming.await.unwrap();
            let (mut send, mut recv) = conn.accept_bi().await.unwrap();
            let _init: PairMessage = read_frame(&mut recv).await.unwrap();
            let (_pake, m_host) = PakeSession::start(&host_code);
            write_frame(
                &mut send,
                &PairMessage::PairCodeChallenge {
                    v: PROTOCOL_VERSION,
                    m_host: BASE64_STD.encode(&m_host),
                },
            )
            .await
            .unwrap();
            let _guest_confirm: PairMessage = read_frame(&mut recv).await.unwrap();
            write_frame(
                &mut send,
                &PairMessage::PairCodeHostConfirm {
                    mac: BASE64_STD.encode([0xdeu8; 32]),
                },
            )
            .await
            .unwrap();
            let _ = conn.closed().await;
        });

        let res = guest_pair_with_code(
            &guest_ep,
            guest_id,
            "Guest",
            "0.6.0",
            host_id,
            &[host_addr],
            &code,
            PairLimits::default(),
            |_| {},
        )
        .await;
        assert_eq!(res, Err(PairRefusal::NotGenuine));
        fake_host.await.unwrap();
        guest_ep.close().await;
    }

    #[tokio::test]
    async fn an_unreachable_host_is_refused_after_the_dial_limit() {
        let guest_key = DeviceKey::generate();
        let guest_id = guest_key.device_id();
        let ghost_id = DeviceKey::generate().device_id();
        let guest_ep = build_endpoint(
            &guest_key,
            BindMode::Loopback(0),
            MemoryLookup::new(),
            crate::discovery::BlindedLookup::new(),
            crate::endpoint::Gatekeeper::new(),
            LinkTimes::default(),
        )
        .await
        .unwrap();

        // Unreachable address on loopback (unused port) with short dial_timeout.
        let limits = PairLimits {
            dial_timeout: Duration::from_millis(150),
            ..PairLimits::default()
        };
        let payload = QrPayload::new_with_loopback(
            ghost_id,
            [7u8; 16],
            u32::MAX - 1000,
            vec!["127.0.0.1:1".parse().unwrap()],
        );
        let res = guest_pair_with_qr_test_relay(
            &guest_ep,
            guest_id,
            "Guest",
            "0.6.0",
            &payload.encode(),
            None,
            &SystemClock,
            limits,
            |_| {},
        )
        .await;
        assert_eq!(res, Err(PairRefusal::Unreachable));
        guest_ep.close().await;
    }

    async fn loopback_endpoints() -> (Endpoint, Endpoint, DeviceId, DeviceId, SocketAddr) {
        let host_key = DeviceKey::generate();
        let guest_key = DeviceKey::generate();
        let host_id = host_key.device_id();
        let guest_id = guest_key.device_id();
        let host_gk = crate::endpoint::Gatekeeper::new();
        host_gk.set_pairing_open(true);
        let host_ep = build_endpoint(
            &host_key,
            BindMode::Loopback(0),
            MemoryLookup::new(),
            crate::discovery::BlindedLookup::new(),
            host_gk,
            LinkTimes::default(),
        )
        .await
        .unwrap();
        let guest_ep = build_endpoint(
            &guest_key,
            BindMode::Loopback(0),
            MemoryLookup::new(),
            crate::discovery::BlindedLookup::new(),
            crate::endpoint::Gatekeeper::new(),
            LinkTimes::default(),
        )
        .await
        .unwrap();
        let host_addr = host_ep
            .bound_sockets()
            .into_iter()
            .find(|a| a.is_ipv4())
            .expect("host bound v4");
        (host_ep, guest_ep, host_id, guest_id, host_addr)
    }

    #[test]
    fn poisoned_window_mutex_recovers_cleanly() {
        let clock = Arc::new(FakeClock::new(1_700_000_000));
        let mgr = PairWindowManager::new(PairLimits::default(), clock, None);
        let host_id = DeviceKey::generate().device_id();
        let addr: SocketAddr = "127.0.0.1:4242".parse().unwrap();
        let _ = mgr
            .open(host_id, "Host", 4242, vec![addr], true)
            .expect("open window");
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = mgr.state.lock().unwrap();
            panic!("simulated panic while holding pairing mutex");
        }));
        assert!(mgr.state.is_poisoned());
        assert!(mgr.is_open(), "is_open should recover after poison");
        let (window_id, _code) = mgr.peek_code_for_spake().expect("recover peek");
        assert_eq!(mgr.record_wrong_try(window_id), PairRefusal::Wrong);
        assert!(mgr.reserve_after_spake(window_id).is_ok());
        assert_eq!(mgr.check_qr_and_reserve(&[0u8; 16]), Err(PairRefusal::Used));
        mgr.finish_window(window_id);
        assert!(!mgr.is_open(), "finish_window should recover after poison");
        let reopened = mgr.open(host_id, "Host", 4242, vec![addr], true);
        assert!(reopened.is_ok(), "reopen should recover after poison");
        assert!(mgr.is_open(), "reopened window should be open after poison");
        mgr.cancel();
        assert!(!mgr.is_open(), "cancel should recover after poison");
    }

    #[test]
    fn window_reservation_releases_window_on_drop() {
        let clock = Arc::new(FakeClock::new(1_700_000_000));
        let mgr = PairWindowManager::new(PairLimits::default(), clock, None);
        let host_id = DeviceKey::generate().device_id();
        let addr: SocketAddr = "192.168.1.42:4242".parse().unwrap();
        let opened = mgr.open(host_id, "Host", 4242, vec![addr], false).unwrap();
        let payload = QrPayload::decode(&opened.qr_text).unwrap();
        {
            let (window_id, _secret) = mgr.check_qr_and_reserve(&*payload.secret).unwrap();
            let _guard = WindowReservation::new(&mgr, window_id);
            assert_eq!(
                mgr.check_qr_and_reserve(&*payload.secret),
                Err(PairRefusal::Used)
            );
            // Drop simulates early error return (e.g. CheckCode failure) or cancellation.
        }
        assert!(!mgr.is_open(), "dropped reservation must finish window");
    }
}
