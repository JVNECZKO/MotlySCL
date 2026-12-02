use egui::{pos2, vec2, Align2, Color32, CornerRadius, Rect, Sense, Stroke, Ui};

use crate::artwork::ArtworkCache;
use crate::models::{NavTab, Playlist, User};
use crate::ui::icons;
use crate::ui::theme::{
    anim_bool, bold, glass, lerp_color, regular, semibold, with_alpha, ACCENT, GLASS_SIDEBAR,
    GREEN_GO, RADIUS_PANEL, RADIUS_ROW, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::ui::widgets::{paint_cover_thumb, paint_elided_text, pill_button, soft_shadow};

pub struct SidebarProps<'a> {
    pub active_tab: &'a mut NavTab,
    pub now_playing_open: bool,
    pub artwork: &'a mut ArtworkCache,
    pub user: Option<&'a User>,
    pub playlists: &'a [Playlist],
    pub selected_playlist_id: Option<u64>,
    pub likes_count: usize,
    pub queue_count: usize,
    pub ambient: Color32,
}

#[derive(Default)]
pub struct SidebarAction {
    pub tab_clicked: Option<NavTab>,
    pub open_playlist: Option<u64>,
    pub open_account_modal: bool,
}

pub fn render_sidebar(ctx: &egui::Context, mut props: SidebarProps<'_>) -> SidebarAction {
    let mut action = SidebarAction::default();

    egui::SidePanel::left("sidebar")
        .exact_width(250.0)
        .resizable(false)
        .frame(
            egui::Frame::new()
                .fill(Color32::TRANSPARENT)
                .inner_margin(egui::Margin {
                    left: 10,
                    top: 10,
                    right: 4,
                    bottom: 0,
                }),
        )
        .show(ctx, |ui| {
            let panel_rect = ui.available_rect_before_wrap();
            soft_shadow(ui.painter(), panel_rect, 16.0, 20.0, 0.34);
            ui.painter()
                .rect_filled(panel_rect, RADIUS_PANEL, GLASS_SIDEBAR);
            // Subtle ambient top tint inside sidebar glass
            let tint_rect = Rect::from_min_size(panel_rect.min, vec2(panel_rect.width(), 120.0));
            crate::ui::widgets::vgradient(
                ui.painter(),
                tint_rect,
                with_alpha(props.ambient, 0.10),
                Color32::TRANSPARENT,
            );
            ui.painter().rect_stroke(
                panel_rect,
                RADIUS_PANEL,
                Stroke::new(1.0_f32, glass(0.10)),
                egui::StrokeKind::Inside,
            );

            let inner = panel_rect.shrink2(vec2(12.0, 14.0));
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(inner)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            child.set_clip_rect(inner);
            render_sidebar_contents(ctx, &mut child, &mut props, &mut action);
        });

    action
}

