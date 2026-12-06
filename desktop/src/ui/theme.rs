use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, OnceLock};

use egui::{
    Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, FontId, Stroke,
    Visuals,
};

use crate::config::{AccentMode, ThemePreset};

static ACTIVE_THEME: AtomicU8 = AtomicU8::new(0);
static BACKDROP_EFFECTS_ENABLED: AtomicBool = AtomicBool::new(true);

pub fn set_active_theme(preset: ThemePreset) {
    ACTIVE_THEME.store(preset.as_u8(), Ordering::Relaxed);
}

pub fn active_theme() -> ThemePreset {
    ThemePreset::from_u8(ACTIVE_THEME.load(Ordering::Relaxed))
}

pub fn set_backdrop_effects_enabled(enabled: bool) {
    BACKDROP_EFFECTS_ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn backdrop_effects_enabled() -> bool {
    BACKDROP_EFFECTS_ENABLED.load(Ordering::Relaxed)
}

const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_premultiplied(
        ((r as u16 * a as u16 + 127) / 255) as u8,
        ((g as u16 * a as u16 + 127) / 255) as u8,
        ((b as u16 * a as u16 + 127) / 255) as u8,
        a,
    )
}

// ── Liquid Glass Smoked Translucent Palette (soundcloud_mod inspired) ─────────
pub const BG_BASE: Color32 = Color32::from_rgb(8, 9, 13);
pub const GLASS_MODAL: Color32 = rgba(18, 19, 26, 238);
pub const GLASS_INPUT: Color32 = rgba(255, 255, 255, 16);

pub const ACCENT: Color32 = Color32::from_rgb(255, 85, 0);
pub const TEXT_PRIMARY: Color32 = rgba(247, 248, 252, 248);
pub const TEXT_SECONDARY: Color32 = rgba(210, 214, 226, 186);
pub const TEXT_MUTED: Color32 = rgba(184, 190, 208, 128);

pub const GREEN_GO: Color32 = Color32::from_rgb(52, 211, 153);
pub const AMBER_PREVIEW: Color32 = Color32::from_rgb(251, 191, 36);
pub const ERROR_RED: Color32 = Color32::from_rgb(248, 113, 113);

pub const RADIUS_PANEL: CornerRadius = CornerRadius::same(20);
pub const RADIUS_CARD: CornerRadius = CornerRadius::same(14);
pub const RADIUS_ROW: CornerRadius = CornerRadius::same(11);

pub fn glass(alpha: f32) -> Color32 {
    Color32::from_white_alpha((alpha.clamp(0.0, 1.0) * 255.0).round() as u8)
}

pub fn shade(alpha: f32) -> Color32 {
    Color32::from_black_alpha((alpha.clamp(0.0, 1.0) * 255.0).round() as u8)
}

pub fn with_alpha(c: Color32, alpha: f32) -> Color32 {
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

pub fn resolve_accent(mode: AccentMode, extracted: Option<Color32>) -> Color32 {
    match mode.fixed_rgb() {
        Some([r, g, b]) => Color32::from_rgb(r, g, b),
        None => extracted.unwrap_or(ACCENT),
    }
}

/// Smoothly interpolates colors and guarantees exact convergence (prevents u8 fixed-point stalls).
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let step = |x: u8, y: u8| -> u8 {
        let diff = y as i16 - x as i16;
        if diff.abs() <= 1 {
            return y;
        }
        let next = (x as f32 + diff as f32 * t).round() as i16;
        if next == x as i16 {
            (x as i16 + diff.signum()).clamp(0, 255) as u8
        } else {
            next.clamp(0, 255) as u8
        }
    };
    Color32::from_rgba_unmultiplied(
        step(a.r(), b.r()),
        step(a.g(), b.g()),
        step(a.b(), b.b()),
        step(a.a(), b.a()),
    )
}

pub fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

pub fn anim_bool(ctx: &egui::Context, id: egui::Id, on: bool, secs: f32) -> f32 {
    ctx.animate_bool_with_time(id, on, secs)
}

