use egui::{
    epaint::{Mesh, Vertex},
    pos2, vec2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Rect,
    Stroke, TextStyle, Visuals,
};
use std::sync::Arc;

pub const BG_WINDOW: Color32 = Color32::from_rgb(0x0b, 0x0d, 0x13);
pub const BG_CANVAS: Color32 = Color32::from_rgba_premultiplied(27, 28, 32, 245);
pub const BG_ELEVATED: Color32 = Color32::from_rgba_premultiplied(35, 37, 44, 248);
pub const PANEL_SURFACE: Color32 = Color32::from_rgba_premultiplied(38, 41, 55, 238);
pub const TILE_FILL: Color32 = Color32::from_rgba_premultiplied(46, 50, 66, 245);
pub const PILL_FILL: Color32 = Color32::from_rgba_premultiplied(45, 49, 61, 242);
pub const BORDER_HAIRLINE: Color32 = Color32::from_rgba_premultiplied(24, 24, 24, 24);
pub const BORDER_STRONG: Color32 = Color32::from_rgba_premultiplied(46, 46, 46, 46);
pub const INK_PRIMARY: Color32 = Color32::from_rgb(0xf2, 0xf5, 0xfc);
pub const INK_SECONDARY: Color32 = Color32::from_rgb(0xb8, 0xc0, 0xd4);
pub const INK_MUTED: Color32 = Color32::from_rgb(0x8a, 0x93, 0xa8);
pub const ACCENT_VIOLET: Color32 = Color32::from_rgb(0x8b, 0x5c, 0xf6);
pub const ACCENT_VIOLET_SOFT: Color32 = Color32::from_rgb(0xa7, 0x8b, 0xfa);
pub const ACCENT_BLUE: Color32 = Color32::from_rgb(0x60, 0xa5, 0xfa);
pub const ACCENT_CYAN: Color32 = Color32::from_rgb(0x2e, 0xd8, 0xf3);
pub const ACCENT_TEAL: Color32 = Color32::from_rgb(0x2d, 0xd4, 0xbf);
pub const STATUS_AMBER: Color32 = Color32::from_rgb(0xf5, 0xb8, 0x3a);
pub const STATUS_ROSE: Color32 = Color32::from_rgb(0xfb, 0x71, 0x85);

// Concentric Floating Bento Islands geometry (single source of truth):
// RADIUS_WINDOW == RADIUS_PANEL + PANEL_GUTTER (16 == 10 + 6).
pub const RADIUS_WINDOW: u8 = 16;
pub const RADIUS_PANEL: u8 = 10;
pub const RADIUS_HEADER_INSET: u8 = 9;
pub const RADIUS_CONTROL: u8 = 7;
pub const PANEL_GUTTER: i8 = 6;
pub const PANEL_HALF_GUTTER: i8 = 3;

pub fn font_semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn paint_ambient_backdrop(painter: &egui::Painter, rect: Rect, opacity: f32, gloss: f32) {
    // Full-window smoked obsidian backing panel behind every zone so gutters & edges stay cohesive
    // while preserving 3-tier translucency (Terminal < Chrome/Sidebar < 100% opaque Preview).
    let shell_opacity = (opacity - 0.22).clamp(0.32, 0.84);
    painter.rect(
        rect,
        CornerRadius::same(RADIUS_WINDOW),
        glass_fill(0x10, 0x12, 0x1a, shell_opacity),
        Stroke::new(1.0, glass_border(gloss, true)),
        egui::StrokeKind::Inside,
    );
    painter.circle_filled(
        pos2(rect.left() + rect.width() * 0.14, rect.top() + 40.0),
        340.0,
        Color32::from_rgba_unmultiplied(46, 216, 243, 10),
    );
    painter.circle_filled(
        pos2(rect.right() - rect.width() * 0.18, rect.top() + 60.0),
        380.0,
        Color32::from_rgba_unmultiplied(124, 58, 237, 12),
    );
}

pub const DEFAULT_GLASS_OPACITY: f32 = 0.92;
pub const DEFAULT_GLASS_GLOSS: f32 = 0.55;

pub fn glass_fill(r: u8, g: u8, b: u8, opacity: f32) -> Color32 {
    let a = (opacity.clamp(0.15, 1.0) * 255.0).round() as u8;
    let pm = |c: u8| ((c as u16 * a as u16) / 255) as u8;
    Color32::from_rgba_premultiplied(pm(r), pm(g), pm(b), a)
}

