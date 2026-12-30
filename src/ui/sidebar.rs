use crate::projects::{GitBadge, ProjectIcon, ProjectSwitcherMeta};
use crate::state::{GlowAnimationMode, Locale, ProjectRecord};
use crate::terminal::{ProjectRunState, TerminalManager};
use crate::ui::i18n::{tr, TextKey};
use crate::ui::icons::{draw_icon, icon_button, icon_from_switcher_name, paint_icon, Icon};
use crate::ui::theme::{
    font_semibold, ACCENT_CYAN, ACCENT_TEAL, ACCENT_VIOLET_SOFT, BG_CANVAS, BORDER_HAIRLINE,
    BORDER_STRONG, INK_MUTED, INK_PRIMARY, INK_SECONDARY, PANEL_SURFACE, STATUS_AMBER, STATUS_ROSE,
    TILE_FILL,
};
use egui::{Color32, CornerRadius, RichText, Stroke, Ui, Vec2};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

pub struct ProjectMetaView {
    pub meta: ProjectSwitcherMeta,
    pub texture: Option<egui::TextureHandle>,
}

pub enum SidebarAction {
    Select(i64),
    TogglePin(i64, bool),
    Relocate(i64),
    Remove(i64),
}

#[allow(clippy::too_many_arguments)]
pub fn show_sidebar(
    ui: &mut Ui,
    locale: Locale,
    search: &mut String,
    projects: &[ProjectRecord],
    selected_id: Option<i64>,
    git_badges: &HashMap<i64, GitBadge>,
    project_metas: &HashMap<i64, ProjectMetaView>,
    terminals: &TerminalManager,
    light_animations: GlowAnimationMode,
    unseen_done_projects: &HashSet<i64>,
) -> Option<SidebarAction> {
    let mut action = None;

    // Align header edges cleanly with the search box below and keep the count badge off the divider.
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), 24.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            ui.add_space(2.0);
            egui::Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 14))
                .stroke(Stroke::new(
                    1.0,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 22),
                ))
                .corner_radius(CornerRadius::same(99))
                .inner_margin(egui::Margin::symmetric(7, 2))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(projects.len().to_string())
                            .font(egui::FontId::monospace(10.5))
                            .color(INK_SECONDARY),
                    );
                });
            let left_w = ui.available_width().max(40.0);
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, 24.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.add_space(2.0);
                    ui.spacing_mut().item_spacing.x = 6.0;
                    draw_icon(ui, Icon::Layers, 14.0, ACCENT_CYAN);
                    ui.add(
                        egui::Label::new(
                            RichText::new(tr(locale, TextKey::Projects))
                                .font(font_semibold(13.5))
                                .color(INK_PRIMARY),
                        )
                        .truncate(),
                    );
                },
            );
        },
    );
    ui.add_space(7.0);

    egui::Frame::NONE
        .fill(BG_CANVAS)
        .stroke(Stroke::new(1.0, BORDER_STRONG))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            let row_w = ui.available_width();
            ui.allocate_ui_with_layout(
                Vec2::new(row_w, 16.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_max_width(row_w);
                    draw_icon(ui, Icon::Search, 12.0, INK_MUTED);
                    // Lay out clear button right-to-left first so it never widens the sidebar;
                    // stable id_salt keeps keyboard focus when X appears/disappears.
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !search.is_empty()
                            && icon_button(ui, Icon::Close, 10.0, INK_MUTED, "Clear").clicked()
                        {
                            search.clear();
                        }
                        let field_w = ui.available_width().max(0.0);
                        ui.add(
                            egui::TextEdit::singleline(search)
                                .id_salt("sidebar_project_search")
                                .frame(egui::Frame::NONE)
                                .margin(egui::Margin::ZERO)
                                .hint_text(tr(locale, TextKey::SearchPlaceholder))
                                .desired_width(field_w),
                        );
                    });
                },
            );
        });

    ui.add_space(9.0);
    let q = search.trim().to_lowercase();
    let filtered: Vec<&ProjectRecord> = projects
        .iter()
        .filter(|p| {
            q.is_empty()
                || p.name.to_lowercase().contains(&q)
                || p.path.to_string_lossy().to_lowercase().contains(&q)
                || project_metas
                    .get(&p.id)
                    .and_then(|m| m.meta.display_name.as_deref())
                    .is_some_and(|dn| dn.to_lowercase().contains(&q))
        })
        .collect();

    if filtered.is_empty() {
        ui.add_space(12.0);
        egui::Frame::NONE
            .fill(PANEL_SURFACE)
            .stroke(Stroke::new(1.0, BORDER_HAIRLINE))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    draw_icon(ui, Icon::FolderOpen, 18.0, INK_MUTED);
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(tr(locale, TextKey::NoProjects))
                            .small()
                            .color(INK_MUTED),
                    );
                });
            });
        return None;
    }

    let pinned: Vec<&&ProjectRecord> = filtered.iter().filter(|p| p.pinned).collect();
    let rest: Vec<&&ProjectRecord> = filtered.iter().filter(|p| !p.pinned).collect();

    egui::ScrollArea::vertical()
        .id_salt("sidebar_projects")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(ui.available_width());
            if !pinned.is_empty() {
                ui.horizontal(|ui| {
                    draw_icon(ui, Icon::Pin, 11.0, INK_MUTED);
                    ui.add(
                        egui::Label::new(
                            RichText::new(tr(locale, TextKey::Pinned))
                                .font(font_semibold(10.0))
                                .color(INK_MUTED),
                        )
                        .truncate(),
                    );
                });
                ui.add_space(2.0);
                for p in pinned {
                    if let Some(a) = project_row(
                        ui,
                        locale,
                        p,
                        selected_id,
                        git_badges.get(&p.id),
                        project_metas.get(&p.id),
                        terminals,
                        light_animations,
                        unseen_done_projects,
                    ) {
                        action = Some(a);
                    }
                }
                ui.add_space(6.0);
            }
            if !rest.is_empty() {
                ui.horizontal(|ui| {
                    draw_icon(ui, Icon::Layers, 11.0, INK_MUTED);
                    ui.add(
                        egui::Label::new(
                            RichText::new(tr(locale, TextKey::AllProjects))
                                .font(font_semibold(10.0))
                                .color(INK_MUTED),
                        )
                        .truncate(),
                    );
                });
                ui.add_space(2.0);
                for p in rest {
                    if let Some(a) = project_row(
                        ui,
                        locale,
                        p,
                        selected_id,
                        git_badges.get(&p.id),
                        project_metas.get(&p.id),
                        terminals,
                        light_animations,
                        unseen_done_projects,
                    ) {
                        action = Some(a);
                    }
                }
            }
        });

    action
}

