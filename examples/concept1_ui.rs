//! Greenfield Rust (`eframe`/`egui`) showcase implementing Concept 1:
//! "Obsidian Liquid Glass" (`docs/mockups/concept-1-obsidian-liquid-glass.jpg`)
//! from scratch with zero legacy UI code.

use eframe::egui;
use egui::{
    epaint::{Mesh, Vertex},
    pos2, vec2, Align, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily,
    FontId, Layout, Margin, Rect, RichText, Sense, Shape, Stroke, StrokeKind, TextStyle, Ui, Vec2,
    Visuals,
};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Design Tokens — Obsidian Liquid Glass (Concept 1)
// ---------------------------------------------------------------------------
const BG_WINDOW: Color32 = Color32::from_rgb(0x09, 0x0b, 0x11);
const BG_STRIP: Color32 = Color32::from_rgba_premultiplied(15, 17, 24, 240);
const BG_SIDEBAR: Color32 = Color32::from_rgba_premultiplied(14, 16, 23, 236);
const BG_WELL: Color32 = Color32::from_rgba_premultiplied(12, 14, 20, 244);
const BG_CARD: Color32 = Color32::from_rgba_premultiplied(21, 24, 33, 235);
const BG_CARD_HOVER: Color32 = Color32::from_rgba_premultiplied(28, 32, 44, 245);
const BG_INPUT: Color32 = Color32::from_rgba_premultiplied(9, 11, 16, 242);
const BG_PILL: Color32 = Color32::from_rgba_premultiplied(28, 31, 42, 235);

const BORDER_GLASS: Color32 = Color32::from_rgba_premultiplied(34, 37, 46, 36);
const BORDER_STRONG: Color32 = Color32::from_rgba_premultiplied(58, 63, 76, 62);
const BORDER_RIM_TOP: Color32 = Color32::from_rgba_premultiplied(52, 56, 68, 56);

const INK_PRIMARY: Color32 = Color32::from_rgb(0xf2, 0xf5, 0xfc);
const INK_SECONDARY: Color32 = Color32::from_rgb(0xb4, 0xbc, 0xcf);
const INK_MUTED: Color32 = Color32::from_rgb(0x7c, 0x85, 0x9b);

const ACCENT_CYAN: Color32 = Color32::from_rgb(0x2e, 0xd8, 0xf3);
const ACCENT_CYAN_SOFT: Color32 = Color32::from_rgb(0x67, 0xe8, 0xf9);
const ACCENT_TEAL: Color32 = Color32::from_rgb(0x2d, 0xd4, 0xbf);
const ACCENT_VIOLET: Color32 = Color32::from_rgb(0x8b, 0x5c, 0xf6);
const ACCENT_VIOLET_SOFT: Color32 = Color32::from_rgb(0xa7, 0x8b, 0xfa);
const STATUS_AMBER: Color32 = Color32::from_rgb(0xf5, 0xb8, 0x3a);
const STATUS_GREEN: Color32 = Color32::from_rgb(0x4a, 0xde, 0x80);
const STATUS_ROSE: Color32 = Color32::from_rgb(0xfb, 0x71, 0x85);

const SYN_KW: Color32 = Color32::from_rgb(0xb7, 0x8b, 0xfa);
const SYN_TYPE: Color32 = Color32::from_rgb(0x38, 0xd9, 0xf5);
const SYN_FN: Color32 = Color32::from_rgb(0x60, 0xa5, 0xfa);
const SYN_STR: Color32 = Color32::from_rgb(0xe8, 0xc6, 0x70);
const SYN_PUNCT: Color32 = Color32::from_rgb(0x8c, 0x96, 0xb0);

// ---------------------------------------------------------------------------
// Data Model
// ---------------------------------------------------------------------------
#[derive(Clone, Copy, PartialEq, Eq)]
enum SideTab {
    Projects,
    Files,
}

#[derive(Clone)]
struct DemoProject {
    name: &'static str,
    branch: &'static str,
    dirty: usize,
    pinned: bool,
    selected: bool,
}

struct Concept1App {
    side_tab: SideTab,
    search: String,
    projects: Vec<DemoProject>,
    active_term: usize,
    editing: bool,
    locale: &'static str,
}

impl Default for Concept1App {
    fn default() -> Self {
        Self {
            side_tab: SideTab::Projects,
            search: String::new(),
            projects: vec![
                DemoProject {
                    name: "divewithbear",
                    branch: "main",
                    dirty: 7,
                    pinned: true,
                    selected: true,
                },
                DemoProject {
                    name: "affiliate-content",
                    branch: "main",
                    dirty: 2,
                    pinned: false,
                    selected: false,
                },
                DemoProject {
                    name: "ai-node-base-writer",
                    branch: "main",
                    dirty: 6,
                    pinned: false,
                    selected: false,
                },
                DemoProject {
                    name: "ai-short-video-maker",
                    branch: "main",
                    dirty: 3,
                    pinned: false,
                    selected: false,
                },
                DemoProject {
                    name: "AiManualCreator",
                    branch: "main",
                    dirty: 0,
                    pinned: false,
                    selected: false,
                },
                DemoProject {
                    name: "documotion-studio",
                    branch: "main",
                    dirty: 1,
                    pinned: false,
                    selected: false,
                },
            ],
            active_term: 0,
            editing: false,
            locale: "TH",
        }
    }
}

