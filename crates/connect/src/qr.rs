//! QR matrix generation (`qrcode`, level M) and greyscale camera frame decoding (`rqrr`) (CN1.3).

use qrcode::{Color, EcLevel, QrCode};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::limits::{SCAN_MAX_HEIGHT, SCAN_MAX_WIDTH};

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum QrError {
    #[error("could not encode QR code")]
    EncodeFailed,
    #[error("camera frame dimensions or byte length are invalid")]
    InvalidFrame,
}

/// Pure module matrix sent to the webview so React renders SVG `<rect>`s with no `innerHTML`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QrMatrix {
    /// Width and height in modules (square).
    pub size: u16,
    /// `size * size` ASCII characters: `'1'` for a dark module, `'0'` for a light module.
    pub cells: String,
}

/// Encodes `text` as a QR matrix at error correction level M.
pub fn encode_qr(text: &str) -> Result<QrMatrix, QrError> {
    let code = QrCode::with_error_correction_level(text.as_bytes(), EcLevel::M)
        .map_err(|_| QrError::EncodeFailed)?;
    let size = u16::try_from(code.width()).map_err(|_| QrError::EncodeFailed)?;
    let colors = code.to_colors();
    let mut cells = String::with_capacity(colors.len());
    for c in colors {
        cells.push(match c {
            Color::Dark => '1',
            Color::Light => '0',
        });
    }
    Ok(QrMatrix { size, cells })
}

/// Decodes the first readable QR code from a greyscale camera frame (at most 640×480).
pub fn decode_greyscale_frame(
    width: u16,
    height: u16,
    grey: &[u8],
) -> Result<Option<String>, QrError> {
    if width == 0
        || height == 0
        || width > SCAN_MAX_WIDTH
        || height > SCAN_MAX_HEIGHT
        || grey.len() != usize::from(width) * usize::from(height)
    {
        return Err(QrError::InvalidFrame);
    }
    let w = usize::from(width);
    let h = usize::from(height);
    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| grey[y * w + x]);
    let grids = prepared.detect_grids();
    for grid in grids {
        if let Ok((_meta, content)) = grid.decode() {
            return Ok(Some(content));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::DeviceKey;
    use crate::payload::QrPayload;

    /// Renders a `QrMatrix` into a greyscale frame with a 4-module white quiet zone and `scale`
    /// pixels per module, then verifies `decode_greyscale_frame` reads it back identically.
    #[test]
    fn qr_matrix_round_trips_through_greyscale_decoder() {
        let host_id = DeviceKey::generate().device_id();
        let payload = QrPayload::new(
            host_id,
            [0x5au8; 16],
            1_800_000_000,
            vec!["192.168.1.25:51234".parse().unwrap()],
        );
        let text = payload.encode();
        let matrix = encode_qr(&text).unwrap();
        assert_eq!(
            matrix.cells.len(),
            usize::from(matrix.size) * usize::from(matrix.size)
        );

        let quiet = 4usize;
        let scale = 4usize;
        let dim = (usize::from(matrix.size) + 2 * quiet) * scale;
        assert!(dim <= usize::from(SCAN_MAX_WIDTH));
        assert!(dim <= usize::from(SCAN_MAX_HEIGHT));

        let mut grey = vec![255u8; dim * dim];
        let bytes = matrix.cells.as_bytes();
        let sz = usize::from(matrix.size);
        for my in 0..sz {
            for mx in 0..sz {
                if bytes[my * sz + mx] == b'1' {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            let px = (mx + quiet) * scale + dx;
                            let py = (my + quiet) * scale + dy;
                            grey[py * dim + px] = 0;
                        }
                    }
                }
            }
        }

        let decoded = decode_greyscale_frame(dim as u16, dim as u16, &grey)
            .unwrap()
            .expect("QR should decode");
        assert_eq!(decoded, text);
    }

    #[test]
    fn invalid_or_oversized_frames_are_refused() {
        assert_eq!(
            decode_greyscale_frame(0, 10, &[]),
            Err(QrError::InvalidFrame)
        );
        assert_eq!(
            decode_greyscale_frame(641, 100, &vec![0u8; 641 * 100]),
            Err(QrError::InvalidFrame)
        );
        assert_eq!(
            decode_greyscale_frame(100, 481, &vec![0u8; 100 * 481]),
            Err(QrError::InvalidFrame)
        );
        assert_eq!(
            decode_greyscale_frame(10, 10, &[0u8; 99]),
            Err(QrError::InvalidFrame)
        );
    }
}
