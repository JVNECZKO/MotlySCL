//! Signature `ytm-rs` edge-to-edge translucent Player Bar (`84px`):
//! - Full-width razor-thin progress line along the VERY TOP EDGE (thickens on hover
//!   with glowing accent knob & floating timestamp preview pill above cursor).
//! - Left: 52×52 rounded cover art + bold title / secondary artist + Heart tucked right beside text + subtle quality pill.
//! - Center: Shuffle, Prev, prominent Play/Pause disc with buffering arc, Next, Repeat/Repeat-1.
//! - Right: elapsed/total time, EQ/Speed quick button, Queue button, sleek subtle Volume bar, Expand Now Playing.

use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Id, Margin, Rect, Sense, Stroke, Vec2,
};

use crate::artwork::ArtworkCache;
use crate::audio::PlaybackSnapshot;
use crate::models::{RepeatMode, StreamQuality, Track};
use crate::ui::icons::{
    paint_heart, paint_lucide, paint_pause, paint_play, paint_repeat_one, LUCIDE_CHEVRON_DOWN,
    LUCIDE_CHEVRON_UP, LUCIDE_QUEUE, LUCIDE_REPEAT, LUCIDE_SHUFFLE, LUCIDE_SKIP_BACK,
    LUCIDE_SKIP_FORWARD, LUCIDE_SLIDERS, LUCIDE_VOLUME_HIGH, LUCIDE_VOLUME_LOW, LUCIDE_VOLUME_MUTE,
};
use crate::ui::theme::{
    anim_bool, format_duration_secs, glass, lerp_color, regular, semibold, shade, with_alpha,
    SURFACE_PLAYER, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::ui::widgets::{paint_artwork, paint_spinner, quality_pill, text_elided};

pub const PLAYER_BAR_HEIGHT: f32 = 84.0;

pub struct PlayerBarProps<'a> {
    pub artwork: &'a mut ArtworkCache,
    pub current_track: Option<&'a Track>,
    pub snap: &'a PlaybackSnapshot,
    pub quality: Option<StreamQuality>,
    pub buffering: bool,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub eq_or_speed_active: bool,
    pub now_playing_open: bool,
    pub queue_open: bool,
    pub drag_seek: &'a mut Option<f64>,
    pub volume: &'a mut f32,
    pub muted_restore: &'a mut Option<f32>,
    pub accent: Color32,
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
    pub open_audio_settings: bool,
}

