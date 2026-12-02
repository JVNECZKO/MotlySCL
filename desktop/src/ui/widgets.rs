use std::f32::consts::TAU;
use std::sync::Arc;

use egui::epaint::Shadow;
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Galley, Mesh, Painter, Pos2, Rect, Response,
    Sense, Shape, Stroke, Ui,
};

use crate::artwork::ArtworkCache;
use crate::models::Playlist;
use crate::ui::icons;
use crate::ui::theme::{
    anim_bool, glass, lerp_color, regular, semibold, shade, with_alpha, ACCENT, ACCENT_HOVER,
    BG_BASE, RADIUS_CARD, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};

/// Draws a soft drop shadow under elevated glass panels, cards, or covers.
pub fn soft_shadow(painter: &Painter, rect: Rect, radius: f32, blur: f32, alpha: f32) {
    let s = Shadow {
        offset: [0, (blur * 0.30).round().clamp(0.0, 16.0) as i8],
        blur: blur.round().clamp(0.0, 64.0) as u8,
        spread: 0,
        color: shade(alpha),
    };
    painter.add(s.as_shape(rect, CornerRadius::same(radius.round() as u8)));
}

/// Vertical linear gradient (top -> bottom) via a 4-vertex GPU mesh.
pub fn vgradient(painter: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    painter.add(Shape::mesh(mesh));
}

