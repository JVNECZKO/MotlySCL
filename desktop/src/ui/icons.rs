use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::OnceLock;

use egui::{pos2, vec2, Align2, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke};

use crate::ui::theme::{bold, with_alpha, ACCENT, ACCENT_HOVER};

/// SoundCloud-inspired glowing rounded emblem with crisp audio waveform bars.
pub fn brand_emblem(painter: &Painter, rect: Rect) {
    let radius = CornerRadius::same((rect.width() * 0.28).round() as u8);
    // Warm vertical mesh gradient inside the emblem
    painter.rect_filled(rect, radius, ACCENT);
    let top_glow = Rect::from_min_size(rect.min, vec2(rect.width(), rect.height() * 0.52));
    painter.rect_filled(top_glow, radius, with_alpha(ACCENT_HOVER, 0.55));
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, Color32::from_white_alpha(48)),
        egui::StrokeKind::Inside,
    );

    // 5 crisp rounded waveform bars centered inside
    let heights = [0.28f32, 0.50, 0.72, 0.56, 0.34];
    let bar_w = (rect.width() * 0.088).max(2.0);
    let gap = bar_w * 0.85;
    let total_w = bar_w * heights.len() as f32 + gap * (heights.len() - 1) as f32;
    let x0 = rect.center().x - total_w * 0.5;
    let cy = rect.center().y;
    for (i, frac) in heights.iter().enumerate() {
        let h = rect.height() * 0.62 * frac;
        let x = x0 + i as f32 * (bar_w + gap);
        let bar = Rect::from_min_size(pos2(x, cy - h * 0.5), vec2(bar_w, h));
        painter.rect_filled(bar, bar_w * 0.5, Color32::WHITE);
    }
}

/// Centroid-balanced play triangle (looks dead-center inside circular FABs).
pub fn play_triangle(painter: &Painter, center: Pos2, r: f32, color: Color32) {
    let pts = vec![
        center + vec2(-r * 0.58 + r * 0.08, -r * 0.95),
        center + vec2(r * 0.98 + r * 0.08, 0.0),
        center + vec2(-r * 0.58 + r * 0.08, r * 0.95),
    ];
    painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
}

/// Crisp twin rounded pause bars.
pub fn pause_bars(painter: &Painter, center: Pos2, r: f32, color: Color32) {
    let w = (r * 0.42).max(2.2);
    let h = r * 1.65;
    let offset = r * 0.46;
    for dx in [-offset, offset] {
        let bar = Rect::from_center_size(center + vec2(dx, 0.0), vec2(w, h));
        painter.rect_filled(bar, w * 0.4, color);
    }
}

/// Skip Previous icon (vertical stop bar on left + left-pointing triangle).
pub fn skip_prev(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let r = size * 0.45;
    let bar = Rect::from_center_size(
        center + vec2(-r * 0.85, 0.0),
        vec2((size * 0.12).max(1.8), r * 1.65),
    );
    painter.rect_filled(bar, 1.0, color);

    let pts = vec![
        center + vec2(r * 0.92, -r * 0.85),
        center + vec2(-r * 0.52, 0.0),
        center + vec2(r * 0.92, r * 0.85),
    ];
    painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
}

/// Skip Next icon (right-pointing triangle + vertical stop bar on right).
pub fn skip_next(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let r = size * 0.45;
    let pts = vec![
        center + vec2(-r * 0.92, -r * 0.85),
        center + vec2(r * 0.52, 0.0),
        center + vec2(-r * 0.92, r * 0.85),
    ];
    painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));

    let bar = Rect::from_center_size(
        center + vec2(r * 0.85, 0.0),
        vec2((size * 0.12).max(1.8), r * 1.65),
    );
    painter.rect_filled(bar, 1.0, color);
}

/// Magnifying glass search icon.
pub fn search(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new((size * 0.11).clamp(1.4, 2.2), color);
    let r = size * 0.30;
    let lens = center + vec2(-size * 0.08, -size * 0.08);
    painter.circle_stroke(lens, r, stroke);
    let diag = r * 0.72;
    painter.line_segment(
        [
            lens + vec2(diag, diag),
            lens + vec2(diag + size * 0.24, diag + size * 0.24),
        ],
        stroke,
    );
}

