use egui::{pos2, vec2, Align, Align2, Color32, CornerRadius, Layout, Rect, Sense, Stroke, Ui};

use crate::artwork::ArtworkCache;
use crate::models::{NavTab, Playlist, StreamQuality, Track, User};
use crate::ui::icons;
use crate::ui::theme::{
    anim_bool, bold, format_duration_ms, glass, lerp_color, regular, semibold, shade, with_alpha,
    ACCENT, ERROR_RED, GLASS_STAGE, GREEN_GO, RADIUS_PANEL, RADIUS_ROW, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY,
};
use crate::ui::widgets::{
    paint_cover_thumb, paint_elided_text, paint_hero_cover, pill_button, playlist_card,
    soft_shadow, tabular_time, vgradient, PlaylistCardEvent,
};

const ROW_INNER_HEIGHT: f32 = 58.0;
const ROW_SPACING_Y: f32 = 4.0;
const ROW_HEIGHT: f32 = ROW_INNER_HEIGHT + ROW_SPACING_Y;

const STARTER_CHIPS: [&str; 6] = [
    "Lofi",
    "Phonk",
    "Synthwave",
    "Chill",
    "Electronic",
    "Hip-Hop",
];

pub struct MainViewProps<'a> {
    pub active_tab: NavTab,
    pub now_playing_open: bool,
    pub artwork: &'a mut ArtworkCache,
    pub user: Option<&'a User>,
    pub prefer_hq: bool,
    pub current_track: Option<&'a Track>,
    pub current_quality: Option<StreamQuality>,
    pub is_playing: bool,
    pub search_query: &'a mut String,
    pub search_results: &'a [Track],
    pub search_has_more: bool,
    pub search_busy: bool,
    pub search_error: Option<&'a str>,
    pub likes_tracks: &'a [Track],
    pub likes_filter: &'a mut String,
    pub likes_has_more: bool,
    pub likes_busy: bool,
    pub likes_error: Option<&'a str>,
    pub playlists: &'a [Playlist],
    pub selected_playlist: Option<&'a Playlist>,
    pub playlists_busy: bool,
    pub playlists_error: Option<&'a str>,
    pub queue: &'a [Track],
    pub queue_index: Option<usize>,
    pub ambient: Color32,
    pub time: f64,
}

#[derive(Default)]
pub struct MainViewAction {
    pub submit_search: Option<String>,
    pub load_more_search: bool,
    pub play_track_in_list: Option<(usize, Vec<Track>)>,
    pub play_shuffled_list: Option<Vec<Track>>,
    pub play_queue_index: Option<usize>,
    pub remove_queue_index: Option<usize>,
    pub shuffle_queue: bool,
    pub clear_queue: bool,
    pub enqueue_track: Option<Track>,
    pub toggle_like: Option<(u64, bool)>,
    pub load_more_likes: bool,
    pub refresh_likes: bool,
    pub open_playlist: Option<u64>,
    pub play_playlist: Option<u64>,
    pub close_playlist: bool,
    pub refresh_playlists: bool,
    pub close_now_playing: bool,
    pub toggle_prefer_hq: bool,
    pub open_account_modal: bool,
}

struct TrackListMeta {
    salt: &'static str,
    current_track_id: Option<u64>,
    is_playing: bool,
    is_queue_view: bool,
    reserve_footer: bool,
    time: f64,
}

pub fn render_main_view(ctx: &egui::Context, mut props: MainViewProps<'_>) -> MainViewAction {
    let mut action = MainViewAction::default();

    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(Color32::TRANSPARENT)
                .inner_margin(egui::Margin {
                    left: 6,
                    top: 10,
                    right: 10,
                    bottom: 0,
                }),
        )
        .show(ctx, |ui| {
            let stage = ui.available_rect_before_wrap();
            soft_shadow(ui.painter(), stage, 16.0, 22.0, 0.34);
            ui.painter().rect_filled(stage, RADIUS_PANEL, GLASS_STAGE);

            // Subtle ambient top wash inside the rounded glass stage
            let top_wash = Rect::from_min_size(stage.min, vec2(stage.width(), 170.0));
            vgradient(
                ui.painter(),
                top_wash,
                with_alpha(props.ambient, 0.14),
                Color32::TRANSPARENT,
            );
            ui.painter().rect_stroke(
                stage,
                RADIUS_PANEL,
                Stroke::new(1.0_f32, glass(0.10)),
                egui::StrokeKind::Inside,
            );

            let inner = stage.shrink2(vec2(20.0, 14.0));
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(inner)
                    .layout(Layout::top_down(Align::Min)),
            );
            child.set_clip_rect(inner);

            // Persistent Top Bar (global pill search + HQ badge + Account pill)
            render_top_bar(ctx, &mut child, &mut props, &mut action);
            child.add_space(12.0);

            if props.now_playing_open && props.current_track.is_some() {
                render_now_playing_view(ctx, &mut child, &mut props, &mut action);
                return;
            }

            match props.active_tab {
                NavTab::Search => render_search_tab(ctx, &mut child, &mut props, &mut action),
                NavTab::Likes => render_likes_tab(ctx, &mut child, &mut props, &mut action),
                NavTab::Playlists => render_playlists_tab(ctx, &mut child, &mut props, &mut action),
                NavTab::Queue => render_queue_tab(ctx, &mut child, &mut props, &mut action),
            }
        });

    action
}

