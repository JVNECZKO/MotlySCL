use egui::{Align, Color32, CornerRadius, Layout, RichText, Sense, Stroke, Ui};

use crate::artwork::ArtworkCache;
use crate::models::{NavTab, Playlist, Track};
use crate::ui::theme::{
    accent_button, format_duration_ms, ACCENT, BG_ACTIVE_ROW, BG_CANVAS, BG_HOVER, BG_SURFACE,
    BORDER_SUBTLE, ERROR_RED, GREEN_GO, RADIUS_CARD, RADIUS_THUMB, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY,
};

const ROW_INNER_HEIGHT: f32 = 58.0;
const ROW_SPACING_Y: f32 = 6.0;
const ROW_HEIGHT: f32 = ROW_INNER_HEIGHT + ROW_SPACING_Y;

pub struct MainViewProps<'a> {
    pub active_tab: NavTab,
    pub artwork: &'a mut ArtworkCache,
    pub current_track_id: Option<u64>,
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
    pub is_authenticated: bool,
}

#[derive(Default)]
pub struct MainViewAction {
    pub submit_search: Option<String>,
    pub load_more_search: bool,
    pub play_track_in_list: Option<(usize, Vec<Track>)>,
    pub play_queue_index: Option<usize>,
    pub remove_queue_index: Option<usize>,
    pub clear_queue: bool,
    pub enqueue_track: Option<Track>,
    pub toggle_like: Option<(u64, bool)>,
    pub load_more_likes: bool,
    pub refresh_likes: bool,
    pub open_playlist: Option<u64>,
    pub close_playlist: bool,
    pub refresh_playlists: bool,
}

struct TrackListMeta {
    salt: &'static str,
    current_track_id: Option<u64>,
    is_playing: bool,
    is_queue_view: bool,
    reserve_footer: bool,
}

pub fn render_main_view(ctx: &egui::Context, mut props: MainViewProps<'_>) -> MainViewAction {
    let mut action = MainViewAction::default();

    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(BG_CANVAS)
                .inner_margin(egui::Margin::symmetric(20, 16)),
        )
        .show(ctx, |ui| match props.active_tab {
            NavTab::Search => render_search_tab(ctx, ui, &mut props, &mut action),
            NavTab::Likes => render_likes_tab(ctx, ui, &mut props, &mut action),
            NavTab::Playlists => render_playlists_tab(ctx, ui, &mut props, &mut action),
            NavTab::Queue => render_queue_tab(ctx, ui, &mut props, &mut action),
        });

    action
}

fn render_search_tab(
    ctx: &egui::Context,
    ui: &mut Ui,
    props: &mut MainViewProps<'_>,
    action: &mut MainViewAction,
) {
    ui.horizontal(|ui| {
        let input_w = (ui.available_width() - 96.0).max(160.0);
        let resp = ui.add(
            egui::TextEdit::singleline(props.search_query)
                .hint_text("Search tracks, artists, mixes...")
                .desired_width(input_w)
                .margin(egui::Margin::symmetric(12, 9)),
        );
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let clicked = ui
            .add_enabled(
                !props.search_busy && !props.search_query.trim().is_empty(),
                accent_button(RichText::new("Search").strong().color(Color32::WHITE))
                    .min_size(egui::vec2(84.0, 34.0)),
            )
            .clicked();

        if (enter || clicked) && !props.search_query.trim().is_empty() {
            action.submit_search = Some(props.search_query.clone());
        }
    });

    ui.add_space(10.0);

    if let Some(err) = props.search_error {
        ui.label(RichText::new(err).color(ERROR_RED));
        ui.add_space(6.0);
    }

    if props.search_busy && props.search_results.is_empty() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new("Searching SoundCloud...").color(TEXT_SECONDARY));
        });
        return;
    }

    if props.search_results.is_empty() {
        empty_placeholder(
            ui,
            "Search SoundCloud",
            "Type any track or artist name above and press Enter. Works even without signing in; add your oauth_token on the left for Go+ HQ 256kbps.",
        );
        return;
    }

    let meta = TrackListMeta {
        salt: "search_list",
        current_track_id: props.current_track_id,
        is_playing: props.is_playing,
        is_queue_view: false,
        reserve_footer: props.search_has_more,
    };
    render_virtual_track_list(ctx, ui, props.artwork, props.search_results, &meta, action);

    if props.search_has_more {
        ui.add_space(6.0);
        if ui
            .add_enabled(!props.search_busy, egui::Button::new("Load more results"))
            .clicked()
        {
            action.load_more_search = true;
        }
    }
}