pub fn glass_border(gloss: f32, strong: bool) -> Color32 {
    let base = if strong { 0.22 } else { 0.14 };
    let boost = gloss.clamp(0.0, 1.0) * if strong { 0.12 } else { 0.08 };
    let a = ((base + boost).min(0.45) * 255.0).round() as u8;
    Color32::from_rgba_premultiplied(a, a, a, a)
}

pub fn paint_gradient_cta(painter: &egui::Painter, rect: Rect, rounding: u8, hovered: bool) {
    let left_col = if hovered {
        Color32::from_rgb(0x3f, 0xc9, 0xf2)
    } else {
        Color32::from_rgb(0x2c, 0xbb, 0xe8)
    };
    let mid_col = if hovered {
        Color32::from_rgb(0x5e, 0x82, 0xe5)
    } else {
        Color32::from_rgb(0x4d, 0x72, 0xd6)
    };
    let right_col = if hovered {
        Color32::from_rgb(0x7e, 0x56, 0xde)
    } else {
        Color32::from_rgb(0x6d, 0x44, 0xcf)
    };
    let r = (rounding as f32)
        .min(rect.height() * 0.5)
        .min(rect.width() * 0.5);
    let lerp = |a: Color32, b: Color32, t: f32| {
        let ch = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
        Color32::from_rgb(ch(a.r(), b.r()), ch(a.g(), b.g()), ch(a.b(), b.b()))
    };
    let grad_at = |x: f32| {
        let t = ((x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
        if t < 0.5 {
            lerp(left_col, mid_col, t * 2.0)
        } else {
            lerp(mid_col, right_col, (t - 0.5) * 2.0)
        }
    };
    // Build a true rounded-rect triangle fan colored per vertex by horizontal position.
    let mut ring: Vec<egui::Pos2> = Vec::with_capacity(28);
    let steps = 6usize;
    let corners = [
        (
            pos2(rect.right() - r, rect.top() + r),
            -std::f32::consts::FRAC_PI_2,
            0.0,
        ),
        (
            pos2(rect.right() - r, rect.bottom() - r),
            0.0,
            std::f32::consts::FRAC_PI_2,
        ),
        (
            pos2(rect.left() + r, rect.bottom() - r),
            std::f32::consts::FRAC_PI_2,
            std::f32::consts::PI,
        ),
        (
            pos2(rect.left() + r, rect.top() + r),
            std::f32::consts::PI,
            std::f32::consts::PI * 1.5,
        ),
    ];
    for (center, a0, a1) in corners {
        for i in 0..=steps {
            let a = a0 + (a1 - a0) * (i as f32 / steps as f32);
            ring.push(pos2(center.x + r * a.cos(), center.y + r * a.sin()));
        }
    }
    let mut mesh = Mesh::default();
    let c = rect.center();
    mesh.vertices.push(Vertex {
        pos: c,
        uv: egui::epaint::WHITE_UV,
        color: grad_at(c.x),
    });
    for pt in &ring {
        mesh.vertices.push(Vertex {
            pos: *pt,
            uv: egui::epaint::WHITE_UV,
            color: grad_at(pt.x),
        });
    }
    let n = ring.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(mesh);
    painter.rect_stroke(
        rect,
        CornerRadius::same(rounding),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(200, 238, 255, 110)),
        egui::StrokeKind::Inside,
    );
}

pub fn paint_gloss_overlay(painter: &egui::Painter, rect: Rect, gloss: f32) {
    let g = gloss.clamp(0.0, 1.0);
    if g <= 0.01 || rect.width() < 24.0 || rect.height() < 12.0 {
        return;
    }
    // Inset past the 1px panel stroke and clip/round top corners to RADIUS_HEADER_INSET so no
    // square sheen ears or rim-line tips ever bleed outside the rounded card corners.
    let inner = rect.shrink(1.0);
    let r = (RADIUS_HEADER_INSET as f32)
        .min(inner.width() * 0.5)
        .min(inner.height() * 0.5);
    let sheen_h = (inner.height() * 0.42).min(90.0).max(r + 2.0);
    let top_alpha = (28.0 * g).round() as u8;
    let top_col = Color32::from_rgba_premultiplied(top_alpha, top_alpha, top_alpha, top_alpha);
    let color_at = |y: f32| {
        let t = ((y - inner.top()) / sheen_h).clamp(0.0, 1.0);
        let a = (top_alpha as f32 * (1.0 - t)).round() as u8;
        Color32::from_rgba_premultiplied(a, a, a, a)
    };

    let mut mesh = Mesh::default();
    let mut ring: Vec<egui::Pos2> = Vec::with_capacity(20);
    let steps = 5usize;
    // Top-left arc
    for i in 0..=steps {
        let a = std::f32::consts::PI + (std::f32::consts::FRAC_PI_2) * (i as f32 / steps as f32);
        ring.push(pos2(
            inner.left() + r + r * a.cos(),
            inner.top() + r + r * a.sin(),
        ));
    }
    // Top-right arc
    for i in 0..=steps {
        let a = -std::f32::consts::FRAC_PI_2
            + (std::f32::consts::FRAC_PI_2) * (i as f32 / steps as f32);
        ring.push(pos2(
            inner.right() - r + r * a.cos(),
            inner.top() + r + r * a.sin(),
        ));
    }
    ring.push(pos2(inner.right(), inner.top() + sheen_h));
    ring.push(pos2(inner.left(), inner.top() + sheen_h));

    let center_y = inner.top() + sheen_h * 0.35;
    mesh.vertices.push(Vertex {
        pos: pos2(inner.center().x, center_y),
        uv: egui::epaint::WHITE_UV,
        color: color_at(center_y),
    });
    for p in &ring {
        mesh.vertices.push(Vertex {
            pos: *p,
            uv: egui::epaint::WHITE_UV,
            color: color_at(p.y),
        });
    }
    let n = ring.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    let _ = top_col;
    painter.add(mesh);

    let rim_a = (68.0 * g).round() as u8;
    let rim_col = Color32::from_rgba_premultiplied(rim_a, rim_a, rim_a, rim_a);
    let y = inner.top() + 0.5;
    painter.line_segment(
        [pos2(inner.left() + r, y), pos2(inner.right() - r, y)],
        Stroke::new(1.0, rim_col),
    );
}

pub fn apply_glass_visuals(ctx: &egui::Context, opacity: f32, gloss: f32) {
    let hairline = glass_border(gloss, false);
    let strong = glass_border(gloss, true);
    let mut visuals = Visuals::dark();
    visuals.window_fill = glass_fill(0x21, 0x23, 0x2f, (opacity + 0.06).min(1.0));
    visuals.panel_fill = glass_fill(0x1d, 0x20, 0x29, opacity);
    visuals.extreme_bg_color = glass_fill(0x15, 0x16, 0x1b, (opacity + 0.08).min(1.0));
    visuals.faint_bg_color = glass_fill(0x23, 0x26, 0x33, (opacity - 0.04).max(0.15));
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.menu_corner_radius = CornerRadius::same(10);
    visuals.window_stroke = Stroke::new(1.0, strong);
    visuals.widgets.noninteractive.bg_fill = glass_fill(0x1d, 0x20, 0x29, opacity);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, INK_SECONDARY);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, hairline);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);
    visuals.widgets.inactive.bg_fill = glass_fill(0x2d, 0x31, 0x3d, (opacity + 0.06).min(1.0));
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, INK_PRIMARY);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, hairline);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x36, 0x3b, 0x49);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, INK_PRIMARY);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, strong);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);
    visuals.widgets.active.bg_fill = Color32::from_rgb(0x3f, 0x45, 0x56);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, INK_PRIMARY);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT_CYAN);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);
    visuals.widgets.open.bg_fill = glass_fill(0x2b, 0x2f, 0x3b, (opacity + 0.06).min(1.0));
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, strong);
    visuals.widgets.open.corner_radius = CornerRadius::same(8);
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(34, 211, 238, 60);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT_CYAN);
    visuals.text_cursor.stroke = Stroke::new(1.5, ACCENT_CYAN);
    ctx.set_visuals(visuals);
}

