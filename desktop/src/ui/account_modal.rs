use egui::{vec2, Align2, Color32, CornerRadius, Id, Order, Rect, Sense, Stroke};

use crate::models::User;
use crate::ui::icons;
use crate::ui::theme::{
    anim_bool, bold, glass, regular, semibold, shade, with_alpha, ACCENT, ERROR_RED, GLASS_MODAL,
    GREEN_GO, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::ui::widgets::{pill_button, soft_shadow};

pub struct AccountModalProps<'a> {
    pub user: Option<&'a User>,
    pub token_input: &'a mut String,
    pub auth_busy: bool,
    pub auth_error: Option<&'a str>,
    pub prefer_hq: &'a mut bool,
    pub config_path_hint: &'a str,
}

#[derive(Default)]
pub struct AccountModalAction {
    pub close: bool,
    pub sign_in_token: Option<String>,
    pub logout: bool,
    pub refresh_library: bool,
    pub prefer_hq_changed: Option<bool>,
}

pub fn render_account_modal(
    ctx: &egui::Context,
    props: AccountModalProps<'_>,
) -> AccountModalAction {
    let mut action = AccountModalAction::default();
    let screen = ctx.content_rect();

    // ESC closes the modal cleanly
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        action.close = true;
    }

    // Dimmed backdrop scrim catching clicks outside the glass modal
    egui::Area::new(Id::new("account_modal_scrim"))
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (_, scrim_resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(screen, 0.0, shade(0.58));
            if scrim_resp.clicked() {
                action.close = true;
            }
        });

    let modal_w = 456.0_f32.min(screen.width() - 40.0);
    let modal_h = if props.user.is_some() { 300.0 } else { 378.0 };
    let modal_rect = Rect::from_center_size(screen.center(), vec2(modal_w, modal_h));

    egui::Area::new(Id::new("account_modal_card"))
        .order(Order::Foreground)
        .fixed_pos(modal_rect.min)
        .show(ctx, |ui| {
            let (card_rect, _) = ui.allocate_exact_size(modal_rect.size(), Sense::click());
            soft_shadow(ui.painter(), card_rect, 20.0, 32.0, 0.62);
            ui.painter()
                .rect_filled(card_rect, CornerRadius::same(20), GLASS_MODAL);
            ui.painter().rect_stroke(
                card_rect,
                CornerRadius::same(20),
                Stroke::new(1.0_f32, glass(0.16)),
                egui::StrokeKind::Inside,
            );

            let inner = card_rect.shrink2(vec2(24.0, 22.0));
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(inner)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            let ui = &mut child;

            // Header row with close button
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(if props.user.is_some() {
                        "Account & Audio Quality"
                    } else {
                        "Sign In to SoundCloud"
                    })
                    .font(bold(18.0))
                    .color(TEXT_PRIMARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (x_rect, x_resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                    let x_resp = x_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    let xh = anim_bool(ctx, x_resp.id.with("h"), x_resp.hovered(), 0.12);
                    if xh > 0.01 {
                        ui.painter()
                            .circle_filled(x_rect.center(), 14.0, glass(0.12 * xh));
                    }
                    icons::close_x(
                        ui.painter(),
                        x_rect.center(),
                        13.0,
                        if x_resp.hovered() {
                            Color32::WHITE
                        } else {
                            TEXT_SECONDARY
                        },
                    );
                    if x_resp.clicked() {
                        action.close = true;
                    }
                });
            });

            ui.add_space(12.0);

            if let Some(profile) = props.user {
                // Signed-in profile card
                egui::Frame::new()
                    .fill(glass(0.055))
                    .corner_radius(CornerRadius::same(14))
                    .stroke(Stroke::new(1.0_f32, glass(0.10)))
                    .inner_margin(egui::Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let (av, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                            ui.painter()
                                .circle_filled(av.center(), 20.0, with_alpha(ACCENT, 0.22));
                            icons::user(ui.painter(), av.center(), 20.0, ACCENT);
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(
                                    egui::RichText::new(&profile.username)
                                        .font(semibold(15.0))
                                        .color(TEXT_PRIMARY),
                                );
                                let sub = profile
                                    .subscription_plan
                                    .as_deref()
                                    .unwrap_or(if profile.is_go_plus {
                                        "SoundCloud Go+"
                                    } else {
                                        "SoundCloud Free"
                                    });
                                ui.label(
                                    egui::RichText::new(sub)
                                        .font(regular(12.0))
                                        .color(TEXT_SECONDARY),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let (txt, col) = if profile.is_go_plus {
                                        ("Go+ HQ", GREEN_GO)
                                    } else {
                                        ("Standard", TEXT_SECONDARY)
                                    };
                                    let (b_rect, _) =
                                        ui.allocate_exact_size(vec2(64.0, 22.0), Sense::hover());
                                    ui.painter().rect_filled(
                                        b_rect,
                                        CornerRadius::same(11),
                                        with_alpha(col, 0.18),
                                    );
                                    ui.painter().text(
                                        b_rect.center(),
                                        Align2::CENTER_CENTER,
                                        txt,
                                        semibold(11.0),
                                        col,
                                    );
                                },
                            );
                        });
                    });

                ui.add_space(14.0);
                if ui
                    .checkbox(props.prefer_hq, "Prefer SoundCloud Go+ HQ (256kbps AAC)")
                    .changed()
                {
                    action.prefer_hq_changed = Some(*props.prefer_hq);
                }

                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    if pill_button(ui, "modal_sync", "Sync Library", true, 34.0).clicked() {
                        action.refresh_library = true;
                        action.close = true;
                    }
                    ui.add_space(6.0);
                    if pill_button(ui, "modal_logout", "Sign Out", false, 34.0).clicked() {
                        action.logout = true;
                    }
                });
            } else {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(
                            "MotlySCL connects directly to api-v2.soundcloud.com with zero intermediary servers. Paste your oauth_token below:",
                        )
                        .font(regular(12.5))
                        .color(TEXT_SECONDARY),
                    )
                    .wrap(),
                );
                ui.add_space(10.0);

                // Quick F12 guide pill box
                egui::Frame::new()
                    .fill(glass(0.045))
                    .corner_radius(CornerRadius::same(12))
                    .stroke(Stroke::new(1.0_f32, glass(0.08)))
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            egui::RichText::new("How to get oauth_token (F12):")
                                .font(semibold(11.8))
                                .color(TEXT_PRIMARY),
                        );
                        ui.label(
                            egui::RichText::new(
                                "1. Open soundcloud.com -> press F12 -> Application -> Cookies\n2. Copy the value of 'oauth_token' (or Network -> Authorization: OAuth ...)",
                            )
                            .font(regular(11.2))
                            .color(TEXT_SECONDARY),
                        );
                    });

                ui.add_space(12.0);
                let mut enter_pressed = false;
                egui::Frame::new()
                    .fill(glass(0.07))
                    .corner_radius(CornerRadius::same(12))
                    .stroke(Stroke::new(1.0_f32, glass(0.14)))
                    .inner_margin(egui::Margin::symmetric(12, 9))
                    .show(ui, |ui| {
                        let resp = ui.add_enabled(
                            !props.auth_busy,
                            egui::TextEdit::singleline(props.token_input)
                                .frame(false)
                                .password(true)
                                .hint_text("Paste oauth_token (2-xxxxxx-...)")
                                .desired_width(f32::INFINITY),
                        );
                        enter_pressed =
                            resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    });

                ui.add_space(10.0);
                if ui
                    .checkbox(props.prefer_hq, "Prefer SoundCloud Go+ HQ (256kbps AAC)")
                    .changed()
                {
                    action.prefer_hq_changed = Some(*props.prefer_hq);
                }

                if let Some(err) = props.auth_error {
                    ui.add_space(6.0);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(err)
                                .font(regular(12.0))
                                .color(ERROR_RED),
                        )
                        .wrap(),
                    );
                }

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let label = if props.auth_busy {
                        "Verifying..."
                    } else {
                        "Sign In"
                    };
                    let can_submit = !props.auth_busy && !props.token_input.trim().is_empty();
                    ui.add_enabled_ui(can_submit, |ui| {
                        if pill_button(ui, "modal_signin_submit", label, true, 34.0).clicked()
                            || (enter_pressed && can_submit)
                        {
                            action.sign_in_token = Some(props.token_input.clone());
                        }
                    });
                    ui.add_space(6.0);
                    if pill_button(ui, "modal_cancel", "Cancel", false, 34.0).clicked() {
                        action.close = true;
                    }
                });
            }

            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!("Config: {}", props.config_path_hint))
                            .font(regular(10.5))
                            .color(TEXT_MUTED),
                    )
                    .truncate(),
                );
            });
        });

    action
}