fn project_row(
    ui: &mut Ui,
    locale: Locale,
    p: &ProjectRecord,
    selected_id: Option<i64>,
    badge: Option<&GitBadge>,
    meta_view: Option<&ProjectMetaView>,
    terminals: &TerminalManager,
    light_animations: GlowAnimationMode,
    unseen_done_projects: &HashSet<i64>,
) -> Option<SidebarAction> {
    let mut action = None;
    let mut consumed_click = false;
    let mut dragging_card = false;
    let is_selected = selected_id == Some(p.id);
    let exists = p.path.exists();
    let live_terms = terminals.count_live_for_project(p.id);
    let run_state = terminals.project_run_state(p.id, Instant::now());
    let now_t = ui.input(|i| i.time);
    let copied_id = ui.make_persistent_id(("project_path_copied", p.id));
    let copied_at = ui.data(|d| d.get_temp::<f64>(copied_id).unwrap_or(-10.0));
    let copied_flash = (0.0..1.2).contains(&(now_t - copied_at));
    if copied_flash {
        ui.ctx().request_repaint_after(Duration::from_millis(100));
    }
    let unseen_done =
        !is_selected && run_state == ProjectRunState::Done && unseen_done_projects.contains(&p.id);
    let state_id = ui.make_persistent_id(("project_run_anim", p.id));
    let (prev_state, mut done_flash_start) = ui
        .data(|d| d.get_temp::<(ProjectRunState, f64)>(state_id))
        .unwrap_or((run_state, -10.0));
    if prev_state == ProjectRunState::Running && run_state == ProjectRunState::Done {
        done_flash_start = now_t;
    } else if unseen_done && done_flash_start < 0.0 {
        // Anchor loop start if the project finished while another sidebar tab was open.
        done_flash_start = now_t;
    } else if run_state != ProjectRunState::Done {
        done_flash_start = -10.0;
    }
    ui.data_mut(|d| d.insert_temp(state_id, (run_state, done_flash_start)));
    let done_elapsed = (now_t - done_flash_start) as f32;
    let done_flash_progress = if light_animations == GlowAnimationMode::Off {
        None
    } else {
        compute_done_flash_progress(run_state, is_selected, unseen_done, done_elapsed)
    };
    match light_animations {
        GlowAnimationMode::Off => {}
        GlowAnimationMode::Eco => {
            if run_state == ProjectRunState::Waiting || unseen_done {
                ui.ctx().request_repaint_after(Duration::from_millis(120));
            } else if done_flash_progress.is_some() {
                ui.ctx().request_repaint_after(Duration::from_millis(50));
            } else if run_state == ProjectRunState::Running {
                // ~4 FPS breathing glow stays visibly smooth while cutting repaints 2.5x vs 10 FPS orbit.
                ui.ctx().request_repaint_after(Duration::from_millis(250));
            }
        }
        GlowAnimationMode::Full => {
            if run_state == ProjectRunState::Waiting
                || unseen_done
                || done_flash_progress.is_some()
            {
                ui.ctx().request_repaint_after(Duration::from_millis(50));
            } else if run_state == ProjectRunState::Running {
                ui.ctx().request_repaint_after(Duration::from_millis(100));
            }
        }
    }

    let inner_id = ui.make_persistent_id(("project_row_hover", p.id));
    let was_hovered = ui.data(|d| d.get_temp::<bool>(inner_id).unwrap_or(false));

    let fill = if is_selected {
        egui::Color32::from_rgba_unmultiplied(18, 86, 106, 145)
    } else if was_hovered {
        TILE_FILL
    } else {
        PANEL_SURFACE
    };
    let stroke = if is_selected {
        Stroke::new(1.5, ACCENT_CYAN)
    } else if was_hovered {
        Stroke::new(1.0, BORDER_STRONG)
    } else {
        Stroke::new(1.0, BORDER_HAIRLINE)
    };

    let inner = egui::Frame::NONE
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.set_max_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            let title = meta_view
                .and_then(|mv| mv.meta.display_name.as_deref())
                .unwrap_or(&p.name);
            let title_text = RichText::new(title)
                .font(if is_selected {
                    font_semibold(12.0)
                } else {
                    egui::FontId::proportional(12.0)
                })
                .color(if is_selected {
                    INK_PRIMARY
                } else {
                    INK_SECONDARY
                });
            let has_switcher_icon = meta_view.is_some_and(|mv| mv.meta.icon.is_some());
            let row_w = ui.available_width();
            let mut clicked_title = false;
            ui.allocate_ui_with_layout(
                egui::vec2(row_w, 18.0),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let pin_icon = if p.pinned { Icon::PinFilled } else { Icon::Pin };
                    let pin_color = if p.pinned {
                        ACCENT_VIOLET_SOFT
                    } else {
                        egui::Color32::from_rgb(0x6e, 0x76, 0x8b)
                    };
                    if icon_button(ui, pin_icon, 10.0, pin_color, "Pin / Unpin").clicked() {
                        action = Some(SidebarAction::TogglePin(p.id, !p.pinned));
                    }
                    let trash_color = if was_hovered || !exists {
                        STATUS_ROSE
                    } else {
                        Color32::from_rgb(0x6e, 0x76, 0x8b)
                    };
                    if icon_button(
                        ui,
                        Icon::Trash,
                        10.0,
                        trash_color,
                        tr(locale, TextKey::Remove),
                    )
                    .clicked()
                    {
                        action = Some(SidebarAction::Remove(p.id));
                    }
                    let copy_color = if copied_flash {
                        ACCENT_CYAN
                    } else if was_hovered {
                        INK_PRIMARY
                    } else {
                        Color32::from_rgb(0x6e, 0x76, 0x8b)
                    };
                    if icon_button(
                        ui,
                        Icon::Copy,
                        10.0,
                        copy_color,
                        tr(locale, TextKey::CopyPath),
                    )
                    .clicked()
                    {
                        ui.ctx().copy_text(p.path.to_string_lossy().into_owned());
                        ui.data_mut(|d| d.insert_temp(copied_id, now_t));
                        consumed_click = true;
                    }

                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let title_resp = if has_switcher_icon {
                            let mv = meta_view.unwrap();
                            let accent = mv
                                .meta
                                .color
                                .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                                .unwrap_or(ACCENT_CYAN);
                            let (icon_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                            if let Some(tex) = &mv.texture {
                                ui.painter().image(
                                    tex.id(),
                                    icon_rect,
                                    egui::Rect::from_min_max(
                                        egui::pos2(0.0, 0.0),
                                        egui::pos2(1.0, 1.0),
                                    ),
                                    Color32::WHITE,
                                );
                                ui.painter().rect_stroke(
                                    icon_rect,
                                    CornerRadius::same(4),
                                    Stroke::new(
                                        1.0,
                                        Color32::from_rgba_unmultiplied(
                                            accent.r(),
                                            accent.g(),
                                            accent.b(),
                                            140,
                                        ),
                                    ),
                                    egui::StrokeKind::Inside,
                                );
                            } else {
                                let lucide_icon = match &mv.meta.icon {
                                    Some(ProjectIcon::Lucide(name)) => {
                                        icon_from_switcher_name(name)
                                    }
                                    _ => Icon::Folder,
                                };
                                ui.painter().rect(
                                    icon_rect,
                                    CornerRadius::same(4),
                                    Color32::from_rgba_unmultiplied(
                                        accent.r(),
                                        accent.g(),
                                        accent.b(),
                                        34,
                                    ),
                                    Stroke::new(
                                        1.0,
                                        Color32::from_rgba_unmultiplied(
                                            accent.r(),
                                            accent.g(),
                                            accent.b(),
                                            120,
                                        ),
                                    ),
                                    egui::StrokeKind::Inside,
                                );
                                paint_icon(ui.painter(), icon_rect.shrink(3.0), lucide_icon, accent);
                            }
                            ui.add(
                                egui::Label::new(title_text)
                                    .truncate()
                                    .sense(egui::Sense::click_and_drag()),
                            )
                        } else {
                            ui.add(
                                egui::Label::new(title_text)
                                    .truncate()
                                    .sense(egui::Sense::click_and_drag()),
                            )
                        };
                        let hover_tip = match meta_view.and_then(|mv| mv.meta.note.as_deref()) {
                            Some(note) => format!("{title}\n{note}"),
                            None => title.to_string(),
                        };
                        let title_resp = title_resp.on_hover_text(hover_tip);
                        if title_resp.clicked() {
                            clicked_title = true;
                        }
                        if title_resp.dragged() {
                            title_resp.dnd_set_drag_payload(p.path.clone());
                            dragging_card = true;
                        }
                        let rem = ui.available_size();
                        if rem.x > 1.0 && rem.y > 1.0 {
                            let (_, gap_resp) =
                                ui.allocate_exact_size(rem, egui::Sense::drag());
                            if gap_resp.dragged() {
                                gap_resp.dnd_set_drag_payload(p.path.clone());
                                dragging_card = true;
                            }
                        }
                    });
                },
            );
            if clicked_title && action.is_none() && !dragging_card {
                action = Some(SidebarAction::Select(p.id));
            }

            let meta_w = ui.available_width();
            let meta_row = ui.allocate_ui_with_layout(
                egui::vec2(meta_w, 16.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    // Draw left-side status/missing/term count first so a long branch truncates instead of hiding them.
                    if !exists {
                        draw_icon(ui, Icon::AlertTriangle, 10.5, STATUS_ROSE);
                        ui.label(
                            RichText::new(tr(locale, TextKey::Missing))
                                .small()
                                .color(STATUS_ROSE),
                        );
                        if ui.small_button(tr(locale, TextKey::Relocate)).clicked() {
                            action = Some(SidebarAction::Relocate(p.id));
                        }
                    } else if run_state != ProjectRunState::None {
                        let (dot_base, pill_fill, pill_stroke, label_key) = match run_state {
                            ProjectRunState::Running => (
                                STATUS_AMBER,
                                Color32::from_rgba_unmultiplied(245, 184, 58, 28),
                                Color32::from_rgba_unmultiplied(245, 184, 58, 95),
                                TextKey::StatusRunning,
                            ),
                            ProjectRunState::Waiting => (
                                STATUS_ROSE,
                                Color32::from_rgba_unmultiplied(244, 63, 94, 34),
                                Color32::from_rgba_unmultiplied(244, 63, 94, 115),
                                TextKey::StatusWaiting,
                            ),
                            ProjectRunState::Done => (
                                ACCENT_TEAL,
                                Color32::from_rgba_unmultiplied(45, 212, 191, 24),
                                Color32::from_rgba_unmultiplied(45, 212, 191, 82),
                                TextKey::StatusDone,
                            ),
                            ProjectRunState::None => unreachable!(),
                        };
                        let (dot_col, ring_progress) = match light_animations {
                            GlowAnimationMode::Off => (dot_base, None),
                            GlowAnimationMode::Eco => {
                                if run_state == ProjectRunState::Waiting {
                                    let pulse = ((now_t * 3.6).sin() * 0.5 + 0.5) as f32;
                                    let a = (95.0 + pulse * 160.0) as u8;
                                    (
                                        Color32::from_rgba_unmultiplied(
                                            dot_base.r(),
                                            dot_base.g(),
                                            dot_base.b(),
                                            a,
                                        ),
                                        Some(pulse * 0.95),
                                    )
                                } else if run_state == ProjectRunState::Running {
                                    let pulse = ((now_t * 2.4).sin() * 0.5 + 0.5) as f32;
                                    let a = (75.0 + pulse * 180.0) as u8;
                                    (
                                        Color32::from_rgba_unmultiplied(
                                            dot_base.r(),
                                            dot_base.g(),
                                            dot_base.b(),
                                            a,
                                        ),
                                        Some(pulse * 0.85),
                                    )
                                } else if let Some(rp) = done_flash_progress {
                                    (dot_base, Some(rp))
                                } else {
                                    (dot_base, None)
                                }
                            }
                            GlowAnimationMode::Full => {
                                if run_state == ProjectRunState::Waiting {
                                    let pulse = ((now_t * 4.8).sin() * 0.5 + 0.5) as f32;
                                    let a = (175.0 + pulse * 80.0) as u8;
                                    (
                                        Color32::from_rgba_unmultiplied(
                                            dot_base.r(),
                                            dot_base.g(),
                                            dot_base.b(),
                                            a,
                                        ),
                                        Some((now_t * 1.4).fract() as f32),
                                    )
                                } else if run_state == ProjectRunState::Running {
                                    let pulse = ((now_t * 4.2).sin() * 0.5 + 0.5) as f32;
                                    let a = (175.0 + pulse * 80.0) as u8;
                                    (
                                        Color32::from_rgba_unmultiplied(
                                            dot_base.r(),
                                            dot_base.g(),
                                            dot_base.b(),
                                            a,
                                        ),
                                        Some((now_t * 1.15).fract() as f32),
                                    )
                                } else if let Some(rp) = done_flash_progress {
                                    (dot_base, Some(rp))
                                } else {
                                    (dot_base, None)
                                }
                            }
                        };
                        let label = if live_terms > 1 {
                            format!("{} ({live_terms})", tr(locale, label_key))
                        } else {
                            tr(locale, label_key).to_string()
                        };
                        egui::Frame::NONE
                            .fill(pill_fill)
                            .stroke(Stroke::new(1.0, pill_stroke))
                            .corner_radius(CornerRadius::same(99))
                            .inner_margin(egui::Margin::symmetric(5, 0))
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                let (dot_rect, _) =
                                    ui.allocate_exact_size(Vec2::splat(7.0), egui::Sense::hover());
                                let dc = dot_rect.center();
                                if let Some(rp) = ring_progress {
                                    let ring_r = 2.4 + rp * 3.4;
                                    let ring_a = ((1.0 - rp) * 185.0) as u8;
                                    ui.painter().circle_stroke(
                                        dc,
                                        ring_r,
                                        Stroke::new(
                                            1.1,
                                            Color32::from_rgba_unmultiplied(
                                                dot_base.r(),
                                                dot_base.g(),
                                                dot_base.b(),
                                                ring_a,
                                            ),
                                        ),
                                    );
                                }
                                ui.painter().circle_filled(dc, 2.4, dot_col);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(label)
                                            .font(font_semibold(9.5))
                                            .color(dot_base),
                                    )
                                    .truncate(),
                                );
                            });
                    } else if live_terms > 0 {
                        egui::Frame::NONE
                            .fill(egui::Color32::from_rgba_unmultiplied(34, 211, 238, 28))
                            .stroke(Stroke::new(
                                1.0,
                                egui::Color32::from_rgba_unmultiplied(34, 211, 238, 90),
                            ))
                            .corner_radius(CornerRadius::same(99))
                            .inner_margin(egui::Margin::symmetric(5, 0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 3.0;
                                    draw_icon(ui, Icon::Terminal, 9.5, ACCENT_CYAN);
                                    ui.label(
                                        RichText::new(live_terms.to_string())
                                            .monospace()
                                            .small()
                                            .color(ACCENT_CYAN),
                                    );
                                });
                            });
                    }

                    if exists {
                        if let Some(git) = badge {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                let col = if git.dirty_count > 0 {
                                    STATUS_AMBER
                                } else {
                                    INK_SECONDARY
                                };
                                let label = if git.dirty_count > 0 {
                                    format!("{} *{}", git.branch, git.dirty_count)
                                } else {
                                    git.branch.clone()
                                };
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(label)
                                            .font(egui::FontId::monospace(10.5))
                                            .color(col),
                                    )
                                    .truncate(),
                                );
                                draw_icon(ui, Icon::GitBranch, 10.5, col);
                            });
                        }
                    }
                },
            );
            if exists {
                let meta_drag = ui.interact(
                    meta_row.response.rect,
                    ui.make_persistent_id(("project_card_drag", p.id)),
                    egui::Sense::drag(),
                );
                if meta_drag.dragged() {
                    meta_drag.dnd_set_drag_payload(p.path.clone());
                    dragging_card = true;
                }
            }
        });

    if dragging_card {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        if let Some(pos) = ui.input(|i| i.pointer.latest_pos()) {
            let drag_layer = ui.ctx().layer_painter(egui::LayerId::new(
                egui::Order::Tooltip,
                ui.make_persistent_id("project_drag_pill"),
            ));
            let label = p.name.clone();
            let galley = drag_layer.layout_no_wrap(label, font_semibold(11.0), INK_PRIMARY);
            let pill_rect = egui::Rect::from_min_size(
                pos + egui::vec2(12.0, 10.0),
                galley.size() + egui::vec2(16.0, 8.0),
            );
            drag_layer.rect(
                pill_rect,
                CornerRadius::same(6),
                Color32::from_rgba_unmultiplied(18, 22, 32, 235),
                Stroke::new(1.0, ACCENT_CYAN),
                egui::StrokeKind::Inside,
            );
            drag_layer.galley(
                pill_rect.min + egui::vec2(8.0, 4.0),
                galley,
                INK_PRIMARY,
            );
        }
    }

    if is_selected {
        ui.painter().rect_stroke(
            inner.response.rect.expand(1.5),
            CornerRadius::same(10),
            Stroke::new(2.0, egui::Color32::from_rgba_unmultiplied(46, 216, 243, 58)),
            egui::StrokeKind::Outside,
        );
        ui.painter().rect_stroke(
            inner.response.rect.expand(3.5),
            CornerRadius::same(12),
            Stroke::new(2.5, egui::Color32::from_rgba_unmultiplied(46, 216, 243, 22)),
            egui::StrokeKind::Outside,
        );
    }
    match run_state {
        ProjectRunState::Running => match light_animations {
            GlowAnimationMode::Full => {
                paint_running_border_glow(ui.painter(), inner.response.rect, now_t, is_selected);
            }
            GlowAnimationMode::Eco => {
                paint_running_breathing_glow(ui.painter(), inner.response.rect, now_t, is_selected);
            }
            GlowAnimationMode::Off => {
                if !is_selected {
                    ui.painter().rect_stroke(
                        inner.response.rect,
                        CornerRadius::same(9),
                        Stroke::new(1.2, Color32::from_rgba_unmultiplied(245, 184, 58, 120)),
                        egui::StrokeKind::Inside,
                    );
                }
            }
        },
        ProjectRunState::Waiting => {
            if light_animations == GlowAnimationMode::Off {
                ui.painter().rect_stroke(
                    inner.response.rect,
                    CornerRadius::same(9),
                    Stroke::new(1.5, STATUS_ROSE),
                    egui::StrokeKind::Inside,
                );
            } else {
                paint_waiting_card_glow(ui.painter(), inner.response.rect, now_t, is_selected);
            }
        }
        ProjectRunState::Done => {
            if light_animations == GlowAnimationMode::Off && unseen_done {
                ui.painter().rect_stroke(
                    inner.response.rect,
                    CornerRadius::same(9),
                    Stroke::new(1.5, ACCENT_TEAL),
                    egui::StrokeKind::Inside,
                );
            } else {
                paint_done_card_glow(
                    ui.painter(),
                    inner.response.rect,
                    done_flash_progress,
                    is_selected,
                );
            }
        }
        ProjectRunState::None => {}
    }
    let is_hovered = ui.rect_contains_pointer(inner.response.rect);
    if !consumed_click
        && !dragging_card
        && action.is_none()
        && is_hovered
        && ui.input(|i| i.pointer.primary_clicked())
    {
        action = Some(SidebarAction::Select(p.id));
    }
    ui.data_mut(|d| d.insert_temp(inner_id, is_hovered));
    ui.add_space(4.0);
    action
}

