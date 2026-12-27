//! Named limits and protocol constants for Connect Part 1 (connect-p1.md 3.5).

use std::time::Duration;

/// ALPN for an authenticated host-guest link.
pub const ALPN_LINK: &[u8] = b"harnessui/link/1";
/// ALPN for pairing by scanning a QR code.
pub const ALPN_PAIR_QR: &[u8] = b"harnessui/pair-qr/1";
/// ALPN for pairing by typing the 6-digit code.
pub const ALPN_PAIR_CODE: &[u8] = b"harnessui/pair-code/1";
/// Service type for private blinded announcements and open pairing windows.
pub const MDNS_SERVICE_TYPE: &str = "_harnessui._udp.local.";
/// Protocol version spoken by this build on `ALPN_LINK` and pairing flows.
pub const PROTOCOL_VERSION: u16 = 1;
/// ALPN for Studio and Voice jobs run for a paired computer (connect-later.md 4.3, CN3.6).
pub const ALPN_MEDIA: &[u8] = b"harnessui/media/1";
/// ALPN for lending GPU memory to a paired computer's split model (1.0.0 plan 2.2, CN4.2).
pub const ALPN_RPC: &[u8] = b"harnessui/rpc/1";

/// Media: open job streams allowed per paired computer; more are refused at once as busy.
pub const MEDIA_MAX_STREAMS_PER_DEVICE: usize = 4;
/// Media: open job streams allowed across every paired computer.
pub const MEDIA_MAX_STREAMS_TOTAL: usize = 8;
/// Media: the first frame (the ask, or the host's answer) must arrive within 10 s.
pub const MEDIA_FIRST_FRAME_SECS: u64 = 10;
/// Media: the host sends a progress frame at least every 15 s while a job runs (keep-alive).
pub const MEDIA_KEEPALIVE_SECS: u64 = 15;
/// Media: the guest ends a job as lost after 60 s without a frame or a byte.
pub const MEDIA_SILENCE_SECS: u64 = 60;
/// Media: progress frames are sent at most once a second.
pub const MEDIA_PROGRESS_MIN_MILLIS: u64 = 1000;
/// Media: added pictures allowed in one Studio ask.
pub const MEDIA_MAX_REFS: usize = 8;
/// Media: parts allowed in one result.
pub const MEDIA_MAX_RESULT_PARTS: usize = 8;
/// Media: an added picture or a picture result (`MediaLimits::picture_cap`, 50 MiB).
pub const MEDIA_PICTURE_MAX: u64 = 50 * 1024 * 1024;
/// Media: total declared payload bytes allowed across one ask (64 MiB).
pub const MEDIA_MAX_ASK_BYTES: u64 = 64 * 1024 * 1024;
/// Media: aggregate in-flight upload payload bytes buffered across all open streams (128 MiB).
pub const MEDIA_MAX_IN_FLIGHT_BYTES: u64 = 128 * 1024 * 1024;
/// Media: a video result (`MediaLimits` video cap, 1 GiB).
pub const MEDIA_VIDEO_MAX: u64 = 1024 * 1024 * 1024;
/// Media: a spoken WAV result (32 MiB).
pub const SPOKEN_MAX: u64 = 32 * 1024 * 1024;
/// Media: the engines answer (names and ids only, 1 MiB).
pub const MEDIA_ENGINES_MAX: u64 = 1024 * 1024;
/// Media: audio sent to be turned into text (the dictation file cap, 32 MiB).
pub const MEDIA_AUDIO_MAX: u64 = 32 * 1024 * 1024;
/// Media: total wall-clock deadline for transferring one payload or small result part (5 min).
pub const MEDIA_MAX_TRANSFER_SECS: u64 = 300;
/// Media: minimum sustained rate assumed when sizing deadlines for streamed large parts (512 KiB/s).
pub const MEDIA_STREAM_MIN_BYTES_PER_SEC: u64 = 512 * 1024;
/// Media: maximum total wall-clock deadline for one streamed large part such as a 1 GiB video (30 min).
pub const MEDIA_MAX_STREAM_TRANSFER_SECS: u64 = 1800;
/// Media: characters in one speak ask (Voice's `MAX_READ_CHARS`).
pub const MEDIA_SPEAK_MAX_CHARS: usize = 2000;
/// Media: the guest resets a job stream nobody has checked for 10 minutes.
pub const MEDIA_UNWATCHED_SECS: u64 = 600;