fn render_top_bar(
    ctx: &egui::Context,
    ui: &mut Ui,
    props: &mut MainViewProps<'_>,
    action: &mut MainViewAction,
) {
    let row_w = ui.available_width();
    let search_w = (row_w - 245.0).clamp(180.0, 440.0);

    ui.horizontal(|ui| {
        // ── Sleek Pill Search Box ───────────────────────────────────────────
        let (pill_rect, _) = ui.allocate_exact_size(vec2(search_w, 36.0), Sense::hover());
        let focused_id = ui.id().with("global_search_input");
        let is_focused = ctx.memory(|m| m.has_focus(focused_id));
        let fh = anim_bool(ctx, focused_id.with("fh"), is_focused, 0.14);

        ui.painter()
            .rect_filled(pill_rect, 18.0, glass(0.065 + 0.03 * fh));
        ui.painter().rect_stroke(
            pill_rect,
            18.0,
            Stroke::new(1.0_f32,
                lerp_color(glass(0.11), with_alpha(ACCENT, 0.72), fh),
            ),
            egui::StrokeKind::Inside,
        );

        icons::search(
            ui.painter(),
            pos2(pill_rect.left() + 18.0, pill_rect.center().y),
            15.0,
            if is_focused { ACCENT } else { TEXT_SECONDARY },
        );

        let has_text = !props.search_query.is_empty();
        let right_inset = if has_text { 34.0 } else { 14.0 };
        let edit_rect = Rect::from_min_max(
            pos2(pill_rect.left() + 34.0, pill_rect.top() + 6.0),
            pos2(pill_rect.right() - right_inset, pill_rect.bottom() - 6.0),
        );
        let mut edit_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(edit_rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        let resp = edit_ui.add(
            egui::TextEdit::singleline(props.search_query)
                .id(focused_id)
                .frame(false)
                .hint_text("Search tracks, artists, mixes...")
                .desired_width(edit_rect.width()),
        );
        if resp.lost_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Enter))
            && !props.search_query.trim().is_empty()
        {
            action.submit_search = Some(props.search_query.clone());
        }

        if has_text {
            let x_rect = Rect::from_center_size(
                pos2(pill_rect.right() - 18.0, pill_rect.center().y),
                vec2(22.0, 22.0),
            );
            let x_resp = ui
                .interact(x_rect, ui.id().with("search_clear"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if x_resp.hovered() {
                ui.painter()
                    .circle_filled(x_rect.center(), 10.0, glass(0.12));
            }
            icons::close_x(
                ui.painter(),
                x_rect.center(),
                10.5,
                if x_resp.hovered() {
                    Color32::WHITE
                } else {
                    TEXT_MUTED
                },
            );
            if x_resp.clicked() {
                props.search_query.clear();
            }
        }

        // ── Right: HQ Pill + Account Pill ───────────────────────────────────
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let acc_label = props
                .user
                .map(|u| u.username.as_str())
                .unwrap_or("Sign In");
            let acc_w = (acc_label.len() as f32 * 7.2 + 44.0).clamp(92.0, 160.0);
            let (acc_rect, acc_resp) = ui.allocate_exact_size(vec2(acc_w, 34.0), Sense::click());
            let acc_resp = acc_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            let ah = anim_bool(ctx, acc_resp.id.with("h"), acc_resp.hovered(), 0.14);

            if props.user.is_some() {
                ui.painter()
                    .rect_filled(acc_rect, 17.0, glass(0.07 + 0.05 * ah));
                ui.painter().rect_stroke(
                    acc_rect,
                    17.0,
                    Stroke::new(1.0_f32, glass(0.12 + 0.08 * ah)),
                    egui::StrokeKind::Inside,
                );
                let dot_c = pos2(acc_rect.left() + 15.0, acc_rect.center().y);
                ui.painter().circle_filled(
                    dot_c,
                    4.0,
                    if props.user.is_some_and(|u| u.is_go_plus) {
                        GREEN_GO
                    } else {
                        ACCENT
                    },
                );
                paint_elided_text(
                    ui,
                    pos2(acc_rect.left() + 26.0, acc_rect.center().y - 7.5),
                    acc_label,
                    semibold(12.5),
                    TEXT_PRIMARY,
                    acc_rect.width() - 36.0,
                );
            } else {
                ui.painter().rect_filled(
                    acc_rect,
                    17.0,
                    with_alpha(ACCENT, 0.85 + 0.15 * ah),
                );
                icons::user(
                    ui.painter(),
                    pos2(acc_rect.left() + 18.0, acc_rect.center().y),
                    14.0,
                    Color32::WHITE,
                );
                ui.painter().text(
                    pos2(acc_rect.left() + 32.0, acc_rect.center().y),
                    Align2::LEFT_CENTER,
                    "Sign In",
                    semibold(12.5),
                    Color32::WHITE,
                );
            }
            if acc_resp.clicked() {
                action.open_account_modal = true;
            }

            // HQ Quick Toggle Pill
            let hq_label = if props.prefer_hq { "HQ 256K" } else { "SQ" };
            let (hq_rect, hq_resp) = ui.allocate_exact_size(vec2(72.0, 34.0), Sense::click());
            let hq_resp = hq_resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("Toggle SoundCloud Go+ HQ (256kbps AAC)");
            let hh = anim_bool(ctx, hq_resp.id.with("h"), hq_resp.hovered(), 0.14);
            let hq_col = if props.prefer_hq {
                GREEN_GO
            } else {
                TEXT_SECONDARY
            };
            ui.painter().rect_filled(
                hq_rect,
                17.0,
                if props.prefer_hq {
                    with_alpha(GREEN_GO, 0.14 + 0.06 * hh)
                } else {
                    glass(0.06 + 0.05 * hh)
                },
            );
            ui.painter().rect_stroke(
                hq_rect,
                17.0,
                Stroke::new(1.0_f32,
                    if props.prefer_hq {
                        with_alpha(GREEN_GO, 0.35)
                    } else {
                        glass(0.11)
                    },
                ),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                hq_rect.center(),
                Align2::CENTER_CENTER,
                hq_label,
                semibold(11.0),
                hq_col,
            );
            if hq_resp.clicked() {
                action.toggle_prefer_hq = true;
            }
        });
    });
}

