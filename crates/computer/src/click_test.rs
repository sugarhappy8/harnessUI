//! [0.6.5 E9.3] Synthetic click-calibration test for computer use.
//!
//! Generates an in-memory picture (plain light background, subtle grey shapes, and a red
//! ring 24 points across at a random spot at least two rings from every edge), resizes it
//! with the model's resize rule exactly as a real screenshot would be, and scores the
//! model's returned coordinate against all four coordinate conventions.
//!
//! Nothing is captured from the screen, nothing is drawn on the screen, and no pointer
//! input is ever sent: this module holds neither [`crate::Capture`] nor [`crate::Injector`].

use image::{ImageBuffer, Rgba, RgbaImage};
use mcp_host::ToolDef;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::geometry::{GlobalPoint, MonitorInfo, fraction_to_global, model_to_fraction};
use crate::image_ops::{encode_png, resize};
use crate::profile::{Convention, ResizeRule};

/// Outer diameter of the red target ring in display points.
pub const RING_DIAMETER_POINTS: f64 = 24.0;

/// Radius of the red target ring in display points.
pub const RING_RADIUS_POINTS: f64 = RING_DIAMETER_POINTS / 2.0;

/// Minimum clearance between the ring centre and every edge of the monitor (two rings).
pub const EDGE_MARGIN_POINTS: f64 = RING_DIAMETER_POINTS * 2.0;

/// The single prompt sentence sent alongside the synthetic test picture.
pub const CLICK_TEST_PROMPT: &str = "Click the centre of the red ring.";

/// Position and size of the generated red ring in global monitor coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RingTarget {
    /// Centre of the ring in global input coordinates (monitor points / pixels).
    pub center_global: GlobalPoint,
    /// Centre of the ring as a fraction `(0..1, 0..1)` of the monitor rectangle.
    pub center_fraction: (f64, f64),
    /// Hit radius in input units (points on macOS, physical pixels on Windows).
    pub radius_points: f64,
}

/// Generated synthetic test picture ready to send to the model.
#[derive(Debug, Clone)]
pub struct ClickTestImage {
    /// PNG bytes at the model's resized dimensions.
    pub png: Vec<u8>,
    /// Resized image size `(width, height)` that the model sees.
    pub image_size: (u32, u32),
    /// Target ring metadata used to score the model's answer.
    pub ring: RingTarget,
}

/// Per-convention hit results for one click-test round.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClickTestHits {
    pub pixels: bool,
    pub grid1000: bool,
    pub box1000: bool,
    pub box1000_yx: bool,
}

/// Outcome of one click-test round returned to the frontend.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClickTestRound {
    pub answered: bool,
    pub hits: ClickTestHits,
}

/// Tool definition offered during the click test — intentionally omits grid instructions
/// so the model replies in its own native coordinate convention.
pub fn click_tool_def() -> ToolDef {
    ToolDef {
        name: crate::TOOL_CLICK.into(),
        description: "Click a position on the screen.".into(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "coordinate": {
                    "type": "array",
                    "items": { "type": "number" },
                    "minItems": 2,
                    "maxItems": 4,
                    "description": "The position to click."
                }
            },
            "required": ["coordinate"],
            "additionalProperties": true
        }),
        destructive: None,
        read_only: Some(false),
    }
}

/// Extracts a coordinate array of 2 or 4 finite numbers from a tool call's arguments,
/// using the same shape rules as `ComputerServer`.
pub fn parse_click_coord(args: &Map<String, Value>) -> Option<Vec<f64>> {
    let arr = args
        .get("coordinate")
        .or_else(|| args.get("coord"))
        .or_else(|| args.get("point"))
        .and_then(Value::as_array)?;
    if arr.len() != 2 && arr.len() != 4 {
        return None;
    }
    let mut out = Vec::with_capacity(arr.len());
    for v in arr {
        let n = v.as_f64()?;
        if !n.is_finite() {
            return None;
        }
        out.push(n);
    }
    Some(out)
}