fn heart_unit_points() -> &'static [[f32; 2]] {
    static PTS: OnceLock<Vec<[f32; 2]>> = OnceLock::new();
    PTS.get_or_init(|| {
        (0..40)
            .map(|i| {
                let t = i as f32 / 40.0 * TAU;
                let x = 16.0 * t.sin().powi(3);
                let y = -(13.0 * t.cos()
                    - 5.0 * (2.0 * t).cos()
                    - 2.0 * (3.0 * t).cos()
                    - (4.0 * t).cos());
                [x / 32.0, (y - 2.0) / 32.0]
            })
            .collect()
    })
}

/// Smooth parametric heart icon (outline or filled).
pub fn heart(painter: &Painter, center: Pos2, size: f32, filled: bool, color: Color32) {
    let pts: Vec<Pos2> = heart_unit_points()
        .iter()
        .map(|&[x, y]| center + vec2(x * size, y * size))
        .collect();

    if filled {
        // Fan triangulation from the heart's interior centroid (stays cleanly inside the concave top cleft).
        let hub = center + vec2(0.0, size * 0.06);
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(hub, color);
        for &p in &pts {
            mesh.colored_vertex(p, color);
        }
        let n = pts.len() as u32;
        for i in 0..n {
            mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
        }
        painter.add(Shape::mesh(mesh));
    } else {
        painter.add(Shape::closed_line(
            pts,
            Stroke::new((size * 0.105).clamp(1.3, 2.0), color),
        ));
    }
}

/// Playlists / Library stacked records icon.
pub fn library(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new((size * 0.10).clamp(1.3, 1.9), color);
    let s = size * 0.38;
    // Main front rounded square
    let front = Rect::from_center_size(center + vec2(0.0, size * 0.08), vec2(s * 1.9, s * 1.55));
    painter.rect_stroke(front, 3.0, stroke, egui::StrokeKind::Middle);
    // Two stepped top edges giving a layered albums look
    let y1 = front.top() - size * 0.14;
    painter.line_segment(
        [
            pos2(front.left() + size * 0.10, y1),
            pos2(front.right() - size * 0.10, y1),
        ],
        stroke,
    );
    let y2 = y1 - size * 0.13;
    painter.line_segment(
        [
            pos2(front.left() + size * 0.20, y2),
            pos2(front.right() - size * 0.20, y2),
        ],
        stroke,
    );
}

/// Queue icon (three clean horizontal tracks + small play arrow at bottom-right).
pub fn queue(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new((size * 0.105).clamp(1.4, 2.0), color);
    let half = size * 0.40;
    let dy = size * 0.26;
    painter.line_segment(
        [
            center + vec2(-half, -dy),
            center + vec2(half, -dy),
        ],
        stroke,
    );
    painter.line_segment(
        [
            center + vec2(-half, 0.0),
            center + vec2(half, 0.0),
        ],
        stroke,
    );
    painter.line_segment(
        [
            center + vec2(-half, dy),
            center + vec2(half * 0.15, dy),
        ],
        stroke,
    );
    play_triangle(painter, center + vec2(half * 0.68, dy), size * 0.17, color);
}

/// Shuffle icon (two sleek crossing paths with arrowheads).
pub fn shuffle(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new((size * 0.105).clamp(1.3, 1.9), color);
    let w = size * 0.40;
    let h = size * 0.28;
    // Bottom-left -> top-right
    painter.line(
        vec![
            center + vec2(-w, h),
            center + vec2(-w * 0.25, h),
            center + vec2(w * 0.25, -h),
            center + vec2(w, -h),
        ],
        stroke,
    );
    // Top-left -> bottom-right
    painter.line(
        vec![
            center + vec2(-w, -h),
            center + vec2(-w * 0.25, -h),
            center + vec2(w * 0.25, h),
            center + vec2(w, h),
        ],
        stroke,
    );
    let tip = size * 0.16;
    for sy in [-h, h] {
        let p = center + vec2(w, sy);
        painter.line(
            vec![p + vec2(-tip, -tip * 0.8), p, p + vec2(-tip, tip * 0.8)],
            stroke,
        );
    }
}