fn render_now_playing_view(
    ctx: &egui::Context,
    ui: &mut Ui,
    props: &mut MainViewProps<'_>,
    action: &mut MainViewAction,
) {
    let Some(track) = props.current_track else {
        return;
    };

    ui.horizontal(|ui| {
        if back_pill(ctx, ui, "np_back", "Back").clicked() {
            action.close_now_playing = true;
        }
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new("NOW PLAYING")
                .font(semibold(11.5))
                .color(TEXT_MUTED),
        );
    });
    ui.add_space(16.0);

    let avail = ui.available_rect_before_wrap();
    let split_two_col = avail.width() >= 680.0;
    let left_w = if split_two_col {
        (avail.width() * 0.46).clamp(280.0, 390.0)
    } else {
        avail.width()
    };

    let left_rect = Rect::from_min_size(avail.min, vec2(left_w, avail.height()));
    let mut left_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(left_rect)
            .layout(Layout::top_down(Align::Center)),
    );

    let cover_side = (left_w - 40.0).clamp(180.0, 268.0);
    left_ui.add_space(8.0);
    let (cover_rect, _) =
        left_ui.allocate_exact_size(vec2(cover_side, cover_side), Sense::hover());
    // Soft ambient halo glow behind hero album art
    crate::ui::widgets::radial_glow(
        left_ui.painter(),
        cover_rect.center(),
        cover_side * 0.80,
        cover_side * 0.80,
        props.ambient,
        0.24,
    );
    soft_shadow(left_ui.painter(), cover_rect, 18.0, 28.0, 0.56);
    paint_hero_cover(
        ctx,
        &left_ui,
        props.artwork,
        cover_rect,
        18.0,
        track.artwork_url.as_deref(),
    );

    left_ui.add_space(20.0);
    let title_g = crate::ui::widgets::elided_galley(
        &left_ui,
        &track.title,
        bold(21.0),
        TEXT_PRIMARY,
        left_w - 24.0,
    );
    let (t_rect, _) = left_ui.allocate_exact_size(title_g.size(), Sense::hover());
    left_ui.painter().galley(t_rect.min, title_g, TEXT_PRIMARY);

    left_ui.add_space(4.0);
    let artist_g = crate::ui::widgets::elided_galley(
        &left_ui,
        &track.artist,
        semibold(14.5),
        TEXT_SECONDARY,
        left_w - 24.0,
    );
    let (a_rect, _) = left_ui.allocate_exact_size(artist_g.size(), Sense::hover());
    left_ui
        .painter()
        .galley(a_rect.min, artist_g, TEXT_SECONDARY);

    left_ui.add_space(12.0);
    left_ui.horizontal(|ui| {
        let total_w = 136.0;
        let pad = ((left_w - total_w) * 0.5).max(0.0);
        ui.add_space(pad);

        if let Some(q) = props.current_quality {
            let col = if q.is_hq() { ACCENT } else { TEXT_SECONDARY };
            let (qr, _) = ui.allocate_exact_size(vec2(74.0, 26.0), Sense::hover());
            ui.painter()
                .rect_filled(qr, 13.0, with_alpha(col, 0.20));
            ui.painter()
                .text(qr.center(), Align2::CENTER_CENTER, q.badge(), semibold(11.0), col);
        }

        let (hr, hresp) = ui.allocate_exact_size(vec2(32.0, 26.0), Sense::click());
        let hresp = hresp.on_hover_cursor(egui::CursorIcon::PointingHand);
        if hresp.hovered() {
            ui.painter().circle_filled(hr.center(), 14.0, glass(0.10));
        }
        icons::heart(
            ui.painter(),
            hr.center(),
            16.5,
            track.liked,
            if track.liked { ACCENT } else { TEXT_SECONDARY },
        );
        if hresp.clicked() {
            action.toggle_like = Some((track.id, !track.liked));
        }
    });

    if split_two_col {
        let right_rect = Rect::from_min_max(
            pos2(left_rect.right() + 18.0, avail.top()),
            avail.max,
        );
        let mut right_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(right_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        right_ui.set_clip_rect(right_rect);

        right_ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!("Up Next ({})", props.queue.len()))
                    .font(semibold(15.0))
                    .color(TEXT_PRIMARY),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if props.queue.len() > 1
                    && pill_button(ui, "np_shuffle", "Shuffle", false, 28.0).clicked()
                {
                    action.shuffle_queue = true;
                }
            });
        });
        right_ui.add_space(8.0);

        let meta = TrackListMeta {
            salt: "np_queue_list",
            current_track_id: Some(track.id),
            is_playing: props.is_playing,
            is_queue_view: true,
            reserve_footer: false,
            time: props.time,
        };
        render_virtual_track_list(ctx, &mut right_ui, props.artwork, props.queue, &meta, action);
    }
}

