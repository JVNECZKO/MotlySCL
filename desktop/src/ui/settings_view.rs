//! Comprehensive `ytm-rs` & `soundcloud_mod`-inspired Settings page:
//! - Audio & EQ (Output device selector, Go+ HQ toggle, Playback speed, 10-band RBJ Graphic EQ + live response curve + presets + Auto-Headroom)
//! - Appearance (Backdrop style, Brightness, Dynamic/Fixed Accent color, Row density, Frameless titlebar)
//! - Storage & Cache (Live disk usage, LRU ceiling, Clear Audio Cache)
//! - Account & General (Close-to-Tray, OAuth token login, Profile card, Sync Library, Sign Out)
//! - About & Diagnostics (Version, Native Rust architecture, config/crash log paths, MIT attribution)

use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Id, Rect, ScrollArea, Sense, Shape,
    Stroke, StrokeKind, Ui,
};

use crate::audio::eq::{preset_name, response_db, BANDS, BAND_LABELS, MAX_DB, PRESETS};
use crate::config::{AccentMode, AppConfig, BackdropStyle};
use crate::models::{SettingsTab, User};
use crate::ui::icons::{paint_brand_mark, paint_lucide, LUCIDE_REFRESH, LUCIDE_SPEAKER};
use crate::ui::theme::{
    bold, glass, lerp_color, regular, semibold, with_alpha, ACCENT, ERROR_RED, GREEN_GO,
    TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::ui::widgets::{
    chip_toggle, paint_liquid_glass_card, paint_spinner, pill_button, toggle_switch,
};

pub struct SettingsViewProps<'a> {
    pub active_tab: &'a mut SettingsTab,
    pub config: &'a mut AppConfig,
    pub output_devices: &'a [String],
    pub cache_bytes: u64,
    pub cache_tracks: usize,
    pub user: Option<&'a User>,
    pub token_input: &'a mut String,
    pub auth_busy: bool,
    pub auth_error: Option<&'a str>,
    pub oauth_waiting_url: Option<&'a str>,
    pub has_session_auth: bool,
    pub cfg_path: &'a str,
    pub cache_path: &'a str,
    pub crash_log_path: &'a str,
    pub accent: Color32,
    pub time: f64,
}

#[derive(Default)]
pub struct SettingsAction {
    pub config_changed: bool,
    pub eq_changed: bool,
    pub speed_changed: Option<f32>,
    pub output_device_changed: Option<Option<String>>,
    pub refresh_devices: bool,
    pub clear_cache: bool,
    pub refresh_cache_stats: bool,
    pub start_browser_oauth: bool,
    pub cancel_browser_oauth: bool,
    pub import_browser_cookie: bool,
    pub sign_in_token: Option<String>,
    pub logout: bool,
    pub refresh_library: bool,
    pub open_external_url: Option<String>,
    pub copy_text: Option<String>,
    pub view_my_profile: Option<u64>,
}