fn render_sidebar_contents(
    ctx: &egui::Context,
    ui: &mut Ui,
    props: &mut SidebarProps<'_>,
    action: &mut SidebarAction,
) {
    // ── 1. Brand Header ─────────────────────────────────────────────────────
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        let (badge_rect, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
        soft_shadow(ui.painter(), badge_rect, 10.0, 12.0, 0.35);
        icons::brand_emblem(ui.painter(), badge_rect);

        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(
                egui::RichText::new("MotlySCL")
                    .font(bold(16.5))
                    .color(TEXT_PRIMARY),
            );
            ui.label(
                egui::RichText::new("Native Rust · Go+")
                    .font(regular(10.8))
                    .color(TEXT_MUTED),
            );
        });
    });

    ui.add_space(16.0);

    // ── 2. Primary Navigation ───────────────────────────────────────────────
    let selected_tab = if props.now_playing_open {
        None
    } else {
        Some(*props.active_tab)
    };
    ui.spacing_mut().item_spacing.y = 3.0;

    if nav_row(
        ui,
        "nav_search",
        "Search",
        selected_tab == Some(NavTab::Search),
        None,
        |p, c, col| icons::search(p, c, 17.0, col),
    ) {
        *props.active_tab = NavTab::Search;
        action.tab_clicked = Some(NavTab::Search);
    }
    if nav_row(
        ui,
        "nav_likes",
        "Liked Tracks",
        selected_tab == Some(NavTab::Likes),
        (props.likes_count > 0).then_some(props.likes_count),
        |p, c, col| icons::heart(p, c, 16.5, selected_tab == Some(NavTab::Likes), col),
    ) {
        *props.active_tab = NavTab::Likes;
        action.tab_clicked = Some(NavTab::Likes);
    }
    if nav_row(
        ui,
        "nav_playlists",
        "Playlists",
        selected_tab == Some(NavTab::Playlists) && props.selected_playlist_id.is_none(),
        (!props.playlists.is_empty()).then_some(props.playlists.len()),
        |p, c, col| icons::library(p, c, 16.5, col),
    ) {
        *props.active_tab = NavTab::Playlists;
        action.tab_clicked = Some(NavTab::Playlists);
    }
    if nav_row(
        ui,
        "nav_queue",
        "Queue",
        selected_tab == Some(NavTab::Queue),
        (props.queue_count > 0).then_some(props.queue_count),
        |p, c, col| icons::queue(p, c, 17.0, col),
    ) {
        *props.active_tab = NavTab::Queue;
        action.tab_clicked = Some(NavTab::Queue);
    }

    // ── 3. Divider + Quick Playlists List (just like ytm-rs & soundcloud_mod) ─
    ui.add_space(10.0);
    let (div, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(div, 0.0, glass(0.08));
    ui.add_space(10.0);

    let bottom_card_h = 62.0;
    let scroll_h = (ui.available_height() - bottom_card_h - 10.0).max(40.0);

    ui.allocate_ui(vec2(ui.available_width(), scroll_h), |ui| {
        if props.user.is_some() {
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("YOUR PLAYLISTS")
                        .font(semibold(10.5))
                        .color(TEXT_MUTED),
                );
            });
            ui.add_space(6.0);

            if props.playlists.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("No playlists loaded")
                            .font(regular(12.0))
                            .color(TEXT_MUTED),
                    );
                });
            } else {
                egui::ScrollArea::vertical()
                    .id_salt("sidebar_playlists")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        for pl in props.playlists {
                            let active = !props.now_playing_open
                                && *props.active_tab == NavTab::Playlists
                                && props.selected_playlist_id == Some(pl.id);
                            let (rect, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 44.0),
                                Sense::click(),
                            );
                            if !ui.is_rect_visible(rect) {
                                continue;
                            }
                            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                            let h = anim_bool(
                                ctx,
                                ui.id().with(("sb_pl", pl.id)),
                                resp.hovered(),
                                0.14,
                            );

                            if active || h > 0.01 {
                                let fill = if active {
                                    with_alpha(ACCENT, 0.18 + 0.04 * h)
                                } else {
                                    glass(0.07 * h)
                                };
                                ui.painter().rect_filled(rect, RADIUS_ROW, fill);
                            }

                            let thumb = Rect::from_min_size(
                                pos2(rect.left() + 6.0, rect.center().y - 16.0),
                                vec2(32.0, 32.0),
                            );
                            paint_cover_thumb(
                                ctx,
                                ui,
                                props.artwork,
                                thumb,
                                6.0,
                                pl.artwork_url.as_deref(),
                                1.0,
                            );

                            let text_x = thumb.right() + 9.0;
                            let text_w = (rect.right() - text_x - 6.0).max(40.0);
                            paint_elided_text(
                                ui,
                                pos2(text_x, rect.top() + 7.0),
                                &pl.title,
                                if active { semibold(12.5) } else { regular(12.5) },
                                if active { ACCENT } else { TEXT_PRIMARY },
                                text_w,
                            );
                            paint_elided_text(
                                ui,
                                pos2(text_x, rect.top() + 23.0),
                                &format!("{} tracks", pl.track_count),
                                regular(11.0),
                                TEXT_MUTED,
                                text_w,
                            );

                            if resp.clicked() {
                                action.open_playlist = Some(pl.id);
                            }
                        }
                    });
            }
        } else {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Go+ HQ & Library")
                            .font(semibold(13.0))
                            .color(TEXT_PRIMARY),
                    );
                    ui.add_space(3.0);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(
                                "Sign in with your SoundCloud oauth_token to unlock Likes, Playlists, and 256kbps AAC.",
                            )
                            .font(regular(11.8))
                            .color(TEXT_SECONDARY),
                        )
                        .wrap(),
                    );
                    ui.add_space(10.0);
                    if pill_button(ui, "sb_signin_cta", "Sign In", true, 32.0).clicked() {
                        action.open_account_modal = true;
                    }
                });
            });
        }
    });

    // ── 4. Compact Bottom Account Glass Pill ────────────────────────────────
    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
        let (card_rect, resp) =
            ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let h = anim_bool(ctx, ui.id().with("sb_account_card"), resp.hovered(), 0.14);

        ui.painter()
            .rect_filled(card_rect, CornerRadius::same(12), glass(0.055 + 0.045 * h));
        ui.painter().rect_stroke(
            card_rect,
            CornerRadius::same(12),
            Stroke::new(1.0_f32, glass(0.10 + 0.08 * h)),
            egui::StrokeKind::Inside,
        );

        let avatar_c = pos2(card_rect.left() + 24.0, card_rect.center().y);
        ui.painter().circle_filled(
            avatar_c,
            14.0,
            if props.user.is_some() {
                with_alpha(ACCENT, 0.24)
            } else {
                glass(0.10)
            },
        );
        icons::user(
            ui.painter(),
            avatar_c,
            15.0,
            if props.user.is_some() {
                ACCENT
            } else {
                TEXT_SECONDARY
            },
        );

        if let Some(profile) = props.user {
            let text_x = card_rect.left() + 46.0;
            let badge_w = 38.0;
            let name_w = (card_rect.right() - text_x - badge_w - 10.0).max(40.0);
            paint_elided_text(
                ui,
                pos2(text_x, card_rect.top() + 9.0),
                &profile.username,
                semibold(13.0),
                TEXT_PRIMARY,
                name_w,
            );
            paint_elided_text(
                ui,
                pos2(text_x, card_rect.top() + 26.0),
                if profile.is_go_plus {
                    "Go+ Active · Settings"
                } else {
                    "Account & HQ Settings"
                },
                regular(11.0),
                TEXT_MUTED,
                name_w + 18.0,
            );

            let (badge_txt, badge_col) = if profile.is_go_plus {
                ("Go+", GREEN_GO)
            } else {
                ("Free", TEXT_SECONDARY)
            };
            let badge_rect = Rect::from_center_size(
                pos2(card_rect.right() - 24.0, card_rect.center().y),
                vec2(32.0, 18.0),
            );
            ui.painter().rect_filled(
                badge_rect,
                CornerRadius::same(6),
                with_alpha(badge_col, 0.18),
            );
            ui.painter().text(
                badge_rect.center(),
                Align2::CENTER_CENTER,
                badge_txt,
                semibold(10.0),
                badge_col,
            );
        } else {
            let text_x = card_rect.left() + 46.0;
            ui.painter().text(
                pos2(text_x, card_rect.top() + 16.0),
                Align2::LEFT_CENTER,
                "Sign In / Token",
                semibold(13.0),
                TEXT_PRIMARY,
            );
            ui.painter().text(
                pos2(text_x, card_rect.top() + 33.0),
                Align2::LEFT_CENTER,
                "Connect SoundCloud OAuth",
                regular(11.0),
                TEXT_MUTED,
            );
        }

        if resp.clicked() {
            action.open_account_modal = true;
        }
    });
}