/// RPC: how long the borrower waits for the helper's answer to its hello.
pub const RPC_HELLO_TIMEOUT_SECS: u64 = 30;
/// RPC: how long a split model's connection may be off the home network before it is closed
/// (long enough for a path change to settle).
pub const RPC_ROUTE_GRACE_SECS: u64 = 2;
/// RPC: longest llama.cpp engine tag accepted in a hello (`b12977`).
pub const RPC_ENGINE_TAG_MAX: usize = 64;
/// RPC: default disk budget for the helper's weight cache (OD-11l, 16 GiB).
pub const RPC_DEFAULT_CACHE_BYTES: u64 = 16 * 1024 * 1024 * 1024;

/// Clean QUIC application close code.
pub const CLOSE_CODE_OK: u32 = 0;
/// QUIC close code when framing or JSON is malformed / oversized.
pub const CLOSE_CODE_PROTOCOL_ERROR: u32 = 2;
/// QUIC close code when the gatekeeper refuses a peer.
pub const CLOSE_CODE_FORBIDDEN: u32 = 403;

/// Pairing window lifetime (5 minutes).
pub const PAIR_WINDOW_SECS: u64 = 300;
/// Wrong secret / SPAKE2 tries allowed before a pairing window closes.
pub const PAIR_MAX_WRONG_TRIES: u8 = 3;
/// Maximum pairing windows opened within a rolling hour.
pub const PAIR_MAX_WINDOWS_PER_HOUR: usize = 10;
/// How long the host user has to press Pair / Don't pair (2 minutes).
pub const PAIR_ANSWER_TIMEOUT_SECS: u64 = 120;
/// How long the guest waits to dial the host during pairing.
pub const PAIR_DIAL_TIMEOUT_SECS: u64 = 10;
/// Maximum past expiry tolerated against the guest's own clock before refusing without dialling.
pub const PAIR_QR_MAX_CLOCK_SKEW_SECS: u64 = 600;
/// How long the guest browses mDNS for nearby open pairing windows.
pub const PAIR_BROWSE_TIMEOUT_SECS: u64 = 5;

/// Maximum length-prefixed JSON control or pairing frame (64 KiB).
pub const MAX_MESSAGE_BYTES: usize = 64 * 1024;
/// Maximum concurrent bidirectional QUIC streams per link (1 control + 3 HTTP).
pub const MAX_BI_STREAMS: u32 = 4;
/// QUIC connection idle timeout (30 s).
pub const QUIC_IDLE_TIMEOUT_SECS: u64 = 30;
/// QUIC keep-alive interval (10 s).
pub const QUIC_KEEP_ALIVE_SECS: u64 = 10;

/// Per paired computer: generation requests in flight at once.
pub const PEER_MAX_IN_FLIGHT: usize = 1;
/// Per paired computer: generation requests allowed to wait behind the active one.
pub const PEER_MAX_WAITING: usize = 2;
/// Per paired computer: maximum requests per minute before HTTP 429.
pub const PEER_MAX_REQUESTS_PER_MINUTE: usize = 60;

/// Idle close for an unused guest link or idle endpoint (5 minutes).
pub const LINK_IDLE_CLOSE_SECS: u64 = 300;
/// Periodic host Status push interval (30 s).
pub const STATUS_INTERVAL_SECS: u64 = 30;
/// Guest reconnect backoff schedule in seconds: 1, 2, 4, 8, then 30 s.
pub const RECONNECT_BACKOFF_SECS: &[u64] = &[1, 2, 4, 8, 30];
/// Consecutive failed dial tries before reporting "can't be reached".
pub const RECONNECT_FAILS_BEFORE_UNREACHABLE: u32 = 3;
/// macOS Local Network retry cadence after permission alert (every 2 s for 60 s).
pub const MACOS_LOCAL_DENIED_RETRY_SECS: u64 = 2;
pub const MACOS_LOCAL_DENIED_WINDOW_SECS: u64 = 60;

/// Unknown-peer refusals per second before silently dropping.
pub const UNKNOWN_PEER_REFUSALS_PER_SEC: u32 = 20;
/// Maximum paired computers stored by the app.
pub const MAX_PAIRED_DEVICES: usize = 16;
/// Maximum display-name length (Unicode scalar values) for a computer.
pub const MAX_DEVICE_NAME_CHARS: usize = 40;
/// Maximum remembered socket addresses per paired computer.
pub const MAX_SAVED_ADDRS: usize = 8;
/// Maximum LAN addresses embedded in a QR payload or mDNS record.
pub const MAX_QR_ADDRS: usize = 4;
/// Maximum byte length of a custom relay URL embedded in settings or QR payloads.
pub const RELAY_URL_MAX: usize = 100;
/// Maximum QR text length accepted by `connect_pair_with_qr` (QR version 10 level M alphanumeric).
pub const QR_TEXT_MAX: usize = 311;
/// Backwards-compatible alias for [`QR_TEXT_MAX`].
pub const MAX_QR_TEXT_CHARS: usize = QR_TEXT_MAX;