/// Radial elliptical light orb rendered as 4 concentric translucent rings (~160 vertices total).
pub fn radial_glow(
    painter: &Painter,
    center: Pos2,
    rx: f32,
    ry: f32,
    color: Color32,
    alpha: f32,
) {
    const STEPS: usize = 36;
    const RINGS: [(f32, f32); 4] = [(0.0, 1.0), (0.38, 0.56), (0.72, 0.18), (1.0, 0.0)];

    let mut mesh = Mesh::default();
    for &(t, a) in &RINGS {
        let ring_col = with_alpha(color, alpha * a);
        for i in 0..STEPS {
            let (sin, cos) = (i as f32 / STEPS as f32 * TAU).sin_cos();
            mesh.colored_vertex(center + vec2(cos * rx, sin * ry) * t, ring_col);
        }
    }
    let at = |ring: usize, i: usize| (ring * STEPS + i % STEPS) as u32;
    for ring in 0..RINGS.len() - 1 {
        for i in 0..STEPS {
            mesh.add_triangle(at(ring, i), at(ring, i + 1), at(ring + 1, i));
            mesh.add_triangle(at(ring, i + 1), at(ring + 1, i + 1), at(ring + 1, i));
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// Atmospheric Liquid Glass ambient backdrop behind the whole app window,
/// softly tinted by the currently playing track's cover-art dominant color.
pub fn ambient_backdrop(painter: &Painter, screen: Rect, ambient: Color32) {
    painter.rect_filled(screen, 0.0, BG_BASE);

    // Primary top-left ambient orb (tracks current artwork accent smoothly)
    radial_glow(
        painter,
        pos2(
            screen.left() + screen.width() * 0.24,
            screen.top() + screen.height() * 0.16,
        ),
        screen.width() * 0.58,
        screen.height() * 0.55,
        ambient,
        0.22,
    );

    // Subtle warm SoundCloud-orange counterbalance glow in bottom-right
    let secondary = lerp_color(ambient, ACCENT, 0.45);
    radial_glow(
        painter,
        pos2(
            screen.left() + screen.width() * 0.84,
            screen.top() + screen.height() * 0.82,
        ),
        screen.width() * 0.44,
        screen.height() * 0.45,
        secondary,
        0.11,
    );

    // Subtle vertical readability scrim so white text stays razor-sharp everywhere
    vgradient(painter, screen, shade(0.06), shade(0.42));
}

/// Builds a strictly single-line text galley with ellipsis (`…`) truncation so titles never
/// spill over artist captions or buttons.
pub fn elided_galley(
    ui: &Ui,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(text.to_string(), TextFormat::simple(font, color));
    job.wrap = TextWrapping {
        max_width: max_width.max(12.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    ui.fonts_mut(|f| f.layout_job(job))
}

/// Paints single-line elided text at `pos` and attaches a hover tooltip only if truncated.
pub fn paint_elided_text(
    ui: &Ui,
    pos: Pos2,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> Rect {
    let g = elided_galley(ui, text, font, color, max_width);
    let rect = Rect::from_min_size(pos, g.size());
    ui.painter().galley(pos, g.clone(), color);
    if g.elided {
        let id = ui.id().with(("elide", text, pos.x as i32, pos.y as i32));
        ui.interact(rect, id, Sense::hover()).on_hover_text(text);
    }
    rect
}

/// Draws right-aligned running timestamps (`1:24`, `3:45`) with even-width digit cells
/// so playback clocks never jitter sideways as digits change (inspired by ytm-rs).
pub fn tabular_time(
    ui: &Ui,
    pos: Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    color: Color32,
) {
    let advance = |ch: char| {
        ui.painter()
            .layout_no_wrap(ch.to_string(), font.clone(), color)
            .size()
            .x
    };
    let cell = (0..10u8)
        .map(|d| advance((b'0' + d) as char))
        .fold(0.0f32, f32::max);
    let colon_w = advance(':');

    let total_w: f32 = text
        .chars()
        .map(|c| if c.is_ascii_digit() { cell } else { colon_w })
        .sum();

    let start_x = match align.x() {
        egui::Align::Min => pos.x,
        egui::Align::Center => pos.x - total_w * 0.5,
        egui::Align::Max => pos.x - total_w,
    };

    let mut x = start_x;
    let mut buf = [0u8; 4];
    for ch in text.chars() {
        let w = if ch.is_ascii_digit() { cell } else { colon_w };
        ui.painter().text(
            pos2(x + w * 0.5, pos.y),
            Align2::CENTER_CENTER,
            ch.encode_utf8(&mut buf),
            font.clone(),
            color,
        );
        x += w;
    }
}

/// Paints rounded artwork thumbnail with optional UV zoom (smooth hover scale inside corners)
/// and a crisp vector note placeholder when loading or missing.
pub fn paint_cover_thumb(
    ctx: &egui::Context,
    ui: &Ui,
    artwork: &mut ArtworkCache,
    rect: Rect,
    radius: f32,
    url: Option<&str>,
    zoom: f32,
) {
    let cr = CornerRadius::same(radius.round() as u8);
    if let Some(u) = url {
        if let Some(tex) = artwork.get_or_request(ctx, u) {
            let mut img = egui::Image::new(tex).corner_radius(cr);
            if zoom > 1.001 {
                let half = 0.5 / zoom;
                img = img.uv(Rect::from_center_size(
                    pos2(0.5, 0.5),
                    vec2(half * 2.0, half * 2.0),
                ));
            }
            img.paint_at(ui, rect);
            ui.painter().rect_stroke(
                rect,
                cr,
                Stroke::new(1.0_f32, glass(0.08)),
                egui::StrokeKind::Inside,
            );
            return;
        }
    }

    ui.painter().rect_filled(rect, cr, glass(0.06));
    ui.painter().rect_stroke(
        rect,
        cr,
        Stroke::new(1.0_f32, glass(0.09)),
        egui::StrokeKind::Inside,
    );
    icons::music_note(
        ui.painter(),
        rect.center(),
        (rect.width() * 0.38).clamp(14.0, 44.0),
        TEXT_MUTED,
    );
}

/// Paints a high-res (`320×320`) hero cover for the Now Playing focus view.
pub fn paint_hero_cover(
    ctx: &egui::Context,
    ui: &Ui,
    artwork: &mut ArtworkCache,
    rect: Rect,
    radius: f32,
    url: Option<&str>,
) {
    let cr = CornerRadius::same(radius.round() as u8);
    if let Some(u) = url {
        if let Some(tex) = artwork.get_or_request_hero(ctx, u) {
            egui::Image::new(tex).corner_radius(cr).paint_at(ui, rect);
            ui.painter().rect_stroke(
                rect,
                cr,
                Stroke::new(1.0_f32, glass(0.14)),
                egui::StrokeKind::Inside,
            );
            return;
        }
    }
    paint_cover_thumb(ctx, ui, artwork, rect, radius, url, 1.0);
}

/// Modern Liquid Glass pill button (primary accent filled or frosted ghost).
pub fn pill_button(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    label: &str,
    primary: bool,
    height: f32,
) -> Response {
    let font = semibold(13.0);
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), TEXT_PRIMARY)
        .size()
        .x;
    let w = (text_w + 30.0).max(68.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, height), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let h = anim_bool(ui.ctx(), ui.id().with(id_salt), resp.hovered(), 0.14);
    let r = height * 0.5;

    if primary {
        if h > 0.01 {
            soft_shadow(ui.painter(), rect, r, 14.0, 0.25 * h);
        }
        let fill = lerp_color(ACCENT, ACCENT_HOVER, h);
        ui.painter().rect_filled(rect, r, fill);
        ui.painter().rect_stroke(
            rect,
            r,
            Stroke::new(1.0_f32, glass(0.18 + 0.12 * h)),
            egui::StrokeKind::Inside,
        );
        ui.painter()
            .text(rect.center(), Align2::CENTER_CENTER, label, font, Color32::WHITE);
    } else {
        ui.painter().rect_filled(rect, r, glass(0.07 + 0.06 * h));
        ui.painter().rect_stroke(
            rect,
            r,
            Stroke::new(1.0_f32, glass(0.11 + 0.10 * h)),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            font,
            lerp_color(TEXT_PRIMARY, Color32::WHITE, h),
        );
    }

    resp
}

/// Outcome from clicking a playlist card in the grid.
pub enum PlaylistCardEvent {
    None,
    Open,
    Play,
}

/// Square `ytm-rs` + Liquid Glass playlist card with hover lift, soft shadow,
/// cover zoom, and rising glowing SoundCloud-orange Play FAB.
pub fn playlist_card(
    ctx: &egui::Context,
    ui: &mut Ui,
    artwork: &mut ArtworkCache,
    pl: &Playlist,
    width: f32,
) -> PlaylistCardEvent {
    let height = width + 58.0;
    let (card_rect, card_resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    if !ui.is_rect_visible(card_rect) {
        return PlaylistCardEvent::None;
    }

    let hovered = card_resp.hovered() || ui.rect_contains_pointer(card_rect);
    let h = anim_bool(ctx, ui.id().with(("pl_card", pl.id)), hovered, 0.18);

    // Subtle glass card plate on hover
    if h > 0.01 {
        let plate = card_rect.expand(6.0);
        ui.painter()
            .rect_filled(plate, RADIUS_CARD, glass(0.055 * h));
        ui.painter().rect_stroke(
            plate,
            RADIUS_CARD,
            Stroke::new(1.0_f32, glass(0.10 * h)),
            egui::StrokeKind::Inside,
        );
    }

    // Cover lifts slightly on hover with deeper shadow + smooth UV zoom
    let img_rect = Rect::from_min_size(
        card_rect.min - vec2(0.0, 3.0 * h),
        vec2(width, width),
    );
    soft_shadow(ui.painter(), img_rect, 12.0, 14.0 + 8.0 * h, 0.28 + 0.18 * h);
    paint_cover_thumb(
        ctx,
        ui,
        artwork,
        img_rect,
        12.0,
        pl.artwork_url.as_deref(),
        1.0 + 0.05 * h,
    );

    if h > 0.01 {
        ui.painter()
            .rect_filled(img_rect, CornerRadius::same(12), shade(0.24 * h));
    }

    // Rising glowing orange Play FAB in bottom-right corner on hover
    let mut play_clicked = false;
    if h > 0.05 {
        let fab_center = img_rect.right_bottom() + vec2(-28.0, -28.0 + 8.0 * (1.0 - h));
        let fab_rect = Rect::from_center_size(fab_center, vec2(40.0, 40.0));
        let fab_resp = ui
            .interact(fab_rect, ui.id().with(("pl_play", pl.id)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let fh = anim_bool(ctx, fab_resp.id.with("fh"), fab_resp.hovered(), 0.12);
        let r = 19.0 + 1.5 * fh;
        soft_shadow(ui.painter(), fab_rect, r, 14.0, 0.42 * h);
        ui.painter().circle_filled(
            fab_center,
            r,
            with_alpha(lerp_color(ACCENT, ACCENT_HOVER, fh), h),
        );
        icons::play_triangle(ui.painter(), fab_center, 7.0, with_alpha(Color32::WHITE, h));
        if fab_resp.clicked() {
            play_clicked = true;
        }
    }

    let title_y = card_rect.top() + width + 10.0;
    paint_elided_text(
        ui,
        pos2(card_rect.left() + 2.0, title_y),
        &pl.title,
        semibold(13.5),
        TEXT_PRIMARY,
        width - 4.0,
    );
    let sub = format!("{} · {} tracks", pl.creator, pl.track_count);
    paint_elided_text(
        ui,
        pos2(card_rect.left() + 2.0, title_y + 20.0),
        &sub,
        regular(12.0),
        TEXT_SECONDARY,
        width - 4.0,
    );

    if play_clicked {
        PlaylistCardEvent::Play
    } else if card_resp.clicked() {
        PlaylistCardEvent::Open
    } else {
        PlaylistCardEvent::None
    }
}