fn nav_row(
    ui: &mut Ui,
    id_salt: &str,
    label: &str,
    selected: bool,
    badge: Option<usize>,
    draw_icon: impl FnOnce(&egui::Painter, egui::Pos2, Color32),
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let h = anim_bool(ui.ctx(), ui.id().with((id_salt, "h")), resp.hovered(), 0.14);
    let s = anim_bool(ui.ctx(), ui.id().with((id_salt, "s")), selected, 0.18);

    if h > 0.01 || s > 0.01 {
        let base_hover = glass(0.075 * h);
        let sel_fill = with_alpha(ACCENT, 0.18 * s);
        ui.painter().rect_filled(rect, RADIUS_ROW, base_hover);
        if s > 0.01 {
            ui.painter().rect_filled(rect, RADIUS_ROW, sel_fill);
            ui.painter().rect_stroke(
                rect,
                RADIUS_ROW,
                Stroke::new(1.0_f32, with_alpha(ACCENT, 0.25 * s)),
                egui::StrokeKind::Inside,
            );
        }
    }

    if s > 0.05 {
        let bar_h = 18.0 * s;
        let bar = Rect::from_center_size(pos2(rect.left() + 4.5, rect.center().y), vec2(3.0, bar_h));
        ui.painter().rect_filled(bar, 1.5, ACCENT);
    }

    let icon_col = lerp_color(
        lerp_color(TEXT_SECONDARY, TEXT_PRIMARY, h),
        ACCENT,
        s,
    );
    let text_col = lerp_color(TEXT_SECONDARY, Color32::WHITE, (h + s).min(1.0));

    draw_icon(ui.painter(), pos2(rect.left() + 24.0, rect.center().y), icon_col);
    ui.painter().text(
        pos2(rect.left() + 44.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        if selected { semibold(13.8) } else { regular(13.8) },
        text_col,
    );

    if let Some(count) = badge {
        let badge_txt = count.to_string();
        let pill = Rect::from_center_size(
            pos2(rect.right() - 22.0, rect.center().y),
            vec2((badge_txt.len() as f32 * 7.0 + 12.0).max(24.0), 19.0),
        );
        ui.painter().rect_filled(
            pill,
            CornerRadius::same(9),
            if selected {
                with_alpha(ACCENT, 0.25)
            } else {
                glass(0.07)
            },
        );
        ui.painter().text(
            pill.center(),
            Align2::CENTER_CENTER,
            badge_txt,
            semibold(10.5),
            if selected { ACCENT } else { TEXT_MUTED },
        );
    }

    resp.clicked()
}