// ---------------------------------------------------------------------------
// Font & Visual Setup
// ---------------------------------------------------------------------------
fn install_theme(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.window_fill = BG_WINDOW;
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.extreme_bg_color = BG_INPUT;
    visuals.faint_bg_color = BG_CARD;
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(46, 216, 243, 52);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT_CYAN);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, INK_SECONDARY);
    visuals.widgets.inactive.bg_fill = BG_PILL;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_GLASS);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, INK_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(7);
    visuals.widgets.hovered.bg_fill = BG_CARD_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, BORDER_STRONG);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(7);
    ctx.set_visuals(visuals);

    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(10.0, 4.0);
        style.spacing.scroll.floating = true;
        style.spacing.scroll.bar_width = 5.0;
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
        "inter".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Inter-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        "jetbrains_mono".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/JetBrainsMono-Regular.ttf"
        ))),
    );
    if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
        prop.insert(0, "inter".into());
    }
    if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
        mono.insert(0, "jetbrains_mono".into());
    }
    #[cfg(target_os = "macos")]
    if let Ok(bytes) = std::fs::read("/System/Library/Fonts/Thonburi.ttc") {
        fonts
            .font_data
            .insert("thai".into(), Arc::new(FontData::from_owned(bytes)));
        if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
            prop.push("thai".into());
        }
        if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
            mono.push("thai".into());
        }
    }
    ctx.set_fonts(fonts);
}

// ---------------------------------------------------------------------------
// Painter Helpers — Glass Sheen & Vector Icons (Zero Raw Emojis)
// ---------------------------------------------------------------------------
fn paint_glass_sheen(p: &egui::Painter, rect: Rect, top_alpha: u8) {
    let h = (rect.height() * 0.36).min(88.0);
    let r = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + h));
    let top = Color32::from_rgba_premultiplied(top_alpha, top_alpha, top_alpha, top_alpha);
    let mut mesh = Mesh::default();
    let idx = mesh.vertices.len() as u32;
    mesh.vertices.push(Vertex {
        pos: r.left_top(),
        uv: egui::epaint::WHITE_UV,
        color: top,
    });
    mesh.vertices.push(Vertex {
        pos: r.right_top(),
        uv: egui::epaint::WHITE_UV,
        color: top,
    });
    mesh.vertices.push(Vertex {
        pos: r.right_bottom(),
        uv: egui::epaint::WHITE_UV,
        color: Color32::TRANSPARENT,
    });
    mesh.vertices.push(Vertex {
        pos: r.left_bottom(),
        uv: egui::epaint::WHITE_UV,
        color: Color32::TRANSPARENT,
    });
    mesh.add_triangle(idx, idx + 1, idx + 2);
    mesh.add_triangle(idx, idx + 2, idx + 3);
    p.add(mesh);
    p.line_segment(
        [
            pos2(rect.left() + 10.0, rect.top() + 0.5),
            pos2(rect.right() - 10.0, rect.top() + 0.5),
        ],
        Stroke::new(1.0, BORDER_RIM_TOP),
    );
}

fn paint_ambient_backdrop(p: &egui::Painter, rect: Rect) {
    p.rect_filled(rect, 0.0, BG_WINDOW);
    // Subtle deep slate-indigo liquid glow in corners matching Concept 1 atmosphere.
    p.circle_filled(
        pos2(rect.left() + rect.width() * 0.14, rect.top() + 40.0),
        340.0,
        Color32::from_rgba_unmultiplied(46, 216, 243, 14),
    );
    p.circle_filled(
        pos2(rect.right() - rect.width() * 0.18, rect.top() + 60.0),
        380.0,
        Color32::from_rgba_unmultiplied(124, 58, 237, 16),
    );
}

#[derive(Clone, Copy)]
enum Icon {
    Layers,
    Folder,
    FolderPlus,
    Search,
    Pin,
    PinFilled,
    Branch,
    FileCode,
    Refresh,
    Close,
    Plus,
    ChevronDown,
    Check,
}

