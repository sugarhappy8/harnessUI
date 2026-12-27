//! Screenshot pixels: resizing to the model's size, the cursor marker, PNG encoding.

use image::{ImageBuffer, Rgba, RgbaImage, imageops::FilterType};

/// Resizes RGBA pixels to exactly `to`. Bicubic (Catmull-Rom, a = -0.5), the same kernel
/// as the Pillow-compatible bicubic llama.cpp uses for Qwen-family projectors, with the
/// support widened when shrinking so small text does not alias away.
pub fn resize(rgba: Vec<u8>, from: (u32, u32), to: (u32, u32)) -> Result<RgbaImage, String> {
    resize_with_filter(rgba, from, to, false)
}

/// Resizes RGBA pixels to exactly `to`. When `fast` is true uses bilinear/triangle
/// filtering for lower latency in Hands Free Turbo mode; otherwise uses bicubic
/// Catmull-Rom to match llama.cpp's Qwen-family preprocessor.
pub fn resize_with_filter(
    rgba: Vec<u8>,
    from: (u32, u32),
    to: (u32, u32),
    fast: bool,
) -> Result<RgbaImage, String> {
    let img: RgbaImage = ImageBuffer::from_raw(from.0, from.1, rgba)
        .ok_or_else(|| "the capture has the wrong number of bytes for its size".to_string())?;
    if from == to {
        return Ok(img);
    }
    if to.0 == 0 || to.1 == 0 {
        return Err("the target image size is empty".into());
    }
    let filter = if fast {
        FilterType::Triangle
    } else {
        FilterType::CatmullRom
    };
    Ok(image::imageops::resize(&img, to.0, to.1, filter))
}

/// Fast deterministic 64-bit fingerprint of every pixel (RGB only), so a change as small as
/// one typed character or a moved caret counts. Used to detect unchanged screens without
/// keeping full frame buffers.
pub fn frame_fingerprint(img: &RgbaImage) -> u64 {
    let (w, h) = img.dimensions();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    // Every step is a bijection of `hash`, so one differing pixel always changes the result.
    let mut mix = |word: u64| {
        hash = (hash ^ word).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        hash ^= hash >> 32;
    };
    mix(u64::from(w) << 32 | u64::from(h));
    let rgb = |r: u8, g: u8, b: u8| u64::from(u32::from_le_bytes([r, g, b, 0]));
    // Two pixels per step.
    let (pairs, rest) = img.as_raw().as_chunks::<8>();
    for &[r0, g0, b0, _, r1, g1, b1, _] in pairs {
        mix(rgb(r0, g0, b0) | rgb(r1, g1, b1) << 32);
    }
    if let &[r, g, b, _] = rest {
        mix(rgb(r, g, b));
    }
    hash
}

/// The outline of the cursor marker: a classic arrow pointer, tip at (0, 0), 12 × 19 at
/// size 1.
const ARROW: [(f64, f64); 7] = [
    (0.0, 0.0),
    (0.0, 16.0),
    (4.0, 12.5),
    (7.0, 19.0),
    (9.5, 18.0),
    (6.5, 11.5),
    (12.0, 11.5),
];

fn inside(poly: &[(f64, f64)], x: f64, y: f64) -> bool {
    let mut c = false;
    let n = poly.len();
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            c = !c;
        }
        j = i;
    }
    c
}

