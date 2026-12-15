//! Camera scanning permission gate and greyscale QR decoding (CN1.11b).
//!
//! - `begin()` opens the scan window for at most 5 minutes (`SCAN_WINDOW_SECS`).
//! - `is_open()` is checked by `mic_permission::answer` for `PermissionKind::Camera`.
//! - `decode_frame()` enforces the active window, <= 8 fps (`SCAN_MAX_FPS`), exact byte length
//!   `4 + w * h`, and dimensions <= 640×480 (`SCAN_MAX_WIDTH` × `SCAN_MAX_HEIGHT`).
//! - Frames are decoded in memory via `connect::qr::decode_greyscale_frame` and dropped at once.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use connect::limits::{SCAN_MAX_FPS, SCAN_MAX_HEIGHT, SCAN_MAX_WIDTH, SCAN_PERMISSION_SECS};
use connect::payload::{PayloadError, QrPayload};

use super::dto::ScanFrameResultDto;
use crate::error::{AppError, AppResult};

/// Stateful camera scan gate managed inside `ConnectState`.
#[derive(Debug, Default)]
pub struct ScanGate {
    inner: Mutex<ScanInner>,
}

#[derive(Debug, Default)]
struct ScanInner {
    expires_at: Option<Instant>,
    last_frame_at: Option<Instant>,
}

impl ScanGate {
    pub fn new() -> Self {
        Self::default()
    }

