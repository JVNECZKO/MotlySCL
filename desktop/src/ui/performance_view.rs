//! Modular Performance & Feature Toggles Settings tab:
//! - Preserves ALL features enabled by default (`Full Experience`).
//! - Gives low-RAM / battery-conscious users a 1-click **Ultra-Lite Mode** or granular
//!   per-module switches that take effect immediately, release RAM/GPU buffers, and remain OFF
//!   permanently across restarts until explicitly re-enabled.

use egui::{pos2, vec2, Color32, CornerRadius, Sense, Ui};

use crate::config::{AppConfig, ArtworkMode};
use crate::i18n::{perf_custom_status_label, tr};
use crate::ui::settings_view::{section_card, setting_toggle_row, SettingsAction};
use crate::ui::theme::{semibold, with_alpha, GREEN_GO, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::ui::widgets::{card_divider, chip_toggle, pill_button};

pub fn render_performance_tab(
    ui: &mut Ui,
    action: &mut SettingsAction,
    config: &mut AppConfig,
    accent: Color32,
) {
    let lang = config.language;
    let s = tr(lang);

    // ── Card 1: 1-Click Ultra-Lite Profile & Status ──────────────────────────
    section_card(ui, s.perf_mode_title, s.perf_mode_sub, |ui| {
        let disabled_cnt = config.disabled_feature_count();
        let (status_text, status_col) = if config.is_ultra_lite() {
            (s.perf_status_lite.to_string(), accent)
        } else if disabled_cnt == 0 {
            (s.perf_status_full.to_string(), GREEN_GO)
        } else {
            (perf_custom_status_label(lang, disabled_cnt), accent)
        };

        let g = ui
            .painter()
            .layout_no_wrap(status_text, semibold(11.5), status_col);
        let bw = g.size().x + 20.0;
        let (badge_rect, _) = ui.allocate_exact_size(vec2(bw, 24.0), Sense::hover());
        ui.painter().rect_filled(
            badge_rect,
            CornerRadius::same(12),
            with_alpha(status_col, 0.16),
        );
        ui.painter().galley(
            pos2(badge_rect.left() + 10.0, badge_rect.center().y - g.size().y * 0.5),
            g,
            status_col,
        );

        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            if pill_button(ui, s.perf_enable_ultra_lite, !config.is_ultra_lite(), accent)
                .clicked()
            {
                config.apply_ultra_lite();
                action.features_changed = true;
                action.trim_ram_now = true;
                action.ultra_lite_toast = true;
                action.config_changed = true;
            }
            if disabled_cnt > 0
                && pill_button(ui, s.perf_restore_defaults, false, accent).clicked()
            {
                config.restore_all_features();
                action.features_changed = true;
                action.features_restored_toast = true;
                action.config_changed = true;
            }
        });
    });

    // ── Card 2: Direct RAM & GPU Memory Savers ───────────────────────────────
    section_card(ui, s.perf_visual_card_title, s.perf_visual_card_sub, |ui| {
        if setting_toggle_row(
            ui,
            "perf_backdrop_effects",
            s.perf_backdrop_title,
            s.perf_backdrop_sub,
            &mut config.enable_backdrop_effects,
            accent,
        ) {
            action.features_changed = true;
            action.trim_ram_now = !config.enable_backdrop_effects;
            action.config_changed = true;
        }

        card_divider(ui);

        ui.label(
            egui::RichText::new(s.perf_artwork_title)
                .font(semibold(13.5))
                .color(TEXT_PRIMARY),
        );
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(s.perf_artwork_sub)
                    .font(crate::ui::theme::regular(12.0))
                    .color(TEXT_SECONDARY),
            )
            .wrap(),
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            for mode in ArtworkMode::ALL {
                if chip_toggle(ui, mode.label(lang), config.artwork_mode == mode, accent).clicked()
                    && config.artwork_mode != mode
                {
                    config.artwork_mode = mode;
                    action.features_changed = true;
                    action.trim_ram_now = mode != ArtworkMode::Full;
                    action.config_changed = true;
                }
            }
        });

        card_divider(ui);

        if setting_toggle_row(
            ui,
            "perf_cjk_fonts",
            s.perf_cjk_title,
            s.perf_cjk_sub,
            &mut config.enable_cjk_fonts,
            accent,
        ) {
            action.features_changed = true;
            action.trim_ram_now = !config.enable_cjk_fonts;
            action.config_changed = true;
        }
    });

    // ── Card 3: Optional Feature Modules (Hide UI & Free Buffers) ───────────
    section_card(ui, s.perf_modules_card_title, s.perf_modules_card_sub, |ui| {
        if setting_toggle_row(
            ui,
            "perf_discover",
            s.perf_discover_title,
            s.perf_discover_sub,
            &mut config.enable_discover,
            accent,
        ) {
            action.features_changed = true;
            action.trim_ram_now = !config.enable_discover;
            action.config_changed = true;
        }

        card_divider(ui);

        if setting_toggle_row(
            ui,
            "perf_lyrics",
            s.perf_lyrics_title,
            s.perf_lyrics_sub,
            &mut config.enable_lyrics,
            accent,
        ) {
            action.features_changed = true;
            action.trim_ram_now = !config.enable_lyrics;
            action.config_changed = true;
        }

        card_divider(ui);

        if setting_toggle_row(
            ui,
            "perf_dsp",
            s.perf_dsp_title,
            s.perf_dsp_sub,
            &mut config.enable_dsp,
            accent,
        ) {
            action.features_changed = true;
            action.trim_ram_now = !config.enable_dsp;
            action.config_changed = true;
        }

        card_divider(ui);

        if setting_toggle_row(
            ui,
            "perf_mini_import",
            s.perf_extras_title,
            s.perf_extras_sub,
            &mut config.enable_miniplayer_and_import,
            accent,
        ) {
            action.features_changed = true;
            action.config_changed = true;
        }
    });
}