/// Draws an arrow pointer with its tip at (`x`, `y`) in image pixels: white with a black
/// outline, so it shows on any background. `scale` 1 is 12 × 19 pixels.
pub fn draw_cursor(img: &mut RgbaImage, x: f64, y: f64, scale: f64) {
    let scale = scale.clamp(0.5, 4.0);
    let outline = 1.5;
    let (w, h) = (img.width() as i64, img.height() as i64);
    let x0 = (x - outline).floor() as i64;
    let y0 = (y - outline).floor() as i64;
    let x1 = (x + 12.0 * scale + outline).ceil() as i64;
    let y1 = (y + 19.0 * scale + outline).ceil() as i64;
    let scaled: Vec<(f64, f64)> = ARROW
        .iter()
        .map(|(ax, ay)| (x + ax * scale, y + ay * scale))
        .collect();
    for py in y0.max(0)..y1.min(h) {
        for px in x0.max(0)..x1.min(w) {
            let (cx, cy) = (px as f64 + 0.5, py as f64 + 0.5);
            let fill = inside(&scaled, cx, cy);
            let edge = !fill
                && [
                    (-outline, 0.0),
                    (outline, 0.0),
                    (0.0, -outline),
                    (0.0, outline),
                    (-outline, -outline),
                    (outline, outline),
                    (-outline, outline),
                    (outline, -outline),
                ]
                .iter()
                .any(|(dx, dy)| inside(&scaled, cx + dx, cy + dy));
            if fill {
                img.put_pixel(px as u32, py as u32, Rgba([255, 255, 255, 255]));
            } else if edge {
                img.put_pixel(px as u32, py as u32, Rgba([0, 0, 0, 255]));
            }
        }
    }
}

/// PNG bytes of the image, without the alpha channel (screens are opaque).
pub fn encode_png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    use image::ImageEncoder;
    let mut rgb = Vec::with_capacity((img.width() * img.height() * 3) as usize);
    for px in img.pixels() {
        rgb.extend_from_slice(&px.0[..3]);
    }
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new(&mut out)
        .write_image(
            &rgb,
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgb8,
        )
        .map_err(|e| format!("the screenshot could not be encoded: {e}"))?;
    Ok(out)
}