pub fn apply_theme_and_fonts(ctx: &egui::Context) {
    apply_glass_visuals(ctx, DEFAULT_GLASS_OPACITY, DEFAULT_GLASS_GLOSS);

    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(8.0, 5.0);
        style.spacing.button_padding = vec2(10.0, 5.0);
        style.spacing.window_margin = Margin::same(12);
        style.spacing.interact_size.y = 26.0;
        style.spacing.scroll.floating = true;
        style.spacing.scroll.bar_width = 6.0;
        style.spacing.scroll.bar_inner_margin = 2.0;
        style.spacing.scroll.bar_outer_margin = 2.0;
        style.spacing.scroll.foreground_color = true;
        style.text_styles.insert(
            TextStyle::Heading,
            FontId::new(14.5, FontFamily::Proportional),
        );
        style
            .text_styles
            .insert(TextStyle::Body, FontId::new(12.5, FontFamily::Proportional));
        style.text_styles.insert(
            TextStyle::Button,
            FontId::new(12.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Small,
            FontId::new(10.5, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(12.5, FontFamily::Monospace),
        );
    });

    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "inter_regular".to_string(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/fonts/Inter-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        "inter_semibold".to_string(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/fonts/Inter-SemiBold.ttf"
        ))),
    );
    fonts.font_data.insert(
        "jetbrains_mono_regular".to_string(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/fonts/JetBrainsMono-Regular.ttf"
        ))),
    );
    if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
        prop.insert(0, "inter_regular".to_string());
    }
    let mut semibold_chain = vec!["inter_semibold".to_string(), "inter_regular".to_string()];
    if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
        mono.insert(0, "jetbrains_mono_regular".to_string());
    }
    if let Some((font_name, bytes)) = load_system_thai_font() {
        fonts
            .font_data
            .insert(font_name.to_string(), Arc::new(FontData::from_owned(bytes)));
        if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
            prop.push(font_name.to_string());
        }
        semibold_chain.push(font_name.to_string());
        if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
            mono.push(font_name.to_string());
        }
    }
    fonts
        .families
        .insert(FontFamily::Name("semibold".into()), semibold_chain);
    ctx.set_fonts(fonts);
}