fn paint_waiting_card_glow(
    painter: &egui::Painter,
    rect: egui::Rect,
    now_t: f64,
    is_selected: bool,
) {
    let pulse = ((now_t * 3.6).sin() * 0.5 + 0.5) as f32;
    let wash_a = (pulse * if is_selected { 24.0 } else { 32.0 }) as u8;
    if wash_a > 0 {
        painter.rect_filled(
            rect.shrink(1.0),
            CornerRadius::same(8),
            Color32::from_rgba_unmultiplied(STATUS_ROSE.r(), STATUS_ROSE.g(), STATUS_ROSE.b(), wash_a),
        );
    }
    let border_a = (65.0 + pulse * 185.0) as u8;
    painter.rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(
            1.3 + pulse * 0.8,
            Color32::from_rgba_unmultiplied(
                STATUS_ROSE.r(),
                STATUS_ROSE.g(),
                STATUS_ROSE.b(),
                border_a,
            ),
        ),
        egui::StrokeKind::Inside,
    );
    let halo_a = (18.0 + pulse * 82.0) as u8;
    painter.rect_stroke(
        rect.expand(1.5),
        CornerRadius::same(10),
        Stroke::new(
            2.0,
            Color32::from_rgba_unmultiplied(
                STATUS_ROSE.r(),
                STATUS_ROSE.g(),
                STATUS_ROSE.b(),
                halo_a,
            ),
        ),
        egui::StrokeKind::Outside,
    );
}

