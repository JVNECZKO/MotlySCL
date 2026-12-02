//! Reusable `ytm-rs`-style UI building blocks: gradients, ambient fallback,
//! soft shadows, rounded artwork, equalizer bars, toggles, pills, and track rows.

use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Mesh, Painter, Pos2, Rect,
    Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
};

use crate::artwork::ArtworkCache;
use crate::models::{Playlist, StreamQuality, Track};
use crate::ui::icons::{
    paint_heart, paint_lucide, paint_music_placeholder, paint_play, LUCIDE_PLUS, LUCIDE_X,
};
use crate::ui::theme::{
    anim_bool, bold, format_duration_ms, glass, lerp_color, regular, semibold, shade, with_alpha,
    BG_BASE, GREEN_GO, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};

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

pub fn soft_shadow(painter: &Painter, rect: Rect, radius: f32, blur: f32, alpha: f32) {
    if alpha <= 0.005 {
        return;
    }
    let shadow = egui::epaint::Shadow {
        offset: [0, (blur * 0.25).round() as i8],
        blur: blur.clamp(2.0, 64.0) as u8,
        spread: 0,
        color: shade(alpha),
    };
    painter.add(shadow.as_shape(rect, CornerRadius::same(radius.round() as u8)));
}

fn radial_glow(painter: &Painter, center: Pos2, rx: f32, ry: f32, color: Color32) {
    const STEPS: usize = 36;
    const RINGS: [(f32, f32); 4] = [(0.0, 1.0), (0.36, 0.56), (0.72, 0.16), (1.0, 0.0)];
    let mut mesh = Mesh::default();
    for &(t, a) in &RINGS {
        for i in 0..STEPS {
            let (s, c) = (i as f32 / STEPS as f32 * std::f32::consts::TAU).sin_cos();
            mesh.colored_vertex(center + vec2(c * rx, s * ry) * t, color.gamma_multiply(a));
        }
    }
    let at = |ring: usize, i: usize| (ring * STEPS + i % STEPS) as u32;
    for ring in 0..RINGS.len() - 1 {
        for i in 0..STEPS {
            mesh.add_triangle(at(ring, i), at(ring, i + 1), at(ring + 1, i));
            mesh.add_triangle(at(ring, i + 1), at(ring + 1, i + 1), at(ring + 1, i));
        }
    }
    painter.add(mesh);
}

pub fn ambient_backdrop(painter: &Painter, screen: Rect, accent: Color32, brightness: f32) {
    let b = brightness.clamp(0.4, 1.6);
    painter.rect_filled(screen, 0.0, BG_BASE);
    radial_glow(
        painter,
        pos2(
            screen.left() + screen.width() * 0.20,
            screen.top() + screen.height() * 0.16,
        ),
        screen.width() * 0.52,
        screen.height() * 0.56,
        with_alpha(accent, (0.22 * b).min(0.45)),
    );
    let secondary = lerp_color(accent, Color32::from_rgb(76, 86, 200), 0.58);
    radial_glow(
        painter,
        pos2(
            screen.left() + screen.width() * 0.84,
            screen.top() + screen.height() * 0.78,
        ),
        screen.width() * 0.44,
        screen.height() * 0.48,
        with_alpha(secondary, (0.14 * b).min(0.32)),
    );
    vgradient(painter, screen, shade(0.08), shade(0.50));
}

pub fn paint_artwork(
    ui: &Ui,
    artwork: &mut ArtworkCache,
    url: Option<&str>,
    rect: Rect,
    radius: f32,
) {
    let cr = CornerRadius::same(radius.round() as u8);
    if let Some(u) = url {
        if let Some(tex) = artwork.get_or_request(ui.ctx(), u) {
            ui.painter().add(
                egui::epaint::RectShape::filled(rect, cr, Color32::WHITE).with_texture(
                    tex.id(),
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                ),
            );
            ui.painter()
                .rect_stroke(rect, cr, Stroke::new(0.8_f32, glass(0.10)), StrokeKind::Inside);
            return;
        }
    }
    paint_music_placeholder(ui.ctx(), ui.painter(), rect, cr);
}

