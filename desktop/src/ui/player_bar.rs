use egui::{pos2, vec2, Align2, Color32, CornerRadius, LayerId, Order, Rect, Sense, Stroke, Ui};

use crate::artwork::ArtworkCache;
use crate::audio::PlaybackSnapshot;
use crate::models::{RepeatMode, StreamQuality, Track};
use crate::ui::icons;
use crate::ui::theme::{
    anim_bool, format_duration_secs, glass, lerp_color, regular, semibold, shade, with_alpha,
    ACCENT, ACCENT_HOVER, GLASS_PLAYER, RADIUS_BAR, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::ui::widgets::{paint_cover_thumb, paint_elided_text, soft_shadow, tabular_time};

pub struct PlayerBarProps<'a> {
    pub artwork: &'a mut ArtworkCache,
    pub current_track: Option<&'a Track>,
    pub snap: &'a PlaybackSnapshot,
    pub quality: Option<StreamQuality>,
    pub buffering: bool,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub now_playing_open: bool,
    pub queue_open: bool,
    pub drag_seek: &'a mut Option<f64>,
    pub volume: &'a mut f32,
    pub muted_restore: &'a mut Option<f32>,
    pub ambient: Color32,
    pub time: f64,
}

#[derive(Default)]
pub struct PlayerBarAction {
    pub toggle_play: bool,
    pub next: bool,
    pub prev: bool,
    pub toggle_shuffle: bool,
    pub cycle_repeat: bool,
    pub seek_secs: Option<f64>,
    pub volume_changed: Option<f32>,
    pub volume_committed: Option<f32>,
    pub toggle_like: Option<(u64, bool)>,
    pub toggle_now_playing: bool,
    pub open_queue: bool,
}

pub fn render_player_bar(ctx: &egui::Context, mut props: PlayerBarProps<'_>) -> PlayerBarAction {
    let mut action = PlayerBarAction::default();

    egui::TopBottomPanel::bottom("player_bar")
        .exact_height(96.0)
        .frame(
            egui::Frame::new()
                .fill(Color32::TRANSPARENT)
                .inner_margin(egui::Margin {
                    left: 10,
                    right: 10,
                    top: 6,
                    bottom: 10,
                }),
        )
        .show(ctx, |ui| {
            let dock = ui.available_rect_before_wrap();

            // Elevated floating Liquid Glass player dock
            soft_shadow(ui.painter(), dock, 18.0, 24.0, 0.48);
            ui.painter().rect_filled(dock, RADIUS_BAR, GLASS_PLAYER);
            // Subtle ambient artwork glow blended softly across the dock
            crate::ui::widgets::vgradient(
                ui.painter(),
                dock,
                with_alpha(props.ambient, 0.11),
                Color32::TRANSPARENT,
            );
            // Specular hairline top border
            ui.painter().rect_stroke(
                dock,
                RADIUS_BAR,
                Stroke::new(1.0_f32, glass(0.13)),
                egui::StrokeKind::Inside,
            );

            let inner = dock.shrink2(vec2(16.0, 8.0));
            let left_w = (inner.width() * 0.29).clamp(210.0, 340.0);
            let right_w = (inner.width() * 0.25).clamp(190.0, 270.0);
            let center_w = (inner.width() - left_w - right_w - 20.0).max(260.0);

            let left_rect = Rect::from_min_size(inner.min, vec2(left_w, inner.height()));
            let center_rect = Rect::from_center_size(
                pos2(inner.center().x, inner.center().y),
                vec2(center_w, inner.height()),
            );
            let right_rect = Rect::from_min_size(
                pos2(inner.right() - right_w, inner.top()),
                vec2(right_w, inner.height()),
            );

            render_left_zone(ctx, ui, left_rect, &mut props, &mut action);
            render_center_zone(ctx, ui, center_rect, &mut props, &mut action);
            render_right_zone(ctx, ui, right_rect, &mut props, &mut action);
        });

    action
}

