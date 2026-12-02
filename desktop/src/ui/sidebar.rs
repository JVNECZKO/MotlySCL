//! Seamless `ytm-rs`-style translucent sidebar with smooth icon-rail collapse,
//! crisp Lucide navigation icons, pinned playlists list, and bottom Settings entry.

use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Margin, Rect, ScrollArea, Sense, Stroke,
    Ui, Vec2,
};

use crate::artwork::ArtworkCache;
use crate::models::{NavTab, Playlist};
use crate::ui::icons::{
    paint_brand_mark, paint_heart, paint_lucide, LUCIDE_MENU, LUCIDE_PLAYLISTS, LUCIDE_QUEUE,
    LUCIDE_SEARCH, LUCIDE_SETTINGS,
};
use crate::ui::theme::{
    anim_bool, bold, ease_in_out, glass, lerp_color, regular, semibold, with_alpha,
    SURFACE_SIDEBAR, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::ui::widgets::{paint_artwork, text_elided};

pub const SIDEBAR_FULL_W: f32 = 234.0;
pub const SIDEBAR_RAIL_W: f32 = 68.0;

pub struct SidebarProps<'a> {
    pub active_tab: &'a mut NavTab,
    pub now_playing_open: bool,
    pub collapsed: &'a mut bool,
    pub artwork: &'a mut ArtworkCache,
    pub playlists: &'a [Playlist],
    pub selected_playlist_id: Option<u64>,
    pub likes_count: usize,
    pub queue_count: usize,
    pub accent: Color32,
    pub frameless: bool,
}

#[derive(Default)]
pub struct SidebarAction {
    pub tab_clicked: Option<NavTab>,
    pub open_playlist: Option<u64>,
    pub collapsed_changed: bool,
}

