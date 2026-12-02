use egui::{Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, Stroke, Visuals};

pub const BG_CANVAS: Color32 = Color32::from_rgb(15, 15, 15);
pub const BG_SIDEBAR: Color32 = Color32::from_rgb(20, 20, 20);
pub const BG_SURFACE: Color32 = Color32::from_rgb(24, 24, 24);
pub const BG_INPUT: Color32 = Color32::from_rgb(30, 30, 30);
pub const BG_HOVER: Color32 = Color32::from_rgb(36, 36, 36);
pub const BG_ACTIVE_ROW: Color32 = Color32::from_rgb(42, 26, 18);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(44, 44, 44);

pub const ACCENT: Color32 = Color32::from_rgb(255, 85, 0);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(255, 108, 36);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(56, 26, 12);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(243, 243, 243);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(156, 156, 156);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(108, 108, 108);

pub const GREEN_GO: Color32 = Color32::from_rgb(34, 197, 94);
pub const ERROR_RED: Color32 = Color32::from_rgb(239, 68, 68);

pub const RADIUS_CARD: CornerRadius = CornerRadius::same(8);
pub const RADIUS_THUMB: CornerRadius = CornerRadius::same(6);

/// Applies a ytm-rs inspired Dark Mode theme with SoundCloud `#FF5500` accents
/// and loads crisp native system fonts (Segoe UI on Windows) without bloating the binary.
pub fn apply_theme(ctx: &egui::Context) {
    load_system_fonts(ctx);

    let mut style = (*ctx.style()).clone();
    let mut visuals = Visuals::dark();

    visuals.dark_mode = true;
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.weak_text_color = Some(TEXT_SECONDARY);

    visuals.panel_fill = BG_CANVAS;
    visuals.window_fill = BG_SURFACE;
    visuals.faint_bg_color = BG_SURFACE;
    visuals.extreme_bg_color = BG_INPUT;
    visuals.text_edit_bg_color = Some(BG_INPUT);
    visuals.code_bg_color = BG_INPUT;

    visuals.window_corner_radius = RADIUS_CARD;
    visuals.menu_corner_radius = RADIUS_CARD;
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.interact_cursor = Some(CursorIcon::PointingHand);

    visuals.selection.bg_fill = ACCENT_SOFT;
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.hyperlink_color = ACCENT;
    visuals.warn_fg_color = ACCENT;
    visuals.error_fg_color = ERROR_RED;

    visuals.widgets.noninteractive.bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.weak_bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = RADIUS_CARD;

    visuals.widgets.inactive.bg_fill = Color32::from_rgb(32, 32, 32);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(32, 32, 32);
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = RADIUS_CARD;

    visuals.widgets.hovered.bg_fill = BG_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(64, 64, 64));
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = RADIUS_CARD;
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = ACCENT;
    visuals.widgets.active.weak_bg_fill = ACCENT;
    visuals.widgets.active.bg_stroke = Stroke::NONE;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.corner_radius = RADIUS_CARD;
    visuals.widgets.active.expansion = 0.0;

    visuals.widgets.open.bg_fill = BG_HOVER;
    visuals.widgets.open.weak_bg_fill = BG_HOVER;
    visuals.widgets.open.corner_radius = RADIUS_CARD;

    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 7.0);
    style.spacing.window_margin = egui::Margin::same(14);
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.scroll.floating = true;

    ctx.set_style(style);
}

fn load_system_fonts(ctx: &egui::Context) {
    let candidates = [
        ("segoe_ui", r"C:\Windows\Fonts\segoeui.ttf"),
        ("segoe_sym", r"C:\Windows\Fonts\seguisym.ttf"),
        (
            "noto_sans",
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        ),
        (
            "dejavu",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ),
    ];

    let mut defs = FontDefinitions::default();
    let mut loaded_any = false;
    for (name, path) in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            defs.font_data
                .insert(name.to_string(), FontData::from_owned(bytes).into());
            if let Some(family) = defs.families.get_mut(&FontFamily::Proportional) {
                family.insert(0, name.to_string());
            }
            loaded_any = true;
        }
    }
    if loaded_any {
        ctx.set_fonts(defs);
    }
}

pub fn format_duration_ms(ms: u64) -> String {
    format_duration_secs(ms as f64 / 1000.0)
}

pub fn format_duration_secs(secs: f64) -> String {
    if !secs.is_finite() || secs <= 0.0 {
        return "0:00".to_string();
    }
    let total = secs.round() as u64;
    let hours = total / 3600;
    let mins = (total % 3600) / 60;
    let rem_secs = total % 60;
    if hours > 0 {
        format!("{hours}:{mins:02}:{rem_secs:02}")
    } else {
        format!("{mins}:{rem_secs:02}")
    }
}

/// Draws a rounded SoundCloud-orange primary button.
pub fn accent_button<'a>(text: impl Into<egui::WidgetText>) -> egui::Button<'a> {
    egui::Button::new(text)
        .fill(ACCENT)
        .corner_radius(RADIUS_CARD)
}