pub fn render_settings_view(ui: &mut Ui, props: SettingsViewProps<'_>) -> SettingsAction {
    let mut action = SettingsAction::default();

    ui.add_space(8.0);
    ui.label(
        egui::RichText::new("Settings")
            .font(bold(24.0))
            .color(TEXT_PRIMARY),
    );
    ui.add_space(12.0);

    // ── Section Tabs ─────────────────────────────────────────────────────────
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let tabs = [
            (SettingsTab::Audio, "Audio"),
            (SettingsTab::Equalizer, "Equalizer"),
            (SettingsTab::Appearance, "Appearance"),
            (SettingsTab::Storage, "Storage & Cache"),
            (SettingsTab::Account, "Account & General"),
            (SettingsTab::About, "About"),
        ];
        for (tab, label) in tabs {
            if chip_toggle(ui, label, *props.active_tab == tab, props.accent).clicked() {
                *props.active_tab = tab;
                if tab == SettingsTab::Audio {
                    action.refresh_devices = true;
                } else if tab == SettingsTab::Storage {
                    action.refresh_cache_stats = true;
                }
            }
        }
    });

    ui.add_space(14.0);

    ScrollArea::vertical()
        .id_salt(("motly_settings_scroll", *props.active_tab as u8))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let max_w = ui.available_width().min(780.0);
            ui.set_max_width(max_w);

            match *props.active_tab {
                SettingsTab::Audio => {
                    render_audio_tab(ui, &mut action, props.config, props.output_devices, props.accent)
                }
                SettingsTab::Equalizer => {
                    render_equalizer_tab(ui, &mut action, props.config, props.accent)
                }
                SettingsTab::Appearance => {
                    render_appearance_tab(ui, &mut action, props.config, props.accent)
                }
                SettingsTab::Storage => render_storage_tab(
                    ui,
                    &mut action,
                    props.config,
                    props.cache_bytes,
                    props.cache_tracks,
                    props.cache_path,
                    props.accent,
                ),
                SettingsTab::Account => render_account_tab(
                    ui,
                    &mut action,
                    props.config,
                    props.user,
                    props.token_input,
                    props.auth_busy,
                    props.auth_error,
                    props.oauth_waiting_url,
                    props.has_session_auth,
                    props.accent,
                    props.time,
                ),
                SettingsTab::About => render_about_tab(
                    ui,
                    props.cfg_path,
                    props.cache_path,
                    props.crash_log_path,
                    props.accent,
                ),
            }
            ui.add_space(28.0);
        });

    action
}

fn section_card(ui: &mut Ui, title: &str, subtitle: &str, add_contents: impl FnOnce(&mut Ui)) {
    let resp = egui::Frame::NONE
        .fill(Color32::TRANSPARENT)
        .inner_margin(egui::Margin::same(18))
        .show(ui, |ui| {
            let panel_rect = ui.max_rect().expand(18.0);
            paint_liquid_glass_card(ui.painter(), panel_rect, 16, 0.20, None);
            ui.set_width(ui.available_width());
            if !title.is_empty() {
                ui.label(
                    egui::RichText::new(title)
                        .font(semibold(15.0))
                        .color(TEXT_PRIMARY),
                );
                if !subtitle.is_empty() {
                    ui.add_space(2.0);
                    ui.label(
                        egui::RichText::new(subtitle)
                            .font(regular(12.5))
                            .color(TEXT_SECONDARY),
                    );
                }
                ui.add_space(12.0);
            }
            add_contents(ui);
        });
    let _ = resp;
    ui.add_space(14.0);
}