pub fn paint_artwork_hero(
    ui: &Ui,
    artwork: &mut ArtworkCache,
    url: Option<&str>,
    rect: Rect,
    radius: f32,
) {
    let cr = CornerRadius::same(radius.round() as u8);
    if let Some(u) = url {
        if let Some(tex) = artwork.get_or_request_hero(ui.ctx(), u) {
            ui.painter().add(
                egui::epaint::RectShape::filled(rect, cr, Color32::WHITE).with_texture(
                    tex.id(),
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                ),
            );
            ui.painter()
                .rect_stroke(rect, cr, Stroke::new(1.0_f32, glass(0.14)), StrokeKind::Inside);
            return;
        }
    }
    paint_music_placeholder(ui.ctx(), ui.painter(), rect, cr);
}

pub fn paint_equalizer_bars(painter: &Painter, rect: Rect, time: f64, color: Color32) {
    let bar_w = (rect.width() * 0.22).max(2.4);
    let gap = (rect.width() - bar_w * 3.0) / 2.0;
    let freqs = [5.2f64, 7.1, 6.0];
    let phases = [0.0f64, 2.1, 4.3];
    let cr = CornerRadius::same(2);
    for i in 0..3 {
        let wave = ((time * freqs[i] + phases[i]).sin() * 0.5 + 0.5) as f32;
        let h = rect.height() * (0.28 + 0.70 * wave);
        let x = rect.left() + i as f32 * (bar_w + gap);
        let bar = Rect::from_min_max(pos2(x, rect.bottom() - h), pos2(x + bar_w, rect.bottom()));
        painter.rect_filled(bar, cr, color);
    }
}

pub fn paint_spinner(painter: &Painter, center: Pos2, radius: f32, time: f64, color: Color32) {
    let start = (time * 5.2) as f32;
    let sweep = std::f32::consts::PI * 1.35;
    let steps = 20;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let a = start + sweep * (i as f32 / steps as f32);
        pts.push(center + vec2(a.cos() * radius, a.sin() * radius));
    }
    painter.add(Shape::line(pts, Stroke::new(2.2_f32, color)));
}

pub fn text_elided(
    ui: &Ui,
    pos: Pos2,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> Rect {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_string(),
        egui::text::TextFormat::simple(font, color),
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_width.max(12.0));
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let rect = Rect::from_min_size(pos, galley.size());
    ui.painter().galley(pos, galley, color);
    rect
}

pub fn pill_button(ui: &mut Ui, label: &str, primary: bool, accent: Color32) -> Response {
    let font = semibold(13.0);
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        font,
        if primary { Color32::WHITE } else { TEXT_PRIMARY },
    );
    let size = galley.size() + vec2(28.0, 14.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let h = anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.14);
    let r = rect.height() * 0.5;
    let fill = if primary {
        lerp_color(accent, Color32::WHITE, 0.12 * h)
    } else {
        glass(0.08 + 0.08 * h)
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(r.round() as u8), fill);
    if !primary {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(r.round() as u8),
            Stroke::new(1.0_f32, glass(0.10 + 0.10 * h)),
            StrokeKind::Inside,
        );
    }
    ui.painter().galley(
        rect.center() - galley.size() * 0.5,
        galley,
        if primary { Color32::WHITE } else { TEXT_PRIMARY },
    );
    resp
}

pub fn chip_toggle(ui: &mut Ui, label: &str, selected: bool, accent: Color32) -> Response {
    let font = semibold(12.5);
    let fg = if selected { Color32::WHITE } else { TEXT_SECONDARY };
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, fg);
    let size = galley.size() + vec2(22.0, 12.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let h = anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.12);
    let s = anim_bool(ui.ctx(), resp.id.with("s"), selected, 0.16);
    let r = rect.height() * 0.5;
    let fill = lerp_color(glass(0.06 + 0.06 * h), with_alpha(accent, 0.88), s);
    ui.painter()
        .rect_filled(rect, CornerRadius::same(r.round() as u8), fill);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(r.round() as u8),
        Stroke::new(
            1.0_f32,
            lerp_color(glass(0.10 + 0.06 * h), with_alpha(accent, 0.95), s),
        ),
        StrokeKind::Inside,
    );
    ui.painter().galley(
        rect.center() - galley.size() * 0.5,
        galley,
        lerp_color(TEXT_SECONDARY, Color32::WHITE, (h + s).min(1.0)),
    );
    resp
}