fn render_likes_tab(
    ctx: &egui::Context,
    ui: &mut Ui,
    props: &mut MainViewProps<'_>,
    action: &mut MainViewAction,
) {
    if !props.is_authenticated {
        empty_placeholder(
            ui,
            "Likes require sign-in",
            "Paste your SoundCloud oauth_token in the bottom-left sidebar card to load your liked tracks.",
        );
        return;
    }

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("Liked Tracks ({})", props.likes_tracks.len()))
                .size(20.0)
                .strong()
                .color(TEXT_PRIMARY),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add_enabled(!props.likes_busy, egui::Button::new("Refresh"))
                .clicked()
            {
                action.refresh_likes = true;
            }
            if !props.likes_tracks.is_empty()
                && ui
                    .add(accent_button(
                        RichText::new("▶ Play All").strong().color(Color32::WHITE),
                    ))
                    .clicked()
            {
                action.play_track_in_list = Some((0, props.likes_tracks.to_vec()));
            }
        });
    });

    ui.add_space(6.0);
    ui.add(
        egui::TextEdit::singleline(props.likes_filter)
            .hint_text("Filter liked tracks...")
            .desired_width(260.0)
            .margin(egui::Margin::symmetric(10, 7)),
    );
    ui.add_space(8.0);

    if let Some(err) = props.likes_error {
        ui.label(RichText::new(err).color(ERROR_RED));
        ui.add_space(4.0);
    }

    if props.likes_busy && props.likes_tracks.is_empty() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new("Loading likes...").color(TEXT_SECONDARY));
        });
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
        empty_placeholder(
            ui,
            "No matching liked tracks",
            "Try clearing the filter or click Refresh.",
        );
        return;
    }

    let meta = TrackListMeta {
        salt: "likes_list",
        current_track_id: props.current_track_id,
        is_playing: props.is_playing,
        is_queue_view: false,
        reserve_footer: props.likes_has_more,
    };
    render_virtual_track_list(ctx, ui, props.artwork, &visible, &meta, action);

    if props.likes_has_more {
        ui.add_space(6.0);
        if ui
            .add_enabled(!props.likes_busy, egui::Button::new("Load more likes"))
            .clicked()
        {
            action.load_more_likes = true;
        }
    }
}