fn render_search_tab(
    ctx: &egui::Context,
    ui: &mut Ui,
    props: &mut MainViewProps<'_>,
    action: &mut MainViewAction,
) {
    if let Some(err) = props.search_error {
        error_banner(ui, err);
        ui.add_space(8.0);
    }

    if props.search_busy && props.search_results.is_empty() {
        loading_state(ui, "Searching SoundCloud...");
        return;
    }

    if props.search_results.is_empty() {
        ui.add_space(44.0);
        ui.vertical_centered(|ui| {
            let (emblem, _) = ui.allocate_exact_size(vec2(58.0, 58.0), Sense::hover());
            soft_shadow(ui.painter(), emblem, 16.0, 22.0, 0.45);
            icons::brand_emblem(ui.painter(), emblem);

            ui.add_space(16.0);
            ui.label(
                egui::RichText::new("Discover SoundCloud")
                    .font(bold(24.0))
                    .color(TEXT_PRIMARY),
            );
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(
                    "Search any track, artist, or mix above — or start with a vibe below.",
                )
                .font(regular(13.5))
                .color(TEXT_SECONDARY),
            );

            ui.add_space(20.0);
            ui.horizontal_wrapped(|ui| {
                let chip_row_w = 460.0_f32.min(ui.available_width());
                let pad = ((ui.available_width() - chip_row_w) * 0.5).max(0.0);
                ui.add_space(pad);
                for genre in STARTER_CHIPS {
                    if pill_button(ui, ("chip", genre), genre, false, 32.0).clicked() {
                        *props.search_query = genre.to_string();
                        action.submit_search = Some(genre.to_string());
                    }
                }
            });
        });
        return;
    }

    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!("Results ({})", props.search_results.len()))
                .font(bold(19.0))
                .color(TEXT_PRIMARY),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if pill_button(ui, "search_play_all", "Play All", true, 32.0).clicked() {
                action.play_track_in_list = Some((0, props.search_results.to_vec()));
            }
        });
    });
    ui.add_space(10.0);

    let meta = TrackListMeta {
        salt: "search_list",
        current_track_id: props.current_track.map(|t| t.id),
        is_playing: props.is_playing,
        is_queue_view: false,
        reserve_footer: props.search_has_more,
        time: props.time,
    };
    render_virtual_track_list(ctx, ui, props.artwork, props.search_results, &meta, action);

    if props.search_has_more {
        ui.add_space(8.0);
        ui.add_enabled_ui(!props.search_busy, |ui| {
            if pill_button(ui, "search_more", "Load More", false, 32.0).clicked() {
                action.load_more_search = true;
            }
        });
    }
}

