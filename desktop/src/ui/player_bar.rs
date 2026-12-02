use egui::{Align, Color32, CornerRadius, Layout, RichText, Sense, Stroke, Ui};

use crate::artwork::ArtworkCache;
use crate::audio::PlaybackSnapshot;
use crate::models::{StreamQuality, Track};
use crate::ui::main_view::paint_cover_thumb;
use crate::ui::theme::{
    format_duration_secs, ACCENT, ACCENT_HOVER, ACCENT_SOFT, BG_HOVER, BG_SURFACE, BORDER_SUBTLE,
    TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};

pub struct PlayerBarProps<'a> {
    pub artwork: &'a mut ArtworkCache,
    pub current_track: Option<&'a Track>,
    pub snap: &'a PlaybackSnapshot,
    pub quality: Option<StreamQuality>,
    pub buffering: bool,
    pub drag_seek: &'a mut Option<f64>,
    pub volume: &'a mut f32,
    pub muted_restore: &'a mut Option<f32>,
}

#[derive(Default)]
pub struct PlayerBarAction {
    pub toggle_play: bool,
    pub next: bool,
    pub prev: bool,
    pub seek_secs: Option<f64>,
    pub volume_changed: Option<f32>,
    pub volume_committed: Option<f32>,
    pub toggle_like: Option<(u64, bool)>,
    pub open_queue: bool,
}

pub fn render_player_bar(ctx: &egui::Context, props: PlayerBarProps<'_>) -> PlayerBarAction {
    let mut action = PlayerBarAction::default();

    egui::TopBottomPanel::bottom("player_bar")
        .exact_height(84.0)
        .frame(
            egui::Frame::new()
                .fill(BG_SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                .inner_margin(egui::Margin::symmetric(16, 10)),
        )
        .show(ctx, |ui| {
            let full_rect = ui.available_rect_before_wrap();
            let left_w = (full_rect.width() * 0.29).clamp(180.0, 320.0);
            let right_w = (full_rect.width() * 0.24).clamp(170.0, 260.0);
            let center_w = (full_rect.width() - left_w - right_w - 24.0).max(240.0);

            ui.horizontal_centered(|ui| {
                // ── Left: Cover + Track Title/Artist + Quality Badge + Like ─────────
                ui.allocate_ui_with_layout(
                    egui::vec2(left_w, full_rect.height()),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        let cover_rect =
                            egui::Rect::from_min_size(ui.cursor().min, egui::vec2(54.0, 54.0));
                        ui.allocate_exact_size(egui::vec2(54.0, 54.0), Sense::hover());
                        paint_cover_thumb(
                            ctx,
                            ui,
                            props.artwork,
                            cover_rect,
                            props.current_track.and_then(|t| t.artwork_url.as_deref()),
                        );

                        ui.add_space(10.0);
                        if let Some(track) = props.current_track {
                            ui.vertical(|ui| {
                                ui.set_max_width((left_w - 104.0).max(70.0));
                                ui.spacing_mut().item_spacing.y = 3.0;
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&track.title)
                                            .size(13.5)
                                            .strong()
                                            .color(TEXT_PRIMARY),
                                    )
                                    .truncate(),
                                );
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&track.artist)
                                                .size(11.5)
                                                .color(TEXT_SECONDARY),
                                        )
                                        .truncate(),
                                    );
                                    if let Some(q) = props.quality {
                                        let badge_col = if q.is_hq() { ACCENT } else { TEXT_MUTED };
                                        egui::Frame::new()
                                            .fill(if q.is_hq() { ACCENT_SOFT } else { BG_HOVER })
                                            .corner_radius(CornerRadius::same(4))
                                            .inner_margin(egui::Margin::symmetric(5, 1))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(q.badge())
                                                        .size(9.5)
                                                        .strong()
                                                        .color(badge_col),
                                                );
                                            });
                                    }
                                });
                            });

                            let heart_col = if track.liked { ACCENT } else { TEXT_MUTED };
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("♥").size(15.0).color(heart_col),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                            {
                                action.toggle_like = Some((track.id, !track.liked));
                            }
                        } else {
                            ui.label(
                                RichText::new("Nothing playing")
                                    .size(13.0)
                                    .color(TEXT_MUTED),
                            );
                        }
                    },
                );

                // ── Center: Transport Controls + Seek Bar ───────────────────────────
                ui.allocate_ui_with_layout(
                    egui::vec2(center_w, full_rect.height()),
                    Layout::top_down(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;

                        // Transport buttons row
                        ui.horizontal(|ui| {
                            let side_pad = ((center_w - 124.0) * 0.5).max(0.0);
                            ui.add_space(side_pad);

                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("⏮").size(16.0).color(TEXT_PRIMARY),
                                    )
                                    .frame(false)
                                    .min_size(egui::vec2(30.0, 30.0)),
                                )
                                .clicked()
                            {
                                action.prev = true;
                            }

                            ui.add_space(6.0);
                            let (play_rect, play_resp) =
                                ui.allocate_exact_size(egui::vec2(36.0, 36.0), Sense::click());
                            let circle_col = if play_resp.hovered() {
                                ACCENT_HOVER
                            } else {
                                ACCENT
                            };
                            ui.painter()
                                .circle_filled(play_rect.center(), 18.0, circle_col);
                            if props.buffering {
                                ui.painter().circle_stroke(
                                    play_rect.center(),
                                    13.0,
                                    Stroke::new(2.0_f32, Color32::WHITE),
                                );
                            } else {
                                ui.painter().text(
                                    play_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    if props.snap.is_playing { "❚❚" } else { "▶" },
                                    egui::FontId::proportional(14.5),
                                    Color32::WHITE,
                                );
                            }
                            if play_resp.clicked() {
                                action.toggle_play = true;
                            }

                            ui.add_space(6.0);
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("⏭").size(16.0).color(TEXT_PRIMARY),
                                    )
                                    .frame(false)
                                    .min_size(egui::vec2(30.0, 30.0)),
                                )
                                .clicked()
                            {
                                action.next = true;
                            }
                        });

                        // Seek bar row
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

                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format_duration_secs(display_pos))
                                    .size(11.0)
                                    .color(TEXT_SECONDARY),
                            );
                            let bar_w = (center_w - 86.0).max(100.0);
                            let frac = if total_secs > 0.0 {
                                (display_pos / total_secs) as f32
                            } else {
                                0.0
                            };
                            let (bar_resp, new_frac, committed) =
                                custom_orange_bar(ui, bar_w, frac, props.snap.has_track);

                            if props.snap.has_track && total_secs > 0.0 {
                                if bar_resp.dragged() {
                                    *props.drag_seek = Some(new_frac as f64 * total_secs);
                                }
                                if committed {
                                    let target = new_frac as f64 * total_secs;
                                    *props.drag_seek = None;
                                    action.seek_secs = Some(target);
                                }
                            } else if !bar_resp.dragged() {
                                *props.drag_seek = None;
                            }

                            ui.label(
                                RichText::new(format_duration_secs(total_secs))
                                    .size(11.0)
                                    .color(TEXT_SECONDARY),
                            );
                        });
                    },
                );

                // ── Right: Queue Toggle + Mute + Volume Slider ──────────────────────
                ui.allocate_ui_with_layout(
                    egui::vec2(right_w, full_rect.height()),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        let vol_w = 96.0;
                        let (vol_resp, new_vol, vol_committed) =
                            custom_orange_bar(ui, vol_w, *props.volume, true);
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

                        let vol_icon = if *props.volume <= 0.001 {
                            "🔇"
                        } else if *props.volume < 0.5 {
                            "🔉"
                        } else {
                            "🔊"
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(vol_icon).size(15.0).color(TEXT_SECONDARY),
                                )
                                .frame(false),
                            )
                            .clicked()
                        {
                            if *props.volume > 0.001 {
                                *props.muted_restore = Some(*props.volume);
                                *props.volume = 0.0;
                            } else {
                                *props.volume = props.muted_restore.take().unwrap_or(0.75);
                            }
                            action.volume_changed = Some(*props.volume);
                            action.volume_committed = Some(*props.volume);
                        }

                        ui.add_space(4.0);
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("☰").size(14.5).color(TEXT_SECONDARY),
                                )
                                .frame(false),
                            )
                            .on_hover_text("Open Queue")
                            .clicked()
                        {
                            action.open_queue = true;
                        }
                    },
                );
            });
        });

    action
}