fn render_audio_tab(
    ui: &mut Ui,
    action: &mut SettingsAction,
    config: &mut AppConfig,
    output_devices: &[String],
    accent: Color32,
) {
    // ── Output Device ────────────────────────────────────────────────────────
    section_card(
        ui,
        "Audio Output Device",
        "Switch soundcards or headphones live without restarting playback.",
        |ui| {
            ui.horizontal(|ui| {
                let current_label = config
                    .output_device
                    .as_deref()
                    .unwrap_or("System Default");

                egui::ComboBox::from_id_salt("motly_output_device_combo")
                    .width((ui.available_width() - 48.0).clamp(200.0, 420.0))
                    .selected_text(current_label)
                    .show_ui(ui, |ui| {
                        let is_def = config.output_device.is_none();
                        if ui.selectable_label(is_def, "System Default").clicked() && !is_def {
                            config.output_device = None;
                            action.output_device_changed = Some(None);
                            action.config_changed = true;
                        }
                        for name in output_devices {
                            let selected = config.output_device.as_deref() == Some(name.as_str());
                            if ui.selectable_label(selected, name).clicked() && !selected {
                                config.output_device = Some(name.clone());
                                action.output_device_changed = Some(Some(name.clone()));
                                action.config_changed = true;
                            }
                        }
                    });

                let (r, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                let resp = resp
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("Rescan audio output devices");
                ui.painter().circle_filled(
                    r.center(),
                    15.0,
                    glass(if resp.hovered() { 0.14 } else { 0.07 }),
                );
                paint_lucide(ui.ctx(), ui.painter(), LUCIDE_REFRESH, r.center(), 15.0, TEXT_PRIMARY);
                if resp.clicked() {
                    action.refresh_devices = true;
                }
            });

            if output_devices.is_empty() {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let (ir, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                    paint_lucide(ui.ctx(), ui.painter(), LUCIDE_SPEAKER, ir.center(), 14.0, TEXT_MUTED);
                    ui.label(
                        egui::RichText::new("Using active OS default audio endpoint.")
                            .font(regular(12.0))
                            .color(TEXT_MUTED),
                    );
                });
            }
        },
    );

    // ── Streaming Quality & Playback Speed ───────────────────────────────────
    section_card(
        ui,
        "Streaming Quality & Speed",
        "Control SoundCloud Go+ 256kbps AAC preference and real-time playback rate.",
        |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Prefer SoundCloud Go+ HQ (256kbps AAC)")
                            .font(semibold(13.5))
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        egui::RichText::new(
                            "Requests high-bitrate AAC streams whenever your account supports them.",
                        )
                        .font(regular(12.0))
                        .color(TEXT_SECONDARY),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if toggle_switch(ui, "prefer_hq", &mut config.prefer_hq, accent) {
                        action.config_changed = true;
                    }
                });
            });

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Go+ DRM Fallback Stream (AAC / M4A)")
                            .font(semibold(13.5))
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        egui::RichText::new(
                            "Automatically resolves compatible Go+ CDN or duration-matched fallback audio when tracks use Widevine/PlayReady CENC.",
                        )
                        .font(regular(12.0))
                        .color(TEXT_SECONDARY),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if toggle_switch(ui, "drm_fallback", &mut config.enable_drm_fallback, accent) {
                        action.config_changed = true;
                    }
                });
            });

            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("Playback Speed: {:.2}×", config.playback_speed))
                        .font(semibold(13.5))
                        .color(TEXT_PRIMARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    for &preset in &[2.0f32, 1.5, 1.25, 1.0, 0.75] {
                        let active = (config.playback_speed - preset).abs() < 0.01;
                        if chip_toggle(ui, &format!("{preset:.2}×"), active, accent).clicked() {
                            config.playback_speed = preset;
                            action.speed_changed = Some(preset);
                            action.config_changed = true;
                        }
                    }
                });
            });
            ui.add_space(6.0);
            let mut spd = config.playback_speed;
            ui.style_mut().spacing.slider_width = (ui.available_width() - 8.0).max(160.0);
            let slider = ui.add(
                egui::Slider::new(&mut spd, 0.5..=2.0)
                    .step_by(0.05)
                    .show_value(false),
            );
            if slider.changed() {
                config.playback_speed = spd;
                action.speed_changed = Some(spd);
            }
            if slider.drag_stopped() {
                action.config_changed = true;
            }
        },
    );
}

