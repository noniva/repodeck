use crate::ui::theme::ACCENT_CYAN;
use egui::{pos2, Color32, CornerRadius, Rect, Sense, Shape, Stroke, Ui, Vec2};

#[derive(Clone, Copy, Debug)]
pub enum Icon {
    Pin,
    PinOff,
    PinFilled,
    Search,
    FolderPlus,
    Refresh,
    Terminal,
    ExternalLink,
    GitBranch,
    FileCode,
    FileText,
    Folder,
    FolderOpen,
    ChevronLeft,
    ChevronRight,
    ChevronDown,
    Close,
    Trash,
    AlertTriangle,
    Copy,
    Layers,
    FolderGit,
    Zap,
    Briefcase,
    FlaskConical,
    Archive,
    AppWindow,
    Settings,
    Globe,
    Sliders,
    Bot,
    Play,
    Pause,
    Volume,
    VolumeMute,
    Cube,
    LayoutReset,
    Plus,
    MoreVertical,
    History,
    Crosshair,
}

pub fn draw_brand_logo(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter();
    p.rect(
        rect.shrink(1.0),
        CornerRadius::same((size * 0.25) as u8),
        Color32::from_rgb(0x10, 0x13, 0x1d),
        Stroke::new(1.2, Color32::from_rgba_unmultiplied(124, 58, 237, 175)),
        egui::StrokeKind::Inside,
    );
    let c = rect.center();
    let r = size * 0.29;
    let pts = (0..6)
        .map(|i| {
            let a = (i as f32 * 60.0 - 90.0).to_radians();
            pos2(c.x + r * a.cos(), c.y + r * a.sin())
        })
        .collect::<Vec<_>>();
    p.add(Shape::closed_line(pts, Stroke::new(1.5, ACCENT_CYAN)));
    p.circle_filled(c, size * 0.085, ACCENT_CYAN);
    p.circle_filled(
        c,
        size * 0.04,
        Color32::from_rgba_unmultiplied(207, 250, 254, 220),
    );
}

pub fn icon_from_switcher_name(name: &str) -> Icon {
    match name {
        "folder-git" => Icon::FolderGit,
        "layers" => Icon::Layers,
        "zap" => Icon::Zap,
        "briefcase" => Icon::Briefcase,
        "flask-conical" => Icon::FlaskConical,
        "archive" => Icon::Archive,
        "app-window" => Icon::AppWindow,
        "settings" => Icon::Settings,
        _ => Icon::Folder,
    }
}

pub fn draw_icon(ui: &mut Ui, icon: Icon, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint_icon(ui.painter(), rect, icon, color);
}

pub fn icon_button(
    ui: &mut Ui,
    icon: Icon,
    size: f32,
    color: Color32,
    tooltip: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size + 8.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(6),
            Color32::from_rgba_unmultiplied(255, 255, 255, 18),
        );
    }
    paint_icon(ui.painter(), rect.shrink(4.0), icon, color);
    resp.on_hover_text(tooltip)
}