fn paint_running_breathing_glow(
    painter: &egui::Painter,
    rect: egui::Rect,
    now_t: f64,
    is_selected: bool,
) {
    let pulse = ((now_t * 2.4).sin() * 0.5 + 0.5) as f32;
    let wash_a = (pulse * if is_selected { 22.0 } else { 28.0 }) as u8;
    if wash_a > 0 {
        painter.rect_filled(
            rect.shrink(1.0),
            CornerRadius::same(8),
            Color32::from_rgba_unmultiplied(245, 184, 58, wash_a),
        );
    }
    let border_a = if is_selected {
        (40.0 + pulse * 180.0) as u8
    } else {
        (45.0 + pulse * 195.0) as u8
    };
    let border_w = 1.2 + pulse * 0.9;
    painter.rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(
            border_w,
            Color32::from_rgba_unmultiplied(245, 184, 58, border_a),
        ),
        egui::StrokeKind::Inside,
    );
    let halo_a = (14.0 + pulse * 72.0) as u8;
    painter.rect_stroke(
        rect.expand(1.5),
        CornerRadius::same(10),
        Stroke::new(2.0, Color32::from_rgba_unmultiplied(245, 184, 58, halo_a)),
        egui::StrokeKind::Outside,
    );
}

fn paint_running_border_glow(
    painter: &egui::Painter,
    rect: egui::Rect,
    now_t: f64,
    is_selected: bool,
) {
    let pulse = ((now_t * 3.0).sin() * 0.5 + 0.5) as f32;
    if !is_selected {
        let base_a = (65.0 + pulse * 85.0) as u8;
        let halo_a = (16.0 + pulse * 30.0) as u8;
        painter.rect_stroke(
            rect,
            CornerRadius::same(9),
            Stroke::new(1.2, Color32::from_rgba_unmultiplied(245, 184, 58, base_a)),
            egui::StrokeKind::Inside,
        );
        painter.rect_stroke(
            rect.expand(1.5),
            CornerRadius::same(10),
            Stroke::new(2.0, Color32::from_rgba_unmultiplied(245, 184, 58, halo_a)),
            egui::StrokeKind::Outside,
        );
    }
    // Orbiting amber comet light hugging the rounded card border.
    let head = (now_t * 0.42).fract() as f32;
    let segments = 14usize;
    let trail_len = 0.22_f32;
    let r = 9.0_f32.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let inner_r = rect.shrink(0.6);
    for i in 0..segments {
        let t0 = (head - (i as f32 / segments as f32) * trail_len).rem_euclid(1.0);
        let t1 = (head - ((i + 1) as f32 / segments as f32) * trail_len).rem_euclid(1.0);
        let fade = 1.0 - (i as f32 / segments as f32);
        let alpha = (fade * fade * 235.0) as u8;
        let p0 = rounded_rect_perimeter_point(inner_r, r, t0);
        let p1 = rounded_rect_perimeter_point(inner_r, r, t1);
        let color = if i < 2 {
            Color32::from_rgba_unmultiplied(255, 232, 165, alpha)
        } else {
            Color32::from_rgba_unmultiplied(
                STATUS_AMBER.r(),
                STATUS_AMBER.g(),
                STATUS_AMBER.b(),
                alpha,
            )
        };
        painter.line_segment([p0, p1], Stroke::new(1.2 + fade * 1.1, color));
    }
}