fn render_equalizer_tab(
    ui: &mut Ui,
    action: &mut SettingsAction,
    config: &mut AppConfig,
    accent: Color32,
) {
    // ── 10-Band Graphic Equalizer ────────────────────────────────────────────
    section_card(
        ui,
        "10-Band Graphic Equalizer",
        "Pure-Rust RBJ biquad filter bank applied live with zero restart and click-free gliding.",
        |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Enable Equalizer")
                        .font(semibold(13.5))
                        .color(TEXT_PRIMARY),
                );
                if toggle_switch(ui, "eq_enabled", &mut config.eq_enabled, accent) {
                    action.eq_changed = true;
                    action.config_changed = true;
                }
                ui.add_space(20.0);
                ui.label(
                    egui::RichText::new("Auto-Headroom (Anti-Clip)")
                        .font(regular(13.0))
                        .color(TEXT_SECONDARY),
                );
                if toggle_switch(ui, "eq_noclip", &mut config.eq_no_clip, accent) {
                    action.eq_changed = true;
                    action.config_changed = true;
                }
            });

            ui.add_space(12.0);
            // Preset chips
            let cur_preset = preset_name(&config.eq_gains);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for (name, preset_gains) in PRESETS {
                    let selected = cur_preset == Some(name);
                    if chip_toggle(ui, name, selected, accent).clicked() {
                        config.eq_gains = preset_gains;
                        if name != "Flat" {
                            config.eq_enabled = true;
                        }
                        action.eq_changed = true;
                        action.config_changed = true;
                    }
                }
            });

            ui.add_space(14.0);
            // Live Frequency Response Curve Canvas
            let graph_w = ui.available_width();
            let (graph_rect, _) = ui.allocate_exact_size(vec2(graph_w, 92.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(graph_rect, CornerRadius::same(10), Color32::from_rgba_premultiplied(8, 8, 12, 130));
            p.rect_stroke(graph_rect, CornerRadius::same(10), Stroke::new(1.0_f32, glass(0.08)), StrokeKind::Inside);

            // 0 dB center line + +/- 6 dB guides
            for db in [-6.0f32, 0.0, 6.0] {
                let y = graph_rect.center().y - (db / MAX_DB) * (graph_rect.height() * 0.42);
                p.hline(
                    graph_rect.left() + 8.0..=graph_rect.right() - 8.0,
                    y,
                    Stroke::new(1.0_f32, glass(if db == 0.0 { 0.16 } else { 0.06 })),
                );
            }

            let active_gains = if config.eq_enabled {
                config.eq_gains
            } else {
                [0.0; 10]
            };
            let curve_col = if config.eq_enabled {
                accent
            } else {
                TEXT_MUTED
            };
            let steps = 72;
            let mut pts = Vec::with_capacity(steps + 1);
            let f_min = 24.0f32;
            let f_max = 18_500.0f32;
            for k in 0..=steps {
                let frac = k as f32 / steps as f32;
                let freq = f_min * (f_max / f_min).powf(frac);
                let db = response_db(&active_gains, freq).clamp(-MAX_DB, MAX_DB);
                let x = egui::lerp((graph_rect.left() + 10.0)..=(graph_rect.right() - 10.0), frac);
                let y = graph_rect.center().y - (db / MAX_DB) * (graph_rect.height() * 0.42);
                pts.push(pos2(x, y));
            }
            p.add(Shape::line(pts, Stroke::new(2.2_f32, curve_col)));

            // Band center dots
            for (i, &hz) in BANDS.iter().enumerate() {
                let frac = (hz / f_min).ln() / (f_max / f_min).ln();
                let x = egui::lerp((graph_rect.left() + 10.0)..=(graph_rect.right() - 10.0), frac);
                let y = graph_rect.center().y
                    - (active_gains[i] / MAX_DB) * (graph_rect.height() * 0.42);
                p.circle_filled(pos2(x, y), 3.5, curve_col);
            }

            ui.add_space(12.0);
            // 10 Interactive Vertical Band Sliders
            let col_w = (ui.available_width() / 10.0).max(40.0);
            let slider_h = 128.0;
            let (sliders_rect, _) = ui.allocate_exact_size(
                vec2(ui.available_width(), slider_h + 38.0),
                Sense::hover(),
            );

            for i in 0..10 {
                let col_x = sliders_rect.left() + (i as f32 + 0.5) * col_w;
                let track_rect = Rect::from_center_size(
                    pos2(col_x, sliders_rect.top() + 18.0 + slider_h * 0.5),
                    vec2(26.0, slider_h),
                );
                let resp = ui
                    .interact(track_rect, Id::new(("motly_eq_band", i)), Sense::click_and_drag())
                    .on_hover_cursor(CursorIcon::ResizeVertical);

                if resp.double_clicked() {
                    config.eq_gains[i] = 0.0;
                    action.eq_changed = true;
                    action.config_changed = true;
                } else if let Some(ptr) = resp.interact_pointer_pos() {
                    if resp.dragged() || resp.clicked() {
                        let norm = 1.0 - ((ptr.y - track_rect.top()) / slider_h).clamp(0.0, 1.0);
                        let raw_db = (norm * 2.0 - 1.0) * MAX_DB;
                        let snapped = (raw_db * 2.0).round() * 0.5;
                        if (config.eq_gains[i] - snapped).abs() > 0.01 {
                            config.eq_gains[i] = snapped;
                            if !config.eq_enabled {
                                config.eq_enabled = true;
                            }
                            action.eq_changed = true;
                        }
                    }
                }
                if resp.drag_stopped() || resp.clicked() {
                    action.config_changed = true;
                }

                let gain = config.eq_gains[i];
                let rail = Rect::from_center_size(track_rect.center(), vec2(4.0, slider_h));
                ui.painter()
                    .rect_filled(rail, CornerRadius::same(2), glass(0.12));

                let mid_y = track_rect.center().y;
                let knob_y = mid_y - (gain / MAX_DB) * (slider_h * 0.5);
                let active_fill = if config.eq_enabled { accent } else { TEXT_MUTED };
                let fill_rect = Rect::from_min_max(
                    pos2(rail.left(), knob_y.min(mid_y)),
                    pos2(rail.right(), knob_y.max(mid_y)),
                );
                ui.painter()
                    .rect_filled(fill_rect, CornerRadius::same(2), active_fill);
                ui.painter().circle_filled(
                    pos2(col_x, knob_y),
                    if resp.hovered() || resp.dragged() { 7.0 } else { 5.5 },
                    if config.eq_enabled { Color32::WHITE } else { TEXT_SECONDARY },
                );

                // dB readout top, frequency bottom
                ui.painter().text(
                    pos2(col_x, sliders_rect.top() + 6.0),
                    Align2::CENTER_CENTER,
                    if gain > 0.0 {
                        format!("+{gain:.0}")
                    } else {
                        format!("{gain:.0}")
                    },
                    regular(10.5),
                    if gain.abs() > 0.05 && config.eq_enabled {
                        TEXT_PRIMARY
                    } else {
                        TEXT_MUTED
                    },
                );
                ui.painter().text(
                    pos2(col_x, sliders_rect.bottom() - 8.0),
                    Align2::CENTER_CENTER,
                    BAND_LABELS[i],
                    semibold(11.0),
                    TEXT_SECONDARY,
                );
            }
        },
    );
}