    /// Opens the camera permission & frame decoder for 5 minutes from `now`.
    pub fn begin_at(&self, now: Instant) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.expires_at = Some(now + Duration::from_secs(SCAN_PERMISSION_SECS));
        g.last_frame_at = None;
    }

    pub fn begin(&self) {
        self.begin_at(Instant::now());
    }

    /// Closes the camera scan window immediately.
    pub fn end(&self) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.expires_at = None;
        g.last_frame_at = None;
    }

    /// True only while a scan window was opened and has not expired.
    pub fn is_open_at(&self, now: Instant) -> bool {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        match g.expires_at {
            Some(exp) if now < exp => true,
            Some(_) => {
                g.expires_at = None;
                false
            }
            None => false,
        }
    }

    pub fn is_open(&self) -> bool {
        self.is_open_at(Instant::now())
    }

    /// Parses a raw IPC frame (`u16 LE width`, `u16 LE height`, `width * height` grey bytes),
    /// enforces size/rate limits, and decodes any QR payload in memory.
    pub fn decode_raw_at(&self, raw: &[u8], now: Instant) -> AppResult<ScanFrameResultDto> {
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let open = match g.expires_at {
                Some(exp) if now < exp => true,
                Some(_) => {
                    g.expires_at = None;
                    false
                }
                None => false,
            };
            if !open {
                return Err(AppError::bad_request("Camera scanning is not active."));
            }
            let min_gap = Duration::from_secs_f64(1.0 / f64::from(SCAN_MAX_FPS));
            if let Some(prev) = g.last_frame_at
                && now.saturating_duration_since(prev) < min_gap
            {
                return Ok(ScanFrameResultDto {
                    text: None,
                    newer: None,
                });
            }
            g.last_frame_at = Some(now);
        }

        if raw.len() < 4 {
            return Err(AppError::bad_request("The camera frame is too short."));
        }
        let width = u16::from_le_bytes([raw[0], raw[1]]);
        let height = u16::from_le_bytes([raw[2], raw[3]]);
        if width == 0 || height == 0 || width > SCAN_MAX_WIDTH || height > SCAN_MAX_HEIGHT {
            return Err(AppError::bad_request(
                "The camera frame dimensions are out of range.",
            ));
        }
        let expected = usize::from(width)
            .checked_mul(usize::from(height))
            .and_then(|n| n.checked_add(4))
            .ok_or_else(|| AppError::bad_request("The camera frame dimensions overflowed."))?;
        if raw.len() != expected {
            return Err(AppError::bad_request(
                "The camera frame byte length does not match its size.",
            ));
        }

        let decoded = connect::qr::decode_greyscale_frame(width, height, &raw[4..])
            .map_err(|_| AppError::bad_request("The camera frame could not be read."))?;

        let Some(text) = decoded else {
            return Ok(ScanFrameResultDto {
                text: None,
                newer: None,
            });
        };

        // Check if the decoded QR is a valid v1 Connect payload or a newer HUI<n>- payload.
        match QrPayload::decode(&text) {
            Ok(_) => Ok(ScanFrameResultDto {
                text: Some(text),
                newer: None,
            }),
            Err(PayloadError::NewerVersion(_)) => Ok(ScanFrameResultDto {
                text: None,
                newer: Some(true),
            }),
            Err(_) => {
                // Ignore unrelated QR codes that happen to be in view.
                Ok(ScanFrameResultDto {
                    text: None,
                    newer: None,
                })
            }
        }
    }

    pub fn decode_raw(&self, raw: &[u8]) -> AppResult<ScanFrameResultDto> {
        self.decode_raw_at(raw, Instant::now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use connect::identity::DeviceKey;

    fn pack_frame(w: u16, h: u16, grey: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(4 + grey.len());
        out.extend_from_slice(&w.to_le_bytes());
        out.extend_from_slice(&h.to_le_bytes());
        out.extend_from_slice(grey);
        out
    }

    fn render_qr_grey(text: &str, scale: usize) -> (u16, u16, Vec<u8>) {
        let matrix = connect::qr::encode_qr(text).unwrap();
        let quiet = 4usize;
        let side = (usize::from(matrix.size) + quiet * 2) * scale;
        let mut grey = vec![255u8; side * side];
        let cells = matrix.cells.as_bytes();
        let n = usize::from(matrix.size);
        for y in 0..n {
            for x in 0..n {
                if cells[y * n + x] == b'1' {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            let py = (y + quiet) * scale + dy;
                            let px = (x + quiet) * scale + dx;
                            grey[py * side + px] = 0;
                        }
                    }
                }
            }
        }
        (side as u16, side as u16, grey)
    }

    #[test]
    fn oversized_or_short_frames_are_refused() {
        let gate = ScanGate::new();
        let t0 = Instant::now();
        gate.begin_at(t0);

        // Short header
        assert!(gate.decode_raw_at(&[1, 2], t0).is_err());
        // Zero width
        assert!(
            gate.decode_raw_at(&pack_frame(0, 10, &[]), t0 + Duration::from_secs(1))
                .is_err()
        );
        // Oversized width (> 640)
        assert!(
            gate.decode_raw_at(
                &pack_frame(641, 10, &vec![0u8; 6410]),
                t0 + Duration::from_secs(2)
            )
            .is_err()
        );
        // Oversized height (> 480)
        assert!(
            gate.decode_raw_at(
                &pack_frame(10, 481, &vec![0u8; 4810]),
                t0 + Duration::from_secs(3)
            )
            .is_err()
        );
        // Mismatched payload length (short)
        assert!(
            gate.decode_raw_at(&pack_frame(10, 10, &[0u8; 99]), t0 + Duration::from_secs(4))
                .is_err()
        );
        // Mismatched payload length (long)
        assert!(
            gate.decode_raw_at(
                &pack_frame(10, 10, &[0u8; 101]),
                t0 + Duration::from_secs(5)
            )
            .is_err()
        );
        // Closed window refuses valid frames
        gate.end();
        assert!(
            gate.decode_raw_at(&pack_frame(8, 8, &[255u8; 64]), t0 + Duration::from_secs(6))
                .is_err()
        );
    }

    #[test]
    fn scan_window_decodes_v1_and_flags_newer_qr() {
        let gate = ScanGate::new();
        let t0 = Instant::now();
        gate.begin_at(t0);
        assert!(gate.is_open_at(t0));
        assert!(gate.is_open_at(t0 + Duration::from_secs(SCAN_PERMISSION_SECS - 1)));
        assert!(!gate.is_open_at(t0 + Duration::from_secs(SCAN_PERMISSION_SECS)));

        // Re-open and decode a v1 payload
        gate.begin_at(t0);
        let id = DeviceKey::generate().device_id();
        let payload = QrPayload::new(id, [3u8; 16], 1_900_000_000, vec![]);
        let text = payload.encode();
        let (w, h, grey) = render_qr_grey(&text, 4);
        let res = gate.decode_raw_at(&pack_frame(w, h, &grey), t0).unwrap();
        assert_eq!(res.text.as_deref(), Some(text.as_str()));
        assert_eq!(res.newer, None);

        // Rate limit skips a frame arriving 10 ms later
        let skipped = gate
            .decode_raw_at(&pack_frame(w, h, &grey), t0 + Duration::from_millis(10))
            .unwrap();
        assert_eq!(skipped.text, None);

        // Newer version HUI2- sets newer: Some(true)
        let (nw, nh, ngrey) = render_qr_grey("HUI2-ABCDEFGH", 6);
        let newer = gate
            .decode_raw_at(&pack_frame(nw, nh, &ngrey), t0 + Duration::from_secs(1))
            .unwrap();
        assert_eq!(newer.text, None);
        assert_eq!(newer.newer, Some(true));
    }
}