/// Repeat icon (rounded loop with arrows + optional `"1"` center badge for Repeat One).
pub fn repeat(painter: &Painter, center: Pos2, size: f32, repeat_one: bool, color: Color32) {
    let stroke = Stroke::new((size * 0.105).clamp(1.3, 1.9), color);
    let w = size * 0.40;
    let h = size * 0.26;
    // Top path going right
    painter.line(
        vec![
            center + vec2(-w, 0.0),
            center + vec2(-w, -h),
            center + vec2(w, -h),
        ],
        stroke,
    );
    // Bottom path going left
    painter.line(
        vec![
            center + vec2(w, 0.0),
            center + vec2(w, h),
            center + vec2(-w, h),
        ],
        stroke,
    );
    let tip = size * 0.15;
    let tr = center + vec2(w, -h);
    painter.line(
        vec![tr + vec2(-tip, -tip * 0.8), tr, tr + vec2(-tip, tip * 0.8)],
        stroke,
    );
    let bl = center + vec2(-w, h);
    painter.line(
        vec![bl + vec2(tip, -tip * 0.8), bl, bl + vec2(tip, tip * 0.8)],
        stroke,
    );

    if repeat_one {
        painter.text(
            center + vec2(0.0, 0.5),
            Align2::CENTER_CENTER,
            "1",
            bold(size * 0.44),
            color,
        );
    }
}

/// Speaker + dynamic sound wave arcs (or crisp X when muted).
pub fn volume(painter: &Painter, center: Pos2, size: f32, level: f32, color: Color32) {
    let s = size * 0.42;
    let body = vec![
        center + vec2(-s * 0.95, -s * 0.36),
        center + vec2(-s * 0.42, -s * 0.36),
        center + vec2(s * 0.12, -s * 0.82),
        center + vec2(s * 0.12, s * 0.82),
        center + vec2(-s * 0.42, s * 0.36),
        center + vec2(-s * 0.95, s * 0.36),
    ];
    painter.add(Shape::convex_polygon(body, color, Stroke::NONE));

    let stroke = Stroke::new((size * 0.10).clamp(1.3, 1.8), color);
    if level <= 0.001 {
        let xc = center + vec2(s * 0.65, 0.0);
        let d = s * 0.32;
        painter.line_segment([xc + vec2(-d, -d), xc + vec2(d, d)], stroke);
        painter.line_segment([xc + vec2(-d, d), xc + vec2(d, -d)], stroke);
        return;
    }

    let origin = center + vec2(s * 0.15, 0.0);
    let draw_arc = |radius: f32| {
        let pts: Vec<Pos2> = (0..=8)
            .map(|i| {
                let a = -0.72 + 1.44 * (i as f32 / 8.0);
                origin + vec2(a.cos() * radius, a.sin() * radius)
            })
            .collect();
        painter.line(pts, stroke);
    };
    draw_arc(s * 0.46);
    if level > 0.45 {
        draw_arc(s * 0.82);
    }
}

pub fn plus(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new((size * 0.12).clamp(1.4, 2.0), color);
    let r = size * 0.36;
    painter.line_segment([center + vec2(-r, 0.0), center + vec2(r, 0.0)], stroke);
    painter.line_segment([center + vec2(0.0, -r), center + vec2(0.0, r)], stroke);
}

pub fn close_x(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new((size * 0.12).clamp(1.4, 2.0), color);
    let r = size * 0.32;
    painter.line_segment([center + vec2(-r, -r), center + vec2(r, r)], stroke);
    painter.line_segment([center + vec2(-r, r), center + vec2(r, -r)], stroke);
}

pub fn refresh(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new((size * 0.11).clamp(1.4, 2.0), color);
    let r = size * 0.35;
    let pts: Vec<Pos2> = (0..=16)
        .map(|i| {
            let a = -FRAC_PI_2 + (i as f32 / 16.0) * (TAU * 0.78);
            center + vec2(a.cos() * r, a.sin() * r)
        })
        .collect();
    painter.line(pts, stroke);
    let head = center + vec2(0.0, -r);
    let t = size * 0.16;
    painter.line(
        vec![head + vec2(-t, -t * 0.5), head, head + vec2(-t * 0.6, t)],
        stroke,
    );
}