fn render_appearance_tab(
    ui: &mut Ui,
    action: &mut SettingsAction,
    config: &mut AppConfig,
    accent: Color32,
) {
    section_card(
        ui,
        "Backdrop Style",
        "Choose between GPU Kawarp blurred cover art or ultra-low-power static themes.",
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                for style in BackdropStyle::ALL {
                    if chip_toggle(ui, style.label(), config.backdrop_style == style, accent)
                        .clicked()
                    {
                        config.backdrop_style = style;
                        action.config_changed = true;
                    }
                }
            });

            ui.add_space(14.0);
            ui.label(
                egui::RichText::new(format!(
                    "Backdrop Brightness: {}%",
                    (config.bg_brightness * 100.0).round() as i32
                ))
                .font(semibold(13.0))
                .color(TEXT_PRIMARY),
            );
            ui.add_space(4.0);
            ui.style_mut().spacing.slider_width = (ui.available_width() - 8.0).max(160.0);
            let s = ui.add(
                egui::Slider::new(&mut config.bg_brightness, 0.4..=1.6)
                    .step_by(0.05)
                    .show_value(false),
            );
            if s.drag_stopped() || s.clicked() {
                action.config_changed = true;
            }
        },
    );

    section_card(
        ui,
        "Accent Color",
        "Automatically adapt to the active track cover or pin a fixed accent color.",
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                for mode in AccentMode::ALL {
                    let swatch_col = mode
                        .fixed_rgb()
                        .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                        .unwrap_or(accent);
                    if chip_toggle(ui, mode.label(), config.accent_mode == mode, swatch_col)
                        .clicked()
                    {
                        config.accent_mode = mode;
                        action.config_changed = true;
                    }
                }
            });
        },
    );

    section_card(
        ui,
        "Interface Density & Window Chrome",
        "Tune track list compactness and custom frameless window header.",
        |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Compact Track Rows")
                            .font(semibold(13.5))
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        egui::RichText::new("Fit more tracks on screen with tighter 48px row height.")
                            .font(regular(12.0))
                            .color(TEXT_SECONDARY),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if toggle_switch(ui, "compact_rows", &mut config.compact_rows, accent) {
                        action.config_changed = true;
                    }
                });
            });

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Frameless Integrated Titlebar")
                            .font(semibold(13.5))
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        egui::RichText::new(
                            "Replaces the OS titlebar with integrated window controls (takes effect on next launch).",
                        )
                        .font(regular(12.0))
                        .color(TEXT_SECONDARY),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if toggle_switch(ui, "frameless_tb", &mut config.frameless_titlebar, accent) {
                        action.config_changed = true;
                    }
                });
            });
        },
    );
}