fn compute_done_flash_progress(
    run_state: ProjectRunState,
    is_selected: bool,
    unseen_done: bool,
    elapsed: f32,
) -> Option<f32> {
    if run_state != ProjectRunState::Done {
        return None;
    }
    if unseen_done && !is_selected {
        let phase = elapsed.max(0.0) % 1.9;
        return (phase < 1.25).then_some(phase / 1.25);
    }
    (0.0..1.25).contains(&elapsed).then_some(elapsed / 1.25)
}

fn paint_done_card_glow(
    painter: &egui::Painter,
    rect: egui::Rect,
    flash_progress: Option<f32>,
    is_selected: bool,
) {
    if let Some(p) = flash_progress {
        let ease = 1.0 - (1.0 - p).powi(3);
        let strength = (1.0 - ease).clamp(0.0, 1.0);
        let border_a = (38.0 + strength * 175.0) as u8;
        let halo_a = (strength * 75.0) as u8;
        painter.rect_stroke(
            rect,
            CornerRadius::same(9),
            Stroke::new(
                1.2 + strength * 0.6,
                Color32::from_rgba_unmultiplied(
                    ACCENT_TEAL.r(),
                    ACCENT_TEAL.g(),
                    ACCENT_TEAL.b(),
                    border_a,
                ),
            ),
            egui::StrokeKind::Inside,
        );
        if halo_a > 0 {
            painter.rect_stroke(
                rect.expand(1.5 + ease * 2.5),
                CornerRadius::same(11),
                Stroke::new(
                    2.0,
                    Color32::from_rgba_unmultiplied(
                        ACCENT_TEAL.r(),
                        ACCENT_TEAL.g(),
                        ACCENT_TEAL.b(),
                        halo_a,
                    ),
                ),
                egui::StrokeKind::Outside,
            );
        }
        // Soft left-to-right sheen clipped inside the card's rounded interior.
        let clipped = painter.with_clip_rect(rect.shrink(1.0));
        let band_w = rect.width() * 0.42;
        let cx = rect.left() - band_w * 0.5 + (rect.width() + band_w) * ease;
        let sweep_rect = egui::Rect::from_center_size(
            egui::pos2(cx, rect.center().y),
            Vec2::new(band_w, rect.height() - 2.0),
        );
        let sheen_a = (strength * 34.0) as u8;
        if sheen_a > 0 {
            clipped.rect_filled(
                sweep_rect,
                CornerRadius::same(9),
                Color32::from_rgba_unmultiplied(
                    ACCENT_TEAL.r(),
                    ACCENT_TEAL.g(),
                    ACCENT_TEAL.b(),
                    sheen_a,
                ),
            );
        }
    } else if !is_selected {
        painter.rect_stroke(
            rect,
            CornerRadius::same(9),
            Stroke::new(
                1.0,
                Color32::from_rgba_unmultiplied(
                    ACCENT_TEAL.r(),
                    ACCENT_TEAL.g(),
                    ACCENT_TEAL.b(),
                    46,
                ),
            ),
            egui::StrokeKind::Inside,
        );
    }
}