pub fn render_sidebar(ctx: &egui::Context, props: SidebarProps<'_>) -> SidebarAction {
    let mut action = SidebarAction::default();
    let t = ease_in_out(anim_bool(
        ctx,
        egui::Id::new("motly_sidebar_collapse"),
        *props.collapsed,
        0.22,
    ));
    let width = egui::lerp(SIDEBAR_FULL_W..=SIDEBAR_RAIL_W, t);
    let label_alpha = ((1.0 - t) * 1.6 - 0.6).clamp(0.0, 1.0);
    let is_rail = *props.collapsed;

    let frame = egui::Frame::NONE
        .fill(SURFACE_SIDEBAR)
        .inner_margin(Margin {
            left: 10,
            right: 10,
            top: 12,
            bottom: 10,
        });

    egui::SidePanel::left("motly_sidebar")
        .exact_width(width)
        .resizable(false)
        .frame(frame)
        .show_separator_line(false)
        .show(ctx, |ui| {
            let panel_rect = ui.max_rect().expand2(vec2(10.0, 12.0));
            // Single clean hairline separator on the right edge (no double divider!).
            ui.painter().vline(
                panel_rect.right() - 0.5,
                panel_rect.top()..=panel_rect.bottom(),
                Stroke::new(1.0_f32, glass(0.07)),
            );

            // Top drag zone inside sidebar for frameless window dragging
            crate::ui::titlebar::drag_area(
                ui,
                Rect::from_min_size(
                    pos2(panel_rect.left(), panel_rect.top()),
                    vec2(panel_rect.width(), crate::ui::titlebar::TITLEBAR_HEIGHT),
                ),
                "sidebar",
                props.frameless,
            );

            // ── Header: Collapse Button + MotlySCL Brand ─────────────────────
            let head_h = 34.0;
            let (head_rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), head_h), Sense::hover());
            let menu_center = pos2(head_rect.left() + 24.0, head_rect.center().y);
            let menu_rect = Rect::from_center_size(menu_center, vec2(36.0, 32.0));
            let menu_resp = ui
                .interact(menu_rect, ui.id().with("menu_toggle"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(if is_rail {
                    "Expand sidebar"
                } else {
                    "Collapse sidebar"
                });
            let mh = anim_bool(ctx, menu_resp.id.with("h"), menu_resp.hovered(), 0.14);
            if mh > 0.01 {
                ui.painter()
                    .circle_filled(menu_center, 16.0, glass(0.09 * mh));
            }
            paint_lucide(
                ctx,
                ui.painter(),
                LUCIDE_MENU,
                menu_center,
                18.0,
                lerp_color(TEXT_SECONDARY, TEXT_PRIMARY, mh),
            );
            if menu_resp.clicked() {
                *props.collapsed = !*props.collapsed;
                action.collapsed_changed = true;
            }

            if label_alpha > 0.02 {
                let logo_c = pos2(head_rect.left() + 60.0, head_rect.center().y);
                paint_brand_mark(
                    ui.painter(),
                    logo_c,
                    11.0,
                    with_alpha(props.accent, label_alpha),
                );
                ui.painter().text(
                    pos2(logo_c.x + 19.0, head_rect.center().y),
                    Align2::LEFT_CENTER,
                    "MotlySCL",
                    bold(16.5),
                    with_alpha(TEXT_PRIMARY, label_alpha),
                );
            }

            ui.add_space(16.0);

            // ── Primary Navigation Items ─────────────────────────────────────
            let nav_items = [
                (NavTab::Search, "Search", None),
                (
                    NavTab::Likes,
                    "Liked Tracks",
                    (props.likes_count > 0).then_some(props.likes_count),
                ),
                (
                    NavTab::Playlists,
                    "Playlists",
                    (!props.playlists.is_empty()).then_some(props.playlists.len()),
                ),
                (
                    NavTab::Queue,
                    "Queue",
                    (props.queue_count > 0).then_some(props.queue_count),
                ),
            ];

            for (tab, label, badge) in nav_items {
                let selected = !props.now_playing_open && *props.active_tab == tab;
                if render_nav_row(
                    ui,
                    tab,
                    label,
                    badge,
                    selected,
                    is_rail,
                    label_alpha,
                    props.accent,
                ) {
                    *props.active_tab = tab;
                    action.tab_clicked = Some(tab);
                }
            }

            ui.add_space(12.0);
            let (div, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
            ui.painter()
                .rect_filled(div.shrink2(vec2(4.0, 0.0)), 0.0, glass(0.07));
            ui.add_space(10.0);

            // Reserve space for the bottom Settings row with generous breathing room
            let bottom_reserve = 62.0;
            let list_h = (ui.available_height() - bottom_reserve).max(0.0);

            ui.allocate_ui(vec2(ui.available_width(), list_h), |ui| {
                if label_alpha > 0.02 && !props.playlists.is_empty() {
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new("PLAYLISTS")
                                .font(semibold(10.5))
                                .color(with_alpha(TEXT_MUTED, label_alpha)),
                        );
                    });
                    ui.add_space(4.0);
                }

                ScrollArea::vertical()
                    .id_salt("motly_sidebar_playlists")
                    .auto_shrink([false, false])
                    .min_scrolled_height(0.0)
                    .scroll_bar_visibility(if is_rail {
                        egui::scroll_area::ScrollBarVisibility::AlwaysHidden
                    } else {
                        egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded
                    })
                    .show(ui, |ui| {
                        for pl in props.playlists {
                            let selected = !props.now_playing_open
                                && *props.active_tab == NavTab::Playlists
                                && props.selected_playlist_id == Some(pl.id);
                            let (rect, mut resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 44.0),
                                Sense::click(),
                            );
                            if !ui.is_rect_visible(rect) {
                                continue;
                            }
                            resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                            if is_rail {
                                resp = resp.on_hover_text(&pl.title);
                            }
                            let h = anim_bool(ctx, resp.id.with("h"), resp.hovered(), 0.14);
                            if selected {
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(8),
                                    with_alpha(props.accent, 0.16),
                                );
                            } else if h > 0.01 {
                                ui.painter()
                                    .rect_filled(rect, CornerRadius::same(8), glass(0.06 * h));
                            }

                            let thumb = Rect::from_center_size(
                                pos2(rect.left() + 24.0, rect.center().y),
                                Vec2::splat(32.0),
                            );
                            paint_artwork(ui, props.artwork, pl.artwork_url.as_deref(), thumb, 6.0);

                            if label_alpha > 0.02 {
                                let tx = thumb.right() + 10.0;
                                let tw = (rect.right() - tx - 6.0).max(20.0);
                                text_elided(
                                    ui,
                                    pos2(tx, rect.center().y - 15.0),
                                    &pl.title,
                                    semibold(12.5),
                                    with_alpha(
                                        if selected { props.accent } else { TEXT_PRIMARY },
                                        label_alpha,
                                    ),
                                    tw,
                                );
                                text_elided(
                                    ui,
                                    pos2(tx, rect.center().y + 2.0),
                                    &format!("{} tracks", pl.track_count),
                                    regular(11.0),
                                    with_alpha(TEXT_MUTED, label_alpha),
                                    tw,
                                );
                            }

                            if resp.clicked() {
                                action.open_playlist = Some(pl.id);
                            }
                        }
                    });
            });

            // ── Bottom Pinned Settings Row (ytm-rs pattern, zero duplicate user pill!) ─
            ui.add_space(4.0);
            let (div2, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
            ui.painter()
                .rect_filled(div2.shrink2(vec2(4.0, 0.0)), 0.0, glass(0.07));
            ui.add_space(6.0);

            let settings_selected = !props.now_playing_open && *props.active_tab == NavTab::Settings;
            if render_nav_row(
                ui,
                NavTab::Settings,
                "Settings",
                None,
                settings_selected,
                is_rail,
                label_alpha,
                props.accent,
            ) {
                *props.active_tab = NavTab::Settings;
                action.tab_clicked = Some(NavTab::Settings);
            }
        });

    action
}