fn custom_orange_bar(
    ui: &mut Ui,
    width: f32,
    fraction: f32,
    enabled: bool,
) -> (egui::Response, f32, bool) {
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(width, 18.0),
        if enabled {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        },
    );

    let frac = if enabled && (resp.dragged() || resp.clicked()) {
        if let Some(pos) = resp.interact_pointer_pos() {
            ((pos.x - rect.min.x) / rect.width()).clamp(0.0, 1.0)
        } else {
            fraction.clamp(0.0, 1.0)
        }
    } else {
        fraction.clamp(0.0, 1.0)
    };

    let track_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width(), 4.0));
    ui.painter().rect_filled(
        track_rect,
        CornerRadius::same(2),
        Color32::from_rgb(56, 56, 56),
    );

    let active_w = track_rect.width() * frac;
    if active_w > 0.5 {
        let active_rect =
            egui::Rect::from_min_size(track_rect.min, egui::vec2(active_w, track_rect.height()));
        ui.painter()
            .rect_filled(active_rect, CornerRadius::same(2), ACCENT);
    }

    if enabled && (resp.hovered() || resp.dragged()) {
        let thumb_x = track_rect.min.x + active_w;
        ui.painter().circle_filled(
            egui::pos2(thumb_x, track_rect.center().y),
            6.0,
            Color32::WHITE,
        );
    }

    let committed = enabled && (resp.drag_stopped() || (resp.clicked() && !resp.dragged()));
    (resp, frac, committed)
}