/// Maps normalized perimeter position `u` in `[0, 1)` clockwise onto a rounded rectangle border.
fn rounded_rect_perimeter_point(rect: egui::Rect, radius: f32, u: f32) -> egui::Pos2 {
    let r = radius
        .max(0.0)
        .min(rect.width() * 0.5)
        .min(rect.height() * 0.5);
    let top_len = (rect.width() - 2.0 * r).max(0.0);
    let side_len = (rect.height() - 2.0 * r).max(0.0);
    let arc_len = std::f32::consts::FRAC_PI_2 * r;
    let total = 2.0 * top_len + 2.0 * side_len + 4.0 * arc_len;
    if total <= f32::EPSILON {
        return rect.center();
    }
    let mut d = u.rem_euclid(1.0) * total;
    let arc_pt = |cx: f32, cy: f32, start_angle: f32, dist: f32| {
        let a = start_angle + if r > 0.0 { dist / r } else { 0.0 };
        egui::pos2(cx + r * a.cos(), cy + r * a.sin())
    };
    if d <= top_len {
        return egui::pos2(rect.left() + r + d, rect.top());
    }
    d -= top_len;
    if d <= arc_len {
        return arc_pt(
            rect.right() - r,
            rect.top() + r,
            -std::f32::consts::FRAC_PI_2,
            d,
        );
    }
    d -= arc_len;
    if d <= side_len {
        return egui::pos2(rect.right(), rect.top() + r + d);
    }
    d -= side_len;
    if d <= arc_len {
        return arc_pt(rect.right() - r, rect.bottom() - r, 0.0, d);
    }
    d -= arc_len;
    if d <= top_len {
        return egui::pos2(rect.right() - r - d, rect.bottom());
    }
    d -= top_len;
    if d <= arc_len {
        return arc_pt(
            rect.left() + r,
            rect.bottom() - r,
            std::f32::consts::FRAC_PI_2,
            d,
        );
    }
    d -= arc_len;
    if d <= side_len {
        return egui::pos2(rect.left(), rect.bottom() - r - d);
    }
    d -= side_len;
    arc_pt(rect.left() + r, rect.top() + r, std::f32::consts::PI, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::path::PathBuf;

    #[test]
    fn sidebar_respects_narrow_panel_width() {
        let ctx = egui::Context::default();
        crate::ui::theme::apply_theme_and_fonts(&ctx);
        let mut search = String::new();
        let projects = vec![
            ProjectRecord {
                id: 1,
                name: "very-long-project-name-for-resize-check".into(),
                path: PathBuf::from("."),
                pinned: true,
                default_agent: None,
                created_at: 0,
                open_count: 0,
                last_opened_at: 0,
                last_preview_path: None,
            },
            ProjectRecord {
                id: 2,
                name: "missing-project-with-long-name".into(),
                path: PathBuf::from("/nonexistent/repodeck/test-path"),
                pinned: false,
                default_agent: None,
                created_at: 0,
                open_count: 0,
                last_opened_at: 0,
                last_preview_path: None,
            },
        ];
        let mut git_badges = HashMap::new();
        git_badges.insert(
            1,
            GitBadge {
                branch: "feat/very-long-branch-name-that-must-truncate".into(),
                dirty_count: 12,
                modified_paths: HashSet::new(),
            },
        );
        let terminals = TerminalManager::default();
        let mut measured_width = 0.0;

        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(800.0, 600.0),
            )),
            ..Default::default()
        };

        let _ = ctx.run_ui(raw, |ui| {
            let resp = egui::Panel::left("sidebar_zone")
                .exact_size(120.0)
                .frame(
                    egui::Frame::NONE
                        .fill(BG_CANVAS)
                        .inner_margin(egui::Margin::same(10)),
                )
                .show(ui, |ui| {
                    ui.set_max_width(ui.available_width());
                    let empty_metas = HashMap::new();
                    let empty_unseen = HashSet::new();
                    show_sidebar(
                        ui,
                        Locale::En,
                        &mut search,
                        &projects,
                        Some(1),
                        &git_badges,
                        &empty_metas,
                        &terminals,
                        GlowAnimationMode::Eco,
                        &empty_unseen,
                    );
                });
            measured_width = resp.response.rect.width();
        });

        assert!(
            measured_width <= 125.0,
            "sidebar expanded beyond narrow panel width: {measured_width}"
        );
    }

    #[test]
    fn project_card_copy_path_and_drag_to_terminal_payload() {
        let ctx = egui::Context::default();
        crate::ui::theme::apply_theme_and_fonts(&ctx);
        let mut search = String::new();
        let target_path = std::env::temp_dir();
        let projects = vec![ProjectRecord {
            id: 42,
            name: "DragMe".into(),
            path: target_path.clone(),
            pinned: false,
            default_agent: None,
            created_at: 0,
            open_count: 0,
            last_opened_at: 0,
            last_preview_path: None,
        }];
        let git_badges = HashMap::new();
        let empty_metas = HashMap::new();
        let terminals = TerminalManager::default();
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));

        let mut run = |events: Vec<egui::Event>| {
            let mut action = None;
            let out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    egui::Panel::left("sidebar_zone")
                        .exact_size(240.0)
                        .frame(
                            egui::Frame::NONE
                                .fill(BG_CANVAS)
                                .inner_margin(egui::Margin::same(10)),
                        )
                        .show(ui, |ui| {
                            ui.set_max_width(ui.available_width());
                            let empty_unseen = HashSet::new();
                            action = show_sidebar(
                                ui,
                                Locale::En,
                                &mut search,
                                &projects,
                                Some(42),
                                &git_badges,
                                &empty_metas,
                                &terminals,
                                GlowAnimationMode::Off,
                                &empty_unseen,
                            );
                        });
                },
            );
            (action, out)
        };

        // Warmup layout pass.
        let _ = run(vec![]);

        // Scan the Copy Path icon (3rd icon from right edge of the 240px sidebar).
        let mut copied: Option<String> = None;
        let mut copy_action_was_none = false;
        for y in (95..145).step_by(4) {
            let p = egui::pos2(240.0 - 10.0 - 10.0 - 44.0, y as f32);
            let (act, out) = run(vec![
                egui::Event::PointerMoved(p),
                egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
            for cmd in out.platform_output.commands {
                if let egui::OutputCommand::CopyText(txt) = cmd {
                    copied = Some(txt);
                    copy_action_was_none = act.is_none();
                }
            }
            if copied.is_some() {
                break;
            }
        }
        assert_eq!(copied, Some(target_path.to_string_lossy().into_owned()));
        assert!(copy_action_was_none, "copy icon must not select card");

        // Drag from the project title toward the terminal panel on the right.
        let mut payload: Option<std::sync::Arc<std::path::PathBuf>> = None;
        for y in (95..145).step_by(6) {
            let start = egui::pos2(45.0, y as f32);
            let end = egui::pos2(360.0, y as f32);
            let _ = run(vec![
                egui::Event::PointerMoved(start),
                egui::Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
            let _ = run(vec![egui::Event::PointerMoved(end)]);
            payload = egui::DragAndDrop::payload::<std::path::PathBuf>(&ctx);
            let _ = run(vec![egui::Event::PointerButton {
                pos: end,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }]);
            if payload.is_some() {
                break;
            }
        }
        assert_eq!(payload.as_deref(), Some(&target_path));
    }

    #[test]
    fn done_flash_progress_loops_for_unseen_done_and_stops_when_selected() {
        // Inactive unseen-done project loops every 1.9s (1.25s sheen + 0.65s pause).
        assert!(compute_done_flash_progress(ProjectRunState::Done, false, true, 0.5).is_some());
        assert_eq!(
            compute_done_flash_progress(ProjectRunState::Done, false, true, 1.5),
            None
        );
        let second_cycle =
            compute_done_flash_progress(ProjectRunState::Done, false, true, 2.4).unwrap();
        assert!(second_cycle > 0.3 && second_cycle < 0.5);

        // Once selected (active), looping stops after the initial 1.25s flash.
        assert_eq!(
            compute_done_flash_progress(ProjectRunState::Done, true, true, 2.4),
            None
        );
        // Non-Done state never flashes.
        assert_eq!(
            compute_done_flash_progress(ProjectRunState::Running, false, true, 0.5),
            None
        );
    }

    #[test]
    fn rounded_rect_perimeter_stays_on_bounds() {
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(200.0, 60.0));
        for i in 0..32 {
            let p = rounded_rect_perimeter_point(rect, 9.0, i as f32 / 32.0);
            assert!(
                rect.expand(0.01).contains(p),
                "point {p:?} left bounds {rect:?}"
            );
        }
    }
}