fn render_likes_tab(
    ctx: &egui::Context,
    ui: &mut Ui,
    props: &mut MainViewProps<'_>,
    action: &mut MainViewAction,
) {
    if props.user.is_none() {
        auth_empty_state(
            ui,
            "Liked Tracks",
            "Sign in with your SoundCloud oauth_token to sync your liked tracks and stream in Go+ HQ.",
            action,
        );
        return;
    }

    // ── Glass Hero Header (inspired by soundcloud_mod GlassHeroPanel & ytm-rs) ──
    let hero_rect = ui.allocate_exact_size(vec2(ui.available_width(), 148.0), Sense::hover()).0;
    ui.painter()
        .rect_filled(hero_rect, CornerRadius::same(14), glass(0.045));
    vgradient(
        ui.painter(),
        hero_rect,
        with_alpha(props.ambient, 0.22),
        Color32::TRANSPARENT,
    );
    ui.painter().rect_stroke(
        hero_rect,
        CornerRadius::same(14),
        Stroke::new(1.0_f32, glass(0.10)),
        egui::StrokeKind::Inside,
    );

    let cover_rect = Rect::from_min_size(
        pos2(hero_rect.left() + 18.0, hero_rect.center().y - 56.0),
        vec2(112.0, 112.0),
    );
    soft_shadow(ui.painter(), cover_rect, 14.0, 18.0, 0.45);
    if let Some(first_art) = props
        .likes_tracks
        .first()
        .and_then(|t| t.artwork_url.as_deref())
    {
        paint_cover_thumb(ctx, ui, props.artwork, cover_rect, 14.0, Some(first_art), 1.0);
    } else {
        ui.painter()
            .rect_filled(cover_rect, CornerRadius::same(14), ACCENT);
        icons::heart(ui.painter(), cover_rect.center(), 42.0, true, Color32::WHITE);
    }

    let info_rect = Rect::from_min_max(
        pos2(cover_rect.right() + 20.0, hero_rect.top() + 18.0),
        pos2(hero_rect.right() - 18.0, hero_rect.bottom() - 14.0),
    );
    let mut info_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(info_rect)
            .layout(Layout::top_down(Align::Min)),
    );
    info_ui.label(
        egui::RichText::new("COLLECTION")
            .font(semibold(10.5))
            .color(ACCENT),
    );
    info_ui.label(
        egui::RichText::new("Liked Tracks")
            .font(bold(25.0))
            .color(TEXT_PRIMARY),
    );
    let sub = format!(
        "{} · {} tracks",
        props.user.map(|u| u.username.as_str()).unwrap_or(""),
        props.likes_tracks.len()
    );
    info_ui.label(
        egui::RichText::new(sub)
            .font(regular(12.5))
            .color(TEXT_SECONDARY),
    );
    info_ui.add_space(8.0);
    info_ui.horizontal(|ui| {
        if !props.likes_tracks.is_empty() {
            if pill_button(ui, "likes_play", "Play All", true, 32.0).clicked() {
                action.play_track_in_list = Some((0, props.likes_tracks.to_vec()));
            }
            if pill_button(ui, "likes_shuffle", "Shuffle", false, 32.0).clicked() {
                action.play_shuffled_list = Some(props.likes_tracks.to_vec());
            }
        }
        if icon_pill_btn(ctx, ui, "likes_refresh", !props.likes_busy, "Refresh Likes", |p, c, col| {
            icons::refresh(p, c, 14.5, col)
        }) {
            action.refresh_likes = true;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let filter_w = 190.0_f32.min(ui.available_width());
            if filter_w >= 110.0 {
                egui::Frame::new()
                    .fill(glass(0.06))
                    .corner_radius(CornerRadius::same(16))
                    .stroke(Stroke::new(1.0_f32, glass(0.11)))
                    .inner_margin(egui::Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(props.likes_filter)
                                .frame(false)
                                .hint_text("Filter likes...")
                                .desired_width(filter_w - 24.0),
                        );
                    });
            }
        });
    });

    ui.add_space(10.0);

    if let Some(err) = props.likes_error {
        error_banner(ui, err);
        ui.add_space(6.0);
    }
    if props.likes_busy && props.likes_tracks.is_empty() {
        loading_state(ui, "Loading your liked tracks...");
        return;
    }

    let filter = props.likes_filter.trim().to_lowercase();
    let visible: Vec<Track> = if filter.is_empty() {
        props.likes_tracks.to_vec()
    } else {
        props
            .likes_tracks
            .iter()
            .filter(|t| {
                t.title.to_lowercase().contains(&filter)
                    || t.artist.to_lowercase().contains(&filter)
            })
            .cloned()
            .collect()
    };

    if visible.is_empty() {
        empty_message(ui, "No matching liked tracks", "Try clearing your filter or click Refresh.");
        return;
    }

    let meta = TrackListMeta {
        salt: "likes_list",
        current_track_id: props.current_track.map(|t| t.id),
        is_playing: props.is_playing,
        is_queue_view: false,
        reserve_footer: props.likes_has_more,
        time: props.time,
    };
    render_virtual_track_list(ctx, ui, props.artwork, &visible, &meta, action);

    if props.likes_has_more {
        ui.add_space(8.0);
        ui.add_enabled_ui(!props.likes_busy, |ui| {
            if pill_button(ui, "likes_more", "Load More Likes", false, 32.0).clicked() {
                action.load_more_likes = true;
            }
        });
    }
}

