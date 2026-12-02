use egui::{Align, Color32, CornerRadius, Layout, RichText, Sense, Stroke, Ui};

use crate::models::{NavTab, User};
use crate::ui::theme::{
    accent_button, ACCENT, ACCENT_SOFT, BG_HOVER, BG_SIDEBAR, BG_SURFACE, BORDER_SUBTLE,
    ERROR_RED, GREEN_GO, RADIUS_CARD, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};

pub struct SidebarProps<'a> {
    pub active_tab: &'a mut NavTab,
    pub user: Option<&'a User>,
    pub token_input: &'a mut String,
    pub auth_busy: bool,
    pub auth_error: Option<&'a str>,
    pub prefer_hq: &'a mut bool,
    pub likes_count: usize,
    pub queue_count: usize,
    pub config_path_hint: &'a str,
}

pub struct SidebarAction {
    pub sign_in_token: Option<String>,
    pub logout: bool,
    pub refresh_library: bool,
    pub prefer_hq_changed: Option<bool>,
}

pub fn render_sidebar(ctx: &egui::Context, props: SidebarProps<'_>) -> SidebarAction {
    let mut action = SidebarAction {
        sign_in_token: None,
        logout: false,
        refresh_library: false,
        prefer_hq_changed: None,
    };

    egui::SidePanel::left("sidebar")
        .exact_width(236.0)
        .resizable(false)
        .frame(
            egui::Frame::new()
                .fill(BG_SIDEBAR)
                .inner_margin(egui::Margin::symmetric(14, 16))
                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE)),
        )
        .show(ctx, |ui| {
            // 1. Brand header
            ui.horizontal(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(30.0, 30.0), Sense::hover());
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(8), ACCENT);
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "♫",
                    egui::FontId::proportional(16.0),
                    Color32::WHITE,
                );
                ui.add_space(2.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(
                        RichText::new("MotlySCL")
                            .size(16.5)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new("Native Go+ Client")
                            .size(11.0)
                            .color(TEXT_MUTED),
                    );
                });
            });

            ui.add_space(18.0);

            // 2. Navigation Tabs
            nav_item(ui, props.active_tab, NavTab::Search, "🔍", "Search", None);
            nav_item(
                ui,
                props.active_tab,
                NavTab::Likes,
                "♥",
                "Likes",
                (props.likes_count > 0).then_some(props.likes_count),
            );
            nav_item(
                ui,
                props.active_tab,
                NavTab::Playlists,
                "☰",
                "Playlists",
                None,
            );
            nav_item(
                ui,
                props.active_tab,
                NavTab::Queue,
                "▶",
                "Queue",
                (props.queue_count > 0).then_some(props.queue_count),
            );

            // 3. Account & oauth_token panel docked cleanly at the bottom
            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                egui::Frame::new()
                    .fill(BG_SURFACE)
                    .corner_radius(RADIUS_CARD)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());

                        if let Some(profile) = props.user {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&profile.username)
                                        .size(13.5)
                                        .strong()
                                        .color(TEXT_PRIMARY),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let (badge_txt, badge_col) = if profile.is_go_plus {
                                        ("Go+", GREEN_GO)
                                    } else {
                                        ("Free", TEXT_SECONDARY)
                                    };
                                    egui::Frame::new()
                                        .fill(badge_col.gamma_multiply(0.18))
                                        .corner_radius(CornerRadius::same(5))
                                        .inner_margin(egui::Margin::symmetric(6, 2))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(badge_txt)
                                                    .size(10.5)
                                                    .strong()
                                                    .color(badge_col),
                                            );
                                        });
                                });
                            });

                            if let Some(ref plan) = profile.subscription_plan {
                                ui.label(RichText::new(plan).size(11.0).color(TEXT_MUTED));
                            }

                            ui.add_space(4.0);
                            if ui
                                .checkbox(props.prefer_hq, "Prefer Go+ HQ (256k)")
                                .changed()
                            {
                                action.prefer_hq_changed = Some(*props.prefer_hq);
                            }

                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if ui.button("Sync").clicked() {
                                    action.refresh_library = true;
                                }
                                if ui.button("Logout").clicked() {
                                    action.logout = true;
                                }
                            });
                        } else {
                            ui.label(
                                RichText::new("SoundCloud OAuth")
                                    .size(13.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new("Paste oauth_token cookie for Go+ HQ & library")
                                    .size(11.0)
                                    .color(TEXT_SECONDARY),
                            );
                            ui.add_space(4.0);

                            let edit = egui::TextEdit::singleline(props.token_input)
                                .password(true)
                                .hint_text("2-xxxxxx-...")
                                .desired_width(f32::INFINITY)
                                .margin(egui::Margin::symmetric(8, 7));
                            let resp = ui.add_enabled(!props.auth_busy, edit);
                            let enter_pressed =
                                resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

                            ui.add_space(4.0);
                            if ui
                                .checkbox(props.prefer_hq, "Prefer Go+ HQ (256k)")
                                .changed()
                            {
                                action.prefer_hq_changed = Some(*props.prefer_hq);
                            }

                            ui.add_space(4.0);
                            let btn_label = if props.auth_busy {
                                "Verifying..."
                            } else {
                                "Sign In"
                            };
                            let submit = ui
                                .add_enabled(
                                    !props.auth_busy && !props.token_input.trim().is_empty(),
                                    accent_button(
                                        RichText::new(btn_label).strong().color(Color32::WHITE),
                                    )
                                    .min_size(egui::vec2(ui.available_width(), 32.0)),
                                )
                                .clicked();

                            if (submit || enter_pressed) && !props.token_input.trim().is_empty() {
                                action.sign_in_token = Some(props.token_input.clone());
                            }

                            if let Some(err) = props.auth_error {
                                ui.add_space(4.0);
                                ui.label(RichText::new(err).size(11.0).color(ERROR_RED));
                            }

                            ui.add_space(2.0);
                            ui.label(
                                RichText::new(format!("Config: {}", props.config_path_hint))
                                    .size(10.0)
                                    .color(TEXT_MUTED),
                            )
                            .on_hover_text(format!("Saved locally at:\n{}", props.config_path_hint));
                        }
                    });
            });
        });

    action
}