fn render_playlists_tab(
    ctx: &egui::Context,
    ui: &mut Ui,
    props: &mut MainViewProps<'_>,
    action: &mut MainViewAction,
) {
    if !props.is_authenticated {
        empty_placeholder(
            ui,
            "Playlists require sign-in",
            "Paste your SoundCloud oauth_token in the bottom-left sidebar card to browse your playlists.",
        );
        return;
    }

    if let Some(pl) = props.selected_playlist {
        ui.horizontal(|ui| {
            if ui.button("← Back").clicked() {
                action.close_playlist = true;
            }
            ui.add_space(6.0);
            ui.label(
                RichText::new(&pl.title)
                    .size(19.0)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.label(
                RichText::new(format!("• {} tracks", pl.tracks.len().max(pl.track_count)))
                    .size(13.0)
                    .color(TEXT_SECONDARY),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !pl.tracks.is_empty()
                    && ui
                        .add(accent_button(
                            RichText::new("▶ Play All").strong().color(Color32::WHITE),
                        ))
                        .clicked()
                {
                    action.play_track_in_list = Some((0, pl.tracks.clone()));
                }
            });
        });

        ui.add_space(10.0);
        if props.playlists_busy && pl.tracks.is_empty() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Loading playlist tracks...").color(TEXT_SECONDARY));
            });
            return;
        }
        let meta = TrackListMeta {
            salt: "playlist_tracks_list",
            current_track_id: props.current_track_id,
            is_playing: props.is_playing,
            is_queue_view: false,
            reserve_footer: false,
        };
        render_virtual_track_list(ctx, ui, props.artwork, &pl.tracks, &meta, action);
        return;
    }

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("Playlists ({})", props.playlists.len()))
                .size(20.0)
                .strong()
                .color(TEXT_PRIMARY),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add_enabled(!props.playlists_busy, egui::Button::new("Refresh"))
                .clicked()
            {
                action.refresh_playlists = true;
            }
        });
    });

    ui.add_space(8.0);
    if let Some(err) = props.playlists_error {
        ui.label(RichText::new(err).color(ERROR_RED));
        ui.add_space(4.0);
    }
    if props.playlists_busy && props.playlists.is_empty() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new("Loading playlists...").color(TEXT_SECONDARY));
        });
        return;
    }
    if props.playlists.is_empty() {
        empty_placeholder(
            ui,
            "No playlists yet",
            "Create or like playlists on SoundCloud, then click Refresh.",
        );
        return;
    }

    let playlists = props.playlists;
    let artwork = &mut *props.artwork;
    egui::ScrollArea::vertical()
        .id_salt("playlists_scroll")
        .show_rows(ui, ROW_HEIGHT, playlists.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = ROW_SPACING_Y;
            for idx in range {
                let pl = &playlists[idx];
                let width = ui.available_width();
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(width, ROW_INNER_HEIGHT), Sense::click());

                let fill = if resp.hovered() { BG_HOVER } else { BG_SURFACE };
                ui.painter().rect_filled(rect, RADIUS_CARD, fill);

                let thumb_rect = egui::Rect::from_min_size(
                    egui::pos2(rect.min.x + 8.0, rect.min.y + 6.0),
                    egui::vec2(46.0, 46.0),
                );
                paint_cover_thumb(ctx, ui, artwork, thumb_rect, pl.artwork_url.as_deref());

                ui.painter().text(
                    egui::pos2(thumb_rect.max.x + 12.0, rect.center().y - 9.0),
                    egui::Align2::LEFT_CENTER,
                    &pl.title,
                    egui::FontId::proportional(14.0),
                    TEXT_PRIMARY,
                );
                ui.painter().text(
                    egui::pos2(thumb_rect.max.x + 12.0, rect.center().y + 10.0),
                    egui::Align2::LEFT_CENTER,
                    format!("{} • {} tracks", pl.creator, pl.track_count),
                    egui::FontId::proportional(12.0),
                    TEXT_SECONDARY,
                );
                ui.painter().text(
                    egui::pos2(rect.max.x - 16.0, rect.center().y),
                    egui::Align2::RIGHT_CENTER,
                    "›",
                    egui::FontId::proportional(18.0),
                    TEXT_MUTED,
                );

                if resp.clicked() {
                    action.open_playlist = Some(pl.id);
                }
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
            RichText::new(format!("Queue ({})", props.queue.len()))
                .size(20.0)
                .strong()
                .color(TEXT_PRIMARY),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !props.queue.is_empty() && ui.button("Clear Queue").clicked() {
                action.clear_queue = true;
            }
        });
    });

    ui.add_space(10.0);
    if props.queue.is_empty() {
        empty_placeholder(
            ui,
            "Queue is empty",
            "Play any track or click + on a row to add tracks to your queue.",
        );
        return;
    }

    let meta = TrackListMeta {
        salt: "queue_list",
        current_track_id: props
            .current_track_id
            .or_else(|| props.queue_index.and_then(|i| props.queue.get(i).map(|t| t.id))),
        is_playing: props.is_playing,
        is_queue_view: true,
        reserve_footer: false,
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
    let footer_pad = if meta.reserve_footer { 40.0 } else { 4.0 };
    let list_height = (ui.available_height() - footer_pad).max(160.0);
    egui::ScrollArea::vertical()
        .id_salt(meta.salt)
        .max_height(list_height)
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
    let is_playing = meta.is_playing;
    let is_queue_view = meta.is_queue_view;
    let track = &all_tracks[idx];
    let is_active = meta.current_track_id == Some(track.id);
    let width = ui.available_width();
    let (row_rect, row_resp) =
        ui.allocate_exact_size(egui::vec2(width, ROW_INNER_HEIGHT), Sense::click());
    let hovered = row_resp.hovered() || ui.rect_contains_pointer(row_rect);

    let bg = if is_active {
        BG_ACTIVE_ROW
    } else if hovered {
        BG_HOVER
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(row_rect, RADIUS_CARD, bg);

    // Artwork thumbnail (46x46)
    let thumb_rect = egui::Rect::from_min_size(
        egui::pos2(row_rect.min.x + 8.0, row_rect.min.y + 6.0),
        egui::vec2(46.0, 46.0),
    );
    paint_cover_thumb(ctx, ui, artwork, thumb_rect, track.artwork_url.as_deref());

    if hovered || is_active {
        ui.painter().rect_filled(
            thumb_rect,
            RADIUS_THUMB,
            Color32::from_rgba_unmultiplied(0, 0, 0, 145),
        );
        let glyph = if is_active && is_playing { "❚❚" } else { "▶" };
        ui.painter().text(
            thumb_rect.center(),
            egui::Align2::CENTER_CENTER,
            glyph,
            egui::FontId::proportional(15.0),
            if is_active { ACCENT } else { Color32::WHITE },
        );
    }

    // Reserve right-side action & duration area
    let actions_w = 152.0;
    let text_left = thumb_rect.max.x + 12.0;
    let text_max_w = (row_rect.max.x - actions_w - text_left).max(80.0);

    // Title + optional Go+ pill
    let title_color = if is_active { ACCENT } else { TEXT_PRIMARY };
    let title_galley = ui.painter().layout(
        track.title.clone(),
        egui::FontId::proportional(14.0),
        title_color,
        text_max_w - if track.is_go_plus { 38.0 } else { 0.0 },
    );
    let title_pos = egui::pos2(text_left, row_rect.min.y + 12.0);
    ui.painter().galley(title_pos, title_galley.clone(), title_color);

    if track.is_go_plus {
        let badge_x =
            (title_pos.x + title_galley.size().x + 6.0).min(row_rect.max.x - actions_w - 30.0);
        let badge_rect = egui::Rect::from_min_size(
            egui::pos2(badge_x, row_rect.min.y + 13.0),
            egui::vec2(26.0, 15.0),
        );
        ui.painter()
            .rect_filled(badge_rect, CornerRadius::same(4), GREEN_GO.gamma_multiply(0.18));
        ui.painter().text(
            badge_rect.center(),
            egui::Align2::CENTER_CENTER,
            "Go+",
            egui::FontId::proportional(9.5),
            GREEN_GO,
        );
    }

    // Muted artist line
    let artist_galley = ui.painter().layout(
        track.artist.clone(),
        egui::FontId::proportional(12.2),
        TEXT_SECONDARY,
        text_max_w,
    );
    ui.painter().galley(
        egui::pos2(text_left, row_rect.min.y + 32.0),
        artist_galley,
        TEXT_SECONDARY,
    );

    // Duration
    ui.painter().text(
        egui::pos2(row_rect.max.x - 12.0, row_rect.center().y),
        egui::Align2::RIGHT_CENTER,
        format_duration_ms(track.duration_ms),
        egui::FontId::proportional(12.0),
        TEXT_MUTED,
    );

    // Interactive action buttons (visible on hover or if liked)
    let mut trigger_play = false;
    let mut consumed_by_button = false;

    let like_rect = egui::Rect::from_center_size(
        egui::pos2(row_rect.max.x - 74.0, row_rect.center().y),
        egui::vec2(28.0, 28.0),
    );
    let secondary_rect = egui::Rect::from_center_size(
        egui::pos2(row_rect.max.x - 106.0, row_rect.center().y),
        egui::vec2(28.0, 28.0),
    );
    let play_btn_rect = egui::Rect::from_center_size(
        egui::pos2(row_rect.max.x - 138.0, row_rect.center().y),
        egui::vec2(28.0, 28.0),
    );

    if hovered || track.liked {
        let like_resp =
            ui.interact(like_rect, ui.id().with(("like", track.id, idx)), Sense::click());
        let like_col = if track.liked {
            ACCENT
        } else if like_resp.hovered() {
            TEXT_PRIMARY
        } else {
            TEXT_MUTED
        };
        if like_resp.hovered() {
            ui.painter()
                .rect_filled(like_rect, CornerRadius::same(6), BG_SURFACE);
        }
        ui.painter().text(
            like_rect.center(),
            egui::Align2::CENTER_CENTER,
            "♥",
            egui::FontId::proportional(14.0),
            like_col,
        );
        if like_resp.clicked() {
            action.toggle_like = Some((track.id, !track.liked));
            consumed_by_button = true;
        }
    }

    if hovered {
        let sec_resp = ui.interact(
            secondary_rect,
            ui.id().with(("sec", track.id, idx)),
            Sense::click(),
        );
        if sec_resp.hovered() {
            ui.painter()
                .rect_filled(secondary_rect, CornerRadius::same(6), BG_SURFACE);
        }
        ui.painter().text(
            secondary_rect.center(),
            egui::Align2::CENTER_CENTER,
            if is_queue_view { "✕" } else { "+" },
            egui::FontId::proportional(14.0),
            if sec_resp.hovered() {
                TEXT_PRIMARY
            } else {
                TEXT_SECONDARY
            },
        );
        if sec_resp.clicked() {
            if is_queue_view {
                action.remove_queue_index = Some(idx);
            } else {
                action.enqueue_track = Some(track.clone());
            }
            consumed_by_button = true;
        }

        let play_resp = ui.interact(
            play_btn_rect,
            ui.id().with(("play", track.id, idx)),
            Sense::click(),
        );
        if play_resp.hovered() {
            ui.painter()
                .circle_filled(play_btn_rect.center(), 13.0, ACCENT);
        }
        ui.painter().text(
            play_btn_rect.center(),
            egui::Align2::CENTER_CENTER,
            "▶",
            egui::FontId::proportional(12.0),
            Color32::WHITE,
        );
        if play_resp.clicked() {
            trigger_play = true;
        }
    }

    // Prevent row click from firing if the pointer clicked the Like or +Queue/Remove button.
    let pointer_in_non_play_btn = row_resp.interact_pointer_pos().is_some_and(|p| {
        ((hovered || track.liked) && like_rect.contains(p))
            || (hovered && secondary_rect.contains(p))
    });

    if trigger_play || (row_resp.clicked() && !consumed_by_button && !pointer_in_non_play_btn) {
        if is_queue_view {
            action.play_queue_index = Some(idx);
        } else {
            action.play_track_in_list = Some((idx, all_tracks.to_vec()));
        }
    }
}

pub fn paint_cover_thumb(
    ctx: &egui::Context,
    ui: &Ui,
    artwork: &mut ArtworkCache,
    rect: egui::Rect,
    url: Option<&str>,
) {
    if let Some(u) = url {
        if let Some(tex) = artwork.get_or_request(ctx, u) {
            egui::Image::new(tex)
                .corner_radius(RADIUS_THUMB)
                .paint_at(ui, rect);
            return;
        }
    }
    ui.painter()
        .rect_filled(rect, RADIUS_THUMB, Color32::from_rgb(36, 36, 36));
    ui.painter().rect_stroke(
        rect,
        RADIUS_THUMB,
        Stroke::new(1.0_f32, BORDER_SUBTLE),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "♪",
        egui::FontId::proportional(16.0),
        TEXT_MUTED,
    );
}

fn empty_placeholder(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.add_space(42.0);
    ui.vertical_centered(|ui| {
        ui.label(
            RichText::new(title)
                .size(18.0)
                .strong()
                .color(TEXT_PRIMARY),
        );
        ui.add_space(6.0);
        ui.label(RichText::new(subtitle).size(13.0).color(TEXT_SECONDARY));
    });
}