fn render_storage_tab(
    ui: &mut Ui,
    action: &mut SettingsAction,
    config: &mut AppConfig,
    cache_bytes: u64,
    cache_tracks: usize,
    cache_path: &str,
    accent: Color32,
) {
    let mb = cache_bytes as f64 / (1024.0 * 1024.0);
    section_card(
        ui,
        "Streaming Audio Disk Cache",
        "Tracks stream through disk cache so RAM stays flat without buffering full audio files.",
        |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(format!("{mb:.1} MB used  ·  {cache_tracks} cached tracks"))
                            .font(semibold(15.0))
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        egui::RichText::new(format!("Folder: {cache_path}"))
                            .font(regular(12.0))
                            .color(TEXT_MUTED),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if pill_button(ui, "Clear Cache", false, accent).clicked() {
                        action.clear_cache = true;
                    }
                });
            });

            ui.add_space(14.0);
            ui.label(
                egui::RichText::new("Maximum Disk Cache Limit (LRU)")
                    .font(semibold(13.0))
                    .color(TEXT_PRIMARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                for &limit in &[100u64, 250, 500, 1000] {
                    let lbl = if limit >= 1000 {
                        "1 GB".to_string()
                    } else {
                        format!("{limit} MB")
                    };
                    if chip_toggle(ui, &lbl, config.audio_cache_limit_mb == limit, accent).clicked()
                    {
                        config.audio_cache_limit_mb = limit;
                        action.config_changed = true;
                    }
                }
            });
        },
    );
}