/// Interactive spring scale factor (gentle lift on hover, tactile squeeze on press).
pub fn spring_scale(ctx: &egui::Context, id: egui::Id, hovered: bool, pressed: bool) -> f32 {
    let h = ease_out_cubic(anim_bool(ctx, id.with("sp_h"), hovered, 0.14));
    let p = ease_out_cubic(anim_bool(ctx, id.with("sp_p"), pressed, 0.08));
    1.0 + 0.06 * h - 0.11 * p
}

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

static SEMIBOLD_FAMILY: OnceLock<FontFamily> = OnceLock::new();
static BOLD_FAMILY: OnceLock<FontFamily> = OnceLock::new();

pub const SCRIPT_JP: u8 = 1 << 0;
pub const SCRIPT_KR: u8 = 1 << 1;
pub const SCRIPT_CN: u8 = 1 << 2;
pub const SCRIPT_SYM: u8 = 1 << 3;
pub const SCRIPT_INTL: u8 = 1 << 4;
const ALL_SCRIPT_MASKS: u8 = SCRIPT_JP | SCRIPT_KR | SCRIPT_CN | SCRIPT_SYM | SCRIPT_INTL;

pub fn semibold(size: f32) -> FontId {
    let fam = SEMIBOLD_FAMILY.get_or_init(|| FontFamily::Name(Arc::from("semibold")));
    FontId::new(size, fam.clone())
}

pub fn bold(size: f32) -> FontId {
    let fam = BOLD_FAMILY.get_or_init(|| FontFamily::Name(Arc::from("bold")));
    FontId::new(size, fam.clone())
}

/// Inspects user/media text to determine which heavy system fallback font packs
/// (Japanese, Korean, Chinese, Symbols/Emoji, other non-Latin scripts) are needed.
/// Returns `0` for ASCII, Latin/Vietnamese, Greek, Cyrillic, and common punctuation.
pub fn detect_script_mask(text: &str) -> u8 {
    let mut mask = 0u8;
    for ch in text.chars() {
        if ch.is_ascii() {
            continue;
        }
        match ch {
            '\u{0080}'..='\u{024F}' // Latin-1 Supplement (incl. ×, ·) + Latin Extended A/B
            | '\u{0370}'..='\u{03FF}' // Greek
            | '\u{0400}'..='\u{04FF}' // Cyrillic
            | '\u{1E00}'..='\u{1EFF}' // Latin Extended Additional (Vietnamese)
            | '\u{2000}'..='\u{206F}' => {} // General Punctuation (—, –, …)
            '\u{3040}'..='\u{30FF}' | '\u{31F0}'..='\u{31FF}' => mask |= SCRIPT_JP,
            '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}' | '\u{AC00}'..='\u{D7AF}' => {
                mask |= SCRIPT_KR;
            }
            '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' => {
                mask |= SCRIPT_CN;
            }
            '\u{2600}'..='\u{27BF}' | '\u{1F000}'..='\u{1FAFF}' => mask |= SCRIPT_SYM,
            _ => mask |= SCRIPT_INTL,
        }
        if mask == ALL_SCRIPT_MASKS {
            break;
        }
    }
    mask
}