pub fn back_arrow(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new((size * 0.115).clamp(1.5, 2.1), color);
    let r = size * 0.36;
    painter.line_segment([center + vec2(r, 0.0), center + vec2(-r, 0.0)], stroke);
    painter.line(
        vec![
            center + vec2(-r * 0.15, -r * 0.75),
            center + vec2(-r, 0.0),
            center + vec2(-r * 0.15, r * 0.75),
        ],
        stroke,
    );
}

pub fn user(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new((size * 0.105).clamp(1.3, 1.9), color);
    painter.circle_stroke(center + vec2(0.0, -size * 0.16), size * 0.19, stroke);
    let pts: Vec<Pos2> = (0..=10)
        .map(|i| {
            let a = PI + (i as f32 / 10.0) * PI;
            center + vec2(a.cos() * size * 0.34, size * 0.38 + a.sin() * size * 0.22)
        })
        .collect();
    painter.line(pts, stroke);
}

pub fn music_note(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = size * 0.42;
    let stroke = Stroke::new((size * 0.10).clamp(1.4, 2.2), color);
    let left_head = center + vec2(-s * 0.48, s * 0.52);
    let right_head = center + vec2(s * 0.44, s * 0.36);
    painter.circle_filled(left_head, s * 0.25, color);
    painter.circle_filled(right_head, s * 0.25, color);
    let lt = center + vec2(-s * 0.26, -s * 0.56);
    let rt = center + vec2(s * 0.66, -s * 0.72);
    painter.line_segment([left_head + vec2(s * 0.22, 0.0), lt], stroke);
    painter.line_segment([right_head + vec2(s * 0.22, 0.0), rt], stroke);
    painter.line_segment([lt, rt], Stroke::new((size * 0.14).clamp(2.0, 3.2), color));
}

pub fn expand(painter: &Painter, center: Pos2, size: f32, expanded: bool, color: Color32) {
    let stroke = Stroke::new((size * 0.11).clamp(1.4, 2.0), color);
    let w = size * 0.32;
    let h = size * 0.18;
    let pts = if expanded {
        vec![
            center + vec2(-w, -h * 0.6),
            center + vec2(0.0, h),
            center + vec2(w, -h * 0.6),
        ]
    } else {
        vec![
            center + vec2(-w, h * 0.6),
            center + vec2(0.0, -h),
            center + vec2(w, h * 0.6),
        ]
    };
    painter.line(pts, stroke);
}

/// Smoothly animated 3-bar bouncing equalizer for the active track (inspired by ytm-rs).
pub fn equalizer_bars(painter: &Painter, rect: Rect, time: f64, playing: bool, color: Color32) {
    let bar_w = (rect.width() * 0.22).max(2.4);
    let gap = bar_w * 0.75;
    let total = bar_w * 3.0 + gap * 2.0;
    let left = rect.center().x - total * 0.5;
    let t = time as f32;
    const WAVES: [(f32, f32, f32, f32); 3] = [
        (4.3, 2.5, 0.0, 0.34),
        (3.5, 5.1, 1.8, 0.62),
        (4.8, 3.0, 3.6, 0.44),
    ];
    for (i, (a, b, off, rest)) in WAVES.into_iter().enumerate() {
        let amp = if playing {
            let wave = 0.5 + 0.3 * (t * a + off).sin() + 0.2 * (t * b + off * 1.7).sin();
            0.28 + 0.72 * wave.clamp(0.0, 1.0)
        } else {
            rest
        };
        let h = (rect.height() * amp).max(bar_w);
        let x = left + i as f32 * (bar_w + gap);
        let bar = Rect::from_min_max(pos2(x, rect.bottom() - h), pos2(x + bar_w, rect.bottom()));
        painter.rect_filled(bar, bar_w * 0.5, color);
    }
}

/// Smooth spinning buffering arc inside the Play FAB.
pub fn loading_arc(painter: &Painter, center: Pos2, radius: f32, time: f64, color: Color32) {
    let start = (time as f32 * 4.8) % TAU;
    let sweep = PI * 1.35;
    let pts: Vec<Pos2> = (0..=18)
        .map(|i| {
            let a = start + sweep * (i as f32 / 18.0);
            center + vec2(a.cos() * radius, a.sin() * radius)
        })
        .collect();
    painter.line(pts, Stroke::new(2.2_f32, color));
}