#[allow(clippy::too_many_arguments)]
fn render_account_tab(
    ui: &mut Ui,
    action: &mut SettingsAction,
    config: &mut AppConfig,
    user: Option<&User>,
    token_input: &mut String,
    auth_busy: bool,
    auth_error: Option<&str>,
    oauth_waiting_url: Option<&str>,
    has_session_auth: bool,
    accent: Color32,
    time: f64,
) {
    section_card(
        ui,
        "SoundCloud Account",
        "Sign in with 1-click SoundCloud browser authorization (Allow API), auto-import Firefox cookies, or paste your oauth_token directly.",
        |ui| {
            if let Some(u) = user {
                ui.horizontal(|ui| {
                    let (av, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                    ui.painter().circle_filled(
                        av.center(),
                        22.0,
                        lerp_color(accent, Color32::BLACK, 0.35),
                    );
                    let init = u
                        .username
                        .chars()
                        .next()
                        .unwrap_or('S')
                        .to_uppercase()
                        .to_string();
                    ui.painter().text(
                        av.center(),
                        Align2::CENTER_CENTER,
                        init,
                        bold(18.0),
                        Color32::WHITE,
                    );
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new(&u.username)
                                .font(semibold(15.5))
                                .color(TEXT_PRIMARY),
                        );
                        let plan = u
                            .subscription_plan
                            .as_deref()
                            .unwrap_or(if u.is_go_plus {
                                "SoundCloud Go+"
                            } else {
                                "Standard Account"
                            });
                        let mode_tag = if config.oauth_token.is_some() {
                            "Direct api-v2"
                        } else if has_session_auth {
                            "Browser OAuth Allow"
                        } else {
                            "Signed In"
                        };
                        ui.label(
                            egui::RichText::new(format!("{plan}  ·  {mode_tag}"))
                                .font(regular(12.5))
                                .color(if u.is_go_plus { GREEN_GO } else { TEXT_SECONDARY }),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if pill_button(ui, "Sign Out", false, accent).clicked() {
                            action.logout = true;
                        }
                        if pill_button(ui, "Sync Library", true, accent).clicked() {
                            action.refresh_library = true;
                        }
                        if pill_button(ui, "View Profile", false, accent).clicked() {
                            action.view_my_profile = Some(u.id);
                        }
                    });
                });
            } else {
                // 1. One-click OAuth Allow Login (soundcloud_mod style)
                ui.horizontal(|ui| {
                    if let Some(auth_url) = oauth_waiting_url {
                        let (sr, _) = ui.allocate_exact_size(egui::Vec2::splat(24.0), Sense::hover());
                        paint_spinner(ui.painter(), sr.center(), 9.0, time, accent);
                        ui.label(
                            egui::RichText::new("Waiting for SoundCloud Allow confirmation in your browser...")
                                .font(semibold(13.0))
                                .color(TEXT_PRIMARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if pill_button(ui, "Cancel", false, accent).clicked() {
                                action.cancel_browser_oauth = true;
                            }
                            if pill_button(ui, "Copy Link", false, accent).clicked() {
                                action.copy_text = Some(auth_url.to_string());
                            }
                            if pill_button(ui, "Open Link", true, accent).clicked() {
                                action.open_external_url = Some(auth_url.to_string());
                            }
                        });
                    } else {
                        if pill_button(
                            ui,
                            if auth_busy {
                                "Connecting..."
                            } else {
                                "Sign in with SoundCloud (Browser Allow)"
                            },
                            true,
                            accent,
                        )
                        .clicked()
                            && !auth_busy
                        {
                            action.start_browser_oauth = true;
                        }

                        if pill_button(ui, "Auto-Import Firefox Cookie", false, accent).clicked()
                            && !auth_busy
                        {
                            action.import_browser_cookie = true;
                        }
                    }
                });

                ui.add_space(12.0);
                ui.label(
                    egui::RichText::new(
                        "Or paste oauth_token, Cookie header, cURL command, or JSON (F12 -> Cookies -> oauth_token):",
                    )
                    .font(regular(12.0))
                    .color(TEXT_SECONDARY),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let box_w = (ui.available_width() - 108.0).max(180.0);
                    let (tr, tclick) = ui.allocate_exact_size(vec2(box_w, 34.0), Sense::click());
                    let tclick = tclick.on_hover_cursor(CursorIcon::Text);
                    let tid = Id::new("motly_oauth_input");
                    let t_foc = ui.ctx().memory(|m| m.has_focus(tid));
                    ui.painter().rect_filled(
                        tr,
                        CornerRadius::same(8),
                        glass(if t_foc { 0.11 } else { 0.065 }),
                    );
                    ui.painter().rect_stroke(
                        tr,
                        CornerRadius::same(8),
                        Stroke::new(
                            1.0_f32,
                            if t_foc { with_alpha(accent, 0.72) } else { glass(0.10) },
                        ),
                        StrokeKind::Inside,
                    );
                    let t_inner = tr.shrink2(vec2(10.0, 5.0));
                    let edit = ui.put(
                        t_inner,
                        egui::TextEdit::singleline(token_input)
                            .id(tid)
                            .frame(false)
                            .password(true)
                            .font(regular(13.0))
                            .hint_text(
                                egui::RichText::new("2-xxxxxx-xxxxxxxx-xxxxxxxxxxxxxx")
                                    .font(regular(13.0))
                                    .color(TEXT_MUTED),
                            ),
                    );
                    if tclick.clicked() {
                        edit.request_focus();
                    }
                    let submit = pill_button(
                        ui,
                        if auth_busy { "Verifying..." } else { "Sign In" },
                        false,
                        accent,
                    )
                    .clicked()
                        || (edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                    if submit && !auth_busy && !token_input.trim().is_empty() {
                        action.sign_in_token = Some(token_input.clone());
                    }
                });
                if let Some(err) = auth_error {
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(err)
                            .font(regular(12.5))
                            .color(ERROR_RED),
                    );
                }
            }
        },
    );

    section_card(
        ui,
        "System Tray & Window Behavior",
        "Keep music playing in the background at near-zero CPU when closing the window.",
        |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Minimize to System Tray on Close")
                            .font(semibold(13.5))
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        egui::RichText::new(
                            "Clicking the close button hides MotlySCL to the system tray instead of exiting.",
                        )
                        .font(regular(12.0))
                        .color(TEXT_SECONDARY),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if toggle_switch(ui, "close_to_tray", &mut config.close_to_tray, accent) {
                        action.config_changed = true;
                    }
                });
            });
        },
    );
}