pub fn apply_theme(ctx: &egui::Context) {
    load_system_fonts(ctx);

    let mut style = (*ctx.style()).clone();
    let mut visuals = Visuals::dark();

    visuals.dark_mode = true;
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.weak_text_color = Some(TEXT_SECONDARY);

    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.window_fill = GLASS_MODAL;
    visuals.faint_bg_color = glass(0.04);
    visuals.extreme_bg_color = GLASS_INPUT;
    visuals.text_edit_bg_color = Some(Color32::TRANSPARENT);
    visuals.code_bg_color = glass(0.08);

    visuals.window_corner_radius = RADIUS_PANEL;
    visuals.menu_corner_radius = RADIUS_CARD;
    visuals.window_stroke = Stroke::new(1.0_f32, glass(0.10));
    visuals.interact_cursor = Some(CursorIcon::PointingHand);

    visuals.selection.bg_fill = with_alpha(ACCENT, 0.28);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.hyperlink_color = ACCENT;
    visuals.warn_fg_color = ACCENT;
    visuals.error_fg_color = ERROR_RED;

    visuals.widgets.noninteractive.bg_fill = glass(0.05);
    visuals.widgets.noninteractive.weak_bg_fill = glass(0.04);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, glass(0.07));
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = RADIUS_ROW;

    visuals.widgets.inactive.bg_fill = glass(0.07);
    visuals.widgets.inactive.weak_bg_fill = glass(0.06);
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = RADIUS_ROW;

    visuals.widgets.hovered.bg_fill = glass(0.12);
    visuals.widgets.hovered.weak_bg_fill = glass(0.11);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, glass(0.16));
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = RADIUS_ROW;
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = ACCENT;
    visuals.widgets.active.weak_bg_fill = ACCENT;
    visuals.widgets.active.bg_stroke = Stroke::NONE;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.corner_radius = RADIUS_ROW;
    visuals.widgets.active.expansion = 0.0;

    visuals.widgets.open.bg_fill = glass(0.12);
    visuals.widgets.open.weak_bg_fill = glass(0.12);
    visuals.widgets.open.corner_radius = RADIUS_ROW;

    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(14.0, 8.0);
    style.spacing.window_margin = egui::Margin::same(16);
    style.spacing.scroll.bar_width = 5.0;
    style.spacing.scroll.floating = true;
    style.spacing.scroll.floating_allocated_width = 0.0;

    ctx.set_style(style);
}

fn try_insert_font(defs: &mut FontDefinitions, key: &str, paths: &[&str]) -> bool {
    // Linux and macOS embed Noto Sans in the binary so UI and Vietnamese glyphs
    // render consistently regardless of host font configuration or app bundle paths.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        let bytes: &[u8] = match key {
            "ui_regular" => include_bytes!("../../assets/fonts/NotoSans-Regular.ttf"),
            "ui_semibold" => include_bytes!("../../assets/fonts/NotoSans-Medium.ttf"),
            "ui_bold" => include_bytes!("../../assets/fonts/NotoSans-Bold.ttf"),
            _ => &[],
        };
        if !bytes.is_empty() {
            defs.font_data
                .insert(key.to_string(), FontData::from_static(bytes).into());
            return true;
        }
    }

    // AppImages can bundle Noto Sans at this stable relative path. Arch-based
    // systems (including CachyOS) also use /usr/share/fonts/noto rather than
    // Debian's /usr/share/fonts/truetype/noto directory.
    let filenames: &[&str] = match key {
        "ui_regular" => &["NotoSans-Regular.ttf", "NotoSans-Regular.ttc"],
        "ui_semibold" => &["NotoSans-Medium.ttf", "NotoSans-Medium.ttc"],
        "ui_bold" => &["NotoSans-Bold.ttf", "NotoSans-Bold.ttc"],
        _ => &[],
    };
    let mut roots = Vec::new();
    if let Some(appdir) = std::env::var_os("APPDIR") {
        roots.push(std::path::PathBuf::from(appdir).join("usr/share/fonts/noto"));
    }
    if let Ok(executable) = std::env::current_exe() {
        if let Some(bin_dir) = executable.parent() {
            roots.push(bin_dir.join("../share/fonts/noto"));
        }
    }
    roots.extend([
        std::path::PathBuf::from("/usr/share/fonts/noto"),
        std::path::PathBuf::from("/usr/share/fonts/truetype/noto"),
        std::path::PathBuf::from("/usr/share/fonts/opentype/noto"),
    ]);
    for root in roots {
        for filename in filenames {
            if let Ok(bytes) = std::fs::read(root.join(filename)) {
                defs.font_data
                    .insert(key.to_string(), FontData::from_owned(bytes).into());
                return true;
            }
        }
    }

    for path in paths {
        if let Ok(bytes) = std::fs::read(path) {
            defs.font_data
                .insert(key.to_string(), FontData::from_owned(bytes).into());
            return true;
        }
    }
    false
}

fn load_system_fonts(ctx: &egui::Context) {
    apply_system_fonts(ctx, 0);
}