fn render_left_zone(
    ctx: &egui::Context,
    ui: &mut Ui,
    zone: Rect,
    props: &mut PlayerBarProps<'_>,
    action: &mut PlayerBarAction,
) {
    let cover_rect = Rect::from_min_size(
        pos2(zone.left(), zone.center().y - 26.0),
        vec2(52.0, 52.0),
    );
    let cover_resp = ui
        .interact(cover_rect, ui.id().with("bar_cover"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(if props.now_playing_open {
            "Close Now Playing"
        } else {
            "Open Now Playing"
        });
    let ch = anim_bool(ctx, cover_resp.id.with("h"), cover_resp.hovered(), 0.14);

    soft_shadow(ui.painter(), cover_rect, 10.0, 12.0, 0.35);
    paint_cover_thumb(
        ctx,
        ui,
        props.artwork,
        cover_rect,
        10.0,
        props.current_track.and_then(|t| t.artwork_url.as_deref()),
        1.0 + 0.06 * ch,
    );
    if ch > 0.05 && props.current_track.is_some() {
        ui.painter()
            .rect_filled(cover_rect, CornerRadius::same(10), shade(0.36 * ch));
        icons::expand(
            ui.painter(),
            cover_rect.center(),
            16.0,
            props.now_playing_open,
            with_alpha(Color32::WHITE, ch),
        );
    }
    if cover_resp.clicked() && props.current_track.is_some() {
        action.toggle_now_playing = true;
    }

    let text_x = cover_rect.right() + 12.0;
    if let Some(track) = props.current_track {
        let heart_rect = Rect::from_center_size(
            pos2(zone.right() - 16.0, zone.center().y),
            vec2(30.0, 30.0),
        );
        let text_max_w = (heart_rect.left() - text_x - 8.0).max(70.0);

        paint_elided_text(
            ui,
            pos2(text_x, zone.center().y - 17.0),
            &track.title,
            semibold(13.5),
            TEXT_PRIMARY,
            text_max_w,
        );

        let badge_w = props.quality.map(|_| 64.0).unwrap_or(0.0);
        let artist_rect = paint_elided_text(
            ui,
            pos2(text_x, zone.center().y + 3.0),
            &track.artist,
            regular(11.8),
            TEXT_SECONDARY,
            (text_max_w - badge_w).max(40.0),
        );

        if let Some(q) = props.quality {
            let bx = (artist_rect.right() + 6.0).min(heart_rect.left() - 62.0);
            let badge_txt = q.badge();
            let bw = (badge_txt.len() as f32 * 5.8 + 10.0).max(34.0);
            let badge_rect = Rect::from_min_size(
                pos2(bx, zone.center().y + 3.0),
                vec2(bw, 15.0),
            );
            let col = if q.is_hq() { ACCENT } else { TEXT_SECONDARY };
            ui.painter().rect_filled(
                badge_rect,
                CornerRadius::same(4),
                with_alpha(col, if q.is_hq() { 0.22 } else { 0.14 }),
            );
            ui.painter().text(
                badge_rect.center(),
                Align2::CENTER_CENTER,
                badge_txt,
                semibold(9.0),
                col,
            );
        }

        let heart_resp = ui
            .interact(heart_rect, ui.id().with("bar_heart"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(if track.liked { "Remove Like" } else { "Like Track" });
        let hh = anim_bool(ctx, heart_resp.id.with("h"), heart_resp.hovered(), 0.14);
        if hh > 0.01 {
            ui.painter()
                .circle_filled(heart_rect.center(), 14.0, glass(0.10 * hh));
        }
        let h_col = if track.liked {
            ACCENT
        } else {
            lerp_color(TEXT_MUTED, Color32::WHITE, hh)
        };
        icons::heart(ui.painter(), heart_rect.center(), 15.5, track.liked, h_col);
        if heart_resp.clicked() {
            action.toggle_like = Some((track.id, !track.liked));
        }
    } else {
        ui.painter().text(
            pos2(text_x, zone.center().y - 6.0),
            Align2::LEFT_CENTER,
            "Nothing playing",
            semibold(13.0),
            TEXT_SECONDARY,
        );
        ui.painter().text(
            pos2(text_x, zone.center().y + 10.0),
            Align2::LEFT_CENTER,
            "Pick any track to listen",
            regular(11.5),
            TEXT_MUTED,
        );
    }
}

fn render_center_zone(
    ctx: &egui::Context,
    ui: &mut Ui,
    zone: Rect,
    props: &mut PlayerBarProps<'_>,
    action: &mut PlayerBarAction,
) {
    let cx = zone.center().x;
    let controls_y = zone.top() + 21.0;

    // ── Transport Row: Shuffle · Prev · Glowing Play FAB · Next · Repeat ────
    if transport_icon_btn(
        ctx,
        ui,
        "bar_shuffle",
        pos2(cx - 88.0, controls_y),
        30.0,
        props.shuffle,
        "Shuffle Queue",
        |p, c, col| icons::shuffle(p, c, 15.0, col),
    ) {
        action.toggle_shuffle = true;
    }

    if transport_icon_btn(
        ctx,
        ui,
        "bar_prev",
        pos2(cx - 46.0, controls_y),
        32.0,
        false,
        "Previous (Ctrl+Left)",
        |p, c, col| icons::skip_prev(p, c, 15.5, col),
    ) {
        action.prev = true;
    }

    // Center 40px glowing circular Play/Pause FAB
    let play_center = pos2(cx, controls_y);
    let play_rect = Rect::from_center_size(play_center, vec2(40.0, 40.0));
    let play_resp = ui
        .interact(play_rect, ui.id().with("bar_play"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(if props.snap.is_playing {
            "Pause (Space)"
        } else {
            "Play (Space)"
        });
    let ph = anim_bool(ctx, play_resp.id.with("h"), play_resp.hovered(), 0.12);
    let r = 19.0 + 1.4 * ph;

    // Subtle orange glow aura behind the Play FAB
    ui.painter()
        .circle_filled(play_center, r + 4.0, with_alpha(ACCENT, 0.16 + 0.12 * ph));
    ui.painter()
        .circle_filled(play_center, r, lerp_color(ACCENT, ACCENT_HOVER, ph));
    ui.painter().circle_stroke(
        play_center,
        r - 0.5,
        Stroke::new(1.0_f32, glass(0.22)),
    );

    if props.buffering {
        icons::loading_arc(ui.painter(), play_center, 8.5, props.time, Color32::WHITE);
    } else if props.snap.is_playing {
        icons::pause_bars(ui.painter(), play_center, 7.2, Color32::WHITE);
    } else {
        icons::play_triangle(ui.painter(), play_center, 7.6, Color32::WHITE);
    }
    if play_resp.clicked() {
        action.toggle_play = true;
    }

    if transport_icon_btn(
        ctx,
        ui,
        "bar_next",
        pos2(cx + 46.0, controls_y),
        32.0,
        false,
        "Next (Ctrl+Right)",
        |p, c, col| icons::skip_next(p, c, 15.5, col),
    ) {
        action.next = true;
    }

    if transport_icon_btn(
        ctx,
        ui,
        "bar_repeat",
        pos2(cx + 88.0, controls_y),
        30.0,
        props.repeat != RepeatMode::Off,
        props.repeat.label(),
        |p, c, col| icons::repeat(p, c, 15.5, props.repeat == RepeatMode::One, col),
    ) {
        action.cycle_repeat = true;
    }

    // ── Sleek Interactive Scrub Bar with Hover Time Preview Pill ────────────
    let total_secs = props.snap.duration_secs.max(
        props
            .current_track
            .map(|t| t.duration_ms as f64 / 1000.0)
            .unwrap_or(0.0),
    );
    let display_pos = props
        .drag_seek
        .unwrap_or(props.snap.position_secs)
        .clamp(0.0, total_secs.max(0.0));

    let seek_y = zone.bottom() - 10.0;
    let time_pad = 44.0;
    tabular_time(
        ui,
        pos2(zone.left() + time_pad - 6.0, seek_y),
        Align2::RIGHT_CENTER,
        &format_duration_secs(display_pos),
        regular(11.0),
        TEXT_SECONDARY,
    );
    tabular_time(
        ui,
        pos2(zone.right() - time_pad + 6.0, seek_y),
        Align2::LEFT_CENTER,
        &format_duration_secs(total_secs),
        regular(11.0),
        TEXT_MUTED,
    );

    let bar_rect = Rect::from_min_max(
        pos2(zone.left() + time_pad, seek_y - 9.0),
        pos2(zone.right() - time_pad, seek_y + 9.0),
    );
    let enabled = props.snap.has_track && total_secs > 0.0;
    let frac = if total_secs > 0.0 {
        (display_pos / total_secs) as f32
    } else {
        0.0
    };

    let (resp, new_frac, committed) = sleek_slider(
        ctx,
        ui,
        "bar_seek",
        bar_rect,
        frac,
        enabled,
        Some(total_secs),
    );
    if enabled {
        if resp.dragged() {
            *props.drag_seek = Some(new_frac as f64 * total_secs);
        }
        if committed {
            let target = new_frac as f64 * total_secs;
            *props.drag_seek = None;
            action.seek_secs = Some(target);
        }
    } else if !resp.dragged() {
        *props.drag_seek = None;
    }
}

fn render_right_zone(
    ctx: &egui::Context,
    ui: &mut Ui,
    zone: Rect,
    props: &mut PlayerBarProps<'_>,
    action: &mut PlayerBarAction,
) {
    let cy = zone.center().y;

    // Rightmost: sleek Volume bar
    let vol_w = 92.0;
    let vol_rect = Rect::from_min_max(
        pos2(zone.right() - vol_w, cy - 9.0),
        pos2(zone.right(), cy + 9.0),
    );
    let (vol_resp, new_vol, vol_committed) =
        sleek_slider(ctx, ui, "bar_vol", vol_rect, *props.volume, true, None);
    if vol_resp.dragged() || vol_resp.clicked() {
        *props.volume = new_vol;
        if new_vol > 0.0 {
            *props.muted_restore = None;
        }
        action.volume_changed = Some(new_vol);
    }
    if vol_committed {
        action.volume_committed = Some(*props.volume);
    }

    // Mute toggle button
    let vol_level = *props.volume;
    if transport_icon_btn(
        ctx,
        ui,
        "bar_mute",
        pos2(vol_rect.left() - 22.0, cy),
        30.0,
        false,
        if vol_level <= 0.001 {
            "Unmute"
        } else {
            "Mute"
        },
        |p, c, col| icons::volume(p, c, 16.5, vol_level, col),
    ) {
        if *props.volume > 0.001 {
            *props.muted_restore = Some(*props.volume);
            *props.volume = 0.0;
        } else {
            *props.volume = props.muted_restore.take().unwrap_or(0.75);
        }
        action.volume_changed = Some(*props.volume);
        action.volume_committed = Some(*props.volume);
    }

    // Queue button
    if transport_icon_btn(
        ctx,
        ui,
        "bar_queue",
        pos2(vol_rect.left() - 56.0, cy),
        30.0,
        props.queue_open,
        "Queue",
        |p, c, col| icons::queue(p, c, 16.0, col),
    ) {
        action.open_queue = true;
    }

    // Now Playing expand button
    if transport_icon_btn(
        ctx,
        ui,
        "bar_np_btn",
        pos2(vol_rect.left() - 90.0, cy),
        30.0,
        props.now_playing_open,
        if props.now_playing_open {
            "Close Now Playing"
        } else {
            "Now Playing View"
        },
        |p, c, col| icons::expand(p, c, 15.0, props.now_playing_open, col),
    ) && props.current_track.is_some()
    {
        action.toggle_now_playing = true;
    }
}

#[allow(clippy::too_many_arguments)]
fn transport_icon_btn(
    ctx: &egui::Context,
    ui: &mut Ui,
    id_salt: &str,
    center: egui::Pos2,
    size: f32,
    active: bool,
    tooltip: &str,
    draw: impl FnOnce(&egui::Painter, egui::Pos2, Color32),
) -> bool {
    let rect = Rect::from_center_size(center, vec2(size, size));
    let resp = ui
        .interact(rect, ui.id().with(id_salt), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tooltip);
    let h = anim_bool(ctx, resp.id.with("h"), resp.hovered(), 0.14);

    if h > 0.01 {
        ui.painter()
            .circle_filled(center, size * 0.48, glass(0.10 * h));
    }

    let col = if active {
        ACCENT
    } else {
        lerp_color(TEXT_SECONDARY, Color32::WHITE, h)
    };
    draw(ui.painter(), center, col);

    if active {
        ui.painter()
            .circle_filled(pos2(center.x, rect.bottom() - 1.5), 2.0, ACCENT);
    }

    resp.clicked()
}

/// Smooth Liquid Glass / ytm-rs slider with hover thickening, glowing knob,
/// and optional floating timestamp preview pill above the cursor.
fn sleek_slider(
    ctx: &egui::Context,
    ui: &mut Ui,
    id_salt: &str,
    hit_rect: Rect,
    fraction: f32,
    enabled: bool,
    preview_total_secs: Option<f64>,
) -> (egui::Response, f32, bool) {
    let resp = ui.interact(
        hit_rect,
        ui.id().with(id_salt),
        if enabled {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        },
    );
    let resp = if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    };

    let active_hover = enabled && (resp.hovered() || resp.dragged());
    let h = anim_bool(ctx, resp.id.with("h"), active_hover, 0.14);

    let frac = if enabled && (resp.dragged() || resp.clicked()) {
        resp.interact_pointer_pos()
            .map(|p| ((p.x - hit_rect.left()) / hit_rect.width().max(1.0)).clamp(0.0, 1.0))
            .unwrap_or_else(|| fraction.clamp(0.0, 1.0))
    } else {
        fraction.clamp(0.0, 1.0)
    };

    let thick = 3.5 + 2.0 * h;
    let track = Rect::from_center_size(hit_rect.center(), vec2(hit_rect.width(), thick));
    let r = thick * 0.5;
    ui.painter().rect_filled(track, r, glass(0.14));

    let active_w = track.width() * frac;
    if active_w > 0.5 {
        let filled = Rect::from_min_size(track.min, vec2(active_w, thick));
        let fill_col = lerp_color(ACCENT, ACCENT_HOVER, h * 0.5);
        ui.painter().rect_filled(filled, r, fill_col);
    }

    if h > 0.02 {
        let knob_c = pos2(track.left() + active_w, track.center().y);
        ui.painter()
            .circle_filled(knob_c, 8.5 * h, with_alpha(ACCENT, 0.25 * h));
        ui.painter().circle_filled(knob_c, 5.5 * h, Color32::WHITE);
    }

    // Floating hover time preview pill (like ytm-rs)
    if let (Some(total), Some(hover_p)) = (preview_total_secs, resp.hover_pos()) {
        if enabled && total > 0.0 {
            let preview_f = ((hover_p.x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0);
            let label = format_duration_secs(preview_f as f64 * total);
            let over = ctx.layer_painter(LayerId::new(
                Order::Foreground,
                ui.id().with((id_salt, "tip")),
            ));
            let font = semibold(11.0);
            let g = over.layout_no_wrap(label, font, Color32::WHITE);
            let tip_c = pos2(
                hover_p.x.clamp(track.left() + 20.0, track.right() - 20.0),
                track.top() - 18.0,
            );
            let pill = Rect::from_center_size(tip_c, g.size() + vec2(12.0, 6.0));
            over.rect_filled(pill, CornerRadius::same(6), shade(0.84));
            over.rect_stroke(
                pill,
                CornerRadius::same(6),
                Stroke::new(1.0_f32, glass(0.14)),
                egui::StrokeKind::Inside,
            );
            over.galley(pill.min + vec2(6.0, 3.0), g, Color32::WHITE);
        }
    }

    let committed = enabled && (resp.drag_stopped() || (resp.clicked() && !resp.dragged()));
    (resp, frac, committed)
}