fn load_system_thai_font() -> Option<(&'static str, Vec<u8>)> {
    let candidates: &[&str] = if cfg!(target_os = "macos") {
        // Prefer Ayuthaya.ttf: clean OpenType GSUB/GPOS shaping with zero dotted circles on U+0E33
        // (sara am). Thonburi.ttc bakes a dotted circle into standalone U+0E33; TextEdit instead
        // expands U+0E33 -> U+0E4D+U+0E32 in the edit buffer to keep glyphs.len() == char_count.
        &[
            "/System/Library/Fonts/Supplemental/Ayuthaya.ttf",
            "/System/Library/Fonts/Supplemental/Sathu.ttf",
            "/System/Library/Fonts/Supplemental/Thonburi.ttc",
        ]
    } else if cfg!(windows) {
        &[
            "C:\\Windows\\Fonts\\leelawui.ttf",
            "C:\\Windows\\Fonts\\tahoma.ttf",
        ]
    } else {
        &[
            "/usr/share/fonts/truetype/noto/NotoSansThai-Regular.ttf",
            "/usr/share/fonts/opentype/noto/NotoSansThai-Regular.otf",
        ]
    };

    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            return Some(("thai_fallback", bytes));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_fonts_load_into_context_families() {
        let ctx = egui::Context::default();
        apply_theme_and_fonts(&ctx);
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            let w = ui.fonts_mut(|f| f.glyph_width(&font_semibold(14.0), 'R'));
            assert!(w > 0.0, "semibold font family failed to resolve");
            let mono = FontId::monospace(12.5);
            let g_cluster =
                ui.fonts_mut(|f| f.layout_no_wrap("ทำ".to_string(), mono.clone(), Color32::WHITE));
            let g_sep = ui.fonts_mut(|f| {
                let w1 = f
                    .layout_no_wrap("ท".to_string(), mono.clone(), Color32::WHITE)
                    .size()
                    .x;
                let w2 = f
                    .layout_no_wrap("ำ".to_string(), mono, Color32::WHITE)
                    .size()
                    .x;
                w1 + w2
            });
            assert!(
                g_cluster.size().x > 0.0 && g_cluster.size().x <= g_sep,
                "expected shaped Thai sara am cluster width ({}) <= separate ({})",
                g_cluster.size().x,
                g_sep
            );
            // Regression guard: with Ayuthaya.ttf, expanded sara am (U+0E4D+U+0E32) keeps
            // glyphs.len() == char_count for accurate TextEdit cursor/selection without dotted circles.
            let sample = crate::ui::workbench::expand_thai_sara_am(
                "กำลังทำงาน แล้วลบข้อความ ลำดับที่ 1 น้ำ",
            );
            let g_sample = ui.fonts_mut(|f| {
                f.layout_no_wrap(sample.clone(), FontId::monospace(12.5), Color32::WHITE)
            });
            let glyph_count: usize = g_sample.rows.iter().map(|r| r.glyphs.len()).sum();
            let char_count = sample.chars().count();
            assert_eq!(
                glyph_count, char_count,
                "Expanded Thai text must keep 1:1 glyph-to-char count for accurate TextEdit cursor/selection"
            );
        });
    }

    #[test]
    fn bento_geometry_tokens_are_concentric() {
        assert_eq!(RADIUS_WINDOW, RADIUS_PANEL + PANEL_GUTTER as u8);
        assert_eq!(PANEL_HALF_GUTTER * 2, PANEL_GUTTER);
        assert_eq!(RADIUS_HEADER_INSET + 1, RADIUS_PANEL);
    }
}