/// Ensures any newly encountered CJK / Emoji / non-Latin script fallback fonts are
/// loaded lazily on demand. Returns `true` if the font atlas was updated.
pub fn ensure_script_fonts(ctx: &egui::Context, loaded_mask: &mut u8, needed_mask: u8) -> bool {
    let missing = needed_mask & !*loaded_mask;
    if missing == 0 {
        return false;
    }
    *loaded_mask |= missing;
    apply_system_fonts(ctx, *loaded_mask);
    true
}

/// Drops heavy optional CJK / Emoji fallback font buffers before hiding to tray so
/// Windows `K32EmptyWorkingSet` / Linux idle footprint stays minimal.
pub fn reset_heavy_script_fonts(ctx: &egui::Context, loaded_mask: &mut u8) {
    if *loaded_mask != 0 {
        *loaded_mask = 0;
        apply_system_fonts(ctx, 0);
    }
}

fn apply_system_fonts(ctx: &egui::Context, script_mask: u8) {
    let mut defs = FontDefinitions::default();

    let has_reg = try_insert_font(
        &mut defs,
        "ui_regular",
        &[
            r"C:\Windows\Fonts\segoeui.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/opentype/noto/NotoSans-Regular.ttc",
            "/usr/share/fonts/TTF/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ],
    );
    let has_semi = try_insert_font(
        &mut defs,
        "ui_semibold",
        &[
            r"C:\Windows\Fonts\seguisb.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Medium.ttf",
            "/usr/share/fonts/TTF/NotoSans-Medium.ttf",
            "/usr/share/fonts/truetype/ubuntu/Ubuntu-M.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        ],
    );

    if has_reg {
        // Drop unused built-in egui TTF buffers while keeping primary Regular + Semibold + Bold.
        // Heavy CJK (~50 MB) & symbol fallback fonts are loaded lazily only when rendered text needs them.
        defs.font_data
            .retain(|k, _| k == "ui_regular" || k == "ui_semibold");
        let has_bold = try_insert_font(
            &mut defs,
            "ui_bold",
            &[
                r"C:\Windows\Fonts\segoeuib.ttf",
                "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
                "/usr/share/fonts/TTF/NotoSans-Bold.ttf",
                "/usr/share/fonts/truetype/ubuntu/Ubuntu-B.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
            ],
        );
        #[cfg(target_os = "macos")]
        let has_mac_sym = try_insert_font(
            &mut defs,
            "ui_mac_sym",
            &[
                "/System/Library/Fonts/Apple Symbols.ttf",
                "/System/Library/Fonts/Menlo.ttc",
            ],
        );
        #[cfg(not(target_os = "macos"))]
        let has_mac_sym = false;

        let fallback_specs: &[(u8, &str, &[&str])] = &[
            (
                SCRIPT_JP,
                "fb_jp",
                &[
                    r"C:\Windows\Fonts\YuGothR.ttc",
                    r"C:\Windows\Fonts\meiryo.ttc",
                    r"C:\Windows\Fonts\msgothic.ttc",
                    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
                    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
                    "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
                    "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc",
                    "/System/Library/Fonts/Hiragino Sans GB.ttc",
                    "/System/Library/Fonts/AquaKana.ttc",
                ],
            ),
            (
                SCRIPT_KR,
                "fb_kr",
                &[
                    r"C:\Windows\Fonts\malgun.ttf",
                    r"C:\Windows\Fonts\gulim.ttc",
                    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
                    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
                    "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
                    "/System/Library/Fonts/AppleSDGothicNeo.ttc",
                ],
            ),
            (
                SCRIPT_CN,
                "fb_cn",
                &[
                    r"C:\Windows\Fonts\msyh.ttc",
                    r"C:\Windows\Fonts\simhei.ttf",
                    r"C:\Windows\Fonts\simsun.ttc",
                    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
                    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
                    "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
                    "/System/Library/Fonts/STHeiti Light.ttc",
                    "/System/Library/Fonts/Supplemental/Songti.ttc",
                    "/System/Library/Fonts/Hiragino Sans GB.ttc",
                ],
            ),
            (
                SCRIPT_SYM,
                "fb_sym",
                &[
                    r"C:\Windows\Fonts\seguisym.ttf",
                    r"C:\Windows\Fonts\seguiemj.ttf",
                    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                    "/System/Library/Fonts/ZapfDingbats.ttf",
                    "/System/Library/Fonts/Menlo.ttc",
                ],
            ),
            (
                SCRIPT_INTL,
                "fb_intl",
                &[
                    r"C:\Windows\Fonts\tahoma.ttf",
                    r"C:\Windows\Fonts\arial.ttf",
                    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
                    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
                    "/System/Library/Fonts/Supplemental/Arial.ttf",
                ],
            ),
        ];

        let mut fallbacks: Vec<String> = Vec::new();
        for (bit, key, paths) in fallback_specs {
            if (script_mask & *bit) != 0 && try_insert_font(&mut defs, key, paths) {
                fallbacks.push((*key).to_string());
            }
        }

        let mut reg_chain = vec!["ui_regular".to_string()];
        if has_mac_sym {
            reg_chain.push("ui_mac_sym".to_string());
        }
        reg_chain.extend(fallbacks.iter().cloned());

        let mut semi_chain = Vec::new();
        if has_semi {
            semi_chain.push("ui_semibold".to_string());
        }
        semi_chain.push("ui_regular".to_string());
        if has_mac_sym {
            semi_chain.push("ui_mac_sym".to_string());
        }
        semi_chain.extend(fallbacks.iter().cloned());

        let mut bold_chain = Vec::new();
        if has_bold {
            bold_chain.push("ui_bold".to_string());
        } else if has_semi {
            bold_chain.push("ui_semibold".to_string());
        }
        bold_chain.push("ui_regular".to_string());
        if has_mac_sym {
            bold_chain.push("ui_mac_sym".to_string());
        }
        bold_chain.extend(fallbacks);

        defs.families
            .insert(FontFamily::Proportional, reg_chain.clone());
        defs.families.insert(FontFamily::Monospace, reg_chain);
        defs.families.insert(
            SEMIBOLD_FAMILY
                .get_or_init(|| FontFamily::Name(Arc::from("semibold")))
                .clone(),
            semi_chain,
        );
        defs.families.insert(
            BOLD_FAMILY
                .get_or_init(|| FontFamily::Name(Arc::from("bold")))
                .clone(),
            bold_chain,
        );
    } else {
        let default_prop = defs
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        defs.families.insert(
            SEMIBOLD_FAMILY
                .get_or_init(|| FontFamily::Name(Arc::from("semibold")))
                .clone(),
            default_prop.clone(),
        );
        defs.families.insert(
            BOLD_FAMILY
                .get_or_init(|| FontFamily::Name(Arc::from("bold")))
                .clone(),
            default_prop,
        );
    }

    ctx.set_fonts(defs);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lerp_color_converges_to_exact_target() {
        let mut cur = Color32::from_rgb(255, 85, 0);
        let target = Color32::from_rgb(40, 190, 255);
        for _ in 0..300 {
            cur = lerp_color(cur, target, 0.10);
            if cur == target {
                break;
            }
        }
        assert_eq!(
            cur, target,
            "lerp_color must never stall before reaching target"
        );
    }

    #[test]
    fn detect_script_mask_skips_latin_and_detects_cjk_emoji_scripts() {
        assert_eq!(detect_script_mask("ODESZA — The Last Goodbye (feat. Bettye LaVette)"), 0);
        assert_eq!(detect_script_mask("Sơn Tùng M-TP - Chúng Ta Của Hiện Tại · 256×"), 0);
        assert_eq!(detect_script_mask("YOASOBI - 夜に駆ける") & SCRIPT_JP, SCRIPT_JP);
        assert_eq!(detect_script_mask("BTS (방탄소년단)") & SCRIPT_KR, SCRIPT_KR);
        assert_eq!(detect_script_mask("周杰倫 - 晴天") & SCRIPT_CN, SCRIPT_CN);
        assert_eq!(detect_script_mask("Night Drive 🌙✨") & SCRIPT_SYM, SCRIPT_SYM);
    }
}