pub fn render_player_bar(ctx: &egui::Context, props: PlayerBarProps<'_>) -> PlayerBarAction {
    let mut action = PlayerBarAction::default();

    let frame = egui::Frame::NONE
        .fill(SURFACE_PLAYER)
        .inner_margin(Margin::ZERO);

    egui::TopBottomPanel::bottom("motly_player_bar")
        .exact_height(PLAYER_BAR_HEIGHT)
        .resizable(false)
        .frame(frame)
        .show_separator_line(false)
        .show(ctx, |ui| {
            let full = ui.max_rect();
            let duration = props.snap.duration_secs.max(0.0);
            let display_pos = props
                .drag_seek
                .unwrap_or(props.snap.position_secs)
                .clamp(0.0, duration.max(1.0));
            let frac = if duration > 0.0 {
                (display_pos / duration).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };

            // ── 1. Full-Width Top-Edge Seek Progress Line (ytm-rs signature) ─
            let hit_rect = Rect::from_min_size(full.min, vec2(full.width(), 14.0));
            let seek_resp = ui
                .interact(hit_rect, Id::new("motly_seek_line"), Sense::click_and_drag())
                .on_hover_cursor(if duration > 0.0 {
                    CursorIcon::PointingHand
                } else {
                    CursorIcon::Default
                });
            let sh = anim_bool(
                ctx,
                Id::new("motly_seek_h"),
                seek_resp.hovered() || seek_resp.dragged(),
                0.14,
            );
            let line_h = 2.5 + 2.5 * sh;
            let track_line = Rect::from_min_size(full.min, vec2(full.width(), line_h));
            ui.painter().rect_filled(track_line, 0.0, glass(0.10));

            let filled_w = full.width() * frac;
            if filled_w > 0.5 {
                let filled_rect = Rect::from_min_size(full.min, vec2(filled_w, line_h));
                ui.painter().rect_filled(filled_rect, 0.0, props.accent);
            }

            if duration > 0.0 {
                if let Some(p) = seek_resp.interact_pointer_pos() {
                    let t = ((p.x - full.left()) / full.width().max(1.0)).clamp(0.0, 1.0) as f64
                        * duration;
                    if seek_resp.dragged() {
                        *props.drag_seek = Some(t);
                    }
                    if seek_resp.drag_stopped() || seek_resp.clicked() {
                        *props.drag_seek = None;
                        action.seek_secs = Some(t);
                    }
                }
                if sh > 0.02 {
                    let over = ctx.layer_painter(egui::LayerId::new(
                        egui::Order::Foreground,
                        Id::new("motly_seek_over"),
                    ));
                    let knob = pos2(full.left() + filled_w, track_line.center().y);
                    over.circle_filled(knob, 6.5 * sh, props.accent);
                    over.circle_filled(knob, 2.8 * sh, Color32::WHITE);

                    if let Some(hp) = seek_resp.hover_pos() {
                        let hover_t = ((hp.x - full.left()) / full.width().max(1.0))
                            .clamp(0.0, 1.0) as f64
                            * duration;
                        let tip_str = format_duration_secs(hover_t);
                        let g = ui
                            .painter()
                            .layout_no_wrap(tip_str, semibold(11.5), Color32::WHITE);
                        let tip_w = g.size().x + 14.0;
                        let tip_h = g.size().y + 7.0;
                        let tip_x = hp
                            .x
                            .clamp(full.left() + tip_w * 0.5 + 6.0, full.right() - tip_w * 0.5 - 6.0);
                        let bg = Rect::from_center_size(
                            pos2(tip_x, full.top() - 16.0),
                            vec2(tip_w, tip_h),
                        );
                        over.rect_filled(bg, CornerRadius::same(6), shade(0.84));
                        over.rect_stroke(
                            bg,
                            CornerRadius::same(6),
                            Stroke::new(1.0_f32, glass(0.14)),
                            egui::StrokeKind::Inside,
                        );
                        over.galley(bg.center() - g.size() * 0.5, g, Color32::WHITE);
                    }
                }
            }

            // Inner layout band below the top seek line
            let row = Rect::from_min_max(
                pos2(full.left() + 18.0, full.top() + 8.0),
                pos2(full.right() - 18.0, full.bottom() - 4.0),
            );
            let cy = row.center().y;
            let cx = row.center().x;

            // ── 2. Center: Transport Controls ────────────────────────────────
            let transport_half = 128.0;

            let play_center = pos2(cx, cy);
            let play_rect = Rect::from_center_size(play_center, Vec2::splat(44.0));
            let play_resp = ui
                .interact(play_rect, Id::new("motly_play_btn"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(if props.snap.is_playing {
                    "Pause (Space)"
                } else {
                    "Play (Space)"
                });
            let ph = anim_bool(ctx, Id::new("motly_play_h"), play_resp.hovered(), 0.12);
            let play_scale = if play_resp.is_pointer_button_down_on() {
                0.93
            } else {
                1.0 + 0.06 * ph
            };
            let disc_r = 21.0 * play_scale;
            ui.painter()
                .circle_filled(play_center, disc_r, Color32::WHITE);
            if props.buffering {
                paint_spinner(ui.painter(), play_center, 9.5, props.time, Color32::from_rgb(16, 16, 20));
            } else if props.snap.is_playing {
                paint_pause(ui.painter(), play_center, 8.2, Color32::from_rgb(14, 14, 18));
            } else {
                paint_play(
                    ui.painter(),
                    play_center + vec2(1.2, 0.0),
                    8.5,
                    Color32::from_rgb(14, 14, 18),
                );
            }
            if play_resp.clicked() {
                action.toggle_play = true;
            }

            if transport_icon(
                ui,
                pos2(cx - 56.0, cy),
                34.0,
                19.0,
                "motly_prev",
                "Previous (Ctrl+Left)",
                false,
                props.accent,
                |c, p, pt, sz, col| paint_lucide(c, p, LUCIDE_SKIP_BACK, pt, sz, col),
            ) {
                action.prev = true;
            }
            if transport_icon(
                ui,
                pos2(cx + 56.0, cy),
                34.0,
                19.0,
                "motly_next",
                "Next (Ctrl+Right)",
                false,
                props.accent,
                |c, p, pt, sz, col| paint_lucide(c, p, LUCIDE_SKIP_FORWARD, pt, sz, col),
            ) {
                action.next = true;
            }
            if transport_icon(
                ui,
                pos2(cx - 104.0, cy),
                32.0,
                16.5,
                "motly_shuffle",
                "Shuffle",
                props.shuffle,
                props.accent,
                |c, p, pt, sz, col| paint_lucide(c, p, LUCIDE_SHUFFLE, pt, sz, col),
            ) {
                action.toggle_shuffle = true;
            }
            let rep_active = props.repeat != RepeatMode::Off;
            let rep_one = props.repeat == RepeatMode::One;
            if transport_icon(
                ui,
                pos2(cx + 104.0, cy),
                32.0,
                16.5,
                "motly_repeat",
                props.repeat.label(),
                rep_active,
                props.accent,
                |c, p, pt, sz, col| {
                    if rep_one {
                        paint_repeat_one(c, p, pt, sz, col);
                    } else {
                        paint_lucide(c, p, LUCIDE_REPEAT, pt, sz, col);
                    }
                },
            ) {
                action.cycle_repeat = true;
            }

            // ── 3. Left: Active Track Cover + Metadata + Heart + Quality ─────
            let left_limit = cx - transport_half - 16.0;
            if let Some(track) = props.current_track {
                let art_rect = Rect::from_center_size(pos2(row.left() + 26.0, cy), Vec2::splat(52.0));
                let art_resp = ui
                    .interact(art_rect, Id::new("motly_bar_art"), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(if props.now_playing_open {
                        "Close Now Playing"
                    } else {
                        "Open Now Playing"
                    });
                let ah = anim_bool(ctx, Id::new("motly_bar_art_h"), art_resp.hovered(), 0.14);
                paint_artwork(ui, props.artwork, track.artwork_url.as_deref(), art_rect, 8.0);
                if ah > 0.02 {
                    ui.painter()
                        .rect_filled(art_rect, CornerRadius::same(8), shade(0.45 * ah));
                    paint_lucide(
                        ctx,
                        ui.painter(),
                        if props.now_playing_open {
                            LUCIDE_CHEVRON_DOWN
                        } else {
                            LUCIDE_CHEVRON_UP
                        },
                        art_rect.center(),
                        19.0,
                        with_alpha(Color32::WHITE, ah),
                    );
                }
                if art_resp.clicked() {
                    action.toggle_now_playing = true;
                }

                let text_x = art_rect.right() + 14.0;
                // Reserve space for the tucked heart button right after the text
                let max_text_w = (left_limit - text_x - 42.0).max(64.0);
                let title_rect = text_elided(
                    ui,
                    pos2(text_x, cy - 18.0),
                    &track.title,
                    semibold(14.0),
                    TEXT_PRIMARY,
                    max_text_w,
                );
                let artist_rect = text_elided(
                    ui,
                    pos2(text_x, cy + 3.0),
                    &track.artist,
                    regular(12.5),
                    TEXT_SECONDARY,
                    max_text_w - if props.quality.is_some() { 68.0 } else { 0.0 },
                );

                let mut text_right = title_rect.right().max(artist_rect.right());
                if let Some(q) = props.quality {
                    let q_x = artist_rect.right() + 8.0;
                    if q_x + 56.0 < left_limit - 36.0 {
                        let w = quality_pill(ui.painter(), pos2(q_x, artist_rect.center().y), q, props.accent);
                        text_right = text_right.max(q_x + w);
                    }
                }

                // Heart button tucked naturally right beside the track metadata (just like ytm-rs!)
                let heart_x = (text_right + 22.0).min(left_limit - 16.0);
                if heart_x > text_x + 24.0 {
                    let heart_c = pos2(heart_x, cy);
                    let heart_r = Rect::from_center_size(heart_c, Vec2::splat(32.0));
                    let hresp = ui
                        .interact(heart_r, Id::new("motly_bar_like"), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(if track.liked { "Unlike" } else { "Like" });
                    let hh = anim_bool(ctx, Id::new("motly_bar_like_h"), hresp.hovered(), 0.14);
                    if hh > 0.01 {
                        ui.painter().circle_filled(heart_c, 15.0, glass(0.10 * hh));
                    }
                    let hcol = if track.liked {
                        props.accent
                    } else {
                        lerp_color(TEXT_SECONDARY, TEXT_PRIMARY, hh)
                    };
                    paint_heart(ctx, ui.painter(), heart_c, 15.5, track.liked, hcol);
                    if hresp.clicked() {
                        action.toggle_like = Some((track.id, !track.liked));
                    }
                }
            } else {
                ui.painter().text(
                    pos2(row.left() + 4.0, cy),
                    Align2::LEFT_CENTER,
                    "Ready to play SoundCloud",
                    regular(13.0),
                    TEXT_MUTED,
                );
            }

            // ── 4. Right: Time + EQ/Speed + Queue + Sleek Volume + Expand ────
            let mut cursor_x = row.right() - 16.0;

            // Expand / Collapse Now Playing chevron
            if transport_icon(
                ui,
                pos2(cursor_x, cy),
                32.0,
                17.5,
                "motly_bar_np_btn",
                if props.now_playing_open {
                    "Close Now Playing"
                } else {
                    "Now Playing"
                },
                props.now_playing_open,
                props.accent,
                |c, p, pt, sz, col| {
                    paint_lucide(
                        c,
                        p,
                        if props.now_playing_open {
                            LUCIDE_CHEVRON_DOWN
                        } else {
                            LUCIDE_CHEVRON_UP
                        },
                        pt,
                        sz,
                        col,
                    )
                },
            ) {
                action.toggle_now_playing = true;
            }
            cursor_x -= 36.0;

            // Subtle white/translucent Volume Slider (turns accent on hover!)
            let vol_w = 82.0;
            let vol_rect = Rect::from_center_size(pos2(cursor_x - vol_w * 0.5, cy), vec2(vol_w, 22.0));
            let vol_resp = ui
                .interact(vol_rect, Id::new("motly_vol_slider"), Sense::click_and_drag())
                .on_hover_cursor(CursorIcon::PointingHand);
            let vh = anim_bool(
                ctx,
                Id::new("motly_vol_h"),
                vol_resp.hovered() || vol_resp.dragged(),
                0.14,
            );
            let track_h = 3.5 + 1.5 * vh;
            let bar_r = Rect::from_center_size(vol_rect.center(), vec2(vol_w, track_h));
            ui.painter()
                .rect_filled(bar_r, CornerRadius::same(3), glass(0.14));
            let v_frac = props.volume.clamp(0.0, 1.0);
            let fill_col = lerp_color(glass(0.84), props.accent, vh);
            if v_frac > 0.005 {
                let filled = Rect::from_min_size(bar_r.min, vec2(vol_w * v_frac, track_h));
                ui.painter()
                    .rect_filled(filled, CornerRadius::same(3), fill_col);
            }
            if vh > 0.02 {
                ui.painter().circle_filled(
                    pos2(bar_r.left() + vol_w * v_frac, bar_r.center().y),
                    5.2 * vh,
                    Color32::WHITE,
                );
            }
            if let Some(p) = vol_resp.interact_pointer_pos() {
                if vol_resp.dragged() || vol_resp.clicked() {
                    let nv = ((p.x - bar_r.left()) / vol_w).clamp(0.0, 1.0);
                    *props.volume = nv;
                    if nv > 0.0 {
                        *props.muted_restore = None;
                    }
                    action.volume_changed = Some(nv);
                }
            }
            if vol_resp.drag_stopped() || vol_resp.clicked() {
                action.volume_committed = Some(*props.volume);
            }

            // Mute / Speaker button
            let mute_x = vol_rect.left() - 18.0;
            let vol_path = if *props.volume <= 0.001 {
                LUCIDE_VOLUME_MUTE
            } else if *props.volume < 0.5 {
                LUCIDE_VOLUME_LOW
            } else {
                LUCIDE_VOLUME_HIGH
            };
            if transport_icon(
                ui,
                pos2(mute_x, cy),
                30.0,
                16.5,
                "motly_mute",
                if *props.volume <= 0.001 {
                    "Unmute"
                } else {
                    "Mute"
                },
                false,
                props.accent,
                |c, p, pt, sz, col| paint_lucide(c, p, vol_path, pt, sz, col),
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

            let queue_x = mute_x - 34.0;
            if transport_icon(
                ui,
                pos2(queue_x, cy),
                30.0,
                16.5,
                "motly_bar_queue",
                "Queue",
                props.queue_open,
                props.accent,
                |c, p, pt, sz, col| paint_lucide(c, p, LUCIDE_QUEUE, pt, sz, col),
            ) {
                action.open_queue = true;
            }

            let eq_x = queue_x - 34.0;
            if transport_icon(
                ui,
                pos2(eq_x, cy),
                30.0,
                16.0,
                "motly_bar_eq",
                "Audio, Equalizer & Speed",
                props.eq_or_speed_active,
                props.accent,
                |c, p, pt, sz, col| paint_lucide(c, p, LUCIDE_SLIDERS, pt, sz, col),
            ) {
                action.open_audio_settings = true;
            }

            // Elapsed / Total timestamp when space permits
            let time_right = eq_x - 24.0;
            let right_min = cx + transport_half + 14.0;
            if duration > 0.0 && time_right - right_min > 86.0 {
                let time_str = format!(
                    "{} / {}",
                    format_duration_secs(display_pos),
                    format_duration_secs(duration)
                );
                ui.painter().text(
                    pos2(time_right, cy),
                    Align2::RIGHT_CENTER,
                    time_str,
                    regular(12.0),
                    TEXT_SECONDARY,
                );
            }
        });

    action
}

#[allow(clippy::too_many_arguments)]
fn transport_icon(
    ui: &mut egui::Ui,
    center: egui::Pos2,
    hit_size: f32,
    icon_size: f32,
    id_salt: &str,
    tooltip: &str,
    active: bool,
    accent: Color32,
    draw: impl FnOnce(&egui::Context, &egui::Painter, egui::Pos2, f32, Color32),
) -> bool {
    let rect = Rect::from_center_size(center, Vec2::splat(hit_size));
    let resp = ui
        .interact(rect, Id::new(id_salt), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tooltip);
    let h = anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.12);
    if h > 0.01 {
        ui.painter()
            .circle_filled(center, hit_size * 0.48, glass(0.10 * h));
    }
    let col = if active {
        accent
    } else {
        lerp_color(TEXT_SECONDARY, Color32::WHITE, h)
    };
    draw(ui.ctx(), ui.painter(), center, icon_size, col);
    if active {
        ui.painter()
            .circle_filled(pos2(center.x, rect.bottom() - 1.5), 2.0, accent);
    }
    resp.clicked()
}