fn draw_icon(p: &egui::Painter, r: Rect, icon: Icon, color: Color32) {
    let s = Stroke::new(1.4, color);
    let pt = |x: f32, y: f32| pos2(r.left() + r.width() * x, r.top() + r.height() * y);
    match icon {
        Icon::Layers => {
            p.add(Shape::closed_line(
                vec![pt(0.5, 0.16), pt(0.88, 0.36), pt(0.5, 0.56), pt(0.12, 0.36)],
                s,
            ));
            p.line_segment([pt(0.14, 0.58), pt(0.5, 0.78)], s);
            p.line_segment([pt(0.5, 0.78), pt(0.86, 0.58)], s);
            p.line_segment([pt(0.14, 0.74), pt(0.5, 0.93)], s);
            p.line_segment([pt(0.5, 0.93), pt(0.86, 0.74)], s);
        }
        Icon::Folder | Icon::FolderPlus => {
            p.add(Shape::closed_line(
                vec![
                    pt(0.1, 0.24),
                    pt(0.4, 0.24),
                    pt(0.48, 0.36),
                    pt(0.9, 0.36),
                    pt(0.9, 0.82),
                    pt(0.1, 0.82),
                ],
                s,
            ));
            if matches!(icon, Icon::FolderPlus) {
                p.line_segment([pt(0.5, 0.48), pt(0.5, 0.72)], s);
                p.line_segment([pt(0.38, 0.6), pt(0.62, 0.6)], s);
            }
        }
        Icon::Search => {
            p.circle_stroke(pt(0.42, 0.42), r.width() * 0.27, s);
            p.line_segment([pt(0.62, 0.62), pt(0.88, 0.88)], s);
        }
        Icon::Pin | Icon::PinFilled => {
            p.line_segment([pt(0.5, 0.58), pt(0.5, 0.9)], s);
            let pts = vec![
                pt(0.32, 0.18),
                pt(0.68, 0.18),
                pt(0.6, 0.44),
                pt(0.75, 0.58),
                pt(0.25, 0.58),
                pt(0.4, 0.44),
            ];
            if matches!(icon, Icon::PinFilled) {
                p.add(Shape::convex_polygon(pts, color, Stroke::NONE));
            } else {
                p.add(Shape::closed_line(pts, s));
            }
        }
        Icon::Branch => {
            p.circle_stroke(pt(0.28, 0.24), r.width() * 0.12, s);
            p.circle_stroke(pt(0.28, 0.78), r.width() * 0.12, s);
            p.circle_stroke(pt(0.74, 0.34), r.width() * 0.12, s);
            p.line_segment([pt(0.28, 0.36), pt(0.28, 0.66)], s);
            p.line_segment([pt(0.28, 0.58), pt(0.64, 0.42)], s);
        }
        Icon::FileCode => {
            p.add(Shape::closed_line(
                vec![
                    pt(0.2, 0.12),
                    pt(0.62, 0.12),
                    pt(0.82, 0.32),
                    pt(0.82, 0.88),
                    pt(0.2, 0.88),
                ],
                s,
            ));
            p.line_segment([pt(0.42, 0.5), pt(0.32, 0.6)], s);
            p.line_segment([pt(0.32, 0.6), pt(0.42, 0.7)], s);
            p.line_segment([pt(0.58, 0.5), pt(0.68, 0.6)], s);
            p.line_segment([pt(0.68, 0.6), pt(0.58, 0.7)], s);
        }
        Icon::Refresh => {
            p.circle_stroke(pt(0.5, 0.5), r.width() * 0.33, s);
            p.line_segment([pt(0.72, 0.16), pt(0.84, 0.32)], s);
            p.line_segment([pt(0.84, 0.32), pt(0.66, 0.34)], s);
        }
        Icon::Close => {
            p.line_segment([pt(0.25, 0.25), pt(0.75, 0.75)], s);
            p.line_segment([pt(0.75, 0.25), pt(0.25, 0.75)], s);
        }
        Icon::Plus => {
            p.line_segment([pt(0.5, 0.2), pt(0.5, 0.8)], s);
            p.line_segment([pt(0.2, 0.5), pt(0.8, 0.5)], s);
        }
        Icon::ChevronDown => {
            p.line_segment([pt(0.24, 0.38), pt(0.5, 0.66)], s);
            p.line_segment([pt(0.5, 0.66), pt(0.76, 0.38)], s);
        }
        Icon::Check => {
            p.line_segment([pt(0.18, 0.54), pt(0.4, 0.76)], s);
            p.line_segment([pt(0.4, 0.76), pt(0.84, 0.26)], s);
        }
    }
}

fn draw_brand_hex(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter();
    p.rect(
        rect.shrink(1.0),
        CornerRadius::same(7),
        Color32::from_rgb(0x10, 0x15, 0x22),
        Stroke::new(1.2, Color32::from_rgba_unmultiplied(124, 58, 237, 175)),
        StrokeKind::Inside,
    );
    let c = rect.center();
    let r = size * 0.30;
    let pts = (0..6)
        .map(|i| {
            let a = (i as f32 * 60.0 - 90.0).to_radians();
            pos2(c.x + r * a.cos(), c.y + r * a.sin())
        })
        .collect::<Vec<_>>();
    p.add(Shape::closed_line(pts, Stroke::new(1.6, ACCENT_CYAN)));
    p.circle_filled(c, size * 0.09, ACCENT_CYAN);
    p.circle_filled(c, size * 0.04, Color32::from_rgb(0xcf, 0xfa, 0xfe));
}

fn icon_box(ui: &mut Ui, icon: Icon, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    draw_icon(ui.painter(), rect, icon, color);
}

