use crate::history::{format_relative_time, ChatHistoryEntry};
use crate::state::Locale;
use crate::ui::i18n::{tr, TextKey};
use crate::ui::icons::{draw_icon, icon_button, Icon};
use crate::ui::theme::{
    font_semibold, ACCENT_CYAN, ACCENT_TEAL, ACCENT_VIOLET_SOFT, BG_CANVAS, BORDER_HAIRLINE,
    BORDER_STRONG, INK_MUTED, INK_PRIMARY, INK_SECONDARY, PANEL_SURFACE, TILE_FILL,
};
use egui::{Color32, CornerRadius, RichText, Stroke, Ui, Vec2};
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HistoryAction {
    Open(ChatHistoryEntry),
    Refresh,
}

fn agent_display(agent_id: &str) -> (&'static str, Color32) {
    match agent_id {
        "agy" => ("Antigravity", ACCENT_CYAN),
        "claude" => ("Claude", ACCENT_VIOLET_SOFT),
        "opencode" => ("OpenCode", ACCENT_TEAL),
        other => (
            match other {
                "codex" => "Codex",
                "gemini" => "Gemini",
                _ => "Shell",
            },
            INK_SECONDARY,
        ),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show_history_pane(
    ui: &mut Ui,
    locale: Locale,
    project_name: Option<&str>,
    search: &mut String,
    agent_filter: &mut Option<String>,
    entries: &[ChatHistoryEntry],
    loading: bool,
    open_sessions: &HashSet<(String, String)>,
    focused_session: Option<(&str, &str)>,
) -> Option<HistoryAction> {
    let mut action = None;
    let panel_w = ui.available_width();
    ui.set_max_width(panel_w);

    // Header row matching show_sidebar proportions.
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), 24.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            ui.add_space(2.0);
            ui.spacing_mut().item_spacing.x = 4.0;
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
                        RichText::new(entries.len().to_string())
                            .font(egui::FontId::monospace(10.5))
                            .color(INK_SECONDARY),
                    );
                });
            if icon_button(
                ui,
                Icon::Refresh,
                12.0,
                INK_SECONDARY,
                tr(locale, TextKey::RefreshHistory),
            )
            .clicked()
            {
                action = Some(HistoryAction::Refresh);
            }
            let left_w = ui.available_width().max(24.0);
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, 24.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.add_space(2.0);
                    ui.spacing_mut().item_spacing.x = 6.0;
                    draw_icon(ui, Icon::History, 14.0, ACCENT_CYAN);
                    ui.add(
                        egui::Label::new(
                            RichText::new(tr(locale, TextKey::ChatHistory))
                                .font(font_semibold(13.5))
                                .color(INK_PRIMARY),
                        )
                        .truncate(),
                    );
                },
            );
        },
    );

    if let Some(name) = project_name {
        ui.add_space(1.0);
        ui.add(
            egui::Label::new(RichText::new(name).small().color(INK_SECONDARY)).truncate(),
        );
    }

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
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !search.is_empty()
                            && icon_button(ui, Icon::Close, 10.0, INK_MUTED, "Clear").clicked()
                        {
                            search.clear();
                        }
                        let field_w = ui.available_width().max(0.0);
                        ui.add(
                            egui::TextEdit::singleline(search)
                                .id_salt("sidebar_history_search")
                                .frame(egui::Frame::NONE)
                                .margin(egui::Margin::ZERO)
                                .hint_text(tr(locale, TextKey::SearchHistory))
                                .desired_width(field_w),
                        );
                    });
                },
            );
        });

    // Show agent filter pills only when the project has history from >1 agent.
    let mut distinct_agents: Vec<&str> = Vec::new();
    for entry in entries {
        if !distinct_agents.contains(&entry.agent_id.as_str()) {
            distinct_agents.push(entry.agent_id.as_str());
        }
    }
    if distinct_agents.len() > 1 {
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
            if filter_pill(
                ui,
                tr(locale, TextKey::HistoryFilterAll),
                agent_filter.is_none(),
                ACCENT_CYAN,
            )
            .clicked()
            {
                *agent_filter = None;
            }
            for agent_id in distinct_agents {
                let (label, color) = agent_display(agent_id);
                let selected = agent_filter.as_deref() == Some(agent_id);
                if filter_pill(ui, label, selected, color).clicked() {
                    *agent_filter = if selected {
                        None
                    } else {
                        Some(agent_id.to_string())
                    };
                }
            }
        });
    } else if agent_filter
        .as_deref()
        .is_some_and(|f| !distinct_agents.contains(&f))
    {
        *agent_filter = None;
    }

    ui.add_space(8.0);

    let q = search.trim().to_lowercase();
    let filtered: Vec<&ChatHistoryEntry> = entries
        .iter()
        .filter(|e| {
            if let Some(f) = agent_filter.as_deref() {
                if e.agent_id != f {
                    return false;
                }
            }
            q.is_empty()
                || e.title.to_lowercase().contains(&q)
                || e.preview
                    .as_deref()
                    .is_some_and(|p| p.to_lowercase().contains(&q))
                || e.session_id.to_lowercase().contains(&q)
        })
        .collect();

    if project_name.is_none() || (filtered.is_empty() && !loading) {
        egui::Frame::NONE
            .fill(PANEL_SURFACE)
            .stroke(Stroke::new(1.0, BORDER_HAIRLINE))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    draw_icon(ui, Icon::History, 18.0, INK_MUTED);
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(tr(locale, TextKey::NoChatHistory))
                            .small()
                            .color(INK_MUTED),
                    );
                });
            });
        return action;
    }

    if loading && entries.is_empty() {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new("...").small().color(INK_MUTED));
        });
        return action;
    }

    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    egui::ScrollArea::vertical()
        .id_salt("sidebar_chat_history")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(ui.available_width());
            for entry in filtered {
                let is_open =
                    open_sessions.contains(&(entry.agent_id.clone(), entry.session_id.clone()));
                let is_focused = focused_session
                    .is_some_and(|(a, s)| a == entry.agent_id && s == entry.session_id);
                let (agent_label, agent_color) = agent_display(&entry.agent_id);
                let rel_time = format_relative_time(entry.updated_at_secs, now_secs);

                let fill = if is_focused {
                    Color32::from_rgba_unmultiplied(18, 92, 114, 120)
                } else {
                    TILE_FILL
                };
                let border = if is_focused {
                    Stroke::new(1.0, ACCENT_CYAN)
                } else {
                    Stroke::new(1.0, BORDER_HAIRLINE)
                };

                let inner = egui::Frame::NONE
                    .fill(fill)
                    .stroke(border)
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(egui::Margin::symmetric(9, 7))
                    .show(ui, |ui| {
                        let card_w = ui.available_width().max(24.0);
                        ui.set_max_width(card_w);
                        ui.set_width(card_w);

                        // Row 1: relative time right-to-left first, status dot + truncated title left.
                        ui.allocate_ui_with_layout(
                            Vec2::new(card_w, 16.0),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if !rel_time.is_empty() {
                                    ui.label(
                                        RichText::new(&rel_time)
                                            .font(egui::FontId::monospace(10.0))
                                            .color(INK_MUTED),
                                    );
                                }
                                let left_w = ui.available_width().max(16.0);
                                ui.allocate_ui_with_layout(
                                    Vec2::new(left_w, 16.0),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 5.0;
                                        let (dot_rect, _) = ui.allocate_exact_size(
                                            Vec2::splat(6.0),
                                            egui::Sense::hover(),
                                        );
                                        let dot_col = if entry.is_running || is_open {
                                            ACCENT_CYAN
                                        } else {
                                            BORDER_STRONG
                                        };
                                        ui.painter().circle_filled(dot_rect.center(), 2.8, dot_col);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&entry.title)
                                                    .font(font_semibold(12.0))
                                                    .color(INK_PRIMARY),
                                            )
                                            .truncate(),
                                        );
                                    },
                                );
                            },
                        );

                        ui.add_space(4.0);

                        // Row 2: agent badge + optional open badge + muted preview snippet.
                        ui.allocate_ui_with_layout(
                            Vec2::new(card_w, 16.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                tiny_pill(ui, agent_label, agent_color);
                                if is_open {
                                    tiny_pill(
                                        ui,
                                        tr(locale, TextKey::HistoryOpenBadge),
                                        ACCENT_CYAN,
                                    );
                                }
                                if let Some(preview) = &entry.preview {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(preview).small().color(INK_MUTED),
                                        )
                                        .truncate(),
                                    );
                                }
                            },
                        );
                    });

                let resp = inner.response;
                let hovered = ui.rect_contains_pointer(resp.rect);
                if hovered && !is_focused {
                    ui.painter().rect_stroke(
                        resp.rect,
                        CornerRadius::same(9),
                        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 48)),
                        egui::StrokeKind::Inside,
                    );
                }
                if hovered {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if action.is_none() && hovered && ui.input(|i| i.pointer.primary_clicked()) {
                    action = Some(HistoryAction::Open(entry.clone()));
                }
                ui.add_space(5.0);
            }
        });

    action
}