fn render_playlists_tab(
    ctx: &egui::Context,
    ui: &mut Ui,
    props: &mut MainViewProps<'_>,
    action: &mut MainViewAction,
) {
    if props.user.is_none() {
        auth_empty_state(
            ui,
            "Playlists",
            "Sign in with your SoundCloud oauth_token to browse and play your playlists.",
            action,
        );
        return;
    }

    // ── Playlist Detail Hero View ───────────────────────────────────────────
    if let Some(pl) = props.selected_playlist {
        ui.horizontal(|ui| {
            if back_pill(ctx, ui, "pl_back", "All Playlists").clicked() {
                action.close_playlist = true;
            }
        });
        ui.add_space(10.0);

        let hero_rect = ui
            .allocate_exact_size(vec2(ui.available_width(), 144.0), Sense::hover())
            .0;
        ui.painter()
            .rect_filled(hero_rect, CornerRadius::same(14), glass(0.045));
        let pl_accent = props
            .artwork
            .accent_for(pl.artwork_url.as_deref())
            .unwrap_or(props.ambient);
        vgradient(
            ui.painter(),
            hero_rect,
            with_alpha(pl_accent, 0.24),
            Color32::TRANSPARENT,
        );
        ui.painter().rect_stroke(
            hero_rect,
            CornerRadius::same(14),
            Stroke::new(1.0_f32, glass(0.10)),
            egui::StrokeKind::Inside,
        );

        let cover_rect = Rect::from_min_size(
            pos2(hero_rect.left() + 18.0, hero_rect.center().y - 54.0),
            vec2(108.0, 108.0),
        );
        soft_shadow(ui.painter(), cover_rect, 14.0, 18.0, 0.45);
        paint_cover_thumb(
            ctx,
            ui,
            props.artwork,
            cover_rect,
            14.0,
            pl.artwork_url.as_deref(),
            1.0,
        );

        let info_rect = Rect::from_min_max(
            pos2(cover_rect.right() + 20.0, hero_rect.top() + 16.0),
            pos2(hero_rect.right() - 18.0, hero_rect.bottom() - 14.0),
        );
        let mut info_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(info_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        info_ui.label(
            egui::RichText::new("PLAYLIST")
                .font(semibold(10.5))
                .color(ACCENT),
        );
        let title_g = crate::ui::widgets::elided_galley(
            &info_ui,
            &pl.title,
            bold(23.0),
            TEXT_PRIMARY,
            info_rect.width(),
        );
        let (tr, _) = info_ui.allocate_exact_size(title_g.size(), Sense::hover());
        info_ui.painter().galley(tr.min, title_g, TEXT_PRIMARY);

        info_ui.label(
            egui::RichText::new(format!(
                "{} · {} tracks",
                pl.creator,
                pl.tracks.len().max(pl.track_count)
            ))
            .font(regular(12.5))
            .color(TEXT_SECONDARY),
        );
        info_ui.add_space(8.0);
        info_ui.horizontal(|ui| {
            if !pl.tracks.is_empty() {
                if pill_button(ui, "pl_play_all", "Play All", true, 32.0).clicked() {
                    action.play_track_in_list = Some((0, pl.tracks.clone()));
                }
                if pill_button(ui, "pl_shuffle", "Shuffle", false, 32.0).clicked() {
                    action.play_shuffled_list = Some(pl.tracks.clone());
                }
            }
        });

        ui.add_space(10.0);
        if props.playlists_busy && pl.tracks.is_empty() {
            loading_state(ui, "Loading playlist tracks...");
            return;
        }
        let meta = TrackListMeta {
            salt: "playlist_tracks_list",
            current_track_id: props.current_track.map(|t| t.id),
            is_playing: props.is_playing,
            is_queue_view: false,
            reserve_footer: false,
            time: props.time,
        };
        render_virtual_track_list(ctx, ui, props.artwork, &pl.tracks, &meta, action);
        return;
    }

    // ── Playlist Card Grid (inspired by ytm-rs & soundcloud_mod PlaylistCard) ─
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!("Playlists ({})", props.playlists.len()))
                .font(bold(21.0))
                .color(TEXT_PRIMARY),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_pill_btn(
                ctx,
                ui,
                "pl_refresh",
                !props.playlists_busy,
                "Refresh Playlists",
                |p, c, col| icons::refresh(p, c, 14.5, col),
            ) {
                action.refresh_playlists = true;
            }
        });
    });

    ui.add_space(12.0);
    if let Some(err) = props.playlists_error {
        error_banner(ui, err);
        ui.add_space(6.0);
    }
    if props.playlists_busy && props.playlists.is_empty() {
        loading_state(ui, "Loading playlists...");
        return;
    }
    if props.playlists.is_empty() {
        empty_message(
            ui,
            "No playlists yet",
            "Create or like playlists on SoundCloud, then click Refresh.",
        );
        return;
    }

    let playlists = props.playlists;
    let artwork = &mut *props.artwork;
    let gap = 18.0;
    let avail_w = (ui.available_width() - 12.0).max(180.0);
    let cols = ((avail_w + gap) / (172.0 + gap)).floor().max(1.0) as usize;
    let card_w = ((avail_w - gap * (cols.saturating_sub(1)) as f32) / cols as f32).clamp(140.0, 210.0);

    egui::ScrollArea::vertical()
        .id_salt("playlists_grid_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(4.0);
            for row in playlists.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.add_space(4.0);
                    ui.spacing_mut().item_spacing.x = gap;
                    for pl in row {
                        match playlist_card(ctx, ui, artwork, pl, card_w) {
                            PlaylistCardEvent::Open => action.open_playlist = Some(pl.id),
                            PlaylistCardEvent::Play => action.play_playlist = Some(pl.id),
                            PlaylistCardEvent::None => {}
                        }
                    }
                });
                ui.add_space(14.0);
            }
        });
}

fn render_queue_tab(
    ctx: &egui::Context,
    ui: &mut Ui,
    props: &mut MainViewProps<'_>,
    action: &mut MainViewAction,
) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!("Up Next ({})", props.queue.len()))
                .font(bold(21.0))
                .color(TEXT_PRIMARY),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !props.queue.is_empty() {
                if pill_button(ui, "q_clear", "Clear", false, 30.0).clicked() {
                    action.clear_queue = true;
                }
                if props.queue.len() > 1
                    && pill_button(ui, "q_shuffle", "Shuffle", false, 30.0).clicked()
                {
                    action.shuffle_queue = true;
                }
            }
        });
    });

    ui.add_space(10.0);
    if props.queue.is_empty() {
        empty_message(
            ui,
            "Your queue is empty",
            "Play any track or click + on a row to line up songs.",
        );
        return;
    }

    let meta = TrackListMeta {
        salt: "queue_list",
        current_track_id: props
            .current_track
            .map(|t| t.id)
            .or_else(|| props.queue_index.and_then(|i| props.queue.get(i).map(|t| t.id))),
        is_playing: props.is_playing,
        is_queue_view: true,
        reserve_footer: false,
        time: props.time,
    };
    render_virtual_track_list(ctx, ui, props.artwork, props.queue, &meta, action);
}

fn render_virtual_track_list(
    ctx: &egui::Context,
    ui: &mut Ui,
    artwork: &mut ArtworkCache,
    tracks: &[Track],
    meta: &TrackListMeta,
    action: &mut MainViewAction,
) {
    let footer_pad = if meta.reserve_footer { 46.0 } else { 4.0 };
    let list_height = (ui.available_height() - footer_pad).max(140.0);
    egui::ScrollArea::vertical()
        .id_salt(meta.salt)
        .max_height(list_height)
        .auto_shrink([false, false])
        .show_rows(ui, ROW_HEIGHT, tracks.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = ROW_SPACING_Y;
            for idx in range {
                render_track_row(ctx, ui, artwork, tracks, idx, meta, action);
            }
        });
}