pub fn paint_icon(p: &egui::Painter, r: Rect, icon: Icon, color: Color32) {
    let s = Stroke::new(1.5, color);
    let w = r.width();
    let h = r.height();
    let pt = |x: f32, y: f32| pos2(r.left() + w * x, r.top() + h * y);

    match icon {
        Icon::Search => {
            p.circle_stroke(pt(0.42, 0.42), w * 0.28, s);
            p.line_segment([pt(0.63, 0.63), pt(0.88, 0.88)], s);
        }
        Icon::Pin | Icon::PinOff | Icon::PinFilled => {
            p.line_segment([pt(0.5, 0.58), pt(0.5, 0.9)], s);
            let pts = vec![
                pt(0.32, 0.2),
                pt(0.68, 0.2),
                pt(0.6, 0.45),
                pt(0.75, 0.58),
                pt(0.25, 0.58),
                pt(0.4, 0.45),
            ];
            if matches!(icon, Icon::PinFilled) {
                p.add(Shape::convex_polygon(pts, color, Stroke::NONE));
            } else {
                p.add(Shape::closed_line(pts, s));
            }
            if matches!(icon, Icon::PinOff) {
                p.line_segment([pt(0.18, 0.18), pt(0.85, 0.85)], s);
            }
        }
        Icon::Folder | Icon::FolderOpen | Icon::FolderPlus => {
            let pts = vec![
                pt(0.12, 0.26),
                pt(0.4, 0.26),
                pt(0.48, 0.36),
                pt(0.88, 0.36),
                pt(0.88, 0.82),
                pt(0.12, 0.82),
            ];
            p.add(Shape::closed_line(pts, s));
            if matches!(icon, Icon::FolderOpen) {
                p.line_segment([pt(0.14, 0.55), pt(0.86, 0.55)], s);
            }
            if matches!(icon, Icon::FolderPlus) {
                p.line_segment([pt(0.5, 0.48), pt(0.5, 0.72)], s);
                p.line_segment([pt(0.38, 0.6), pt(0.62, 0.6)], s);
            }
        }
        Icon::Refresh => {
            // Open clockwise arc (Lucide RotateCw) so it reads unmistakably as reload at 12px.
            let rad = 0.34;
            let start = 25.0_f32.to_radians();
            let end = 325.0_f32.to_radians();
            let steps = 18;
            let arc: Vec<_> = (0..=steps)
                .map(|i| {
                    let t = start + (end - start) * (i as f32 / steps as f32);
                    pt(0.5 + rad * t.cos(), 0.5 + rad * t.sin())
                })
                .collect();
            let tip = *arc.last().unwrap_or(&pt(0.78, 0.31));
            p.add(Shape::line(arc, s));
            p.line_segment([pt(0.78, 0.10), tip], s);
            p.line_segment([pt(0.56, 0.31), tip], s);
        }
        Icon::LayoutReset => {
            // Three-pane window (sidebar | preview | terminal).
            p.rect_stroke(
                Rect::from_min_max(pt(0.12, 0.2), pt(0.88, 0.8)),
                CornerRadius::same(2),
                s,
                egui::StrokeKind::Inside,
            );
            p.line_segment([pt(0.34, 0.2), pt(0.34, 0.8)], s);
            p.line_segment([pt(0.64, 0.2), pt(0.64, 0.8)], s);
        }
        Icon::Plus => {
            p.line_segment([pt(0.5, 0.18), pt(0.5, 0.82)], s);
            p.line_segment([pt(0.18, 0.5), pt(0.82, 0.5)], s);
        }
        Icon::MoreVertical => {
            for y in [0.22, 0.5, 0.78] {
                p.circle_filled(pt(0.5, y), w * 0.08, color);
            }
        }
        Icon::Terminal => {
            p.rect_stroke(
                r.shrink(1.0),
                CornerRadius::same(2),
                s,
                egui::StrokeKind::Inside,
            );
            p.line_segment([pt(0.26, 0.36), pt(0.44, 0.5)], s);
            p.line_segment([pt(0.44, 0.5), pt(0.26, 0.64)], s);
            p.line_segment([pt(0.52, 0.64), pt(0.74, 0.64)], s);
        }
        Icon::ExternalLink => {
            p.line_segment([pt(0.55, 0.18), pt(0.85, 0.18)], s);
            p.line_segment([pt(0.85, 0.18), pt(0.85, 0.48)], s);
            p.line_segment([pt(0.44, 0.56), pt(0.85, 0.18)], s);
            p.line_segment([pt(0.2, 0.32), pt(0.2, 0.82)], s);
            p.line_segment([pt(0.2, 0.82), pt(0.72, 0.82)], s);
        }
        Icon::GitBranch => {
            p.circle_stroke(pt(0.3, 0.25), w * 0.12, s);
            p.circle_stroke(pt(0.3, 0.78), w * 0.12, s);
            p.circle_stroke(pt(0.72, 0.35), w * 0.12, s);
            p.line_segment([pt(0.3, 0.37), pt(0.3, 0.66)], s);
            p.line_segment([pt(0.3, 0.58), pt(0.64, 0.42)], s);
        }
        Icon::FileCode | Icon::FileText => {
            p.add(Shape::closed_line(
                vec![
                    pt(0.22, 0.12),
                    pt(0.62, 0.12),
                    pt(0.8, 0.3),
                    pt(0.8, 0.88),
                    pt(0.22, 0.88),
                ],
                s,
            ));
            if matches!(icon, Icon::FileText) {
                p.line_segment([pt(0.35, 0.48), pt(0.67, 0.48)], s);
                p.line_segment([pt(0.35, 0.66), pt(0.62, 0.66)], s);
            } else {
                p.line_segment([pt(0.42, 0.48), pt(0.32, 0.58)], s);
                p.line_segment([pt(0.32, 0.58), pt(0.42, 0.68)], s);
                p.line_segment([pt(0.58, 0.48), pt(0.68, 0.58)], s);
                p.line_segment([pt(0.68, 0.58), pt(0.58, 0.68)], s);
            }
        }
        Icon::ChevronLeft => {
            p.line_segment([pt(0.62, 0.22), pt(0.32, 0.5)], s);
            p.line_segment([pt(0.32, 0.5), pt(0.62, 0.78)], s);
        }
        Icon::ChevronRight => {
            p.line_segment([pt(0.38, 0.22), pt(0.68, 0.5)], s);
            p.line_segment([pt(0.68, 0.5), pt(0.38, 0.78)], s);
        }
        Icon::ChevronDown => {
            p.line_segment([pt(0.22, 0.38), pt(0.5, 0.68)], s);
            p.line_segment([pt(0.5, 0.68), pt(0.78, 0.38)], s);
        }
        Icon::Close => {
            p.line_segment([pt(0.24, 0.24), pt(0.76, 0.76)], s);
            p.line_segment([pt(0.76, 0.24), pt(0.24, 0.76)], s);
        }
        Icon::Trash => {
            p.line_segment([pt(0.2, 0.28), pt(0.8, 0.28)], s);
            p.rect_stroke(
                Rect::from_min_max(pt(0.28, 0.28), pt(0.72, 0.85)),
                CornerRadius::same(1),
                s,
                egui::StrokeKind::Inside,
            );
            p.line_segment([pt(0.4, 0.16), pt(0.6, 0.16)], s);
        }
        Icon::AlertTriangle => {
            p.add(Shape::closed_line(
                vec![pt(0.5, 0.14), pt(0.88, 0.84), pt(0.12, 0.84)],
                s,
            ));
            p.line_segment([pt(0.5, 0.4), pt(0.5, 0.6)], s);
            p.circle_filled(pt(0.5, 0.72), w * 0.05, color);
        }
        Icon::Copy => {
            p.rect_stroke(
                Rect::from_min_max(pt(0.34, 0.32), pt(0.84, 0.84)),
                CornerRadius::same(1),
                s,
                egui::StrokeKind::Inside,
            );
            p.line_segment([pt(0.18, 0.66), pt(0.18, 0.18)], s);
            p.line_segment([pt(0.18, 0.18), pt(0.66, 0.18)], s);
        }
        Icon::Layers => {
            p.add(Shape::closed_line(
                vec![pt(0.5, 0.16), pt(0.88, 0.36), pt(0.5, 0.56), pt(0.12, 0.36)],
                s,
            ));
            p.line_segment([pt(0.14, 0.58), pt(0.5, 0.78)], s);
            p.line_segment([pt(0.5, 0.78), pt(0.86, 0.58)], s);
        }
        Icon::FolderGit => {
            p.add(Shape::closed_line(
                vec![
                    pt(0.12, 0.24),
                    pt(0.4, 0.24),
                    pt(0.48, 0.34),
                    pt(0.88, 0.34),
                    pt(0.88, 0.84),
                    pt(0.12, 0.84),
                ],
                s,
            ));
            p.circle_filled(pt(0.38, 0.6), w * 0.07, color);
            p.circle_filled(pt(0.64, 0.6), w * 0.07, color);
            p.line_segment([pt(0.44, 0.6), pt(0.58, 0.6)], s);
        }
        Icon::Zap => {
            p.add(Shape::closed_line(
                vec![
                    pt(0.56, 0.12),
                    pt(0.22, 0.54),
                    pt(0.5, 0.54),
                    pt(0.44, 0.88),
                    pt(0.78, 0.46),
                    pt(0.5, 0.46),
                ],
                s,
            ));
        }
        Icon::Briefcase => {
            p.rect_stroke(
                Rect::from_min_max(pt(0.14, 0.32), pt(0.86, 0.84)),
                CornerRadius::same(2),
                s,
                egui::StrokeKind::Inside,
            );
            p.rect_stroke(
                Rect::from_min_max(pt(0.36, 0.16), pt(0.64, 0.32)),
                CornerRadius::same(1),
                s,
                egui::StrokeKind::Inside,
            );
            p.line_segment([pt(0.16, 0.56), pt(0.84, 0.56)], s);
        }
        Icon::FlaskConical => {
            p.line_segment([pt(0.36, 0.16), pt(0.64, 0.16)], s);
            p.add(Shape::closed_line(
                vec![
                    pt(0.42, 0.16),
                    pt(0.58, 0.16),
                    pt(0.58, 0.38),
                    pt(0.84, 0.82),
                    pt(0.16, 0.82),
                    pt(0.42, 0.38),
                ],
                s,
            ));
            p.line_segment([pt(0.28, 0.64), pt(0.72, 0.64)], s);
        }
        Icon::Archive => {
            p.rect_stroke(
                Rect::from_min_max(pt(0.12, 0.18), pt(0.88, 0.36)),
                CornerRadius::same(1),
                s,
                egui::StrokeKind::Inside,
            );
            p.rect_stroke(
                Rect::from_min_max(pt(0.18, 0.36), pt(0.82, 0.84)),
                CornerRadius::same(1),
                s,
                egui::StrokeKind::Inside,
            );
            p.line_segment([pt(0.4, 0.56), pt(0.6, 0.56)], s);
        }
        Icon::AppWindow => {
            p.rect_stroke(
                Rect::from_min_max(pt(0.12, 0.18), pt(0.88, 0.82)),
                CornerRadius::same(2),
                s,
                egui::StrokeKind::Inside,
            );
            p.line_segment([pt(0.14, 0.36), pt(0.86, 0.36)], s);
            p.circle_filled(pt(0.24, 0.27), w * 0.04, color);
            p.circle_filled(pt(0.36, 0.27), w * 0.04, color);
        }
        Icon::Settings => {
            p.circle_stroke(pt(0.5, 0.5), w * 0.16, s);
            p.circle_stroke(pt(0.5, 0.5), w * 0.34, s);
        }
        Icon::Globe => {
            p.circle_stroke(pt(0.5, 0.5), w * 0.38, s);
            p.line_segment([pt(0.14, 0.5), pt(0.86, 0.5)], s);
            p.line_segment([pt(0.5, 0.12), pt(0.5, 0.88)], s);
            p.line_segment([pt(0.34, 0.2), pt(0.34, 0.8)], Stroke::new(1.1, color));
            p.line_segment([pt(0.66, 0.2), pt(0.66, 0.8)], Stroke::new(1.1, color));
        }
        Icon::Sliders => {
            p.line_segment([pt(0.14, 0.26), pt(0.86, 0.26)], s);
            p.line_segment([pt(0.14, 0.5), pt(0.86, 0.5)], s);
            p.line_segment([pt(0.14, 0.74), pt(0.86, 0.74)], s);
            p.circle_filled(pt(0.36, 0.26), w * 0.09, color);
            p.circle_filled(pt(0.68, 0.5), w * 0.09, color);
            p.circle_filled(pt(0.42, 0.74), w * 0.09, color);
        }
        Icon::Bot => {
            p.line_segment([pt(0.5, 0.14), pt(0.5, 0.3)], s);
            p.circle_filled(pt(0.5, 0.14), w * 0.06, color);
            p.rect_stroke(
                Rect::from_min_max(pt(0.16, 0.3), pt(0.84, 0.82)),
                CornerRadius::same(3),
                s,
                egui::StrokeKind::Inside,
            );
            p.circle_filled(pt(0.38, 0.54), w * 0.065, color);
            p.circle_filled(pt(0.62, 0.54), w * 0.065, color);
            p.line_segment([pt(0.36, 0.7), pt(0.64, 0.7)], Stroke::new(1.2, color));
        }
        Icon::Play => {
            p.add(Shape::convex_polygon(
                vec![pt(0.28, 0.18), pt(0.82, 0.5), pt(0.28, 0.82)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Pause => {
            p.rect_filled(Rect::from_min_max(pt(0.24, 0.2), pt(0.42, 0.8)), 1.0, color);
            p.rect_filled(Rect::from_min_max(pt(0.58, 0.2), pt(0.76, 0.8)), 1.0, color);
        }
        Icon::Volume | Icon::VolumeMute => {
            p.add(Shape::closed_line(
                vec![
                    pt(0.14, 0.38),
                    pt(0.32, 0.38),
                    pt(0.52, 0.2),
                    pt(0.52, 0.8),
                    pt(0.32, 0.62),
                    pt(0.14, 0.62),
                ],
                s,
            ));
            if matches!(icon, Icon::VolumeMute) {
                p.line_segment([pt(0.66, 0.36), pt(0.88, 0.64)], s);
                p.line_segment([pt(0.88, 0.36), pt(0.66, 0.64)], s);
            } else {
                p.line_segment([pt(0.68, 0.36), pt(0.74, 0.5)], s);
                p.line_segment([pt(0.74, 0.5), pt(0.68, 0.64)], s);
                p.line_segment([pt(0.82, 0.26), pt(0.9, 0.5)], s);
                p.line_segment([pt(0.9, 0.5), pt(0.82, 0.74)], s);
            }
        }
        Icon::Cube => {
            p.add(Shape::closed_line(
                vec![
                    pt(0.5, 0.12),
                    pt(0.86, 0.32),
                    pt(0.86, 0.7),
                    pt(0.5, 0.9),
                    pt(0.14, 0.7),
                    pt(0.14, 0.32),
                ],
                s,
            ));
            p.line_segment([pt(0.5, 0.52), pt(0.5, 0.9)], s);
            p.line_segment([pt(0.5, 0.52), pt(0.14, 0.32)], s);
            p.line_segment([pt(0.5, 0.52), pt(0.86, 0.32)], s);
        }
        Icon::History => {
            // Lucide History: counterclockwise arc + top-left arrowhead + clock hands.
            let rad = 0.36;
            let start = (-150.0_f32).to_radians();
            let end = 140.0_f32.to_radians();
            let steps = 18;
            let arc: Vec<_> = (0..=steps)
                .map(|i| {
                    let t = start + (end - start) * (i as f32 / steps as f32);
                    pt(0.5 + rad * t.cos(), 0.5 + rad * t.sin())
                })
                .collect();
            let tip = arc[0];
            p.add(Shape::line(arc, s));
            p.line_segment([pt(0.16, 0.16), tip], s);
            p.line_segment([pt(0.36, 0.32), tip], s);
            p.line_segment([pt(0.5, 0.5), pt(0.5, 0.3)], s);
            p.line_segment([pt(0.5, 0.5), pt(0.66, 0.58)], s);
        }
        Icon::Crosshair => {
            p.circle_stroke(pt(0.5, 0.5), w * 0.28, s);
            p.line_segment([pt(0.5, 0.1), pt(0.5, 0.28)], s);
            p.line_segment([pt(0.5, 0.72), pt(0.5, 0.9)], s);
            p.line_segment([pt(0.1, 0.5), pt(0.28, 0.5)], s);
            p.line_segment([pt(0.72, 0.5), pt(0.9, 0.5)], s);
        }
    }
}