pub fn toggle_switch(ui: &mut Ui, id_salt: impl std::hash::Hash, on: &mut bool, accent: Color32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(42.0, 24.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let mut changed = false;
    if resp.clicked() {
        *on = !*on;
        changed = true;
    }
    let t = anim_bool(ui.ctx(), Id::new(("motly_sw", id_salt)), *on, 0.16);
    let bg = lerp_color(glass(0.14), accent, t);
    ui.painter()
        .rect_filled(rect, CornerRadius::same(12), bg);
    let knob_x = egui::lerp((rect.left() + 12.0)..=(rect.right() - 12.0), t);
    ui.painter()
        .circle_filled(pos2(knob_x, rect.center().y), 9.0, Color32::WHITE);
    changed
}

pub fn quality_pill(
    painter: &Painter,
    left_center: Pos2,
    quality: StreamQuality,
    accent: Color32,
) -> f32 {
    let label = quality.badge();
    let fg = if quality.is_hq() { GREEN_GO } else { TEXT_SECONDARY };
    let bg = if quality.is_hq() {
        with_alpha(GREEN_GO, 0.15)
    } else {
        with_alpha(accent, 0.10)
    };
    let border = if quality.is_hq() {
        with_alpha(GREEN_GO, 0.36)
    } else {
        glass(0.12)
    };
    let galley = painter.layout_no_wrap(label.to_string(), bold(9.5), fg);
    let size = galley.size() + vec2(12.0, 6.0);
    let rect = Rect::from_min_size(pos2(left_center.x, left_center.y - size.y * 0.5), size);
    painter.rect_filled(rect, CornerRadius::same(5), bg);
    painter.rect_stroke(rect, CornerRadius::same(5), Stroke::new(1.0_f32, border), StrokeKind::Inside);
    painter.galley(rect.center() - galley.size() * 0.5, galley, fg);
    size.x
}

pub struct TrackRowAction {
    pub play: bool,
    pub toggle_like: bool,
    pub enqueue: bool,
    pub remove: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn track_row(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    index: usize,
    track: &Track,
    is_current: bool,
    is_playing: bool,
    show_remove: bool,
    compact: bool,
    artwork: &mut ArtworkCache,
    accent: Color32,
    time: f64,
) -> TrackRowAction {
    let mut act = TrackRowAction {
        play: false,
        toggle_like: false,
        enqueue: false,
        remove: false,
    };

    let row_h = if compact { 48.0 } else { 58.0 };
    let art_side = if compact { 36.0 } else { 44.0 };
    let row_w = ui.available_width().max(260.0);
    let (rect, row_resp) = ui.allocate_exact_size(vec2(row_w, row_h), Sense::click());
    if !ui.is_rect_visible(rect) {
        return act;
    }

    let id = ui.id().with(id_salt);
    let pointer_in_row = ui.rect_contains_pointer(rect);
    let h = anim_bool(ui.ctx(), id.with("h"), pointer_in_row, 0.12);

    if is_current {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(8), with_alpha(accent, 0.14 + 0.05 * h));
    } else if h > 0.01 {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(8), glass(0.07 * h));
    }

    // Track number / live equalizer / play hover indicator
    let num_center = pos2(rect.left() + 20.0, rect.center().y);
    if is_current && is_playing {
        paint_equalizer_bars(
            ui.painter(),
            Rect::from_center_size(num_center, vec2(14.0, 14.0)),
            time,
            accent,
        );
    } else if pointer_in_row {
        paint_play(ui.painter(), num_center, 6.2, Color32::WHITE);
    } else {
        ui.painter().text(
            num_center,
            Align2::CENTER_CENTER,
            format!("{}", index + 1),
            regular(12.5),
            if is_current { accent } else { TEXT_MUTED },
        );
    }

    // Cover art thumbnail
    let art_rect = Rect::from_center_size(
        pos2(rect.left() + 40.0 + art_side * 0.5, rect.center().y),
        Vec2::splat(art_side),
    );
    paint_artwork(ui, artwork, track.artwork_url.as_deref(), art_rect, 6.0);
    if pointer_in_row && !(is_current && is_playing) {
        ui.painter()
            .rect_filled(art_rect, CornerRadius::same(6), shade(0.42 * h));
        paint_play(
            ui.painter(),
            art_rect.center(),
            7.5,
            with_alpha(Color32::WHITE, h),
        );
    }

    // Right-aligned actions & duration
    let dur_right = rect.right() - 14.0;
    let dur_text = format_duration_ms(track.duration_ms);
    let dur_galley = ui
        .painter()
        .layout_no_wrap(dur_text, regular(12.5), TEXT_MUTED);
    ui.painter().galley(
        pos2(dur_right - dur_galley.size().x, rect.center().y - dur_galley.size().y * 0.5),
        dur_galley,
        TEXT_MUTED,
    );

    let like_center = pos2(dur_right - 72.0, rect.center().y);
    let like_rect = Rect::from_center_size(like_center, vec2(30.0, 30.0));
    let like_resp = ui
        .interact(like_rect, id.with("like"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(if track.liked { "Unlike" } else { "Like" });
    let lh = anim_bool(ui.ctx(), id.with("lh"), like_resp.hovered(), 0.12);
    if lh > 0.01 {
        ui.painter()
            .circle_filled(like_center, 14.0, glass(0.10 * lh));
    }
    if track.liked || pointer_in_row || like_resp.hovered() {
        let heart_col = if track.liked {
            accent
        } else {
            lerp_color(TEXT_MUTED, TEXT_PRIMARY, lh.max(h * 0.7))
        };
        paint_heart(ui.ctx(), ui.painter(), like_center, 14.0, track.liked, heart_col);
    }
    if like_resp.clicked() {
        act.toggle_like = true;
    }

    let extra_center = pos2(like_center.x - 32.0, rect.center().y);
    let extra_rect = Rect::from_center_size(extra_center, vec2(28.0, 28.0));
    let mut consumed_click = like_resp.clicked();
    if pointer_in_row || ui.rect_contains_pointer(extra_rect) {
        let tip = if show_remove {
            "Remove from queue"
        } else {
            "Add to queue"
        };
        let extra_resp = ui
            .interact(extra_rect, id.with("extra"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(tip);
        let eh = anim_bool(ui.ctx(), id.with("eh"), extra_resp.hovered(), 0.12);
        if eh > 0.01 {
            ui.painter()
                .circle_filled(extra_center, 13.0, glass(0.12 * eh));
        }
        let fg = lerp_color(TEXT_SECONDARY, TEXT_PRIMARY, eh);
        paint_lucide(
            ui.ctx(),
            ui.painter(),
            if show_remove { LUCIDE_X } else { LUCIDE_PLUS },
            extra_center,
            14.5,
            fg,
        );
        if extra_resp.clicked() {
            consumed_click = true;
            if show_remove {
                act.remove = true;
            } else {
                act.enqueue = true;
            }
        }
    }

    // Track title & artist
    let text_x = art_rect.right() + 14.0;
    let text_max_w = (extra_rect.left() - text_x - 10.0).max(60.0);
    let title_col = if is_current { accent } else { TEXT_PRIMARY };
    let title_y = if compact {
        rect.center().y - 16.5
    } else {
        rect.center().y - 18.0
    };
    let artist_y = if compact {
        rect.center().y + 1.5
    } else {
        rect.center().y + 2.5
    };
    let title_rect = text_elided(
        ui,
        pos2(text_x, title_y),
        &track.title,
        semibold(if compact { 13.5 } else { 14.0 }),
        title_col,
        text_max_w - if track.is_go_plus { 42.0 } else { 0.0 },
    );

    if track.is_go_plus {
        let badge_pos = pos2(title_rect.right() + 8.0, title_rect.center().y);
        if badge_pos.x + 34.0 < extra_rect.left() {
            let b_rect = Rect::from_center_size(badge_pos + vec2(15.0, 0.0), vec2(32.0, 16.0));
            ui.painter()
                .rect_filled(b_rect, CornerRadius::same(4), with_alpha(GREEN_GO, 0.16));
            ui.painter().text(
                b_rect.center(),
                Align2::CENTER_CENTER,
                "GO+",
                bold(8.5),
                GREEN_GO,
            );
        }
    }

    text_elided(
        ui,
        pos2(text_x, artist_y),
        &track.artist,
        regular(if compact { 12.0 } else { 12.5 }),
        TEXT_SECONDARY,
        text_max_w,
    );

    if row_resp.clicked() && !consumed_click {
        act.play = true;
    }
    if row_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    act
}

pub struct PlaylistCardAction {
    pub open: bool,
    pub play: bool,
}

pub fn playlist_card(
    ui: &mut Ui,
    playlist: &Playlist,
    card_w: f32,
    artwork: &mut ArtworkCache,
    accent: Color32,
) -> PlaylistCardAction {
    let mut act = PlaylistCardAction {
        open: false,
        play: false,
    };
    let card_h = card_w + 58.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(card_w, card_h), Sense::click());
    if !ui.is_rect_visible(rect) {
        return act;
    }

    let id = ui.id().with(("pl_card", playlist.id));
    let hovered = ui.rect_contains_pointer(rect);
    let h = anim_bool(ui.ctx(), id.with("h"), hovered, 0.14);

    if h > 0.01 {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(12), glass(0.06 * h));
    }

    let pad = 8.0;
    let art_side = card_w - pad * 2.0;
    let art_rect = Rect::from_min_size(rect.min + vec2(pad, pad), Vec2::splat(art_side));
    soft_shadow(ui.painter(), art_rect, 10.0, 14.0, 0.30);
    paint_artwork(ui, artwork, playlist.artwork_url.as_deref(), art_rect, 10.0);

    // Floating Play FAB on hover
    let fab_center = pos2(art_rect.right() - 26.0, art_rect.bottom() - 26.0 + 4.0 * (1.0 - h));
    let fab_rect = Rect::from_center_size(fab_center, Vec2::splat(40.0));
    let mut play_clicked = false;
    if h > 0.05 {
        let fab_resp = ui
            .interact(fab_rect, id.with("fab"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Play playlist");
        let fh = anim_bool(ui.ctx(), id.with("fh"), fab_resp.hovered(), 0.10);
        let r = 19.0 + 1.5 * fh;
        ui.painter()
            .circle_filled(fab_center, r, with_alpha(accent, h));
        paint_play(ui.painter(), fab_center + vec2(1.0, 0.0), 7.5, with_alpha(Color32::WHITE, h));
        if fab_resp.clicked() {
            play_clicked = true;
            act.play = true;
        }
    }

    let text_x = art_rect.left() + 2.0;
    text_elided(
        ui,
        pos2(text_x, art_rect.bottom() + 9.0),
        &playlist.title,
        semibold(13.5),
        TEXT_PRIMARY,
        art_side - 4.0,
    );
    text_elided(
        ui,
        pos2(text_x, art_rect.bottom() + 28.0),
        &format!("{} tracks · {}", playlist.track_count, playlist.creator),
        regular(12.0),
        TEXT_SECONDARY,
        art_side - 4.0,
    );

    if resp.clicked() && !play_clicked {
        act.open = true;
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    act
}

pub fn empty_state(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.add_space(56.0);
    ui.vertical_centered(|ui| {
        ui.label(
            egui::RichText::new(title)
                .font(semibold(17.0))
                .color(TEXT_PRIMARY),
        );
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(subtitle)
                .font(regular(13.5))
                .color(TEXT_SECONDARY),
        );
    });
}