fn filter_pill(ui: &mut Ui, label: &str, active: bool, accent: Color32) -> egui::Response {
    let fill = if active {
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 42)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 10)
    };
    let stroke = if active {
        Stroke::new(1.0, accent)
    } else {
        Stroke::new(1.0, BORDER_HAIRLINE)
    };
    let text_col = if active { accent } else { INK_SECONDARY };
    let resp = egui::Frame::NONE
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(99))
        .inner_margin(egui::Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(label).size(10.0).color(text_col));
        })
        .response;
    ui.interact(resp.rect, resp.id, egui::Sense::click())
}

fn tiny_pill(ui: &mut Ui, label: &str, accent: Color32) {
    let fill = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 28);
    let stroke = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 85);
    egui::Frame::NONE
        .fill(fill)
        .stroke(Stroke::new(1.0, stroke))
        .corner_radius(CornerRadius::same(99))
        .inner_margin(egui::Margin::symmetric(5, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(label).size(9.5).color(accent));
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::apply_theme_and_fonts;

    #[test]
    fn history_pane_respects_narrow_width_and_opens_clicked_entry() {
        let ctx = egui::Context::default();
        apply_theme_and_fonts(&ctx);
        let mut search = String::new();
        let mut filter = None;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let entries = vec![
            ChatHistoryEntry {
                agent_id: "agy".into(),
                session_id: "sess-1".into(),
                title: "Very long conversation title that must truncate cleanly".into(),
                preview: Some("Long preview snippet that should not widen the sidebar".into()),
                updated_at_secs: now - 120,
                is_running: true,
                step_count: Some(12),
            },
            ChatHistoryEntry {
                agent_id: "claude".into(),
                session_id: "sess-2".into(),
                title: "Second session".into(),
                preview: None,
                updated_at_secs: now - 3600,
                is_running: false,
                step_count: Some(3),
            },
        ];
        let open = HashSet::new();
        let mut measured_width = 0.0;

        let make_raw = |events| egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(800.0, 600.0),
            )),
            events,
            ..Default::default()
        };

        let _ = ctx.run_ui(make_raw(vec![]), |ui| {
            let resp = egui::Panel::left("sidebar_zone")
                .exact_size(130.0)
                .frame(
                    egui::Frame::NONE
                        .fill(BG_CANVAS)
                        .inner_margin(egui::Margin::same(10)),
                )
                .show(ui, |ui| {
                    ui.set_max_width(ui.available_width());
                    show_history_pane(
                        ui,
                        Locale::En,
                        Some("RepoDeck"),
                        &mut search,
                        &mut filter,
                        &entries,
                        false,
                        &open,
                        None,
                    );
                });
            measured_width = resp.response.rect.width();
        });
        assert!(
            measured_width <= 140.0,
            "history pane expanded beyond narrow panel width: {measured_width}"
        );

        let mut action = None;
        for y in (110..210).step_by(6) {
            let click_pos = egui::pos2(80.0, y as f32);
            let events = vec![
                egui::Event::PointerMoved(click_pos),
                egui::Event::PointerButton {
                    pos: click_pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerButton {
                    pos: click_pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ];
            let _ = ctx.run_ui(make_raw(events), |ui| {
                egui::Panel::left("sidebar_zone")
                    .exact_size(240.0)
                    .frame(
                        egui::Frame::NONE
                            .fill(BG_CANVAS)
                            .inner_margin(egui::Margin::same(10)),
                    )
                    .show(ui, |ui| {
                        ui.set_max_width(ui.available_width());
                        action = show_history_pane(
                            ui,
                            Locale::En,
                            Some("RepoDeck"),
                            &mut search,
                            &mut filter,
                            &entries,
                            false,
                            &open,
                            None,
                        );
                    });
            });
            if action.is_some() {
                break;
            }
        }
        assert_eq!(action, Some(HistoryAction::Open(entries[0].clone())));
    }
}