/// Fast lossless PNG bytes (no row filtering + fast zlib level) for low-latency Hands Free
/// vision captures while preserving crisp UI text.
pub fn encode_png_fast(img: &RgbaImage) -> Result<Vec<u8>, String> {
    use image::ImageEncoder;
    use image::codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder};
    let mut rgb = Vec::with_capacity((img.width() * img.height() * 3) as usize);
    for px in img.pixels() {
        rgb.extend_from_slice(&px.0[..3]);
    }
    let mut out = Vec::new();
    PngEncoder::new_with_quality(&mut out, CompressionType::Fast, PngFilter::NoFilter)
        .write_image(
            &rgb,
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgb8,
        )
        .map_err(|e| format!("the screenshot could not be encoded: {e}"))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: u32, h: u32, c: [u8; 4]) -> Vec<u8> {
        let mut v = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..w * h {
            v.extend_from_slice(&c);
        }
        v
    }

    #[test]
    fn resize_produces_exactly_the_requested_size() {
        let img = resize(solid(300, 200, [10, 200, 30, 255]), (300, 200), (112, 84)).unwrap();
        assert_eq!(img.dimensions(), (112, 84));
        // A flat colour stays that colour.
        assert_eq!(img.get_pixel(50, 40).0, [10, 200, 30, 255]);
        // Same size is returned unchanged.
        let same = resize(solid(4, 4, [1, 2, 3, 255]), (4, 4), (4, 4)).unwrap();
        assert_eq!(same.dimensions(), (4, 4));
        // Wrong byte count is an error, not a panic.
        assert!(resize(vec![0; 10], (4, 4), (2, 2)).is_err());
        assert!(resize(solid(4, 4, [0; 4]), (4, 4), (0, 2)).is_err());
    }

    #[test]
    fn cursor_marker_has_its_tip_at_the_point_and_an_outline() {
        let mut img: RgbaImage = ImageBuffer::from_pixel(60, 60, Rgba([128, 128, 128, 255]));
        draw_cursor(&mut img, 20.0, 20.0, 1.0);
        // Inside the arrow, just below the tip: white.
        assert_eq!(img.get_pixel(21, 24).0, [255, 255, 255, 255]);
        // Left of the arrow's left edge: black outline.
        assert_eq!(img.get_pixel(19, 26).0, [0, 0, 0, 255]);
        // Far away: untouched.
        assert_eq!(img.get_pixel(50, 5).0, [128, 128, 128, 255]);
        // Near the edges it is clipped, not a panic.
        draw_cursor(&mut img, 58.0, 58.0, 2.0);
        draw_cursor(&mut img, -5.0, -5.0, 1.0);
    }

    #[test]
    fn png_round_trips() {
        let mut img: RgbaImage = ImageBuffer::from_pixel(8, 6, Rgba([1, 2, 3, 255]));
        img.put_pixel(7, 5, Rgba([200, 100, 50, 255]));
        let png = encode_png(&img).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let back = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
            .unwrap()
            .to_rgb8();
        assert_eq!(back.dimensions(), (8, 6));
        assert_eq!(back.get_pixel(7, 5).0, [200, 100, 50]);
        assert_eq!(back.get_pixel(0, 0).0, [1, 2, 3]);
    }

    #[test]
    fn fast_resize_and_fast_png_round_trip() {
        let img = resize_with_filter(
            solid(160, 120, [25, 140, 220, 255]),
            (160, 120),
            (80, 60),
            true,
        )
        .unwrap();
        assert_eq!(img.dimensions(), (80, 60));
        let mut img = img;
        img.put_pixel(40, 30, Rgba([250, 90, 10, 255]));
        let png = encode_png_fast(&img).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let back = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
            .unwrap()
            .to_rgb8();
        assert_eq!(back.dimensions(), (80, 60));
        assert_eq!(back.get_pixel(40, 30).0, [250, 90, 10]);
        assert_eq!(back.get_pixel(0, 0).0, [25, 140, 220]);
    }

    #[test]
    fn frame_fingerprint_detects_changes() {
        let a: RgbaImage = ImageBuffer::from_pixel(64, 64, Rgba([10, 20, 30, 255]));
        let b: RgbaImage = ImageBuffer::from_pixel(64, 64, Rgba([10, 20, 30, 255]));
        assert_eq!(frame_fingerprint(&a), frame_fingerprint(&b));
        let mut c = b;
        c.put_pixel(16, 24, Rgba([255, 255, 255, 255]));
        assert_ne!(frame_fingerprint(&a), frame_fingerprint(&c));
        let d: RgbaImage = ImageBuffer::from_pixel(32, 64, Rgba([10, 20, 30, 255]));
        assert_ne!(frame_fingerprint(&a), frame_fingerprint(&d));
    }

    /// The model reads "the screen did not change" from this, so a caret, a thin stroke or a
    /// small toggle anywhere must count.
    #[test]
    fn frame_fingerprint_sees_every_pixel_but_not_alpha() {
        let a: RgbaImage = ImageBuffer::from_pixel(17, 9, Rgba([10, 20, 30, 255]));
        let before = frame_fingerprint(&a);
        for y in 0..9 {
            for x in 0..17 {
                let mut b = a.clone();
                b.put_pixel(x, y, Rgba([10, 20, 31, 255]));
                assert_ne!(before, frame_fingerprint(&b), "pixel {x},{y} was not seen");
                b.put_pixel(x, y, Rgba([10, 20, 30, 0]));
                assert_eq!(before, frame_fingerprint(&b));
            }
        }
        // A one-pixel caret moving by one pixel.
        let mut c = a.clone();
        let mut d = a.clone();
        for y in 1..6 {
            c.put_pixel(3, y, Rgba([0, 0, 0, 255]));
            d.put_pixel(4, y, Rgba([0, 0, 0, 255]));
        }
        assert_ne!(frame_fingerprint(&c), frame_fingerprint(&d));
    }

    #[test]
    fn pre_cursor_fingerprint_ignores_cursor_position() {
        let mut frame1: RgbaImage = ImageBuffer::from_pixel(64, 64, Rgba([40, 50, 60, 255]));
        let mut frame2 = frame1.clone();
        let pre1 = frame_fingerprint(&frame1);
        let pre2 = frame_fingerprint(&frame2);
        assert_eq!(pre1, pre2);
        draw_cursor(&mut frame1, 8.0, 8.0, 1.0);
        draw_cursor(&mut frame2, 32.0, 32.0, 1.0);
        assert_ne!(frame_fingerprint(&frame1), frame_fingerprint(&frame2));
    }
}