// ---------------------------------------------------------------------------
// Concept 1 UI Layout
// ---------------------------------------------------------------------------
impl Concept1App {
    fn render_top_strip(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        egui::Panel::top("c1_top_strip")
            .exact_size(48.0)
            .frame(
                egui::Frame::NONE
                    .fill(BG_STRIP)
                    .stroke(Stroke::new(1.0, BORDER_GLASS))
                    .inner_margin(Margin::symmetric(14, 8)),
            )
            .show(ui, |ui| {
                let full_rect = ui.max_rect();
                paint_glass_sheen(ui.painter(), full_rect, 22);
                let drag =
                    ui.interact(full_rect, egui::Id::new("c1_drag"), Sense::click_and_drag());
                if drag.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                if drag.double_clicked() {
                    let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
                }

                ui.horizontal_centered(|ui| {
                    #[cfg(target_os = "macos")]
                    ui.add_space(74.0);

                    draw_brand_hex(ui, 24.0);
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new("RepoDeck")
                            .strong()
                            .size(15.0)
                            .color(INK_PRIMARY),
                    );
                    egui::Frame::NONE
                        .fill(Color32::from_rgba_unmultiplied(124, 58, 237, 42))
                        .stroke(Stroke::new(
                            1.0,
                            Color32::from_rgba_unmultiplied(139, 92, 246, 95),
                        ))
                        .corner_radius(CornerRadius::same(99))
                        .inner_margin(Margin::symmetric(8, 2))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("v0.2.0")
                                    .monospace()
                                    .size(10.5)
                                    .color(ACCENT_VIOLET_SOFT),
                            );
                        });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 7.0;

                        // TH button
                        let th_btn = egui::Button::new(
                            RichText::new(self.locale)
                                .size(11.5)
                                .strong()
                                .color(INK_PRIMARY),
                        )
                        .fill(BG_PILL)
                        .stroke(Stroke::new(1.0, BORDER_STRONG))
                        .corner_radius(CornerRadius::same(8))
                        .min_size(vec2(38.0, 28.0));
                        if ui.add(th_btn).clicked() {
                            self.locale = if self.locale == "TH" { "EN" } else { "TH" };
                        }

                        // Glass button
                        let glass_btn =
                            egui::Button::new(RichText::new("Glass").size(12.0).color(INK_PRIMARY))
                                .fill(BG_PILL)
                                .stroke(Stroke::new(1.0, BORDER_STRONG))
                                .corner_radius(CornerRadius::same(8))
                                .min_size(vec2(58.0, 28.0));
                        let _ = ui.add(glass_btn);

                        // Primary + New AI Terminal (luminous cyan pill)
                        let cta = egui::Button::new(
                            RichText::new("+ New AI Terminal")
                                .strong()
                                .size(12.0)
                                .color(Color32::from_rgb(0x06, 0x0c, 0x12)),
                        )
                        .fill(ACCENT_CYAN)
                        .stroke(Stroke::new(1.0, ACCENT_CYAN_SOFT))
                        .corner_radius(CornerRadius::same(8))
                        .min_size(vec2(132.0, 28.0));
                        let _ = ui.add(cta);

                        // Agent picker pill
                        egui::Frame::NONE
                            .fill(BG_PILL)
                            .stroke(Stroke::new(1.0, BORDER_STRONG))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(12, 5))
                            .show(ui, |ui| {
                                ui.set_min_size(vec2(82.0, 18.0));
                                ui.horizontal(|ui| {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        icon_box(ui, Icon::ChevronDown, 11.0, INK_MUTED);
                                        ui.add_space(28.0);
                                        ui.label(
                                            RichText::new("agy").size(12.0).color(INK_PRIMARY),
                                        );
                                    });
                                });
                            });

                        // Add / Scan Folder pill with icon on the LEFT
                        egui::Frame::NONE
                            .fill(BG_PILL)
                            .stroke(Stroke::new(1.0, BORDER_STRONG))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(10, 5))
                            .show(ui, |ui| {
                                ui.set_min_height(18.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    ui.label(
                                        RichText::new("Add / Scan Folder")
                                            .size(12.0)
                                            .color(INK_PRIMARY),
                                    );
                                    icon_box(ui, Icon::FolderPlus, 13.0, INK_SECONDARY);
                                });
                            });
                    });
                });
            });
    }

    fn render_activity_bar(&mut self, ui: &mut Ui) {
        egui::Panel::left("c1_activity")
            .exact_size(44.0)
            .resizable(false)
            .frame(
                egui::Frame::NONE
                    .fill(BG_SIDEBAR)
                    .stroke(Stroke::new(1.0, BORDER_GLASS))
                    .inner_margin(Margin::symmetric(6, 12)),
            )
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    for (tab, icon) in [
                        (SideTab::Projects, Icon::Layers),
                        (SideTab::Files, Icon::Folder),
                    ] {
                        let active = self.side_tab == tab;
                        let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
                        if active {
                            ui.painter().rect(
                                rect,
                                CornerRadius::same(8),
                                Color32::from_rgba_unmultiplied(46, 216, 243, 32),
                                Stroke::new(1.0, ACCENT_CYAN),
                                StrokeKind::Inside,
                            );
                        } else if resp.hovered() {
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::same(8),
                                Color32::from_rgba_unmultiplied(255, 255, 255, 14),
                            );
                        }
                        draw_icon(
                            ui.painter(),
                            rect.shrink(7.0),
                            icon,
                            if active { ACCENT_CYAN } else { INK_MUTED },
                        );
                        if resp.clicked() {
                            self.side_tab = tab;
                        }
                        ui.add_space(6.0);
                    }
                });
            });
    }

    fn render_sidebar(&mut self, ui: &mut Ui) {
        egui::Panel::left("c1_sidebar")
            .exact_size(240.0)
            .resizable(false)
            .frame(
                egui::Frame::NONE
                    .fill(BG_SIDEBAR)
                    .stroke(Stroke::new(1.0, BORDER_GLASS))
                    .inner_margin(Margin::symmetric(12, 12)),
            )
            .show(ui, |ui| {
                // Header: Projects   26
                ui.horizontal(|ui| {
                    icon_box(ui, Icon::Layers, 13.0, ACCENT_CYAN);
                    ui.label(
                        RichText::new("Projects")
                            .strong()
                            .size(13.0)
                            .color(INK_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new("26").monospace().size(12.0).color(INK_MUTED));
                    });
                });
                ui.add_space(8.0);

                // Recessed Search Box
                egui::Frame::NONE
                    .fill(BG_INPUT)
                    .stroke(Stroke::new(1.0, BORDER_STRONG))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(9, 7))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            icon_box(ui, Icon::Search, 12.5, INK_MUTED);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.search)
                                    .frame(egui::Frame::NONE)
                                    .hint_text(RichText::new("Search projects...").color(INK_MUTED))
                                    .desired_width(f32::INFINITY),
                            );
                        });
                    });
                ui.add_space(12.0);

                let mut clicked_idx = None;
                // PINNED section
                ui.horizontal(|ui| {
                    icon_box(ui, Icon::Pin, 10.5, INK_MUTED);
                    ui.label(RichText::new("PINNED").size(10.0).strong().color(INK_MUTED));
                });
                ui.add_space(4.0);
                for (i, proj) in self.projects.iter().enumerate().filter(|(_, p)| p.pinned) {
                    if project_card(ui, proj) {
                        clicked_idx = Some(i);
                    }
                }

                ui.add_space(10.0);
                // ALL PROJECTS section
                ui.horizontal(|ui| {
                    icon_box(ui, Icon::Layers, 10.5, INK_MUTED);
                    ui.label(
                        RichText::new("ALL PROJECTS")
                            .size(10.0)
                            .strong()
                            .color(INK_MUTED),
                    );
                });
                ui.add_space(4.0);
                for (i, proj) in self.projects.iter().enumerate().filter(|(_, p)| !p.pinned) {
                    if project_card(ui, proj) {
                        clicked_idx = Some(i);
                    }
                }

                if let Some(sel) = clicked_idx {
                    for (i, p) in self.projects.iter_mut().enumerate() {
                        p.selected = i == sel;
                    }
                }
            });
    }

    fn render_code_pane(&mut self, ui: &mut Ui) {
        let full_rect = ui.max_rect();
        ui.painter().rect(
            full_rect,
            CornerRadius::same(10),
            BG_WELL,
            Stroke::new(1.0, BORDER_STRONG),
            StrokeKind::Inside,
        );
        paint_glass_sheen(ui.painter(), full_rect, 18);

        // Header Toolbar flush at top
        let header_h = 40.0;
        let header_rect = Rect::from_min_size(full_rect.min, vec2(full_rect.width(), header_h));
        ui.painter().rect(
            header_rect,
            CornerRadius {
                nw: 10,
                ne: 10,
                sw: 0,
                se: 0,
            },
            Color32::from_rgba_premultiplied(15, 18, 25, 220),
            Stroke::new(1.0, BORDER_GLASS),
            StrokeKind::Inside,
        );
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(header_rect.shrink2(vec2(14.0, 6.0))),
            |ui| {
                ui.horizontal_centered(|ui| {
                    icon_box(ui, Icon::FileCode, 13.0, INK_SECONDARY);
                    ui.label(
                        RichText::new("divewithbear / src / ")
                            .size(12.0)
                            .color(INK_MUTED),
                    );
                    ui.label(
                        RichText::new("app.rs")
                            .strong()
                            .size(12.0)
                            .color(INK_PRIMARY),
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        icon_box(ui, Icon::Refresh, 13.0, INK_SECONDARY);
                        ui.add_space(4.0);
                        // auto-reload teal pill
                        egui::Frame::NONE
                            .fill(Color32::from_rgba_unmultiplied(45, 212, 191, 24))
                            .stroke(Stroke::new(
                                1.0,
                                Color32::from_rgba_unmultiplied(45, 212, 191, 100),
                            ))
                            .corner_radius(CornerRadius::same(99))
                            .inner_margin(Margin::symmetric(10, 3))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("auto-reload").size(11.0).color(ACCENT_TEAL),
                                );
                            });
                        ui.add_space(4.0);
                        // Segmented Edit | Save pill (explicit left-to-right order)
                        egui::Frame::NONE
                            .fill(BG_PILL)
                            .stroke(Stroke::new(1.0, BORDER_STRONG))
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(Margin::ZERO)
                            .show(ui, |ui| {
                                ui.set_width(88.0);
                                ui.set_height(22.0);
                                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    let edit_btn = egui::Button::new(
                                        RichText::new("Edit").strong().size(11.5).color(
                                            if !self.editing {
                                                INK_PRIMARY
                                            } else {
                                                INK_MUTED
                                            },
                                        ),
                                    )
                                    .fill(if !self.editing {
                                        Color32::from_rgb(0x28, 0x2d, 0x3d)
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .stroke(Stroke::NONE)
                                    .corner_radius(CornerRadius {
                                        nw: 6,
                                        sw: 6,
                                        ne: 0,
                                        se: 0,
                                    })
                                    .min_size(vec2(44.0, 22.0));
                                    if ui.add(edit_btn).clicked() {
                                        self.editing = true;
                                    }
                                    let save_btn =
                                        egui::Button::new(RichText::new("Save").size(11.5).color(
                                            if self.editing { ACCENT_CYAN } else { INK_MUTED },
                                        ))
                                        .fill(Color32::TRANSPARENT)
                                        .stroke(Stroke::NONE)
                                        .corner_radius(CornerRadius {
                                            nw: 0,
                                            sw: 0,
                                            ne: 6,
                                            se: 6,
                                        })
                                        .min_size(vec2(44.0, 22.0));
                                    if ui.add(save_btn).clicked() {
                                        self.editing = false;
                                    }
                                });
                            });
                    });
                });
            },
        );

        // Rust Code Preview matching Concept 1
        let code_lines: Vec<(usize, Vec<(&str, Color32)>)> = vec![
            (
                1,
                vec![
                    ("use ", SYN_KW),
                    ("std::sync::", INK_PRIMARY),
                    ("Arc", SYN_TYPE),
                    (";", SYN_PUNCT),
                ],
            ),
            (
                2,
                vec![
                    ("use ", SYN_KW),
                    ("tokio::sync::", INK_PRIMARY),
                    ("Mutex", SYN_TYPE),
                    (";", SYN_PUNCT),
                ],
            ),
            (3, vec![]),
            (4, vec![]),
            (
                5,
                vec![
                    ("pub struct ", SYN_KW),
                    ("RepoDeckWindow", SYN_TYPE),
                    (" {", SYN_PUNCT),
                ],
            ),
            (
                6,
                vec![
                    ("    pub ", SYN_KW),
                    ("id: ", INK_PRIMARY),
                    ("String", SYN_TYPE),
                    (",", SYN_PUNCT),
                ],
            ),
            (
                7,
                vec![
                    ("    pub ", SYN_KW),
                    ("title: ", INK_PRIMARY),
                    ("String", SYN_TYPE),
                    (",", SYN_PUNCT),
                ],
            ),
            (
                8,
                vec![
                    ("    pub ", SYN_KW),
                    ("active_project: ", INK_PRIMARY),
                    ("Arc", SYN_TYPE),
                    ("<", SYN_PUNCT),
                    ("Project", SYN_TYPE),
                    (">,", SYN_PUNCT),
                ],
            ),
            (9, vec![("}", SYN_PUNCT)]),
            (10, vec![]),
            (11, vec![]),
            (
                12,
                vec![
                    ("impl ", SYN_KW),
                    ("RepoDeckWindow", SYN_TYPE),
                    (" {", SYN_PUNCT),
                ],
            ),
            (
                13,
                vec![
                    ("    pub async fn ", SYN_KW),
                    ("new", SYN_FN),
                    ("(project: ", INK_PRIMARY),
                    ("Project", SYN_TYPE),
                    (") -> ", SYN_PUNCT),
                    ("Self", SYN_TYPE),
                    (" {", SYN_PUNCT),
                ],
            ),
            (14, vec![]),
            (
                15,
                vec![
                    ("        ", INK_PRIMARY),
                    ("Self", SYN_TYPE),
                    (" {", SYN_PUNCT),
                ],
            ),
            (
                16,
                vec![
                    ("            id: ", INK_PRIMARY),
                    ("format!", SYN_FN),
                    ("(", SYN_PUNCT),
                    ("\"win-{}\"", SYN_STR),
                    (", uuid::", SYN_PUNCT),
                    ("Uuid::new_v4", SYN_FN),
                    ("()),", SYN_PUNCT),
                ],
            ),
            (
                17,
                vec![
                    ("            title: ", INK_PRIMARY),
                    ("\"RepoDeck v0.2.0\"", SYN_STR),
                    (".", SYN_PUNCT),
                    ("to_string", SYN_FN),
                    ("(),", SYN_PUNCT),
                ],
            ),
            (
                18,
                vec![
                    ("            active_project: ", INK_PRIMARY),
                    ("Arc::new", SYN_FN),
                    ("(project),", SYN_PUNCT),
                ],
            ),
            (19, vec![("        }", SYN_PUNCT)]),
            (20, vec![]),
            (21, vec![("    }", SYN_PUNCT)]),
            (22, vec![]),
            (
                23,
                vec![
                    ("    async fn ", SYN_KW),
                    ("attach_terminal", SYN_FN),
                    ("(&mut self) -> ", SYN_PUNCT),
                    ("Result", SYN_TYPE),
                    ("<(), ", SYN_PUNCT),
                    ("Error", SYN_TYPE),
                    ("> {", SYN_PUNCT),
                ],
            ),
            (
                24,
                vec![
                    ("        let mut ", SYN_KW),
                    ("terminal = ", INK_PRIMARY),
                    ("Terminal::spawn", SYN_FN),
                    ("().", SYN_PUNCT),
                    ("await", SYN_KW),
                    ("?;", SYN_PUNCT),
                ],
            ),
            (
                25,
                vec![
                    ("        terminal.", INK_PRIMARY),
                    ("connect_agent", SYN_FN),
                    ("(", SYN_PUNCT),
                    ("\"agy\"", SYN_STR),
                    (").", SYN_PUNCT),
                    ("await", SYN_KW),
                    ("?;", SYN_PUNCT),
                ],
            ),
            (26, vec![]),
            (27, vec![]),
            (
                28,
                vec![
                    ("        ", INK_PRIMARY),
                    ("Ok", SYN_TYPE),
                    ("(())", SYN_PUNCT),
                ],
            ),
            (29, vec![("    }", SYN_PUNCT)]),
            (30, vec![]),
            (31, vec![("}", SYN_PUNCT)]),
            (32, vec![]),
        ];

        let mono = FontId::monospace(12.2);
        let line_h = 19.2;
        let body_area = Rect::from_min_max(
            pos2(full_rect.left() + 1.0, header_rect.bottom()),
            pos2(full_rect.right() - 1.0, full_rect.bottom() - 1.0),
        );
        let p = ui.painter_at(body_area);
        let gutter_x = body_area.left() + 34.0;
        let code_x = body_area.left() + 52.0;

        for (i, (num, spans)) in code_lines.iter().enumerate() {
            let y = body_area.top() + 10.0 + i as f32 * line_h;
            if y + line_h > body_area.bottom() {
                break;
            }
            if *num == 14 {
                p.rect_filled(
                    Rect::from_min_max(
                        pos2(body_area.left() + 1.0, y - 1.0),
                        pos2(body_area.right() - 1.0, y + line_h - 1.0),
                    ),
                    0.0,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 10),
                );
            }
            p.text(
                pos2(gutter_x, y + 2.0),
                Align2::RIGHT_TOP,
                format!("{num}"),
                mono.clone(),
                INK_MUTED,
            );
            let mut x = code_x;
            for (tok, col) in spans {
                let g = p.layout_no_wrap((*tok).to_string(), mono.clone(), *col);
                let w = g.size().x;
                p.galley(pos2(x, y + 2.0), g, *col);
                x += w;
            }
        }
    }

    fn render_terminal_pane(&mut self, ui: &mut Ui) {
        let full_rect = ui.max_rect();
        ui.painter().rect(
            full_rect,
            CornerRadius::same(10),
            BG_WELL,
            Stroke::new(1.0, BORDER_STRONG),
            StrokeKind::Inside,
        );
        paint_glass_sheen(ui.painter(), full_rect, 18);

        let bar_rect = Rect::from_min_max(
            full_rect.min,
            pos2(full_rect.right(), full_rect.top() + 36.0),
        );
        let p_bar = ui.painter_at(bar_rect);
        p_bar.line_segment(
            [
                pos2(bar_rect.left(), bar_rect.bottom()),
                pos2(bar_rect.right(), bar_rect.bottom()),
            ],
            Stroke::new(1.0, BORDER_GLASS),
        );

        for (idx, title) in ["divewithbear - agy", "RepoDeck - claude"]
            .iter()
            .enumerate()
        {
            let tab_rect = Rect::from_min_size(
                pos2(bar_rect.left() + idx as f32 * 154.0, bar_rect.top()),
                vec2(154.0, 36.0),
            );
            let resp = ui.interact(tab_rect, ui.id().with(("c1_tab", idx)), Sense::click());
            let active = self.active_term == idx;
            if active {
                p_bar.rect_filled(
                    tab_rect,
                    CornerRadius {
                        nw: if idx == 0 { 10 } else { 0 },
                        ne: 0,
                        sw: 0,
                        se: 0,
                    },
                    Color32::from_rgba_unmultiplied(46, 216, 243, 18),
                );
                p_bar.line_segment(
                    [
                        pos2(tab_rect.left() + 10.0, tab_rect.bottom() - 1.0),
                        pos2(tab_rect.right() - 10.0, tab_rect.bottom() - 1.0),
                    ],
                    Stroke::new(1.8, ACCENT_CYAN),
                );
            }
            p_bar.line_segment(
                [
                    pos2(tab_rect.right(), tab_rect.top() + 8.0),
                    pos2(tab_rect.right(), tab_rect.bottom() - 8.0),
                ],
                Stroke::new(1.0, BORDER_GLASS),
            );
            p_bar.text(
                pos2(tab_rect.left() + 14.0, tab_rect.center().y),
                Align2::LEFT_CENTER,
                *title,
                FontId::proportional(11.8),
                if active { INK_PRIMARY } else { INK_MUTED },
            );
            draw_icon(
                &p_bar,
                Rect::from_center_size(
                    pos2(tab_rect.right() - 16.0, tab_rect.center().y),
                    vec2(9.0, 9.0),
                ),
                Icon::Close,
                INK_MUTED,
            );
            if resp.clicked() {
                self.active_term = idx;
            }
        }

        let plus_r = Rect::from_min_size(
            pos2(bar_rect.left() + 308.0, bar_rect.top()),
            vec2(34.0, 36.0),
        );
        draw_icon(
            &p_bar,
            Rect::from_center_size(plus_r.center(), vec2(12.0, 12.0)),
            Icon::Plus,
            INK_SECONDARY,
        );

        let body = Rect::from_min_max(
            pos2(full_rect.left() + 1.0, bar_rect.bottom()),
            pos2(full_rect.right() - 1.0, full_rect.bottom() - 1.0),
        );
        let p = ui.painter_at(body);
        let mono = FontId::monospace(12.2);
        let x = body.left() + 18.0;
        let mut y = body.top() + 20.0;
        let lh = 22.0;

        p.text(
            pos2(x, y),
            Align2::LEFT_TOP,
            "[Agent Session: agy · divewithbear]",
            mono.clone(),
            ACCENT_CYAN,
        );
        y += lh * 1.6;

        for line in ["Analyzed 12 project files", "Indexing repository complete"] {
            draw_icon(
                &p,
                Rect::from_min_size(pos2(x, y + 3.0), vec2(11.0, 11.0)),
                Icon::Check,
                STATUS_GREEN,
            );
            p.text(
                pos2(x + 17.0, y),
                Align2::LEFT_TOP,
                line,
                mono.clone(),
                INK_SECONDARY,
            );
            y += lh;
        }
        y += lh * 0.6;

        let mut dx = x;
        for (seg, col) in [
            ("git diff: src/app.rs ", INK_SECONDARY),
            ("+24 ", STATUS_GREEN),
            ("-6", STATUS_ROSE),
        ] {
            let g = p.layout_no_wrap(seg.into(), mono.clone(), col);
            let w = g.size().x;
            p.galley(pos2(dx, y), g, col);
            dx += w;
        }
        y += lh * 1.6;

        p.text(
            pos2(x, y),
            Align2::LEFT_TOP,
            "cargo clippy --all-targets -> 0 warnings",
            mono.clone(),
            INK_SECONDARY,
        );
        y += lh;
        p.text(
            pos2(x, y),
            Align2::LEFT_TOP,
            "cargo test -> 16/16 tests passed",
            mono.clone(),
            INK_SECONDARY,
        );
        y += lh * 1.6;

        let prompt = "> running agent commands...";
        let g = p.layout_no_wrap(prompt.into(), mono.clone(), INK_PRIMARY);
        let pw = g.size().x;
        p.galley(pos2(x, y), g, INK_PRIMARY);
        p.rect_filled(
            Rect::from_min_size(pos2(x + pw + 3.0, y - 1.0), vec2(8.0, 16.0)),
            1.0,
            ACCENT_CYAN,
        );
    }
}