/// How long the guest loopback tunnel waits to open a stream on a link.
pub const TUNNEL_OPEN_STREAM_TIMEOUT_SECS: u64 = 5;
/// How long camera permission stays open for QR scanning (5 minutes).
pub const SCAN_PERMISSION_SECS: u64 = 300;
/// Maximum scan frames decoded per second.
pub const SCAN_MAX_FPS: u32 = 8;
/// Maximum scan frame width in pixels.
pub const SCAN_MAX_WIDTH: u16 = 640;
/// Maximum scan frame height in pixels.
pub const SCAN_MAX_HEIGHT: u16 = 480;

/// Blinded mDNS epoch length (10 minutes).
pub const MDNS_EPOCH_SECS: u64 = 600;
/// Blinded mDNS instance name length (16 unpadded base32 characters).
pub const BLINDED_NAME_CHARS: usize = 16;
/// Default auto-stop idle minutes on the host (1 day, OD-11i).
pub const DEFAULT_AUTO_STOP_MINUTES: u32 = 1440;
/// Maximum graceful shutdown wait on app exit.
pub const QUIT_SHUTDOWN_SECS: u64 = 2;

/// Configurable pairing limits; defaults come from the named constants above so real-socket
/// tests can pass shorter durations without faking tokio time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PairLimits {
    pub window_secs: u64,
    pub max_wrong_tries: u8,
    pub max_windows_per_hour: usize,
    pub answer_timeout: Duration,
    pub dial_timeout: Duration,
    pub qr_max_clock_skew_secs: u64,
}

impl Default for PairLimits {
    fn default() -> Self {
        Self {
            window_secs: PAIR_WINDOW_SECS,
            max_wrong_tries: PAIR_MAX_WRONG_TRIES,
            max_windows_per_hour: PAIR_MAX_WINDOWS_PER_HOUR,
            answer_timeout: Duration::from_secs(PAIR_ANSWER_TIMEOUT_SECS),
            dial_timeout: Duration::from_secs(PAIR_DIAL_TIMEOUT_SECS),
            qr_max_clock_skew_secs: PAIR_QR_MAX_CLOCK_SKEW_SECS,
        }
    }
}

/// Configurable link timers; defaults come from the named constants above.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkTimes {
    pub idle_close: Duration,
    pub status_interval: Duration,
    pub open_stream_timeout: Duration,
    pub quic_idle_timeout: Duration,
    pub quic_keep_alive: Duration,
}

impl Default for LinkTimes {
    fn default() -> Self {
        Self {
            idle_close: Duration::from_secs(LINK_IDLE_CLOSE_SECS),
            status_interval: Duration::from_secs(STATUS_INTERVAL_SECS),
            open_stream_timeout: Duration::from_secs(TUNNEL_OPEN_STREAM_TIMEOUT_SECS),
            quic_idle_timeout: Duration::from_secs(QUIC_IDLE_TIMEOUT_SECS),
            quic_keep_alive: Duration::from_secs(QUIC_KEEP_ALIVE_SECS),
        }
    }
}

/// Reconnect delay for a 0-based attempt index (1, 2, 4, 8, then 30 s).
#[must_use]
pub fn reconnect_delay(attempt: u32) -> Duration {
    let idx = (attempt as usize).min(RECONNECT_BACKOFF_SECS.len() - 1);
    Duration::from_secs(RECONNECT_BACKOFF_SECS[idx])
}

/// Configurable media timers (CN3.6); defaults come from the named constants above so loopback
/// tests can pass shorter durations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediaTimes {
    pub first_frame: Duration,
    pub keepalive: Duration,
    pub silence: Duration,
    pub progress_min: Duration,
    pub max_transfer: Duration,
}

impl Default for MediaTimes {
    fn default() -> Self {
        Self {
            first_frame: Duration::from_secs(MEDIA_FIRST_FRAME_SECS),
            keepalive: Duration::from_secs(MEDIA_KEEPALIVE_SECS),
            silence: Duration::from_secs(MEDIA_SILENCE_SECS),
            progress_min: Duration::from_millis(MEDIA_PROGRESS_MIN_MILLIS),
            max_transfer: Duration::from_secs(MEDIA_MAX_TRANSFER_SECS),
        }
    }
}