fn render_about_tab(
    ui: &mut Ui,
    cfg_path: &str,
    cache_path: &str,
    crash_log_path: &str,
    accent: Color32,
) {
    section_card(ui, "", "", |ui| {
        ui.horizontal(|ui| {
            let (mr, _) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::hover());
            ui.painter()
                .rect_filled(mr, CornerRadius::same(12), with_alpha(ACCENT, 0.14));
            paint_brand_mark(ui.painter(), mr.center(), 15.0, accent);
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new(format!("MotlySCL v{}", env!("CARGO_PKG_VERSION")))
                        .font(bold(18.0))
                        .color(TEXT_PRIMARY),
                );
                ui.label(
                    egui::RichText::new(
                        "Ultra-lightweight pure Native Rust SoundCloud client for Windows with Go+ HQ support.",
                    )
                    .font(regular(13.0))
                    .color(TEXT_SECONDARY),
                );
            });
        });
        ui.add_space(12.0);
        ui.label(
            egui::RichText::new(
                "Engine: winit + glutin + egui_glow (OpenGL) + rodio/symphonia + rustls (zero Electron, zero WebView2).",
            )
            .font(regular(12.5))
            .color(TEXT_SECONDARY),
        );
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(format!("Config file: {cfg_path}"))
                .font(regular(12.0))
                .color(TEXT_MUTED),
        );
        ui.label(
            egui::RichText::new(format!("Audio cache: {cache_path}"))
                .font(regular(12.0))
                .color(TEXT_MUTED),
        );
        ui.label(
            egui::RichText::new(format!("Crash log:   {crash_log_path}"))
                .font(regular(12.0))
                .color(TEXT_MUTED),
        );
        ui.add_space(10.0);
        ui.label(
            egui::RichText::new(
                "Open Source under MIT License. Core API & auth logic adapted from LazerProOk1/soundcloud_mod (MIT License).",
            )
            .font(regular(12.0))
            .color(TEXT_MUTED),
        );
    });
}
