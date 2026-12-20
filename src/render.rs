//! 3D world trajectory + billboard impact reticle and 2D scope-style rangefinder HUD.

use crate::ballistics::{BallisticResult, HitKind};
use mod_api::{DrawContext, WorldDepth, WorldDrawContext, WorldLine};

/// Bright tactical yellow (`0xFFFFE63B`), matching scope rangefinder aesthetics.
pub const COLOR_YELLOW: u32 = 0xFF_FF_E6_3B;
/// Translucent yellow for the parabolic trajectory arc.
pub const COLOR_ARC_NORMAL: u32 = 0xAA_FF_E6_3B;
/// Translucent orange-red when the predicted trajectory hits an entity.
pub const COLOR_ARC_HIT: u32 = 0xCC_FF_78_3C;
/// Entity body hit reticle color.
pub const COLOR_RETICLE_HIT: u32 = 0xFF_FF_B9_3C;
/// Entity headshot reticle & HUD color.
pub const COLOR_RETICLE_HEADSHOT: u32 = 0xFF_FF_50_3C;
/// Subdued light gray for flight time readout.
pub const COLOR_SUBTEXT: u32 = 0xFF_D8_D8_D8;

/// Lightweight snapshot passed from `submit_custom_geometry` to `render_gui_post`.
#[derive(Clone, Debug)]
pub struct HudSnapshot {
    pub distance: f64,
    pub flight_seconds: f32,
    pub hit_entity_name: Option<String>,
    pub is_headshot: bool,
}

impl HudSnapshot {
    pub fn from_result(res: &BallisticResult) -> Self {
        Self {
            distance: res.distance,
            flight_seconds: res.flight_seconds,
            hit_entity_name: res.hit_entity_name.clone(),
            is_headshot: res.is_headshot,
        }
    }
}

/// Submits the 3D parabolic trajectory lines and camera-facing yellow square impact reticle.
pub fn draw_world(
    draw: &mut dyn WorldDrawContext,
    camera: [f64; 3],
    result: &BallisticResult,
    show_arc: bool,
    show_marker: bool,
) {
    let mut lines: Vec<WorldLine> = Vec::with_capacity(result.points.len() + 8);
    let hits_entity = result.hit_kind == HitKind::Entity;

    if show_arc && result.points.len() >= 3 {
        let arc_color = if hits_entity {
            COLOR_ARC_HIT
        } else {
            COLOR_ARC_NORMAL
        };
        // Skip segment 0->1 so the line doesn't clip straight through the camera lens.
        for seg in result.points[1..].windows(2) {
            lines.push(WorldLine::new(
                seg[0],
                seg[1],
                arc_color,
                2.0,
                WorldDepth::Tested,
            ));
        }
    }

    if show_marker && result.hit_kind != HitKind::None {
        let color = if hits_entity {
            if result.is_headshot {
                COLOR_RETICLE_HEADSHOT
            } else {
                COLOR_RETICLE_HIT
            }
        } else {
            COLOR_YELLOW
        };
        push_billboard_reticle(&mut lines, result.impact_pos, camera, result.distance, color);
    }

    if !lines.is_empty() {
        let _ = draw.lines(&lines);
    }
}

/// Draws the scope-style yellow rangefinder (`093 M`), flight time, and hit target near the crosshair.
pub fn draw_hud(draw: &mut dyn DrawContext, snapshot: &HudSnapshot, hit_prefix: &str) {
    let [w, h] = draw.size();
    let cx = w * 0.5;
    let cy = h * 0.5;
    let x = cx + 18.0;
    let y = cy - 16.0;

    let dist_int = snapshot.distance.round() as i64;
    let range_text = format!("{dist_int:03} M");
    let time_text = format!("{:.2}s", snapshot.flight_seconds);

    draw.text(&range_text, [x, y], COLOR_YELLOW, true);
    draw.text(&time_text, [x, y + 10.0], COLOR_SUBTEXT, true);

    if let Some(name) = &snapshot.hit_entity_name {
        let label = format!("{hit_prefix}{name}");
        let color = if snapshot.is_headshot {
            COLOR_RETICLE_HEADSHOT
        } else {
            COLOR_YELLOW
        };
        draw.text(&label, [x, y + 20.0], color, true);
    }
}

fn push_billboard_reticle(
    out: &mut Vec<WorldLine>,
    center: [f64; 3],
    camera: [f64; 3],
    distance: f64,
    color: u32,
) {
    let half = (0.08 + distance * 0.0085).clamp(0.08, 0.95);
    let inner = half * 0.32;

    let fwd = normalize([
        camera[0] - center[0],
        camera[1] - center[1],
        camera[2] - center[2],
    ]);
    let world_up = if fwd[1].abs() > 0.98 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let right = normalize(cross(world_up, fwd));
    let up = cross(fwd, right);

    let pt = |rx: f64, ry: f64| -> [f64; 3] {
        [
            center[0] + right[0] * rx + up[0] * ry,
            center[1] + right[1] * rx + up[1] * ry,
            center[2] + right[2] * rx + up[2] * ry,
        ]
    };

    let bl = pt(-half, -half);
    let br = pt(half, -half);
    let tr = pt(half, half);
    let tl = pt(-half, half);

    // Outer yellow/red square box
    out.push(WorldLine::new(bl, br, color, 2.5, WorldDepth::Tested));
    out.push(WorldLine::new(br, tr, color, 2.5, WorldDepth::Tested));
    out.push(WorldLine::new(tr, tl, color, 2.5, WorldDepth::Tested));
    out.push(WorldLine::new(tl, bl, color, 2.5, WorldDepth::Tested));

    // Inner crosshair center mark
    out.push(WorldLine::new(
        pt(-inner, 0.0),
        pt(inner, 0.0),
        color,
        2.0,
        WorldDepth::Tested,
    ));
    out.push(WorldLine::new(
        pt(0.0, -inner),
        pt(0.0, inner),
        color,
        2.0,
        WorldDepth::Tested,
    ));
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize(v: [f64; 3]) -> [f64; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 1e-9 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0, 0.0, 1.0]
    }
}