fn project_card(ui: &mut Ui, p: &DemoProject) -> bool {
    let fill = if p.selected {
        Color32::from_rgba_unmultiplied(46, 216, 243, 28)
    } else {
        BG_CARD
    };
    let stroke = if p.selected {
        Stroke::new(1.3, ACCENT_CYAN)
    } else {
        Stroke::new(1.0, BORDER_GLASS)
    };
    let mut clicked = false;
    let resp = egui::Frame::NONE
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let name_resp =
                ui.add(
                    egui::Label::new(RichText::new(p.name).strong().size(12.5).color(
                        if p.selected {
                            INK_PRIMARY
                        } else {
                            INK_SECONDARY
                        },
                    ))
                    .sense(Sense::click()),
                );
            if name_resp.clicked() {
                clicked = true;
            }
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let col = if p.dirty > 0 { STATUS_AMBER } else { INK_MUTED };
                icon_box(ui, Icon::Branch, 11.5, col);
                let txt = if p.dirty > 0 {
                    format!("{} *{}", p.branch, p.dirty)
                } else {
                    p.branch.to_string()
                };
                ui.label(RichText::new(txt).monospace().size(11.0).color(col));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    icon_box(
                        ui,
                        if p.pinned { Icon::PinFilled } else { Icon::Pin },
                        11.5,
                        if p.pinned { ACCENT_VIOLET } else { INK_MUTED },
                    );
                });
            });
        });
    if p.selected {
        // Subtle inner cyan luminous rim matching Concept 1 active card.
        ui.painter().rect_stroke(
            resp.response.rect.expand(1.5),
            CornerRadius::same(9),
            Stroke::new(2.0, Color32::from_rgba_unmultiplied(46, 216, 243, 45)),
            StrokeKind::Outside,
        );
    }
    ui.add_space(6.0);
    clicked
}