#[allow(clippy::too_many_arguments)]
fn render_nav_row(
    ui: &mut Ui,
    tab: NavTab,
    label: &str,
    badge: Option<usize>,
    selected: bool,
    is_rail: bool,
    label_alpha: f32,
    accent: Color32,
) -> bool {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
    resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if is_rail {
        resp = resp.on_hover_text(label);
    }

    let h = anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.14);
    let s = anim_bool(ui.ctx(), resp.id.with("s"), selected, 0.18);

    if h > 0.01 || s > 0.01 {
        let fill = lerp_color(glass(0.08 * h), glass(0.11 + 0.04 * h), s);
        ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
    }
    if s > 0.02 {
        let bar = Rect::from_center_size(
            pos2(rect.left() + 2.5, rect.center().y),
            vec2(3.0, 18.0 * s),
        );
        ui.painter().rect_filled(bar, CornerRadius::same(2), accent);
    }

    let icon_center = pos2(rect.left() + 24.0, rect.center().y);
    let icon_col = lerp_color(
        lerp_color(TEXT_SECONDARY, TEXT_PRIMARY, h),
        accent,
        s,
    );

    match tab {
        NavTab::Search => {
            paint_lucide(ui.ctx(), ui.painter(), LUCIDE_SEARCH, icon_center, 18.0, icon_col)
        }
        NavTab::Likes => {
            paint_heart(ui.ctx(), ui.painter(), icon_center, 16.5, selected, icon_col)
        }
        NavTab::Playlists => paint_lucide(
            ui.ctx(),
            ui.painter(),
            LUCIDE_PLAYLISTS,
            icon_center,
            18.0,
            icon_col,
        ),
        NavTab::Queue => {
            paint_lucide(ui.ctx(), ui.painter(), LUCIDE_QUEUE, icon_center, 18.0, icon_col)
        }
        NavTab::Settings => paint_lucide(
            ui.ctx(),
            ui.painter(),
            LUCIDE_SETTINGS,
            icon_center,
            18.0,
            icon_col,
        ),
    }

    if label_alpha > 0.02 {
        let fg = lerp_color(TEXT_SECONDARY, TEXT_PRIMARY, (h + s).min(1.0));
        ui.painter().text(
            pos2(rect.left() + 48.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            if selected { semibold(14.0) } else { regular(14.0) },
            with_alpha(fg, label_alpha),
        );

        if let Some(count) = badge {
            ui.painter().text(
                pos2(rect.right() - 10.0, rect.center().y),
                Align2::RIGHT_CENTER,
                count.to_string(),
                regular(11.5),
                with_alpha(TEXT_MUTED, label_alpha),
            );
        }
    }

    resp.clicked()
}