/// Deterministic PRNG step (splitmix64) for placing rings without extra dependencies.
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn unit_f64(seed: u64) -> f64 {
    // 53 bits of mantissa precision in [0, 1).
    ((seed >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
}

/// Picks a random ring centre `(fx, fy)` on `monitor` at least two ring diameters from
/// every edge.
pub fn pick_ring_fraction(monitor: &MonitorInfo, seed: u64) -> (f64, f64) {
    let margin_x = (EDGE_MARGIN_POINTS / monitor.bounds.width.max(1.0)).min(0.45);
    let margin_y = (EDGE_MARGIN_POINTS / monitor.bounds.height.max(1.0)).min(0.45);
    let r1 = splitmix64(seed);
    let r2 = splitmix64(r1);
    let fx = margin_x + unit_f64(r1) * (1.0 - 2.0 * margin_x);
    let fy = margin_y + unit_f64(r2) * (1.0 - 2.0 * margin_y);
    (fx, fy)
}

/// Generates a synthetic click-test PNG for `monitor` resized by `resize_rule`, with the
/// red ring placed using `seed`.
pub fn generate_ring_image(
    monitor: &MonitorInfo,
    resize_rule: ResizeRule,
    seed: u64,
) -> Result<ClickTestImage, String> {
    let (fx, fy) = pick_ring_fraction(monitor, seed);
    generate_ring_image_at(monitor, resize_rule, fx, fy)
}

/// Generates a synthetic click-test PNG with the red ring placed at monitor fraction
/// `(fx, fy)`.
pub fn generate_ring_image_at(
    monitor: &MonitorInfo,
    resize_rule: ResizeRule,
    fx: f64,
    fy: f64,
) -> Result<ClickTestImage, String> {
    let (cap_w, cap_h) = monitor.pixel_size();
    // Draw at a clean working size proportional to the monitor (capped at 4096 px per side
    // so even ultra-wide 8K test configs stay fast and bounded in memory) before applying
    // the exact model resize rule.
    let scale = (4096.0 / (cap_w.max(cap_h) as f64)).min(1.0);
    let draw_w = ((cap_w as f64) * scale).round().max(64.0) as u32;
    let draw_h = ((cap_h as f64) * scale).round().max(64.0) as u32;
    let ppu = monitor.pixels_per_unit.max(0.5) * scale;

    let bg = Rgba([244, 245, 247, 255]);
    let panel = Rgba([229, 231, 235, 255]);
    let card = Rgba([218, 222, 228, 255]);
    let red = Rgba([220, 38, 38, 255]);

    let mut img: RgbaImage = ImageBuffer::from_pixel(draw_w, draw_h, bg);

    // Subtle grey shapes (a top bar and two neutral cards) so the picture is not blank.
    let fill_rect = |img: &mut RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32, c: Rgba<u8>| {
        for y in y0.min(img.height())..y1.min(img.height()) {
            for x in x0.min(img.width())..x1.min(img.width()) {
                img.put_pixel(x, y, c);
            }
        }
    };
    fill_rect(&mut img, 0, 0, draw_w, (draw_h / 18).max(8), panel);
    fill_rect(
        &mut img,
        draw_w / 12,
        draw_h / 6,
        (draw_w * 5) / 12,
        (draw_h * 5) / 12,
        card,
    );
    fill_rect(
        &mut img,
        (draw_w * 7) / 12,
        (draw_h * 7) / 12,
        (draw_w * 11) / 12,
        (draw_h * 10) / 12,
        card,
    );

    // Draw the red ring (24 pt outer diameter, 16 pt inner diameter) with a small red centre dot.
    let cx = fx * (draw_w as f64);
    let cy = fy * (draw_h as f64);
    let outer_r = (RING_RADIUS_POINTS * ppu).max(6.0);
    let inner_r = (outer_r * 0.65).max(3.0);
    let dot_r = (outer_r * 0.18).max(1.5);
    let x0 = (cx - outer_r - 1.0).floor().max(0.0) as u32;
    let y0 = (cy - outer_r - 1.0).floor().max(0.0) as u32;
    let x1 = ((cx + outer_r + 1.0).ceil() as u32).min(draw_w);
    let y1 = ((cy + outer_r + 1.0).ceil() as u32).min(draw_h);
    for y in y0..y1 {
        for x in x0..x1 {
            let d = ((x as f64 + 0.5) - cx).hypot((y as f64 + 0.5) - cy);
            if (d >= inner_r && d <= outer_r) || d <= dot_r {
                img.put_pixel(x, y, red);
            }
        }
    }

    let target_size = resize_rule.target_size(cap_w, cap_h);
    let resized = resize(img.into_raw(), (draw_w, draw_h), target_size)?;
    let png = encode_png(&resized)?;
    let center_global = fraction_to_global(fx, fy, monitor);

    Ok(ClickTestImage {
        png,
        image_size: target_size,
        ring: RingTarget {
            center_global,
            center_fraction: (fx, fy),
            radius_points: RING_RADIUS_POINTS,
        },
    })
}

/// Scores a model's click coordinate against all four conventions.
pub fn score_click_answer(
    coord: Option<&[f64]>,
    monitor: &MonitorInfo,
    image_size: (u32, u32),
    ring: &RingTarget,
) -> ClickTestRound {
    let Some(coord) = coord else {
        return ClickTestRound::default();
    };
    if (coord.len() != 2 && coord.len() != 4) || !coord.iter().all(|v| v.is_finite()) {
        return ClickTestRound::default();
    }

    let check = |conv: Convention| -> bool {
        if matches!(conv, Convention::Box1000 | Convention::Box1000Yx) && coord.len() != 4 {
            return false;
        }
        let Ok((fx, fy)) = model_to_fraction(coord, conv, image_size) else {
            return false;
        };
        let mapped = fraction_to_global(fx, fy, monitor);
        let dist = (mapped.x - ring.center_global.x).hypot(mapped.y - ring.center_global.y);
        dist <= ring.radius_points
    };

    ClickTestRound {
        answered: true,
        hits: ClickTestHits {
            pixels: check(Convention::Pixels),
            grid1000: check(Convention::Grid1000),
            box1000: check(Convention::Box1000),
            box1000_yx: check(Convention::Box1000Yx),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Rect;
    use crate::profile::SmartResize;

    fn retina_monitor() -> MonitorInfo {
        MonitorInfo {
            id: 1,
            name: "Built-in Retina Display".into(),
            bounds: Rect::new(0.0, 0.0, 1440.0, 900.0),
            pixels_per_unit: 2.0,
            ui_scale: 2.0,
            primary: true,
        }
    }

    #[test]
    fn the_test_picture_is_made_not_captured() {
        let mon = retina_monitor();
        let rule = ResizeRule::Smart(SmartResize::qwen3_vl(1024, 4096));
        let pic = generate_ring_image_at(&mon, rule, 0.5, 0.5).unwrap();
        assert_eq!(&pic.png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(pic.image_size, rule.target_size(2880, 1800));
        // Decoded PNG holds the red ring near the centre.
        let decoded = image::load_from_memory(&pic.png).unwrap().to_rgb8();
        assert_eq!(decoded.dimensions(), pic.image_size);
        let cx = pic.image_size.0 / 2;
        let cy = pic.image_size.1 / 2;
        let has_red = ((cx.saturating_sub(30))..(cx + 30).min(pic.image_size.0)).any(|x| {
            ((cy.saturating_sub(30))..(cy + 30).min(pic.image_size.1)).any(|y| {
                let p = decoded.get_pixel(x, y).0;
                p[0] > 180 && p[1] < 80 && p[2] < 80
            })
        });
        assert!(has_red, "expected a visible red ring in the generated PNG");
    }

    #[test]
    fn the_ring_stays_away_from_the_edges() {
        let mon = retina_monitor();
        for seed in 0..200u64 {
            let (fx, fy) = pick_ring_fraction(&mon, seed);
            let p = fraction_to_global(fx, fy, &mon);
            assert!(
                p.x >= EDGE_MARGIN_POINTS - 1e-6
                    && p.x <= mon.bounds.width - EDGE_MARGIN_POINTS + 1e-6,
                "seed {seed}: x={} too close to edge",
                p.x
            );
            assert!(
                p.y >= EDGE_MARGIN_POINTS - 1e-6
                    && p.y <= mon.bounds.height - EDGE_MARGIN_POINTS + 1e-6,
                "seed {seed}: y={} too close to edge",
                p.y
            );
        }
    }

    #[test]
    fn click_test_scores_each_convention() {
        let mon = retina_monitor();
        let rule = ResizeRule::Smart(SmartResize::qwen3_vl(1024, 4096));
        // Asymmetric spot so x != y and pixels != 0..1000.
        let pic = generate_ring_image_at(&mon, rule, 0.25, 0.72).unwrap();
        let (w, h) = pic.image_size;

        // 1. Pixels answer: [0.25 * w, 0.72 * h]
        let px_ans = score_click_answer(
            Some(&[0.25 * w as f64, 0.72 * h as f64]),
            &mon,
            pic.image_size,
            &pic.ring,
        );
        assert!(px_ans.answered);
        assert!(px_ans.hits.pixels);
        assert!(!px_ans.hits.grid1000);
        assert!(!px_ans.hits.box1000);
        assert!(!px_ans.hits.box1000_yx);

        // 2. Grid1000 answer: [250, 720]
        let g_ans = score_click_answer(Some(&[250.0, 720.0]), &mon, pic.image_size, &pic.ring);
        assert!(g_ans.answered);
        assert!(g_ans.hits.grid1000);
        assert!(!g_ans.hits.pixels);
        assert!(!g_ans.hits.box1000);
        assert!(!g_ans.hits.box1000_yx);

        // 3. Box1000 answer: [240, 710, 260, 730]
        let b_ans = score_click_answer(
            Some(&[240.0, 710.0, 260.0, 730.0]),
            &mon,
            pic.image_size,
            &pic.ring,
        );
        assert!(b_ans.answered);
        assert!(b_ans.hits.box1000);
        assert!(!b_ans.hits.box1000_yx);

        // 4. Box1000Yx answer: [y1, x1, y2, x2] = [710, 240, 730, 260]
        let yx_ans = score_click_answer(
            Some(&[710.0, 240.0, 730.0, 260.0]),
            &mon,
            pic.image_size,
            &pic.ring,
        );
        assert!(yx_ans.answered);
        assert!(yx_ans.hits.box1000_yx);
        assert!(!yx_ans.hits.box1000);
    }

    #[test]
    fn a_bad_answer_hits_nothing() {
        let mon = retina_monitor();
        let rule = ResizeRule::Smart(SmartResize::qwen3_vl(1024, 4096));
        let pic = generate_ring_image_at(&mon, rule, 0.5, 0.5).unwrap();
        for bad in [
            None,
            Some(&[][..]),
            Some(&[500.0][..]),
            Some(&[f64::NAN, 500.0][..]),
            Some(&[-10.0, 500.0][..]),
            Some(&[99999.0, 99999.0][..]),
            Some(&[10.0, 10.0][..]),
        ] {
            let res = score_click_answer(bad, &mon, pic.image_size, &pic.ring);
            assert_eq!(res.hits, ClickTestHits::default(), "bad={bad:?}");
        }
        assert!(!score_click_answer(None, &mon, pic.image_size, &pic.ring).answered);
        assert!(
            !score_click_answer(Some(&[f64::INFINITY, 1.0]), &mon, pic.image_size, &pic.ring)
                .answered
        );
    }
}