fn render_track_row(
    ctx: &egui::Context,
    ui: &mut Ui,
    artwork: &mut ArtworkCache,
    all_tracks: &[Track],
    idx: usize,
    meta: &TrackListMeta,
    action: &mut MainViewAction,
) {
    let track = &all_tracks[idx];
    let is_active = meta.current_track_id == Some(track.id);
    let width = ui.available_width();
    let (row_rect, row_resp) =
        ui.allocate_exact_size(vec2(width, ROW_INNER_HEIGHT), Sense::click());
    let row_resp = row_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hovered = row_resp.hovered() || ui.rect_contains_pointer(row_rect);
    let h = anim_bool(
        ctx,
        ui.id().with((meta.salt, "row_h", track.id, idx)),
        hovered,
        0.14,
    );

    if is_active || h > 0.01 {
        let bg = if is_active {
            with_alpha(ACCENT, 0.14 + 0.05 * h)
        } else {
            glass(0.065 * h)
        };
        ui.painter().rect_filled(row_rect, RADIUS_ROW, bg);
        if is_active {
            let bar = Rect::from_min_size(
                pos2(row_rect.left() + 3.0, row_rect.top() + 12.0),
                vec2(3.0, row_rect.height() - 24.0),
            );
            ui.painter().rect_filled(bar, 1.5, ACCENT);
        } else if h > 0.05 {
            ui.painter().rect_stroke(
                row_rect,
                RADIUS_ROW,
                Stroke::new(1.0_f32, glass(0.08 * h)),
                egui::StrokeKind::Inside,
            );
        }
    }

    // Artwork thumbnail (46x46) with smooth UV hover zoom
    let thumb_rect = Rect::from_min_size(
        pos2(row_rect.left() + 12.0, row_rect.center().y - 23.0),
        vec2(46.0, 46.0),
    );
    paint_cover_thumb(
        ctx,
        ui,
        artwork,
        thumb_rect,
        8.0,
        track.artwork_url.as_deref(),
        1.0 + 0.06 * h,
    );

    if is_active {
        ui.painter()
            .rect_filled(thumb_rect, CornerRadius::same(8), shade(0.52));
        icons::equalizer_bars(
            ui.painter(),
            thumb_rect.shrink(12.0),
            meta.time,
            meta.is_playing,
            ACCENT,
        );
    } else if h > 0.05 {
        ui.painter()
            .rect_filled(thumb_rect, CornerRadius::same(8), shade(0.42 * h));
        icons::play_triangle(
            ui.painter(),
            thumb_rect.center(),
            7.0,
            with_alpha(Color32::WHITE, h),
        );
    }

    // Reserve right-side action & duration area
    let actions_w = 136.0;
    let text_left = thumb_rect.right() + 14.0;
    let text_max_w = (row_rect.right() - actions_w - text_left).max(80.0);

    let title_color = if is_active { ACCENT } else { TEXT_PRIMARY };
    let title_room = text_max_w - if track.is_go_plus { 38.0 } else { 0.0 };
    let title_rect = paint_elided_text(
        ui,
        pos2(text_left, row_rect.top() + 11.0),
        &track.title,
        semibold(13.8),
        title_color,
        title_room,
    );

    if track.is_go_plus {
        let bx = (title_rect.right() + 7.0).min(row_rect.right() - actions_w - 30.0);
        let badge_rect = Rect::from_min_size(pos2(bx, row_rect.top() + 12.5), vec2(26.0, 15.0));
        ui.painter().rect_filled(
            badge_rect,
            CornerRadius::same(4),
            with_alpha(GREEN_GO, 0.18),
        );
        ui.painter().text(
            badge_rect.center(),
            Align2::CENTER_CENTER,
            "Go+",
            semibold(9.5),
            GREEN_GO,
        );
    }

    paint_elided_text(
        ui,
        pos2(text_left, row_rect.top() + 31.5),
        &track.artist,
        regular(12.2),
        TEXT_SECONDARY,
        text_max_w,
    );

    // Tabular Duration
    tabular_time(
        ui,
        pos2(row_rect.right() - 14.0, row_rect.center().y),
        Align2::RIGHT_CENTER,
        &format_duration_ms(track.duration_ms),
        regular(12.0),
        TEXT_MUTED,
    );

    // Interactive Heart & +Queue/Remove buttons
    let mut consumed_by_button = false;
    let like_rect = Rect::from_center_size(
        pos2(row_rect.right() - 78.0, row_rect.center().y),
        vec2(28.0, 28.0),
    );
    let sec_rect = Rect::from_center_size(
        pos2(row_rect.right() - 110.0, row_rect.center().y),
        vec2(28.0, 28.0),
    );

    if hovered || track.liked {
        let like_resp = ui
            .interact(like_rect, ui.id().with((meta.salt, "like", track.id, idx)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(if track.liked { "Unlike" } else { "Like" });
        if like_resp.hovered() {
            ui.painter()
                .circle_filled(like_rect.center(), 13.0, glass(0.10));
        }
        let col = if track.liked {
            ACCENT
        } else if like_resp.hovered() {
            Color32::WHITE
        } else {
            TEXT_MUTED
        };
        icons::heart(ui.painter(), like_rect.center(), 14.5, track.liked, col);
        if like_resp.clicked() {
            action.toggle_like = Some((track.id, !track.liked));
            consumed_by_button = true;
        }
    }

    if hovered {
        let sec_resp = ui
            .interact(sec_rect, ui.id().with((meta.salt, "sec", track.id, idx)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(if meta.is_queue_view {
                "Remove from Queue"
            } else {
                "Add to Queue"
            });
        if sec_resp.hovered() {
            ui.painter()
                .circle_filled(sec_rect.center(), 13.0, glass(0.10));
        }
        let col = if sec_resp.hovered() {
            Color32::WHITE
        } else {
            TEXT_SECONDARY
        };
        if meta.is_queue_view {
            icons::close_x(ui.painter(), sec_rect.center(), 12.5, col);
        } else {
            icons::plus(ui.painter(), sec_rect.center(), 14.0, col);
        }
        if sec_resp.clicked() {
            if meta.is_queue_view {
                action.remove_queue_index = Some(idx);
            } else {
                action.enqueue_track = Some(track.clone());
            }
            consumed_by_button = true;
        }
    }

    let pointer_in_btn = row_resp.interact_pointer_pos().is_some_and(|p| {
        ((hovered || track.liked) && like_rect.contains(p)) || (hovered && sec_rect.contains(p))
    });

    if row_resp.clicked() && !consumed_by_button && !pointer_in_btn {
        if meta.is_queue_view {
            action.play_queue_index = Some(idx);
        } else {
            action.play_track_in_list = Some((idx, all_tracks.to_vec()));
        }
    }
}

fn back_pill(ctx: &egui::Context, ui: &mut Ui, id: &str, label: &str) -> egui::Response {
    let font = semibold(12.5);
    let tw = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), TEXT_PRIMARY)
        .size()
        .x;
    let (rect, resp) = ui.allocate_exact_size(vec2(tw + 42.0, 30.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let h = anim_bool(ctx, ui.id().with(id), resp.hovered(), 0.14);
    ui.painter().rect_filled(rect, 15.0, glass(0.07 + 0.06 * h));
    ui.painter().rect_stroke(
        rect,
        15.0,
        Stroke::new(1.0_f32, glass(0.11 + 0.08 * h)),
        egui::StrokeKind::Inside,
    );
    icons::back_arrow(
        ui.painter(),
        pos2(rect.left() + 16.0, rect.center().y),
        13.5,
        TEXT_PRIMARY,
    );
    ui.painter().text(
        pos2(rect.left() + 29.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        TEXT_PRIMARY,
    );
    resp
}

fn icon_pill_btn(
    ctx: &egui::Context,
    ui: &mut Ui,
    id: &str,
    enabled: bool,
    tooltip: &str,
    draw: impl FnOnce(&egui::Painter, egui::Pos2, Color32),
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(
        vec2(32.0, 32.0),
        if enabled { Sense::click() } else { Sense::hover() },
    );
    let resp = if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tooltip)
    } else {
        resp
    };
    let h = anim_bool(ctx, ui.id().with(id), enabled && resp.hovered(), 0.14);
    ui.painter().circle_filled(rect.center(), 16.0, glass(0.07 + 0.06 * h));
    ui.painter().circle_stroke(
        rect.center(),
        15.5,
        Stroke::new(1.0_f32, glass(0.11 + 0.08 * h)),
    );
    let col = if !enabled {
        TEXT_MUTED
    } else {
        lerp_color(TEXT_SECONDARY, Color32::WHITE, h)
    };
    draw(ui.painter(), rect.center(), col);
    enabled && resp.clicked()
}

fn error_banner(ui: &mut Ui, err: &str) {
    egui::Frame::new()
        .fill(with_alpha(ERROR_RED, 0.14))
        .corner_radius(CornerRadius::same(10))
        .stroke(Stroke::new(1.0_f32, with_alpha(ERROR_RED, 0.35)))
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new(err)
                    .font(regular(12.5))
                    .color(ERROR_RED),
            );
        });
}

fn loading_state(ui: &mut Ui, label: &str) {
    ui.add_space(28.0);
    ui.horizontal(|ui| {
        ui.spinner();
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(label)
                .font(regular(13.5))
                .color(TEXT_SECONDARY),
        );
    });
}

fn empty_message(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.add_space(48.0);
    ui.vertical_centered(|ui| {
        ui.label(
            egui::RichText::new(title)
                .font(bold(19.0))
                .color(TEXT_PRIMARY),
        );
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(subtitle)
                .font(regular(13.0))
                .color(TEXT_SECONDARY),
        );
    });
}

fn auth_empty_state(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    action: &mut MainViewAction,
) {
    ui.add_space(54.0);
    ui.vertical_centered(|ui| {
        ui.label(
            egui::RichText::new(title)
                .font(bold(22.0))
                .color(TEXT_PRIMARY),
        );
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(subtitle)
                .font(regular(13.5))
                .color(TEXT_SECONDARY),
        );
        ui.add_space(16.0);
        if pill_button(ui, ("auth_cta", title), "Sign In with Token", true, 36.0).clicked() {
            action.open_account_modal = true;
        }
    });
}