impl eframe::App for Concept1App {
    fn clear_color(&self, _visuals: &Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let win_rect = ui.max_rect();
        paint_ambient_backdrop(ui.painter(), win_rect);

        self.render_top_strip(ui);
        self.render_activity_bar(ui);
        self.render_sidebar(ui);

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.inner_margin(Margin::same(10)))
            .show(ui, |ui| {
                let full = ui.available_rect_before_wrap();
                let gap = 10.0;
                let left_w = ((full.width() - gap) * 0.60).max(320.0);
                let code_rect = Rect::from_min_size(full.min, vec2(left_w, full.height()));
                let term_rect =
                    Rect::from_min_max(pos2(code_rect.right() + gap, full.top()), full.max);
                ui.scope_builder(egui::UiBuilder::new().max_rect(code_rect), |ui| {
                    self.render_code_pane(ui);
                });
                ui.scope_builder(egui::UiBuilder::new().max_rect(term_rect), |ui| {
                    self.render_terminal_pane(ui);
                });
            });
    }
}

fn main() -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([960.0, 620.0])
        .with_transparent(true)
        .with_title("RepoDeck — Concept 1");

    #[cfg(target_os = "macos")]
    {
        viewport = viewport
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "RepoDeck — Concept 1",
        options,
        Box::new(|cc| {
            install_theme(&cc.egui_ctx);
            Ok(Box::new(Concept1App::default()))
        }),
    )
}