fn nav_item(
    ui: &mut Ui,
    active_tab: &mut NavTab,
    target: NavTab,
    icon: &str,
    label: &str,
    badge: Option<usize>,
) {
    let selected = *active_tab == target;
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 38.0), Sense::click());

    let fill = if selected {
        ACCENT_SOFT
    } else if resp.hovered() {
        BG_HOVER
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, RADIUS_CARD, fill);

    if selected {
        let bar = egui::Rect::from_min_size(
            egui::pos2(rect.min.x + 4.0, rect.min.y + 8.0),
            egui::vec2(3.0, rect.height() - 16.0),
        );
        ui.painter()
            .rect_filled(bar, CornerRadius::same(2), ACCENT);
    }

    let icon_col = if selected { ACCENT } else { TEXT_SECONDARY };
    let text_col = if selected || resp.hovered() {
        TEXT_PRIMARY
    } else {
        TEXT_SECONDARY
    };

    ui.painter().text(
        egui::pos2(rect.min.x + 18.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        icon,
        egui::FontId::proportional(14.0),
        icon_col,
    );
    ui.painter().text(
        egui::pos2(rect.min.x + 42.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(14.0),
        text_col,
    );

    if let Some(count) = badge {
        ui.painter().text(
            egui::pos2(rect.max.x - 12.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            count.to_string(),
            egui::FontId::proportional(11.5),
            if selected { ACCENT } else { TEXT_MUTED },
        );
    }

    if resp.clicked() {
        *active_tab = target;
    }
}
