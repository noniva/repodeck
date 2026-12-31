use crate::explorer::PreviewContent;
use crate::media::{format_time, open_with_system, MediaPlayer, ModelViewerState, PdfViewState};
use crate::web_preview::{ViewportMode, WebPreviewState};
use crate::state::Locale;
use crate::terminal::TerminalManager;
use crate::ui::i18n::{tr, TextKey};
use crate::ui::icons::{draw_icon, icon_button, Icon};
use crate::ui::theme::{
    ACCENT_CYAN, ACCENT_TEAL, BG_CANVAS, BG_ELEVATED, BORDER_HAIRLINE, BORDER_STRONG, INK_MUTED,
    INK_PRIMARY, INK_SECONDARY, PANEL_SURFACE, PILL_FILL, RADIUS_HEADER_INSET, STATUS_AMBER,
    STATUS_ROSE,
};
use egui::{
    pos2, Color32, CornerRadius, FontId, Key, Margin, Rect, RichText, Sense, Stroke, Ui, Vec2,
};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use egui_extras::syntax_highlighting::{self, CodeTheme};
use egui_tiles::{TileId, Tiles, UiResponse};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pane {
    FilePreview,
    AiTerminal { session_id: u64 },
}

pub struct WorkbenchBehavior<'a> {
    pub locale: Locale,
    pub preview_path: Option<&'a PathBuf>,
    pub preview: Option<&'a PreviewContent>,
    pub preview_word_wrap: bool,
    pub editing_preview: &'a mut bool,
    pub editor_buffer: &'a mut String,
    pub editor_dirty: &'a mut bool,
    pub md_cache: &'a mut CommonMarkCache,
    pub preview_texture: Option<&'a egui::TextureHandle>,
    pub preview_media_error: Option<&'a str>,
    pub media_player: &'a mut MediaPlayer,
    pub media_volume: &'a mut f32,
    pub volume_changed: bool,
    pub request_video_frame: bool,
    pub model_viewer: &'a mut ModelViewerState,
    pub pdf_viewer: &'a mut PdfViewState,
    pub web_preview: &'a mut WebPreviewState,
    pub terminals: &'a mut TerminalManager,
    pub focused_terminal: &'a mut Option<u64>,
    pub request_preview_reload: bool,
    pub request_preview_save: bool,
    pub request_preview_close: bool,
    pub pinned_previews: &'a [PathBuf],
    pub open_preview_tab: Option<PathBuf>,
    pub toggle_pin_preview: Option<PathBuf>,
    pub close_preview_tab: Option<PathBuf>,
    pub open_preview_path: Option<PathBuf>,
    pub close_sessions: Vec<u64>,
}

impl<'a> egui_tiles::Behavior<Pane> for WorkbenchBehavior<'a> {
    fn tab_title_for_pane(&mut self, pane: &Pane) -> egui::WidgetText {
        match pane {
            Pane::FilePreview => {
                let mut name = self
                    .preview_path
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| tr(self.locale, TextKey::FilePreview).to_string());
                if *self.editor_dirty {
                    name.push_str(" *");
                }
                egui::WidgetText::from(name)
            }
            Pane::AiTerminal { session_id } => {
                let title = self
                    .terminals
                    .get(*session_id)
                    .map(|s| format!("{} - {}", s.project_name, s.agent_id))
                    .unwrap_or_else(|| format!("Terminal {session_id}"));
                egui::WidgetText::from(title)
            }
        }
    }

    fn is_tab_closable(&self, tiles: &Tiles<Pane>, tile_id: TileId) -> bool {
        matches!(
            tiles.get(tile_id),
            Some(egui_tiles::Tile::Pane(Pane::AiTerminal { .. }))
        )
    }

    fn on_tab_close(&mut self, tiles: &mut Tiles<Pane>, tile_id: TileId) -> bool {
        if let Some(egui_tiles::Tile::Pane(Pane::AiTerminal { session_id })) = tiles.get(tile_id) {
            self.close_sessions.push(*session_id);
        }
        true
    }

    fn tab_bar_height(&self, _style: &egui::Style) -> f32 {
        32.0
    }

    fn tab_bar_color(&self, _visuals: &egui::Visuals) -> Color32 {
        BG_ELEVATED
    }

    fn tab_bg_color(
        &self,
        _visuals: &egui::Visuals,
        _tiles: &Tiles<Pane>,
        _tile_id: TileId,
        state: &egui_tiles::TabState,
    ) -> Color32 {
        if state.active {
            PANEL_SURFACE
        } else {
            Color32::TRANSPARENT
        }
    }

    fn tab_outline_stroke(
        &self,
        _visuals: &egui::Visuals,
        _tiles: &Tiles<Pane>,
        _tile_id: TileId,
        state: &egui_tiles::TabState,
    ) -> Stroke {
        if state.active {
            Stroke::new(1.0, ACCENT_CYAN)
        } else {
            Stroke::new(1.0, BORDER_HAIRLINE)
        }
    }

    fn pane_ui(&mut self, ui: &mut Ui, _tile_id: TileId, pane: &mut Pane) -> UiResponse {
        match pane {
            Pane::FilePreview => self.show_preview(ui),
            Pane::AiTerminal { session_id } => self.show_terminal(ui, *session_id, BG_CANVAS),
        }
        UiResponse::None
    }
}

impl<'a> WorkbenchBehavior<'a> {
    pub fn show_preview(&mut self, ui: &mut Ui) {
        let is_editable = matches!(
            self.preview,
            Some(PreviewContent::Text { .. } | PreviewContent::Markdown { .. })
        );

        // Header sits inside CentralPanel's rounded card: no duplicate outer stroke/seam,
        // and lay out right-to-left first so the Close button never hugs the right border.
        let header_w = ui.available_width();
        let header_resp = egui::Frame::NONE
            .fill(Color32::from_rgb(0x23, 0x25, 0x2c))
            .corner_radius(CornerRadius {
                nw: RADIUS_HEADER_INSET,
                ne: RADIUS_HEADER_INSET,
                sw: 0,
                se: 0,
            })
            .inner_margin(Margin::ZERO)
            .show(ui, |ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(header_w, 40.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        ui.add_space(12.0);
                        ui.spacing_mut().item_spacing.x = 8.0;

                        let is_html_file = self
                            .preview_path
                            .and_then(|p| p.extension())
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| {
                                e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm")
                            });
                        let web_col = if self.web_preview.active || is_html_file {
                            ACCENT_CYAN
                        } else {
                            INK_SECONDARY
                        };
                        if icon_button(
                            ui,
                            Icon::Globe,
                            12.0,
                            web_col,
                            tr(self.locale, TextKey::WebPreview),
                        )
                        .clicked()
                        {
                            if self.web_preview.active {
                                self.web_preview.active = false;
                                self.web_preview.picking = false;
                            } else {
                                self.web_preview.active = true;
                                if is_html_file {
                                    self.web_preview.req_navigate = self
                                        .preview_path
                                        .map(|p| crate::web_preview::path_to_file_url(p));
                                }
                            }
                        }

                        if !self.web_preview.active && self.preview.is_some() {
                            if icon_button(ui, Icon::Close, 11.0, INK_SECONDARY, "Close").clicked()
                            {
                                self.request_preview_close = true;
                            }
                            if let Some(p) = self.preview_path {
                                let is_pinned = self.pinned_previews.iter().any(|x| x == p);
                                let pin_icon = if is_pinned {
                                    Icon::PinFilled
                                } else {
                                    Icon::Pin
                                };
                                let pin_col = if is_pinned {
                                    Color32::from_rgb(0xa7, 0x8b, 0xfa)
                                } else {
                                    INK_SECONDARY
                                };
                                let pin_tip = tr(
                                    self.locale,
                                    if is_pinned {
                                        TextKey::UnpinTab
                                    } else {
                                        TextKey::PinTab
                                    },
                                );
                                if icon_button(ui, pin_icon, 12.0, pin_col, pin_tip).clicked() {
                                    self.toggle_pin_preview = Some(p.clone());
                                }
                                if icon_button(
                                    ui,
                                    Icon::ExternalLink,
                                    12.0,
                                    INK_SECONDARY,
                                    tr(self.locale, TextKey::OpenExternal),
                                )
                                .clicked()
                                {
                                    open_with_system(p);
                                }
                            }
                            if icon_button(ui, Icon::Refresh, 12.0, INK_SECONDARY, "Reload")
                                .clicked()
                            {
                                self.request_preview_reload = true;
                            }
                            if !*self.editor_dirty {
                                egui::Frame::NONE
                                    .fill(Color32::from_rgba_unmultiplied(45, 212, 191, 24))
                                    .stroke(Stroke::new(
                                        1.0,
                                        Color32::from_rgba_unmultiplied(45, 212, 191, 80),
                                    ))
                                    .corner_radius(CornerRadius::same(99))
                                    .inner_margin(Margin::symmetric(9, 0))
                                    .show(ui, |ui| {
                                        ui.set_height(22.0);
                                        ui.horizontal_centered(|ui| {
                                            ui.label(
                                                RichText::new(tr(self.locale, TextKey::AutoReload))
                                                    .monospace()
                                                    .small()
                                                    .color(ACCENT_TEAL),
                                            );
                                        });
                                    });
                            }
                            if is_editable {
                                let seg_w = if *self.editing_preview { 96.0 } else { 48.0 };
                                egui::Frame::NONE
                                    .fill(PILL_FILL)
                                    .stroke(Stroke::new(1.0, BORDER_STRONG))
                                    .corner_radius(CornerRadius::same(7))
                                    .inner_margin(Margin::ZERO)
                                    .show(ui, |ui| {
                                        ui.set_width(seg_w);
                                        ui.set_height(22.0);
                                        ui.with_layout(
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                ui.spacing_mut().item_spacing.x = 0.0;
                                                let toggle_label = if *self.editing_preview {
                                                    tr(self.locale, TextKey::Preview)
                                                } else {
                                                    tr(self.locale, TextKey::Edit)
                                                };
                                                let toggle_radius = if *self.editing_preview {
                                                    CornerRadius {
                                                        nw: 6,
                                                        sw: 6,
                                                        ne: 0,
                                                        se: 0,
                                                    }
                                                } else {
                                                    CornerRadius::same(6)
                                                };
                                                let toggle_btn = egui::Button::new(
                                                    RichText::new(toggle_label)
                                                        .small()
                                                        .color(INK_PRIMARY),
                                                )
                                                .fill(Color32::TRANSPARENT)
                                                .stroke(Stroke::NONE)
                                                .corner_radius(toggle_radius)
                                                .min_size(Vec2::new(48.0, 22.0));
                                                if ui.add(toggle_btn).clicked() {
                                                    *self.editing_preview = !*self.editing_preview;
                                                }

                                                if *self.editing_preview {
                                                    if !*self.editor_dirty {
                                                        let (div_rect, _) = ui.allocate_exact_size(
                                                            Vec2::new(1.0, 22.0),
                                                            Sense::hover(),
                                                        );
                                                        ui.painter().rect_filled(
                                                            div_rect,
                                                            0.0,
                                                            BORDER_STRONG,
                                                        );
                                                    }
                                                    let save_btn = egui::Button::new(
                                                        RichText::new(tr(
                                                            self.locale,
                                                            TextKey::Save,
                                                        ))
                                                        .small()
                                                        .color(if *self.editor_dirty {
                                                            Color32::from_rgb(0x06, 0x0c, 0x12)
                                                        } else {
                                                            INK_SECONDARY
                                                        }),
                                                    )
                                                    .fill(if *self.editor_dirty {
                                                        ACCENT_CYAN
                                                    } else {
                                                        Color32::TRANSPARENT
                                                    })
                                                    .stroke(Stroke::NONE)
                                                    .corner_radius(CornerRadius {
                                                        nw: 0,
                                                        sw: 0,
                                                        ne: 6,
                                                        se: 6,
                                                    })
                                                    .min_size(Vec2::new(47.0, 22.0));
                                                    if ui.add(save_btn).clicked() {
                                                        self.request_preview_save = true;
                                                    }
                                                }
                                            },
                                        );
                                    });
                            }
                        }

                        let left_w = ui.available_width().max(40.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(left_w, 40.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.add_space(14.0);
                                ui.spacing_mut().item_spacing.x = 8.0;
                                draw_icon(
                                    ui,
                                    if self.web_preview.active {
                                        Icon::Globe
                                    } else {
                                        Icon::FileCode
                                    },
                                    13.0,
                                    if self.web_preview.active || self.preview.is_some() {
                                        ACCENT_CYAN
                                    } else {
                                        INK_MUTED
                                    },
                                );
                                let path_label = if self.web_preview.active {
                                    if self.web_preview.current_url.is_empty() {
                                        self.web_preview.url_input.clone()
                                    } else {
                                        self.web_preview.current_url.clone()
                                    }
                                } else {
                                    self.preview_path
                                        .map(|p| {
                                            let parts: Vec<_> = p
                                                .components()
                                                .filter_map(|c| c.as_os_str().to_str())
                                                .collect();
                                            let take = parts.len().min(3);
                                            parts[parts.len() - take..].join(" / ")
                                        })
                                        .unwrap_or_else(|| {
                                            tr(self.locale, TextKey::SelectFileHint).to_string()
                                        })
                                };
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(path_label)
                                            .monospace()
                                            .small()
                                            .color(INK_SECONDARY),
                                    )
                                    .truncate(),
                                );
                            },
                        );
                    },
                );
            });
        let hr = header_resp.response.rect;
        ui.painter().line_segment(
            [pos2(hr.left(), hr.bottom()), pos2(hr.right(), hr.bottom())],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 18)),
        );

        if self.web_preview.active {
            self.show_web_preview(ui);
            return;
        }

        let preview_tabs = build_preview_tabs(self.pinned_previews, self.preview_path);
        if !preview_tabs.is_empty() {
            let tab_bar_resp = egui::Frame::NONE
                .fill(Color32::from_rgb(0x1d, 0x1f, 0x26))
                .inner_margin(Margin::symmetric(10, 4))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    egui::ScrollArea::horizontal()
                        .id_salt("preview_tabs_scroll")
                        .max_width(ui.available_width())
                        .auto_shrink([true, true])
                        .scroll_bar_visibility(
                            egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                        )
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                for (tab_path, is_pinned) in &preview_tabs {
                                    let is_active = self.preview_path == Some(tab_path);
                                    let name = tab_path
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or("file");
                                    let fill = if is_active {
                                        Color32::from_rgba_unmultiplied(18, 86, 106, 130)
                                    } else if *is_pinned {
                                        PANEL_SURFACE
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    let stroke = if is_active {
                                        Stroke::new(1.0, ACCENT_CYAN)
                                    } else {
                                        Stroke::new(1.0, BORDER_HAIRLINE)
                                    };
                                    egui::Frame::NONE
                                        .fill(fill)
                                        .stroke(stroke)
                                        .corner_radius(CornerRadius::same(7))
                                        .inner_margin(Margin::symmetric(7, 2))
                                        .show(ui, |ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            let ext = tab_path
                                                .extension()
                                                .and_then(|e| e.to_str())
                                                .unwrap_or("")
                                                .to_ascii_lowercase();
                                            let file_icon = if ext == "md" || ext == "txt" {
                                                Icon::FileText
                                            } else {
                                                Icon::FileCode
                                            };
                                            draw_icon(
                                                ui,
                                                file_icon,
                                                11.0,
                                                if is_active { ACCENT_CYAN } else { INK_MUTED },
                                            );
                                            let mut rt = RichText::new(name).small().color(
                                                if is_active {
                                                    INK_PRIMARY
                                                } else {
                                                    INK_SECONDARY
                                                },
                                            );
                                            if !is_pinned {
                                                rt = rt.italics();
                                            }
                                            let label_resp = ui
                                                .add(egui::Label::new(rt).sense(Sense::click()))
                                                .on_hover_text(tab_path.to_string_lossy().as_ref());
                                            if label_resp.clicked() && !is_active {
                                                self.open_preview_tab = Some(tab_path.clone());
                                            }
                                            let pin_icon = if *is_pinned {
                                                Icon::PinFilled
                                            } else {
                                                Icon::Pin
                                            };
                                            let pin_col = if *is_pinned {
                                                Color32::from_rgb(0xa7, 0x8b, 0xfa)
                                            } else {
                                                INK_MUTED
                                            };
                                            let pin_tip = tr(
                                                self.locale,
                                                if *is_pinned {
                                                    TextKey::UnpinTab
                                                } else {
                                                    TextKey::PinTab
                                                },
                                            );
                                            if icon_button(ui, pin_icon, 9.5, pin_col, pin_tip)
                                                .clicked()
                                            {
                                                self.toggle_pin_preview = Some(tab_path.clone());
                                            }
                                            if icon_button(ui, Icon::Close, 9.0, INK_MUTED, "Close")
                                                .clicked()
                                            {
                                                self.close_preview_tab = Some(tab_path.clone());
                                            }
                                        });
                                }
                            });
                        });
                });
            let tr_rect = tab_bar_resp.response.rect;
            ui.painter().line_segment(
                [
                    pos2(tr_rect.left(), tr_rect.bottom()),
                    pos2(tr_rect.right(), tr_rect.bottom()),
                ],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 16)),
            );
        }

        let Some(content) = self.preview else {
            let top_pad = (ui.available_height() * 0.36).max(24.0);
            ui.add_space(top_pad);
            ui.vertical_centered(|ui| {
                draw_icon(ui, Icon::FileCode, 30.0, INK_MUTED);
                ui.add_space(8.0);
                ui.label(RichText::new(tr(self.locale, TextKey::SelectFileHint)).color(INK_MUTED));
            });
            return;
        };

        if *self.editing_preview && is_editable {
            let save_shortcut = ui.input(|i| i.modifiers.command && i.key_pressed(Key::S));
            if save_shortcut {
                self.request_preview_save = true;
            }
            egui::Frame::NONE
                .fill(Color32::from_rgb(0x1b, 0x1c, 0x20))
                .corner_radius(CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 10,
                    se: 10,
                })
                .inner_margin(Margin::symmetric(14, 12))
                .show(ui, |ui| {
                    egui::ScrollArea::new([!self.preview_word_wrap, true])
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if self.editor_buffer.contains('\u{0E33}') {
                                *self.editor_buffer = expand_thai_sara_am(self.editor_buffer);
                            }
                            let mut no_wrap_layouter =
                                |ui: &egui::Ui, buf: &dyn egui::TextBuffer, _wrap_width: f32| {
                                    let mut job = egui::text::LayoutJob::single_section(
                                        buf.as_str().to_owned(),
                                        egui::TextFormat {
                                            font_id: FontId::monospace(12.5),
                                            color: INK_PRIMARY,
                                            ..Default::default()
                                        },
                                    );
                                    job.wrap.max_width = f32::INFINITY;
                                    ui.fonts_mut(|f| f.layout_job(job))
                                };
                            let mut edit = egui::TextEdit::multiline(self.editor_buffer)
                                .code_editor()
                                .font(FontId::monospace(12.5))
                                .desired_width(f32::INFINITY)
                                .desired_rows(24)
                                .lock_focus(true);
                            if !self.preview_word_wrap {
                                edit = edit.layouter(&mut no_wrap_layouter);
                            }
                            let resp = ui.add(edit);
                            if resp.changed() {
                                *self.editor_dirty = true;
                                if self.editor_buffer.contains('\u{0E33}') {
                                    if let Some(mut state) =
                                        egui::TextEdit::load_state(ui.ctx(), resp.id)
                                    {
                                        if let Some(range) = state.cursor.char_range() {
                                            let extra_before = |idx: usize| -> usize {
                                                self.editor_buffer
                                                    .chars()
                                                    .take(idx)
                                                    .filter(|&c| c == '\u{0E33}')
                                                    .count()
                                            };
                                            let mut p = range.primary;
                                            let mut s = range.secondary;
                                            p.index += extra_before(p.index.0);
                                            s.index += extra_before(s.index.0);
                                            state.cursor.set_char_range(Some(
                                                egui::text::CCursorRange::two(s, p),
                                            ));
                                            state.store(ui.ctx(), resp.id);
                                        }
                                    }
                                    *self.editor_buffer = expand_thai_sara_am(self.editor_buffer);
                                }
                            }
                        });
                });
            return;
        }

        egui::Frame::NONE
            .fill(Color32::from_rgb(0x1b, 0x1c, 0x20))
            .corner_radius(CornerRadius {
                nw: 0,
                ne: 0,
                sw: 10,
                se: 10,
            })
            .inner_margin(Margin::symmetric(14, 12))
            .show(ui, |ui| {
                egui::ScrollArea::new([!self.preview_word_wrap, true])
                    .auto_shrink([false, false])
                    .show(ui, |ui| match content {
                        PreviewContent::Markdown { text, .. } => {
                            CommonMarkViewer::new().show(ui, self.md_cache, text);
                        }
                        PreviewContent::Text {
                            text,
                            language,
                            mtime,
                        } => {
                            let lines = text.lines().count().max(1);
                            let num_digits = lines.to_string().len().max(3);
                            let mono_w = ui
                                .fonts_mut(|f| f.glyph_width(&FontId::monospace(12.5), '0'))
                                .max(7.0);
                            let gutter_w = num_digits as f32 * mono_w;
                            let code_wrap_w = (ui.available_width() - gutter_w - 18.0).max(80.0);
                            let wrap_w_bucket = if self.preview_word_wrap {
                                (code_wrap_w / 4.0).round() as i32
                            } else {
                                0
                            };

                            let cache_id = ui.make_persistent_id("preview_highlight_cache");
                            let text_hash = {
                                use std::hash::{Hash, Hasher};
                                let mut h = std::collections::hash_map::DefaultHasher::new();
                                text.hash(&mut h);
                                h.finish()
                            };
                            let cache_key = (
                                self.preview_path.cloned(),
                                *mtime,
                                language.clone(),
                                text.len(),
                                text_hash,
                                self.preview_word_wrap,
                                wrap_w_bucket,
                            );
                            let cached = ui.data(|d| {
                                d.get_temp::<(
                                    (
                                        Option<PathBuf>,
                                        Option<std::time::SystemTime>,
                                        String,
                                        usize,
                                        u64,
                                        bool,
                                        i32,
                                    ),
                                    std::sync::Arc<egui::Galley>,
                                    egui::text::LayoutJob,
                                )>(cache_id)
                                .filter(|(k, _, _)| k == &cache_key)
                                .map(|(_, j, g)| (j, g))
                            });
                            let (galley, gutter_job) = match cached {
                                Some(pair) => pair,
                                None => {
                                    let theme = CodeTheme::dark(12.5);
                                    let mut job = syntax_highlighting::highlight(
                                        ui.ctx(),
                                        ui.style(),
                                        &theme,
                                        text,
                                        language,
                                    );
                                    for sec in &mut job.sections {
                                        sec.format.line_height = Some(19.5);
                                    }
                                    job.wrap.max_width = if self.preview_word_wrap {
                                        code_wrap_w
                                    } else {
                                        f32::INFINITY
                                    };
                                    let galley = ui.fonts_mut(|f| f.layout_job(job));
                                    let line_nums = if self.preview_word_wrap {
                                        let ends_nl: Vec<bool> =
                                            galley.rows.iter().map(|r| r.ends_with_newline).collect();
                                        let skip_last = text.ends_with('\n')
                                            && galley
                                                .rows
                                                .last()
                                                .is_some_and(|r| r.row.glyphs.is_empty());
                                        build_wrapped_gutter_lines(&ends_nl, skip_last, num_digits)
                                    } else {
                                        (1..=lines)
                                            .map(|n| format!("{n:>width$}", width = num_digits))
                                            .collect::<Vec<_>>()
                                            .join("\n")
                                    };
                                    let mut gutter_job = egui::text::LayoutJob::default();
                                    gutter_job.append(
                                        &line_nums,
                                        0.0,
                                        egui::TextFormat {
                                            font_id: FontId::monospace(12.5),
                                            color: INK_MUTED,
                                            line_height: Some(19.5),
                                            ..Default::default()
                                        },
                                    );
                                    ui.data_mut(|d| {
                                        d.insert_temp(
                                            cache_id,
                                            (cache_key, galley.clone(), gutter_job.clone()),
                                        );
                                    });
                                    (galley, gutter_job)
                                }
                            };
                            ui.horizontal_top(|ui| {
                                let gutter_resp =
                                    ui.add(egui::Label::new(gutter_job).selectable(false));
                                ui.add_space(10.0);
                                let div_x = ui.cursor().left() - 5.0;
                                ui.painter().line_segment(
                                    [
                                        pos2(div_x, gutter_resp.rect.top()),
                                        pos2(div_x, gutter_resp.rect.bottom()),
                                    ],
                                    Stroke::new(1.0, BORDER_HAIRLINE),
                                );
                                ui.add_space(4.0);
                                ui.add(egui::Label::new(galley).selectable(true));
                            });
                        }
                        PreviewContent::Image { size, .. } => {
                            let avail = ui.available_size();
                            if let Some(tex) = self.preview_texture {
                                let ts = tex.size_vec2();
                                let scale = ((avail.x - 16.0) / ts.x.max(1.0))
                                    .min((avail.y - 44.0) / ts.y.max(1.0))
                                    .clamp(0.05, 1.0);
                                let draw_size = ts * scale;
                                ui.vertical_centered(|ui| {
                                    ui.image((tex.id(), draw_size));
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(format!(
                                            "{} x {} px  |  {} bytes",
                                            ts.x as u32, ts.y as u32, size
                                        ))
                                        .monospace()
                                        .small()
                                        .color(INK_MUTED),
                                    );
                                });
                            } else if let Some(err) = self.preview_media_error {
                                ui.label(RichText::new(err).color(STATUS_ROSE));
                            }
                        }
                        PreviewContent::Audio { path, size } => {
                            self.show_media_controls(ui, path, *size, false);
                        }
                        PreviewContent::Video { path, size } => {
                            self.show_media_controls(ui, path, *size, true);
                        }
                        PreviewContent::Model3d { path, size, ext } => {
                            self.show_model_viewer(ui, path, *size, ext);
                        }
                        PreviewContent::Pdf { path, size } => {
                            self.show_pdf_preview(ui, path, *size);
                        }
                        PreviewContent::Binary { size } => {
                            ui.label(
                                RichText::new(format!(
                                    "{} ({size} bytes)",
                                    tr(self.locale, TextKey::BinaryNotice)
                                ))
                                .color(STATUS_ROSE),
                            );
                        }
                        PreviewContent::TooLarge { size } => {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{} ({:.2} MB)",
                                        tr(self.locale, TextKey::TooLargeNotice),
                                        *size as f64 / 1_048_576.0
                                    ))
                                    .color(STATUS_AMBER),
                                );
                                if let Some(p) = self.preview_path {
                                    ui.add_space(8.0);
                                    if ui
                                        .button(tr(self.locale, TextKey::OpenFile))
                                        .clicked()
                                    {
                                        open_with_system(p);
                                    }
                                }
                            });
                        }
                        PreviewContent::Error(err) => {
                            ui.label(RichText::new(err).color(STATUS_ROSE));
                        }
                    });
            });
    }

    fn show_web_preview(&mut self, ui: &mut Ui) {
        egui::Frame::NONE
            .fill(Color32::from_rgb(0x1f, 0x22, 0x29))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    if icon_button(ui, Icon::ChevronLeft, 12.0, INK_SECONDARY, "Back").clicked() {
                        self.web_preview.req_back = true;
                    }
                    if icon_button(ui, Icon::ChevronRight, 12.0, INK_SECONDARY, "Forward")
                        .clicked()
                    {
                        self.web_preview.req_forward = true;
                    }
                    if icon_button(ui, Icon::Refresh, 12.0, INK_SECONDARY, "Reload").clicked() {
                        self.web_preview.req_reload = true;
                    }

                    // Reserve right-side controls before the URL input expands to fill the center.
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        if icon_button(ui, Icon::Close, 11.0, INK_SECONDARY, "Close").clicked() {
                            self.web_preview.req_close = true;
                        }
                        if icon_button(
                            ui,
                            Icon::ExternalLink,
                            12.0,
                            INK_SECONDARY,
                            tr(self.locale, TextKey::OpenExternal),
                        )
                        .clicked()
                        {
                            let url = if !self.web_preview.current_url.is_empty() {
                                self.web_preview.current_url.clone()
                            } else {
                                self.web_preview.url_input.clone()
                            };
                            if let Some(norm) = crate::web_preview::normalize_preview_url(&url) {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(norm));
                            }
                        }

                        let pick_active = self.web_preview.picking;
                        let pick_fill = if pick_active {
                            Color32::from_rgba_unmultiplied(46, 216, 243, 46)
                        } else {
                            PILL_FILL
                        };
                        let pick_stroke = if pick_active {
                            Stroke::new(1.0, ACCENT_CYAN)
                        } else {
                            Stroke::new(1.0, BORDER_STRONG)
                        };
                        let pick_col = if pick_active {
                            ACCENT_CYAN
                        } else {
                            INK_PRIMARY
                        };
                        let pick_resp = egui::Frame::NONE
                            .fill(pick_fill)
                            .stroke(pick_stroke)
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(Margin::symmetric(8, 3))
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                draw_icon(ui, Icon::Crosshair, 11.5, pick_col);
                                ui.label(
                                    RichText::new(tr(self.locale, TextKey::PickElement))
                                        .small()
                                        .color(pick_col),
                                );
                            })
                            .response;
                        let pick_btn = ui.interact(
                            pick_resp.rect,
                            pick_resp.id,
                            Sense::click(),
                        );
                        if pick_btn.clicked() {
                            self.web_preview.req_toggle_pick = true;
                        }

                        let vp_label = match self.web_preview.viewport {
                            ViewportMode::Desktop => tr(self.locale, TextKey::ViewportDesktop),
                            ViewportMode::Mobile => tr(self.locale, TextKey::ViewportMobile),
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(vp_label).small().color(INK_SECONDARY),
                                )
                                .fill(PILL_FILL)
                                .stroke(Stroke::new(1.0, BORDER_STRONG))
                                .corner_radius(CornerRadius::same(7)),
                            )
                            .clicked()
                        {
                            self.web_preview.viewport = match self.web_preview.viewport {
                                ViewportMode::Desktop => ViewportMode::Mobile,
                                ViewportMode::Mobile => ViewportMode::Desktop,
                            };
                        }

                        let url_w = ui.available_width().max(80.0);
                        let resp = egui::Frame::NONE
                            .fill(BG_CANVAS)
                            .stroke(Stroke::new(1.0, BORDER_STRONG))
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.web_preview.url_input)
                                        .id_salt("web_preview_url_input")
                                        .frame(egui::Frame::NONE)
                                        .margin(Margin::ZERO)
                                        .font(FontId::monospace(11.5))
                                        .hint_text(tr(self.locale, TextKey::WebUrlPlaceholder))
                                        .desired_width((url_w - 18.0).max(40.0)),
                                )
                            })
                            .inner;
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            self.web_preview.req_navigate =
                                Some(self.web_preview.url_input.clone());
                        }
                    });
                });
            });

        if self.web_preview.picking
            || self.web_preview.last_picked_summary.is_some()
            || self.web_preview.error.is_some()
        {
            egui::Frame::NONE
                .fill(Color32::from_rgb(0x18, 0x1a, 0x20))
                .inner_margin(Margin::symmetric(12, 4))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if let Some(err) = &self.web_preview.error {
                        ui.label(RichText::new(err).small().color(STATUS_ROSE));
                    } else if self.web_preview.picking {
                        ui.label(
                            RichText::new(tr(self.locale, TextKey::PickingHint))
                                .small()
                                .color(ACCENT_CYAN),
                        );
                    } else if let Some(summary) = &self.web_preview.last_picked_summary {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("Sent to Terminal: {summary}"))
                                    .monospace()
                                    .small()
                                    .color(ACCENT_TEAL),
                            )
                            .truncate(),
                        );
                    }
                });
        }

        let stage = ui.available_rect_before_wrap();
        if stage.width() > 2.0 && stage.height() > 2.0 {
            ui.painter()
                .rect_filled(stage, CornerRadius::same(0), Color32::from_rgb(0x14, 0x16, 0x1b));
            let view_rect = match self.web_preview.viewport {
                ViewportMode::Desktop => stage.shrink(2.0),
                ViewportMode::Mobile => {
                    let target_w = 390.0_f32.min((stage.width() - 16.0).max(160.0));
                    let left = stage.center().x - target_w * 0.5;
                    let r = Rect::from_min_max(
                        pos2(left, stage.top() + 8.0),
                        pos2(left + target_w, (stage.bottom() - 8.0).max(stage.top() + 40.0)),
                    );
                    ui.painter().rect_stroke(
                        r.expand(1.5),
                        CornerRadius::same(10),
                        Stroke::new(1.5, BORDER_STRONG),
                        egui::StrokeKind::Outside,
                    );
                    r
                }
            };
            if self.web_preview.error.is_none() {
                self.web_preview.stage_rect = Some(view_rect);
            }
        }
    }

    fn show_pdf_preview(&mut self, ui: &mut Ui, path: &std::path::Path, size: u64) {
        let size_label = if size >= 1_048_576 {
            format!("{:.2} MB", size as f64 / 1_048_576.0)
        } else {
            format!("{:.1} KB", size as f64 / 1024.0)
        };
        let page = self.pdf_viewer.page.max(1);
        let page_count = self.pdf_viewer.page_count;

        egui::Frame::NONE
            .fill(BG_ELEVATED)
            .stroke(Stroke::new(1.0, BORDER_HAIRLINE))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let can_prev = page > 1;
                    let prev_col = if can_prev { INK_PRIMARY } else { INK_MUTED };
                    if icon_button(ui, Icon::ChevronLeft, 12.0, prev_col, "Previous page")
                        .clicked()
                        && can_prev
                    {
                        self.pdf_viewer.requested_page = Some(page - 1);
                    }
                    let page_text = if page_count > 0 {
                        format!("{page} / {page_count}")
                    } else {
                        "...".to_string()
                    };
                    ui.label(
                        RichText::new(page_text)
                            .font(FontId::monospace(11.0))
                            .color(INK_PRIMARY),
                    );
                    let can_next = page_count > 0 && page < page_count;
                    let next_col = if can_next { INK_PRIMARY } else { INK_MUTED };
                    if icon_button(ui, Icon::ChevronRight, 12.0, next_col, "Next page").clicked()
                        && can_next
                    {
                        self.pdf_viewer.requested_page = Some(page + 1);
                    }

                    ui.separator();

                    if ui.small_button("-").clicked() {
                        self.pdf_viewer.zoom = (self.pdf_viewer.zoom - 0.25).clamp(0.5, 2.5);
                    }
                    let zoom_lbl = format!("{:.0}%", self.pdf_viewer.zoom * 100.0);
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(zoom_lbl)
                                    .font(FontId::monospace(10.5))
                                    .color(INK_SECONDARY),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        self.pdf_viewer.zoom = 1.0;
                    }
                    if ui.small_button("+").clicked() {
                        self.pdf_viewer.zoom = (self.pdf_viewer.zoom + 0.25).clamp(0.5, 2.5);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(tr(self.locale, TextKey::OpenFile)).clicked() {
                            open_with_system(path);
                        }
                        ui.label(
                            RichText::new(size_label)
                                .font(FontId::monospace(10.5))
                                .color(INK_MUTED),
                        );
                    });
                });
            });

        ui.add_space(8.0);

        let avail = ui.available_size();
        egui::ScrollArea::both()
            .id_salt("pdf_preview_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if let Some(tex) = self.preview_texture {
                    let ts = tex.size_vec2();
                    let target_w = ((avail.x - 24.0).max(160.0)) * self.pdf_viewer.zoom;
                    let scale = target_w / ts.x.max(1.0);
                    let draw_size = ts * scale;
                    ui.vertical_centered(|ui| {
                        egui::Frame::NONE
                            .stroke(Stroke::new(1.0, BORDER_HAIRLINE))
                            .corner_radius(CornerRadius::same(4))
                            .show(ui, |ui| {
                                ui.image((tex.id(), draw_size));
                            });
                    });
                } else if let Some(err) = self.preview_media_error {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(err).color(STATUS_ROSE));
                        ui.add_space(8.0);
                        if ui.button(tr(self.locale, TextKey::OpenFile)).clicked() {
                            open_with_system(path);
                        }
                    });
                } else {
                    ui.vertical_centered(|ui| {
                        ui.add_space(24.0);
                        ui.spinner();
                    });
                }
            });
    }

    fn show_media_controls(
        &mut self,
        ui: &mut Ui,
        path: &std::path::Path,
        size: u64,
        is_video: bool,
    ) {
        self.media_player.poll();
        let avail = ui.available_size();
        let dock_pad: i8 = 12;
        let has_dur = dur_estimate(self.media_player) > 0.0;
        let deck_h = if has_dur { 86.0 } else { 60.0 };

        ui.vertical(|ui| {
            if is_video {
                let stage_h = (avail.y - deck_h - 16.0).max(140.0);
                let (stage_rect, _) =
                    ui.allocate_exact_size(Vec2::new(avail.x, stage_h), Sense::hover());
                if let Some(tex) = self.preview_texture {
                    let ts = tex.size_vec2();
                    let scale = ((stage_rect.width() - 24.0) / ts.x.max(1.0))
                        .min((stage_rect.height() - 16.0) / ts.y.max(1.0))
                        .clamp(0.05, 4.0);
                    let img_size = ts * scale;
                    let img_rect = Rect::from_center_size(stage_rect.center(), img_size);
                    ui.put(
                        img_rect,
                        egui::Image::new((tex.id(), img_size)).corner_radius(CornerRadius::same(8)),
                    );
                } else {
                    let placeholder_r =
                        Rect::from_center_size(stage_rect.center(), Vec2::new(220.0, 110.0));
                    let mut p_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(placeholder_r)
                            .layout(egui::Layout::top_down(egui::Align::Center)),
                    );
                    egui::Frame::NONE
                        .fill(BG_ELEVATED)
                        .stroke(Stroke::new(1.0, BORDER_HAIRLINE))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::same(24))
                        .show(&mut p_ui, |ui| {
                            ui.vertical_centered(|ui| {
                                draw_icon(ui, Icon::Play, 32.0, INK_MUTED);
                                if let Some(err) = self.preview_media_error {
                                    ui.add_space(6.0);
                                    ui.label(RichText::new(err).small().color(STATUS_ROSE));
                                }
                            });
                        });
                }
            } else {
                ui.add_space((avail.y * 0.16).max(16.0));
                ui.vertical_centered(|ui| {
                    egui::Frame::NONE
                        .fill(BG_ELEVATED)
                        .stroke(Stroke::new(1.0, BORDER_STRONG))
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(Margin::same(26))
                        .show(ui, |ui| {
                            draw_icon(
                                ui,
                                if *self.media_volume <= 0.001 {
                                    Icon::VolumeMute
                                } else {
                                    Icon::Volume
                                },
                                38.0,
                                ACCENT_CYAN,
                            );
                        });
                    ui.add_space(10.0);
                    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                        ui.label(RichText::new(name).strong().size(14.0).color(INK_PRIMARY));
                    }
                    ui.label(
                        RichText::new(format!("{size} bytes"))
                            .monospace()
                            .small()
                            .color(INK_MUTED),
                    );
                });
                ui.add_space(12.0);
            }

            let cur = self.media_player.current_position();
            let dur = self.media_player.duration_secs.unwrap_or(0.0);

            // Outer margin directly inside vertical layout (never wrap Frame::show in ui.horizontal!)
            // so Row 1 (full-width seek bar) and Row 2 (controls) always stack cleanly.
            egui::Frame::NONE
                .outer_margin(Margin::symmetric(dock_pad, 8))
                .fill(Color32::from_rgba_unmultiplied(30, 33, 42, 238))
                .stroke(Stroke::new(
                    1.0,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 20),
                ))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    let inner_w = ui.available_width().max(160.0);
                    ui.set_width(inner_w);
                    ui.vertical(|ui| {
                        if dur > 0.0 {
                            if let Some(target) = draw_glass_seek_bar(ui, cur, dur) {
                                self.media_player.seek(target, *self.media_volume);
                                if is_video && !self.media_player.is_streaming_video() {
                                    self.request_video_frame = true;
                                }
                            }
                            ui.add_space(8.0);
                        }
                        ui.allocate_ui_with_layout(
                            Vec2::new(inner_w, 32.0),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                if icon_button(
                                    ui,
                                    Icon::ExternalLink,
                                    12.0,
                                    INK_SECONDARY,
                                    tr(self.locale, TextKey::OpenExternal),
                                )
                                .clicked()
                                {
                                    open_with_system(path);
                                }
                                ui.label(
                                    RichText::new(format!(
                                        "{}%",
                                        (*self.media_volume * 100.0).round() as u32
                                    ))
                                    .monospace()
                                    .small()
                                    .color(INK_MUTED),
                                );
                                if let Some(new_vol) = draw_volume_bar(ui, *self.media_volume) {
                                    *self.media_volume = new_vol;
                                    self.volume_changed = true;
                                    self.media_player.apply_volume(*self.media_volume);
                                }
                                let mute_icon = if *self.media_volume <= 0.001 {
                                    Icon::VolumeMute
                                } else {
                                    Icon::Volume
                                };
                                if icon_button(ui, mute_icon, 13.0, INK_SECONDARY, "Mute / Unmute")
                                    .clicked()
                                {
                                    *self.media_volume =
                                        if *self.media_volume > 0.001 { 0.0 } else { 0.8 };
                                    self.volume_changed = true;
                                    self.media_player.apply_volume(*self.media_volume);
                                }

                                let left_w = ui.available_width().max(80.0);
                                ui.allocate_ui_with_layout(
                                    Vec2::new(left_w, 32.0),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 10.0;
                                        let play_icon = if self.media_player.playing {
                                            Icon::Pause
                                        } else {
                                            Icon::Play
                                        };
                                        let play_label = if self.media_player.playing {
                                            "Pause"
                                        } else {
                                            "Play"
                                        };
                                        let (pr, pr_resp) = ui
                                            .allocate_exact_size(Vec2::splat(30.0), Sense::click());
                                        let p_fill = if pr_resp.hovered() {
                                            Color32::from_rgba_unmultiplied(46, 216, 243, 56)
                                        } else {
                                            Color32::from_rgba_unmultiplied(46, 216, 243, 30)
                                        };
                                        ui.painter().rect(
                                            pr,
                                            CornerRadius::same(99),
                                            p_fill,
                                            Stroke::new(
                                                1.0,
                                                Color32::from_rgba_unmultiplied(46, 216, 243, 150),
                                            ),
                                            egui::StrokeKind::Inside,
                                        );
                                        crate::ui::icons::paint_icon(
                                            ui.painter(),
                                            pr.shrink(8.0),
                                            play_icon,
                                            ACCENT_CYAN,
                                        );
                                        if pr_resp.on_hover_text(play_label).clicked() {
                                            if self.media_player.playing {
                                                self.media_player.pause();
                                            } else {
                                                self.media_player.play(*self.media_volume);
                                                if is_video
                                                    && !self.media_player.is_streaming_video()
                                                {
                                                    self.request_video_frame = true;
                                                }
                                            }
                                        }
                                        let time_txt = if dur > 0.0 {
                                            format!("{} / {}", format_time(cur), format_time(dur))
                                        } else {
                                            format_time(cur)
                                        };
                                        ui.label(
                                            RichText::new(time_txt)
                                                .monospace()
                                                .size(11.5)
                                                .color(INK_SECONDARY),
                                        );
                                    },
                                );
                            },
                        );
                        if let Some(err) = &self.media_player.last_error {
                            ui.add_space(4.0);
                            ui.label(RichText::new(err).small().color(STATUS_ROSE));
                        }
                    });
                });
        });

        if self.media_player.playing {
            if is_video && self.media_player.should_refresh_video_frame() {
                self.request_video_frame = true;
            }
            let wait_ms = if self.media_player.is_streaming_video() {
                32
            } else {
                200
            };
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(wait_ms));
        }
    }

    fn show_model_viewer(&mut self, ui: &mut Ui, path: &std::path::Path, size: u64, ext: &str) {
        if ext == "glb" {
            self.show_glb_viewer(ui, path);
            return;
        }
        if ext != "obj" {
            ui.add_space((ui.available_height() * 0.25).max(20.0));
            ui.vertical_centered(|ui| {
                draw_icon(ui, Icon::Cube, 38.0, ACCENT_CYAN);
                ui.add_space(10.0);
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    ui.label(RichText::new(name).strong().size(14.0).color(INK_PRIMARY));
                }
                ui.label(
                    RichText::new(format!("{}  |  {} bytes", ext.to_ascii_uppercase(), size))
                        .monospace()
                        .small()
                        .color(INK_MUTED),
                );
                ui.add_space(10.0);
                if ui.button("Open in System Viewer").clicked() {
                    open_with_system(path);
                }
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Interactive in-app preview supports .obj and .glb models.")
                        .small()
                        .color(INK_MUTED),
                );
            });
            return;
        }

        self.model_viewer.load_obj(path);
        ui.horizontal(|ui| {
            let stats = self
                .model_viewer
                .mesh
                .as_ref()
                .map(|m| format!("{} verts  |  {} tris", m.vertices.len(), m.faces.len()))
                .unwrap_or_else(|| "OBJ".into());
            ui.label(RichText::new(stats).monospace().small().color(INK_MUTED));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Open").clicked() {
                    open_with_system(path);
                }
                let wire_label = if self.model_viewer.wireframe {
                    "Shaded"
                } else {
                    "Wireframe"
                };
                if ui.small_button(wire_label).clicked() {
                    self.model_viewer.wireframe = !self.model_viewer.wireframe;
                }
                if ui.small_button("Reset").clicked() {
                    self.model_viewer.yaw = 0.65;
                    self.model_viewer.pitch = 0.35;
                    self.model_viewer.zoom = 1.0;
                }
            });
        });
        ui.add_space(6.0);
        if let Some(err) = &self.model_viewer.error {
            ui.label(RichText::new(err).color(STATUS_ROSE));
            return;
        }
        let avail = ui.available_size().max(Vec2::new(200.0, 220.0));
        let (rect, resp) = ui.allocate_exact_size(avail, Sense::drag());
        if resp.dragged() {
            let delta = resp.drag_delta();
            self.model_viewer.yaw += delta.x * 0.012;
            self.model_viewer.pitch = (self.model_viewer.pitch + delta.y * 0.012).clamp(-1.4, 1.4);
        }
        let scroll = ui.input(|i| {
            if resp.hovered() {
                i.smooth_scroll_delta.y
            } else {
                0.0
            }
        });
        if scroll.abs() > 0.1 {
            self.model_viewer.zoom =
                (self.model_viewer.zoom * (1.0 + scroll * 0.002)).clamp(0.3, 4.0);
        }
        let painter = ui.painter_at(rect);
        painter.rect(
            rect,
            CornerRadius::same(10),
            BG_ELEVATED,
            Stroke::new(1.0, BORDER_HAIRLINE),
            egui::StrokeKind::Inside,
        );
        self.model_viewer.paint(&painter, rect);
    }

    fn show_glb_viewer(&mut self, ui: &mut Ui, path: &std::path::Path) {
        self.model_viewer.load_glb(path);
        let scene_opt = self.model_viewer.glb_scene.clone();
        let (stats, anim_count, anim_name) = if let Some(s) = &scene_opt {
            let cur_name = self
                .model_viewer
                .anim_idx
                .and_then(|i| s.animations.get(i))
                .map(|a| a.name.clone());
            (
                format!(
                    "{} verts  |  {} tris  |  {} tex",
                    s.vertex_count,
                    s.tri_count,
                    s.textures.len()
                ),
                s.animations.len(),
                cur_name,
            )
        } else {
            ("GLB".into(), 0, None)
        };

        ui.horizontal(|ui| {
            ui.label(RichText::new(stats).monospace().small().color(INK_MUTED));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Open").clicked() {
                    open_with_system(path);
                }
                let wire_label = if self.model_viewer.wireframe {
                    "Shaded"
                } else {
                    "Wireframe"
                };
                if ui.small_button(wire_label).clicked() {
                    self.model_viewer.wireframe = !self.model_viewer.wireframe;
                }
                if ui.small_button("Reset").clicked() {
                    self.model_viewer.yaw = 0.65;
                    self.model_viewer.pitch = 0.35;
                    self.model_viewer.zoom = 1.0;
                    self.model_viewer.pan = [0.0, 0.0];
                }
                if anim_count > 0 {
                    if let Some(name) = &anim_name {
                        if anim_count > 1 && ui.small_button(name).clicked() {
                            let next = (self.model_viewer.anim_idx.unwrap_or(0) + 1) % anim_count;
                            self.model_viewer.anim_idx = Some(next);
                            self.model_viewer.anim_time = 0.0;
                            self.model_viewer.anim_last_tick = Some(std::time::Instant::now());
                        }
                    }
                    let play_label = if self.model_viewer.anim_playing {
                        "Pause"
                    } else {
                        "Play"
                    };
                    if ui.small_button(play_label).clicked() {
                        self.model_viewer.anim_playing = !self.model_viewer.anim_playing;
                        self.model_viewer.anim_last_tick =
                            self.model_viewer.anim_playing.then(std::time::Instant::now);
                    }
                }
            });
        });
        ui.add_space(6.0);

        let gl_err = self
            .model_viewer
            .glb_gl_error
            .lock()
            .ok()
            .and_then(|e| e.clone());
        if let Some(err) = self.model_viewer.error.as_deref().or(gl_err.as_deref()) {
            ui.vertical(|ui| {
                ui.label(RichText::new(err).color(STATUS_ROSE));
                ui.add_space(6.0);
                if ui.button(tr(self.locale, TextKey::OpenFile)).clicked() {
                    open_with_system(path);
                }
            });
            return;
        }
        let Some(scene) = scene_opt else {
            return;
        };

        let avail = ui.available_size().max(Vec2::new(200.0, 220.0));
        let (rect, resp) = ui.allocate_exact_size(avail, Sense::click_and_drag());
        let shift = ui.input(|i| i.modifiers.shift);
        if resp.dragged_by(egui::PointerButton::Secondary) || (resp.dragged() && shift) {
            let delta = resp.drag_delta();
            let scale = 0.0045 / self.model_viewer.zoom.clamp(0.15, 10.0);
            self.model_viewer.pan[0] -= delta.x * scale;
            self.model_viewer.pan[1] += delta.y * scale;
        } else if resp.dragged() {
            let delta = resp.drag_delta();
            self.model_viewer.yaw -= delta.x * 0.012;
            self.model_viewer.pitch = (self.model_viewer.pitch + delta.y * 0.012).clamp(-1.45, 1.45);
        }
        let scroll = ui.input(|i| {
            if resp.hovered() {
                i.smooth_scroll_delta.y
            } else {
                0.0
            }
        });
        if scroll.abs() > 0.1 {
            self.model_viewer.zoom =
                (self.model_viewer.zoom * (1.0 + scroll * 0.002)).clamp(0.15, 10.0);
        }

        if self.model_viewer.anim_playing && self.model_viewer.anim_idx.is_some() {
            let now = std::time::Instant::now();
            if let Some(prev) = self.model_viewer.anim_last_tick {
                let dt = now.duration_since(prev).as_secs_f32().clamp(0.0, 0.1);
                self.model_viewer.anim_time += dt;
            }
            self.model_viewer.anim_last_tick = Some(now);
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
        }

        let painter = ui.painter_at(rect);
        painter.rect(
            rect,
            CornerRadius::same(10),
            BG_ELEVATED,
            Stroke::new(1.0, BORDER_HAIRLINE),
            egui::StrokeKind::Inside,
        );

        let params = crate::glb::GlbRenderParams {
            yaw: self.model_viewer.yaw,
            pitch: self.model_viewer.pitch,
            zoom: self.model_viewer.zoom,
            pan: self.model_viewer.pan,
            wireframe: self.model_viewer.wireframe,
            anim_idx: self.model_viewer.anim_idx,
            anim_time: self.model_viewer.anim_time,
            bg_color: [0.0, 0.0, 0.0, 0.0],
        };
        let generation = self.model_viewer.glb_generation;
        let renderer_arc = self.model_viewer.glb_renderer.clone();
        let gl_err_arc = self.model_viewer.glb_gl_error.clone();
        let cb_rect = rect.shrink(2.0);
        if cb_rect.is_positive() {
            let callback = eframe::egui_glow::CallbackFn::new(move |info, glow_painter| {
                let gl = glow_painter.gl();
                let Ok(mut slot) = renderer_arc.lock() else {
                    return;
                };
                if slot.is_none() {
                    match crate::glb::GlbRenderer::new(gl) {
                        Ok(r) => *slot = Some(r),
                        Err(err) => {
                            if let Ok(mut e) = gl_err_arc.lock() {
                                *e = Some(err);
                            }
                            return;
                        }
                    }
                }
                if let Some(renderer) = slot.as_mut() {
                    let vp = info.viewport_in_pixels();
                    renderer.paint(gl, [vp.width_px, vp.height_px], generation, &scene, params);
                }
            });
            painter.add(egui::PaintCallback {
                rect: cb_rect,
                callback: std::sync::Arc::new(callback),
            });
        }

        painter.text(
            rect.left_bottom() + egui::vec2(10.0, -8.0),
            egui::Align2::LEFT_BOTTOM,
            "Drag: orbit  |  Shift/Right-drag: pan  |  Scroll: zoom",
            egui::FontId::proportional(10.5),
            INK_MUTED,
        );
    }

    pub fn show_terminal(&mut self, ui: &mut Ui, session_id: u64, term_bg: Color32) {
        let Some(session) = self.terminals.get_mut(session_id) else {
            ui.label(RichText::new(tr(self.locale, TextKey::Exited)).color(INK_MUTED));
            return;
        };

        let avail = ui.available_size().max(Vec2::new(80.0, 48.0));
        let font = FontId::monospace(12.5);
        let char_w = ui.fonts_mut(|f| f.glyph_width(&font, 'M')).max(6.0);
        let line_h = ui.fonts_mut(|f| f.row_height(&font)).max(13.0);
        let cols = (avail.x / char_w).floor().clamp(20.0, 300.0) as u16;
        let rows = (avail.y / line_h).floor().clamp(5.0, 120.0) as u16;
        session.resize(rows, cols);

        let (rect, resp) = ui.allocate_exact_size(avail, Sense::click_and_drag());
        if resp.clicked() || resp.drag_started() {
            *self.focused_terminal = Some(session_id);
            ui.ctx().memory_mut(|m| {
                if let Some(focused) = m.focused() {
                    m.surrender_focus(focused);
                }
            });
        }
        let is_focused = *self.focused_terminal == Some(session_id);

        let (s_rows_u16, s_cols_u16) = {
            let (sr, sc) = session.parser.screen().size();
            (sr.get(), sc.get())
        };
        let pos_to_cell = |pos: egui::Pos2| -> (u16, u16) {
            let r = ((pos.y - rect.top()) / line_h)
                .floor()
                .clamp(0.0, (s_rows_u16.saturating_sub(1)) as f32) as u16;
            let c = ((pos.x - rect.left()) / char_w)
                .floor()
                .clamp(0.0, (s_cols_u16.saturating_sub(1)) as f32) as u16;
            (r, c)
        };

        let sel_id = ui.make_persistent_id(("term_sel", session_id));
        let mut selection = ui.data(|d| d.get_temp::<((i32, u16), (i32, u16))>(sel_id));

        // Process wheel/trackpad scroll before drag selection so the anchor tracks scrollback text.
        if resp.hovered() || resp.dragged_by(egui::PointerButton::Primary) {
            let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll_y.abs() >= 1.0 {
                let delta_lines = (scroll_y / line_h).round() as isize;
                if delta_lines != 0 {
                    let cur = session.parser.screen().scrollback() as isize;
                    let next = (cur + delta_lines).max(0) as usize;
                    session.parser.screen_mut().set_scrollback(next);
                }
            }
        }

        if resp.drag_started_by(egui::PointerButton::Primary) {
            if let Some(pos) = resp.interact_pointer_pos() {
                let sb = session.parser.screen().scrollback() as i32;
                let (vr, vc) = pos_to_cell(pos);
                let cell = (vr as i32 - sb, vc);
                selection = Some((cell, cell));
            }
        } else if resp.dragged_by(egui::PointerButton::Primary) {
            let pos_opt = resp
                .interact_pointer_pos()
                .or_else(|| ui.input(|i| i.pointer.latest_pos()));
            if let Some(pos) = pos_opt {
                if pos.y < rect.top() {
                    let lines = (((rect.top() - pos.y) / line_h).ceil() as usize).clamp(1, 5);
                    let cur = session.parser.screen().scrollback();
                    session
                        .parser
                        .screen_mut()
                        .set_scrollback(cur.saturating_add(lines));
                    if session.parser.screen().scrollback() != cur {
                        ui.ctx()
                            .request_repaint_after(std::time::Duration::from_millis(45));
                    }
                } else if pos.y > rect.bottom() {
                    let lines = (((pos.y - rect.bottom()) / line_h).ceil() as usize).clamp(1, 5);
                    let cur = session.parser.screen().scrollback();
                    session
                        .parser
                        .screen_mut()
                        .set_scrollback(cur.saturating_sub(lines));
                    if cur > 0 {
                        ui.ctx()
                            .request_repaint_after(std::time::Duration::from_millis(45));
                    }
                }
                let sb = session.parser.screen().scrollback() as i32;
                let (vr, vc) = pos_to_cell(pos);
                let head = (vr as i32 - sb, vc);
                selection = Some(match selection {
                    Some((anchor, _)) => (anchor, head),
                    None => (head, head),
                });
            }
        } else if resp.double_clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let sb = session.parser.screen().scrollback() as i32;
                let (vr, vc) = pos_to_cell(pos);
                let cells = row_cells_slice(session.parser.screen(), vr, s_cols_u16);
                if let Some((sc, ec, _)) = token_bounds_in_cells(&cells, vc as usize) {
                    let log_r = vr as i32 - sb;
                    selection = Some(((log_r, sc as u16), (log_r, ec.saturating_sub(1) as u16)));
                }
            }
        } else if resp.clicked() {
            selection = None;
        }

        if let Some(sel) = selection {
            ui.data_mut(|d| d.insert_temp(sel_id, sel));
        } else {
            ui.data_mut(|d| d.remove::<((i32, u16), (i32, u16))>(sel_id));
        }

        let has_selection = selection.is_some();
        let mut copied_selection = false;
        if is_focused && has_selection && !ui.ctx().egui_wants_keyboard_input() {
            let wants_copy = ui.input(|i| {
                i.events.iter().any(|e| matches!(e, egui::Event::Copy))
                    || (i.modifiers.command && i.key_pressed(Key::C))
                    || (i.modifiers.ctrl && i.modifiers.shift && i.key_pressed(Key::C))
            });
            if wants_copy {
                if let Some((a, b)) = selection {
                    let text = extract_selected_terminal_text(session.parser.screen_mut(), a, b);
                    if !text.is_empty() {
                        ui.ctx().copy_text(text);
                        copied_selection = true;
                    }
                }
            }
        }

        if resp.secondary_clicked() {
            *self.focused_terminal = Some(session_id);
            if let Some((a, b)) = selection {
                let text = extract_selected_terminal_text(session.parser.screen_mut(), a, b);
                if !text.is_empty() {
                    ui.ctx().copy_text(text);
                }
            } else if session.alive {
                let bracketed = session.parser.screen().bracketed_paste();
                let mut pasted = Vec::new();
                if let Some(img_path) = save_clipboard_image_to_temp() {
                    let quoted = quote_shell_path_if_needed(&img_path);
                    append_pasted_bytes(&mut pasted, &format!("{quoted} "), bracketed);
                } else if let Some(clip_text) = read_clipboard_text_fallback() {
                    append_pasted_bytes(&mut pasted, &clip_text, bracketed);
                }
                if !pasted.is_empty() {
                    let _ = session.write_bytes(&pasted);
                }
            }
        }

        // Handle OS file drops (Finder) and internal file-tree drags even when the terminal
        // was not previously focused, so dropping a file never silently disappears.
        let (os_dropped, os_hovering_files) = ui.input(|i| {
            let dropped: Vec<PathBuf> = i
                .raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect();
            let hovering = !i.raw.hovered_files.is_empty();
            (dropped, hovering)
        });
        let internal_hover = resp.dnd_hover_payload::<PathBuf>().is_some();
        let internal_dropped = resp.dnd_release_payload::<PathBuf>();
        let mut drop_paths = os_dropped;
        if let Some(p) = internal_dropped {
            drop_paths.push((*p).clone());
        }
        if session.alive && !drop_paths.is_empty() {
            let bracketed = session.parser.screen().bracketed_paste();
            let mut drop_bytes = Vec::new();
            for p in drop_paths {
                let quoted = quote_shell_path_if_needed(&p);
                append_pasted_bytes(&mut drop_bytes, &format!("{quoted} "), bracketed);
            }
            if !drop_bytes.is_empty() {
                if session.parser.screen().scrollback() > 0 {
                    session.parser.screen_mut().set_scrollback(0);
                }
                let _ = session.write_bytes(&drop_bytes);
                *self.focused_terminal = Some(session_id);
                ui.ctx().memory_mut(|m| {
                    if let Some(focused) = m.focused() {
                        m.surrender_focus(focused);
                    }
                });
            }
        }
        let is_file_drop_hover = session.alive && (os_hovering_files || internal_hover);

        let preedit_id = ui.make_persistent_id(("term_ime_preedit", session_id));
        let mut ime_preedit = ui.data(|d| d.get_temp::<String>(preedit_id));
        if !is_focused || !session.alive {
            ime_preedit = None;
            ui.data_mut(|d| d.remove::<String>(preedit_id));
        }

        if is_focused && session.alive && !ui.ctx().egui_wants_keyboard_input() {
            let (cur_r, cur_c) = session.parser.screen().cursor_position();
            let cx = rect.left() + (cur_c.min(s_cols_u16.saturating_sub(1)) as f32) * char_w;
            let cy = rect.top() + (cur_r.min(s_rows_u16.saturating_sub(1)) as f32) * line_h;
            let ime_cursor_rect = Rect::from_min_size(pos2(cx, cy), Vec2::new(char_w, line_h));
            let to_global = ui
                .ctx()
                .layer_transform_to_global(ui.layer_id())
                .unwrap_or_default();
            // Opt into OS IME/Dictation and place the candidate/mic UI at the terminal cursor.
            ui.output_mut(|o| {
                o.ime = Some(egui::output::IMEOutput {
                    rect: to_global * ime_cursor_rect,
                    cursor_rect: to_global * ime_cursor_rect,
                    should_interrupt_composition: false,
                });
            });
        }

        if is_focused && session.alive && !ui.ctx().egui_wants_keyboard_input() && !copied_selection
        {
            let bracketed = session.parser.screen().bracketed_paste();
            let mut outbound = Vec::new();
            let mut saw_text_paste = false;
            let mut paste_shortcut = false;
            ui.input(|i| {
                for ev in &i.events {
                    match ev {
                        egui::Event::Text(t) => outbound.extend_from_slice(t.as_bytes()),
                        egui::Event::Ime(ime_ev) => {
                            handle_terminal_ime_event(ime_ev, &mut ime_preedit, &mut outbound);
                        }
                        // egui-winit turns Ctrl+C / Ctrl+X into Copy/Cut on Windows/Linux and drops
                        // the key, so forward them as SIGINT / ^X when there is no selection to copy.
                        egui::Event::Copy if !cfg!(target_os = "macos") => outbound.push(0x03),
                        egui::Event::Cut if !cfg!(target_os = "macos") => outbound.push(0x18),
                        egui::Event::Paste(t) => {
                            if !t.is_empty() {
                                saw_text_paste = true;
                                // Finder Cmd+C puts a bare filename in plain text alongside the real file URL.
                                if let Some(file_path) = resolve_finder_file_paste(t) {
                                    let quoted = quote_shell_path_if_needed(&file_path);
                                    append_pasted_bytes(
                                        &mut outbound,
                                        &format!("{quoted} "),
                                        bracketed,
                                    );
                                } else {
                                    append_pasted_bytes(&mut outbound, t, bracketed);
                                }
                            }
                        }
                        egui::Event::Key {
                            key,
                            pressed: true,
                            modifiers,
                            ..
                        } => {
                            if modifiers.command && *key == Key::C {
                                continue;
                            }
                            if (modifiers.command || modifiers.ctrl) && *key == Key::V {
                                paste_shortcut = true;
                                continue;
                            }
                            if let Some(seq) = encode_key(*key, *modifiers) {
                                outbound.extend_from_slice(seq);
                            }
                        }
                        _ => {}
                    }
                }
            });
            if let Some(ref text) = ime_preedit {
                ui.data_mut(|d| d.insert_temp(preedit_id, text.clone()));
            } else {
                ui.data_mut(|d| d.remove::<String>(preedit_id));
            }
            if paste_shortcut && !saw_text_paste {
                if let Some(img_path) = save_clipboard_image_to_temp() {
                    let quoted = quote_shell_path_if_needed(&img_path);
                    append_pasted_bytes(&mut outbound, &format!("{quoted} "), bracketed);
                } else if let Some(clip_text) = read_clipboard_text_fallback() {
                    append_pasted_bytes(&mut outbound, &clip_text, bracketed);
                }
            }
            for text in crate::ui::macos_ime::take_pending_text() {
                ime_preedit = None;
                ui.data_mut(|d| d.remove::<String>(preedit_id));
                outbound.extend_from_slice(text.as_bytes());
            }
            if !outbound.is_empty() {
                if session.parser.screen().scrollback() > 0 {
                    session.parser.screen_mut().set_scrollback(0);
                }
                let _ = session.write_bytes(&outbound);
            }
        }

        let painter = ui.painter_at(rect);
        painter.rect_filled(
            rect,
            CornerRadius {
                nw: 0,
                ne: 0,
                sw: RADIUS_HEADER_INSET,
                se: RADIUS_HEADER_INSET,
            },
            term_bg,
        );

        if session.in_sync_update() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(50));
        }

        let screen = session.parser.screen();
        let (s_rows, s_cols) = screen.size();
        let cursor = screen.cursor_position();

        // Detect file path or http(s) URL under pointer (supports hard/soft wrapped lines, box borders, Thai combining marks, :line:col, #L, and bare project filenames).
        let pointer_pos = resp.hover_pos().or_else(|| resp.interact_pointer_pos());
        let hovered_link = pointer_pos.and_then(|pos| {
            if !rect.contains(pos) {
                return None;
            }
            let r = ((pos.y - rect.top()) / line_h).floor() as i32;
            let c = ((pos.x - rect.left()) / char_w).floor() as i32;
            if r < 0 || c < 0 || r >= s_rows.get() as i32 || c >= s_cols.get() as i32 {
                return None;
            }
            let row_u = r as u16;
            let col_u = c as u16;
            if let Some((spans, url)) =
                detect_terminal_url_at(screen, row_u, col_u, s_rows.get(), s_cols.get())
            {
                return Some((spans, TerminalLinkTarget::Url(url)));
            }
            let candidates =
                collect_terminal_click_candidates(screen, row_u, col_u, s_rows.get(), s_cols.get());
            if candidates.is_empty() {
                return None;
            }
            let cache_key = format!(
                "{row_u}:{col_u}:{}",
                candidates.first().map(|x| x.token.as_str()).unwrap_or("")
            );
            let cache_id = ui.make_persistent_id(("term_path_cache", session_id));
            let resolved = ui.data(|d| {
                d.get_temp::<(String, Option<(Vec<(u16, usize, usize)>, PathBuf)>)>(cache_id)
                    .filter(|(k, _)| k == &cache_key)
                    .map(|(_, v)| v)
            });
            let path_hit = match resolved {
                Some(cached) => cached,
                None => {
                    let found = candidates.into_iter().find_map(|cand| {
                        resolve_terminal_token(&cand.token, &session.project_path)
                            .map(|path| (cand.spans, path))
                    });
                    ui.data_mut(|d| d.insert_temp(cache_id, (cache_key, found.clone())));
                    found
                }
            };
            path_hit.map(|(spans, path)| (spans, TerminalLinkTarget::File(path)))
        });

        if let Some((_, ref target)) = hovered_link {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            if resp.clicked() {
                match target {
                    TerminalLinkTarget::File(path) => {
                        self.open_preview_path = Some(path.clone());
                    }
                    TerminalLinkTarget::Url(url) => {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(url.clone()));
                    }
                }
            }
        }

        let norm_sel = selection.map(|(a, b)| if a <= b { (a, b) } else { (b, a) });
        let cur_sb = screen.scrollback() as i32;
        let sel_bg = Color32::from_rgba_unmultiplied(46, 216, 243, 85);

        let mut run_buf = String::with_capacity(s_cols.get() as usize);
        let mut run_fg = INK_PRIMARY;
        let mut run_start_col: Option<u16>;

        for row in 0..s_rows.get() {
            let log_row = row as i32 - cur_sb;
            let y = rect.top() + row as f32 * line_h;
            // Pass 1: backgrounds & selection highlights so batched glyph runs never clip beneath neighbors.
            let mut col = 0u16;
            while col < s_cols.get() {
                let Some(cell) = screen.cell(row, col) else {
                    col += 1;
                    continue;
                };
                if cell.is_wide_continuation() {
                    col += 1;
                    continue;
                }
                let x = rect.left() + col as f32 * char_w;
                let cell_w = if cell.is_wide() { char_w * 2.0 } else { char_w };
                let cell_rect = Rect::from_min_size(pos2(x, y), Vec2::new(cell_w, line_h));
                let bg = vt_color(cell.bgcolor(), term_bg);
                if bg != term_bg {
                    painter.rect_filled(cell_rect, 0.0, bg);
                }
                if let Some((start, end)) = norm_sel {
                    if (log_row, col) >= start && (log_row, col) <= end {
                        painter.rect_filled(cell_rect, 0.0, sel_bg);
                    }
                }
                col += 1;
            }

            // Pass 2: batch contiguous same-color printable ASCII cells into one text shape call per run.
            run_buf.clear();
            run_start_col = None;
            let flush_run = |buf: &mut String, start_col: &mut Option<u16>, fg: Color32| {
                if let Some(sc) = start_col.take() {
                    let trimmed = buf.trim_end();
                    if !trimmed.is_empty() {
                        painter.text(
                            pos2(rect.left() + sc as f32 * char_w, y),
                            egui::Align2::LEFT_TOP,
                            trimmed,
                            font.clone(),
                            fg,
                        );
                    }
                    buf.clear();
                }
            };

            let mut col = 0u16;
            while col < s_cols.get() {
                let Some(cell) = screen.cell(row, col) else {
                    flush_run(&mut run_buf, &mut run_start_col, run_fg);
                    col += 1;
                    continue;
                };
                if cell.is_wide_continuation() {
                    flush_run(&mut run_buf, &mut run_start_col, run_fg);
                    col += 1;
                    continue;
                }

                // Merge a Thai consonant cell with a following sara am (U+0E33) cell so harfrust
                // OpenType GSUB/GPOS anchors nikhahit above the consonant instead of clipping/splitting.
                if let Some(cluster) = merge_thai_sara_am_pair(screen, row, col, s_cols.get()) {
                    flush_run(&mut run_buf, &mut run_start_col, run_fg);
                    let fg = vt_color(cell.fgcolor(), INK_PRIMARY);
                    painter.text(
                        pos2(rect.left() + col as f32 * char_w, y),
                        egui::Align2::LEFT_TOP,
                        cluster,
                        font.clone(),
                        fg,
                    );
                    col += 2;
                    continue;
                }

                if cell.has_contents() {
                    let contents = cell.contents();
                    let fg = vt_color(cell.fgcolor(), INK_PRIMARY);
                    if contents == " " {
                        if run_start_col.is_some() {
                            run_buf.push(' ');
                        }
                    } else if !cell.is_wide()
                        && contents.len() == 1
                        && contents.as_bytes()[0].is_ascii_graphic()
                    {
                        if run_start_col.is_some() && run_fg != fg {
                            flush_run(&mut run_buf, &mut run_start_col, run_fg);
                        }
                        if run_start_col.is_none() {
                            run_start_col = Some(col);
                            run_fg = fg;
                        }
                        run_buf.push_str(contents);
                    } else {
                        flush_run(&mut run_buf, &mut run_start_col, run_fg);
                        painter.text(
                            pos2(rect.left() + col as f32 * char_w, y),
                            egui::Align2::LEFT_TOP,
                            contents,
                            font.clone(),
                            fg,
                        );
                    }
                } else if run_start_col.is_some() {
                    run_buf.push(' ');
                }
                col += 1;
            }
            flush_run(&mut run_buf, &mut run_start_col, run_fg);
        }

        if is_file_drop_hover {
            painter.rect(
                rect.shrink(2.0),
                CornerRadius::same(8),
                Color32::from_rgba_unmultiplied(46, 216, 243, 22),
                Stroke::new(2.0, ACCENT_CYAN),
                egui::StrokeKind::Inside,
            );
            let pill_rect = Rect::from_center_size(rect.center(), Vec2::new(164.0, 30.0));
            painter.rect(
                pill_rect,
                CornerRadius::same(8),
                Color32::from_rgba_unmultiplied(16, 22, 32, 230),
                Stroke::new(1.0, ACCENT_CYAN),
                egui::StrokeKind::Inside,
            );
            painter.text(
                pill_rect.center(),
                egui::Align2::CENTER_CENTER,
                "Drop file path here",
                egui::FontId::proportional(12.0),
                INK_PRIMARY,
            );
        }

        if let Some((ref spans, ref target)) = hovered_link {
            if let TerminalLinkTarget::Url(url) = target {
                let _ = resp.on_hover_text(url);
            }
            for &(seg_row, seg_c0, seg_c1) in spans {
                let uy = rect.top() + (seg_row as f32 + 1.0) * line_h - 1.0;
                painter.line_segment(
                    [
                        pos2(rect.left() + seg_c0 as f32 * char_w, uy),
                        pos2(rect.left() + seg_c1 as f32 * char_w, uy),
                    ],
                    Stroke::new(1.0, ACCENT_CYAN),
                );
            }
        }

        if session.alive && !screen.hide_cursor() && cursor.0 < s_rows.get() && s_cols.get() > 0 {
            let cur_col = cursor.1.min(s_cols.get().saturating_sub(1));
            let cx = rect.left() + cur_col as f32 * char_w;
            let cy = rect.top() + cursor.0 as f32 * line_h;
            painter.rect_filled(
                Rect::from_min_size(pos2(cx, cy), Vec2::new(char_w, line_h)),
                0.0,
                Color32::from_rgba_unmultiplied(34, 211, 238, if is_focused { 130 } else { 50 }),
            );
            if is_focused {
                if let Some(ref text) = ime_preedit {
                    if !text.is_empty() {
                        let galley = painter.layout_no_wrap(text.clone(), font.clone(), INK_PRIMARY);
                        let g_rect = Rect::from_min_size(pos2(cx, cy), galley.size());
                        painter.rect_filled(g_rect, 0.0, term_bg);
                        painter.galley(pos2(cx, cy), galley, INK_PRIMARY);
                        painter.line_segment(
                            [
                                pos2(g_rect.left(), g_rect.bottom() - 1.0),
                                pos2(g_rect.right(), g_rect.bottom() - 1.0),
                            ],
                            Stroke::new(1.0, ACCENT_CYAN),
                        );
                    }
                }
            }
        }
    }
}

fn handle_terminal_ime_event(
    ev: &egui::ImeEvent,
    preedit: &mut Option<String>,
    outbound: &mut Vec<u8>,
) {
    match ev {
        egui::ImeEvent::Preedit { text, .. } => {
            let cleaned = text.replace('\u{FFFC}', "");
            *preedit = if cleaned.is_empty() {
                None
            } else {
                Some(cleaned)
            };
        }
        egui::ImeEvent::Commit(text) => {
            *preedit = None;
            let cleaned = crate::ui::macos_ime::sanitize_dictated_text(text);
            if !cleaned.is_empty() {
                outbound.extend_from_slice(cleaned.as_bytes());
            }
        }
        _ => {}
    }
}

pub(crate) fn append_pasted_bytes(outbound: &mut Vec<u8>, text: &str, bracketed: bool) {
    let normalized = text.replace("\r\n", "\n");
    if bracketed {
        // Strip any embedded end-marker so pasted text cannot break out of paste mode and auto-run.
        let safe = normalized.replace("\x1b[201~", "");
        outbound.extend_from_slice(b"\x1b[200~");
        outbound.extend_from_slice(safe.as_bytes());
        outbound.extend_from_slice(b"\x1b[201~");
    } else {
        outbound.extend_from_slice(normalized.as_bytes());
    }
}

// Clipboard reads happen in-process via arboard during the user's paste: macOS pasteboard
// privacy blocks/empties reads from helper processes (osascript/pbpaste) for data copied in
// other apps (e.g. screenshots), which is why subprocess-based image paste silently failed.
fn resolve_finder_file_paste(pasted_text: &str) -> Option<PathBuf> {
    let trimmed = pasted_text.trim();
    if trimmed.is_empty()
        || trimmed.contains('\n')
        || trimmed.contains('\r')
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || !trimmed.contains('.')
    {
        return None;
    }
    // Finder Cmd+C puts a bare filename in plain text alongside the real file URL.
    let files = arboard::Clipboard::new().ok()?.get().file_list().ok()?;
    files
        .into_iter()
        .find(|p| p.is_file() && p.file_name().and_then(|n| n.to_str()) == Some(trimmed))
}

fn quote_shell_path_if_needed(path: &std::path::Path) -> String {
    let s = path.to_string_lossy();
    let safe = |c: char| {
        c.is_ascii_alphanumeric()
            || "/._-+:@%,~\\".contains(c)
            || (!c.is_ascii() && !c.is_whitespace())
    };
    if s.chars().all(safe) {
        s.into_owned()
    } else if cfg!(windows) {
        format!("\"{s}\"")
    } else {
        // POSIX single quotes keep $ ` " & ( ) ; literal; embedded ' becomes '\''.
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

fn save_clipboard_image_to_temp() -> Option<PathBuf> {
    if let Ok(mut cb) = arboard::Clipboard::new() {
        if let Ok(files) = cb.get().file_list() {
            if let Some(p) = files.into_iter().find(|p| p.is_file()) {
                return Some(p);
            }
        }
    }
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let out = std::env::temp_dir().join(format!("repodeck-paste-{ts}.png"));
    crate::explorer::write_clipboard_image_png(&out).then_some(out)
}

fn read_clipboard_text_fallback() -> Option<String> {
    arboard::Clipboard::new()
        .ok()?
        .get_text()
        .ok()
        .filter(|t| !t.is_empty())
}

fn extract_selected_terminal_text(
    screen: &mut vt100::Screen,
    a: (i32, u16),
    b: (i32, u16),
) -> String {
    let orig_sb = screen.scrollback();
    let (start, end) = if a <= b { (a, b) } else { (b, a) };
    let (s_rows_nz, s_cols_nz) = screen.size();
    let s_rows = s_rows_nz.get() as i32;
    let max_col = s_cols_nz.get().saturating_sub(1);
    let mut cur_sb = orig_sb;
    let mut lines = Vec::new();
    for log_row in start.0..=end.0 {
        let mut vr = log_row + cur_sb as i32;
        if vr < 0 || vr >= s_rows {
            let want_sb = if log_row < 0 { (-log_row) as usize } else { 0 };
            screen.set_scrollback(want_sb);
            cur_sb = screen.scrollback();
            vr = log_row + cur_sb as i32;
            if vr < 0 || vr >= s_rows {
                continue;
            }
        }
        let c0 = if log_row == start.0 { start.1 } else { 0 };
        let c1 = if log_row == end.0 {
            end.1.min(max_col)
        } else {
            max_col
        };
        let mut line = String::new();
        for col in c0..=c1 {
            let Some(cell) = screen.cell(vr as u16, col) else {
                line.push(' ');
                continue;
            };
            if cell.is_wide_continuation() {
                continue;
            }
            if cell.has_contents() {
                line.push_str(cell.contents());
            } else {
                line.push(' ');
            }
        }
        lines.push(line.trim_end().to_string());
    }
    screen.set_scrollback(orig_sb);
    lines.join("\n")
}

fn build_wrapped_gutter_lines(
    ends_nl: &[bool],
    skip_trailing_empty: bool,
    width: usize,
) -> String {
    let count = if skip_trailing_empty && !ends_nl.is_empty() {
        ends_nl.len() - 1
    } else {
        ends_nl.len()
    };
    if count == 0 {
        return format!("{:>width$}", 1);
    }
    let mut line_no = 1usize;
    let mut at_line_start = true;
    let mut out = Vec::with_capacity(count);
    for &ended in &ends_nl[..count] {
        if at_line_start {
            out.push(format!("{line_no:>width$}"));
            line_no += 1;
        } else {
            out.push(String::new());
        }
        at_line_start = ended;
    }
    out.join("\n")
}

pub fn build_preview_tabs(
    pinned: &[PathBuf],
    current: Option<&PathBuf>,
) -> Vec<(PathBuf, bool)> {
    let mut tabs: Vec<(PathBuf, bool)> = pinned.iter().map(|p| (p.clone(), true)).collect();
    if let Some(cur) = current {
        if !pinned.iter().any(|p| p == cur) {
            tabs.push((cur.clone(), false));
        }
    }
    tabs
}

pub fn expand_thai_sara_am(text: &str) -> String {
    if !text.contains('\u{0E33}') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len() + 16);
    for ch in text.chars() {
        if ch == '\u{0E33}' {
            // Decompose U+0E33 so harfrust emits 1 glyph per char for Ayuthaya.ttf inside TextEdit.
            out.push('\u{0E4D}');
            out.push('\u{0E32}');
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn collapse_thai_sara_am(text: &str) -> String {
    if !text.contains('\u{0E4D}') {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\u{0E4D}' {
            if i + 1 < chars.len() && chars[i + 1] == '\u{0E32}' {
                out.push('\u{0E33}');
                i += 2;
                continue;
            }
            if i + 2 < chars.len()
                && ('\u{0E48}'..='\u{0E4B}').contains(&chars[i + 1])
                && chars[i + 2] == '\u{0E32}'
            {
                out.push(chars[i + 1]);
                out.push('\u{0E33}');
                i += 3;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn is_thai_char(ch: char) -> bool {
    ('\u{0E00}'..='\u{0E7F}').contains(&ch)
}

fn merge_thai_sara_am_pair(
    screen: &vt100::Screen,
    row: u16,
    col: u16,
    total_cols: u16,
) -> Option<String> {
    if col + 1 >= total_cols {
        return None;
    }
    let cur = screen.cell(row, col)?;
    let next = screen.cell(row, col + 1)?;
    if !cur.has_contents() || !next.has_contents() {
        return None;
    }
    let next_str = next.contents();
    if !next_str.contains('\u{0E33}') {
        return None;
    }
    let cur_str = cur.contents();
    if !cur_str.chars().any(is_thai_char) {
        return None;
    }
    // Canonicalize tone marks (U+0E48..=U+0E4B) BEFORE sara am (U+0E33) so OpenType GSUB/GPOS
    // anchors nikhahit + tone mark over the consonant instead of floating over sara aa.
    let mut base = String::with_capacity(cur_str.len() + next_str.len());
    let mut tones = String::new();
    let mut rest = String::new();
    base.push_str(cur_str);
    for ch in next_str.chars() {
        if ('\u{0E48}'..='\u{0E4B}').contains(&ch) {
            tones.push(ch);
        } else {
            rest.push(ch);
        }
    }
    base.push_str(&tones);
    base.push_str(&rest);
    Some(base)
}

fn is_path_delimiter(ch: char) -> bool {
    ch.is_whitespace()
        || ('\u{2500}'..='\u{257F}').contains(&ch)
        || matches!(
            ch,
            '"' | '\''
                | '`'
                | '('
                | ')'
                | '['
                | ']'
                | '{'
                | '}'
                | '<'
                | '>'
                | ','
                | ';'
                | '='
                | '|'
        )
}

#[derive(Clone)]
enum TerminalLinkTarget {
    File(PathBuf),
    Url(String),
}

fn dur_estimate(player: &MediaPlayer) -> f64 {
    player.duration_secs.unwrap_or(0.0)
}

fn draw_glass_seek_bar(ui: &mut Ui, cur: f64, dur: f64) -> Option<f64> {
    let w = ui.available_width().max(60.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 18.0), Sense::click_and_drag());
    let active = resp.hovered() || resp.dragged();
    let track_h = if active { 6.0 } else { 4.0 };
    let track_r = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), track_h));
    let ptr_frac = |pos: egui::Pos2| {
        ((pos.x - track_r.left()) / track_r.width().max(1.0)).clamp(0.0, 1.0) as f64
    };
    let scrub_id = ui.make_persistent_id("media_seek_scrub");
    let mut display_cur = cur;
    let mut commit = None;
    if resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let t = ptr_frac(pos) * dur;
            display_cur = t;
            ui.data_mut(|d| d.insert_temp(scrub_id, t));
        }
    } else if resp.drag_stopped() {
        if let Some(t) = ui.data_mut(|d| d.remove_temp::<f64>(scrub_id)) {
            display_cur = t;
            commit = Some(t);
        }
    } else if resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let t = ptr_frac(pos) * dur;
            display_cur = t;
            commit = Some(t);
        }
    }

    let frac = (display_cur / dur.max(0.001)).clamp(0.0, 1.0) as f32;
    let p = ui.painter();

    p.rect_filled(
        track_r,
        CornerRadius::same(99),
        Color32::from_rgba_unmultiplied(255, 255, 255, 28),
    );
    let fill_w = (track_r.width() * frac).max(if frac > 0.0 { track_h } else { 0.0 });
    if fill_w > 0.0 {
        let fill_r = Rect::from_min_size(track_r.left_top(), Vec2::new(fill_w, track_h));
        p.rect_filled(fill_r, CornerRadius::same(99), ACCENT_CYAN);
    }
    let thumb_x = (track_r.left() + track_r.width() * frac).clamp(track_r.left(), track_r.right());
    let thumb_c = pos2(thumb_x, rect.center().y);
    if active {
        p.circle_filled(
            thumb_c,
            9.0,
            Color32::from_rgba_unmultiplied(46, 216, 243, 55),
        );
    }
    p.circle_filled(thumb_c, if active { 6.0 } else { 4.5 }, INK_PRIMARY);

    if let Some(pos) = resp.hover_pos() {
        let _ = resp.on_hover_text(format_time(ptr_frac(pos) * dur));
    }
    commit
}

fn draw_volume_bar(ui: &mut Ui, volume: f32) -> Option<f32> {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(72.0, 18.0), Sense::click_and_drag());
    let active = resp.hovered() || resp.dragged();
    let track_h = if active { 5.0 } else { 4.0 };
    let track_r = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), track_h));
    let frac = volume.clamp(0.0, 1.0);
    let p = ui.painter();
    p.rect_filled(
        track_r,
        CornerRadius::same(99),
        Color32::from_rgba_unmultiplied(255, 255, 255, 28),
    );
    let fill_w = track_r.width() * frac;
    if fill_w > 0.0 {
        p.rect_filled(
            Rect::from_min_size(track_r.left_top(), Vec2::new(fill_w, track_h)),
            CornerRadius::same(99),
            ACCENT_CYAN,
        );
    }
    let tx = (track_r.left() + fill_w).clamp(track_r.left(), track_r.right());
    p.circle_filled(
        pos2(tx, rect.center().y),
        if active { 5.5 } else { 4.0 },
        INK_PRIMARY,
    );
    if resp.clicked() || resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            return Some(((pos.x - track_r.left()) / track_r.width().max(1.0)).clamp(0.0, 1.0));
        }
    }
    None
}

fn is_url_boundary(ch: char) -> bool {
    ch.is_whitespace()
        || ('\u{2500}'..='\u{257F}').contains(&ch)
        || matches!(ch, '"' | '\'' | '`' | '<' | '>' | '[' | ']' | '{' | '}')
}

type LinkSpan = (u16, usize, usize);

fn extract_http_url(raw: &str) -> Option<String> {
    let trimmed = raw
        .trim_start_matches(['(', '[', '{', '<', '"', '\'', '`'])
        .trim_end_matches([
            '.', ',', ';', ':', '!', '?', ')', ']', '}', '>', '"', '\'', '`',
        ]);
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() || host.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    Some(trimmed.to_string())
}

fn detect_terminal_url_at(
    screen: &vt100::Screen,
    row: u16,
    col: u16,
    total_rows: u16,
    total_cols: u16,
) -> Option<(Vec<LinkSpan>, String)> {
    let cols_usize = total_cols as usize;
    let (start_row, cells) = collect_logical_cells(screen, row, total_rows, total_cols);
    let idx = (row - start_row) as usize * cols_usize + col as usize;
    let is_delim = |s: &str| s.chars().next().is_none_or(is_url_boundary);
    if idx >= cells.len() || is_delim(&cells[idx]) {
        return None;
    }
    let mut start = idx;
    while start > 0 && !is_delim(&cells[start - 1]) {
        start -= 1;
    }
    let mut end = idx + 1;
    while end < cells.len() && !is_delim(&cells[end]) {
        end += 1;
    }
    let raw: String = cells[start..end].iter().map(String::as_str).collect();
    let url = extract_http_url(&raw)?;
    let leading_trim = raw.find(&url).unwrap_or(0);
    let lead_cells = raw[..leading_trim].chars().count();
    let url_cells = url.chars().count();
    let s_cell = (start + lead_cells).min(end);
    let e_cell = (s_cell + url_cells).min(end);
    Some((
        spans_from_logical(start_row, s_cell, e_cell, cols_usize),
        url,
    ))
}

struct TerminalTokenCandidate {
    token: String,
    spans: Vec<(u16, usize, usize)>,
}

fn cell_text(screen: &vt100::Screen, row: u16, col: u16) -> &str {
    screen
        .cell(row, col)
        .filter(|cell| cell.has_contents())
        .map(|cell| cell.contents())
        .unwrap_or(" ")
}

fn cell_is_delimiter(text: &str) -> bool {
    text.chars().next().is_none_or(is_path_delimiter)
}

fn row_cells_slice(screen: &vt100::Screen, row: u16, total_cols: u16) -> Vec<String> {
    (0..total_cols)
        .map(|c| cell_text(screen, row, c).to_string())
        .collect()
}

fn collect_logical_cells(
    screen: &vt100::Screen,
    row: u16,
    total_rows: u16,
    total_cols: u16,
) -> (u16, Vec<String>) {
    let mut start_row = row;
    let mut up = 0;
    while start_row > 0 && up < 4 && screen.row_wrapped(start_row - 1) {
        start_row -= 1;
        up += 1;
    }
    let mut end_row = row;
    let mut down = 0;
    while end_row + 1 < total_rows && down < 4 && screen.row_wrapped(end_row) {
        end_row += 1;
        down += 1;
    }
    let mut cells = Vec::with_capacity((end_row - start_row + 1) as usize * total_cols as usize);
    for r in start_row..=end_row {
        for c in 0..total_cols {
            cells.push(cell_text(screen, r, c).to_string());
        }
    }
    (start_row, cells)
}

fn spans_from_logical(
    start_row: u16,
    sc: usize,
    ec: usize,
    cols_usize: usize,
) -> Vec<(u16, usize, usize)> {
    let mut out = Vec::new();
    let mut idx = sc;
    while idx < ec {
        let seg_row = start_row + (idx / cols_usize) as u16;
        let seg_c0 = idx % cols_usize;
        let row_end = ((idx / cols_usize) + 1) * cols_usize;
        let seg_c1 = ec.min(row_end) - (idx / cols_usize) * cols_usize;
        out.push((seg_row, seg_c0, seg_c1));
        idx = row_end;
    }
    out
}

fn token_bounds_in_cells(cells: &[String], col: usize) -> Option<(usize, usize, String)> {
    if col >= cells.len() || cell_is_delimiter(&cells[col]) {
        return None;
    }
    let mut start = col;
    while start > 0 && !cell_is_delimiter(&cells[start - 1]) {
        start -= 1;
    }
    let mut end = col + 1;
    while end < cells.len() && !cell_is_delimiter(&cells[end]) {
        end += 1;
    }
    let raw: String = cells[start..end].iter().map(String::as_str).collect();
    (!raw.is_empty()).then_some((start, end, raw))
}

fn quoted_bounds_in_cells(cells: &[String], col: usize) -> Option<(usize, usize, String)> {
    if col >= cells.len() {
        return None;
    }
    let is_q = |s: &str| matches!(s, "\"" | "'" | "`");
    let mut start = col;
    while start > 0 && !is_q(&cells[start - 1]) {
        start -= 1;
    }
    if start == 0 {
        return None;
    }
    let quote = cells[start - 1].as_str();
    let mut end = col + 1;
    while end < cells.len() && cells[end] != quote {
        end += 1;
    }
    if end >= cells.len() || end <= start {
        return None;
    }
    let raw: String = cells[start..end].iter().map(String::as_str).collect();
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then_some((start, end, trimmed.to_string()))
}

fn trailing_token_of_row(cells: &[String]) -> Option<(usize, usize, String)> {
    let mut end = cells.len();
    while end > 0 && cell_is_delimiter(&cells[end - 1]) {
        end -= 1;
    }
    if end == 0 {
        return None;
    }
    let mut start = end - 1;
    while start > 0 && !cell_is_delimiter(&cells[start - 1]) {
        start -= 1;
    }
    let raw: String = cells[start..end].iter().map(String::as_str).collect();
    (!raw.is_empty()).then_some((start, end, raw))
}

fn leading_token_of_row(cells: &[String]) -> Option<(usize, usize, String)> {
    let mut start = 0;
    while start < cells.len() && cell_is_delimiter(&cells[start]) {
        start += 1;
    }
    if start >= cells.len() {
        return None;
    }
    let mut end = start + 1;
    while end < cells.len() && !cell_is_delimiter(&cells[end]) {
        end += 1;
    }
    let raw: String = cells[start..end].iter().map(String::as_str).collect();
    (!raw.is_empty()).then_some((start, end, raw))
}

fn collect_terminal_click_candidates(
    screen: &vt100::Screen,
    row: u16,
    col: u16,
    total_rows: u16,
    total_cols: u16,
) -> Vec<TerminalTokenCandidate> {
    let cols_usize = total_cols as usize;
    let (start_row, logical_cells) = collect_logical_cells(screen, row, total_rows, total_cols);
    let logical_col = (row - start_row) as usize * cols_usize + col as usize;
    let mut out = Vec::new();

    if let Some((sc, ec, raw)) = token_bounds_in_cells(&logical_cells, logical_col) {
        out.push(TerminalTokenCandidate {
            token: raw,
            spans: spans_from_logical(start_row, sc, ec, cols_usize),
        });
    }
    if let Some((sc, ec, quoted)) = quoted_bounds_in_cells(&logical_cells, logical_col) {
        out.push(TerminalTokenCandidate {
            token: quoted,
            spans: spans_from_logical(start_row, sc, ec, cols_usize),
        });
    }

    // Handle TUI soft-wrapped paths where CLIs (e.g. agy/claude) emit \r\n + indent spaces
    // instead of terminal auto-wrap (row_wrapped == false).
    let cur_row = row_cells_slice(screen, row, total_cols);
    if let Some((sc, ec, cur_tok)) = token_bounds_in_cells(&cur_row, col as usize) {
        let is_first_tok = cur_row[..sc].iter().all(|s| cell_is_delimiter(s));
        let is_last_tok = cur_row[ec..].iter().all(|s| cell_is_delimiter(s));

        if is_first_tok && row > 0 {
            let prev_row = row_cells_slice(screen, row - 1, total_cols);
            if let Some((psc, pec, prev_tok)) = trailing_token_of_row(&prev_row) {
                out.push(TerminalTokenCandidate {
                    token: format!("{prev_tok}{cur_tok}"),
                    spans: vec![(row - 1, psc, pec), (row, sc, ec)],
                });
            }
        }
        if is_last_tok && row + 1 < total_rows {
            let next_row = row_cells_slice(screen, row + 1, total_cols);
            if let Some((nsc, nec, next_tok)) = leading_token_of_row(&next_row) {
                out.push(TerminalTokenCandidate {
                    token: format!("{cur_tok}{next_tok}"),
                    spans: vec![(row, sc, ec), (row + 1, nsc, nec)],
                });
            }
        }
    }
    out
}

fn strip_line_col_suffix(token: &str) -> &str {
    // Strip #L10-L20 anchors and trailing :line or :line:col while preserving Windows drives (C:\...).
    let mut s = token;
    if let Some((head, anchor)) = s.rsplit_once('#') {
        if !head.is_empty() && anchor.starts_with('L') {
            s = head;
        }
    }
    for _ in 0..2 {
        if let Some((head, tail)) = s.rsplit_once(':') {
            let is_win_drive = head.len() == 1 && head.chars().all(|c| c.is_ascii_alphabetic());
            if !head.is_empty()
                && !tail.is_empty()
                && !is_win_drive
                && tail.chars().all(|c| c.is_ascii_digit())
            {
                s = head;
                continue;
            }
        }
        break;
    }
    s
}

fn extract_terminal_token(row_chars: &[char], col: usize) -> Option<(usize, usize, String)> {
    if col >= row_chars.len() || is_path_delimiter(row_chars[col]) {
        return None;
    }
    let mut start = col;
    while start > 0 && !is_path_delimiter(row_chars[start - 1]) {
        start -= 1;
    }
    let mut end = col + 1;
    while end < row_chars.len() && !is_path_delimiter(row_chars[end]) {
        end += 1;
    }
    let raw: String = row_chars[start..end].iter().collect();
    if raw.is_empty() {
        return None;
    }
    Some((start, end, raw))
}

fn looks_like_file_token(clean: &str) -> bool {
    if clean.contains("://") || clean.len() < 2 {
        return false;
    }
    if clean.contains('/') || clean.contains('\\') {
        return true;
    }
    if let Some((_, ext)) = clean.rsplit_once('.') {
        !ext.is_empty() && ext.len() <= 10 && ext.chars().all(|c| c.is_ascii_alphanumeric())
    } else {
        false
    }
}

fn find_file_in_project(project_root: &std::path::Path, suffix: &str) -> Option<PathBuf> {
    const SKIP: &[&str] = &[
        ".git",
        ".venv",
        "venv",
        "env",
        ".tox",
        ".mypy_cache",
        ".pytest_cache",
        ".cache",
        ".cargo",
        "target",
        "node_modules",
        ".godot",
        "dist",
        "build",
        "out",
        ".next",
        "vendor",
        "Pods",
        "__pycache__",
    ];
    let suffix_path = std::path::Path::new(suffix);
    let mut queue = std::collections::VecDeque::new();
    queue.push_back((project_root.to_path_buf(), 0usize));
    let mut visited = 0usize;
    while let Some((dir, depth)) = queue.pop_front() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            visited += 1;
            if visited > 6000 {
                return None;
            }
            let path = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_file() {
                if path.ends_with(suffix_path) {
                    return Some(path);
                }
            } else if ft.is_dir() && depth < 6 {
                let name = entry.file_name();
                let name_s = name.to_string_lossy();
                if !SKIP.contains(&name_s.as_ref()) {
                    queue.push_back((path, depth + 1));
                }
            }
        }
    }
    None
}

fn resolve_terminal_token(raw: &str, project_root: &std::path::Path) -> Option<PathBuf> {
    let trimmed = raw
        .trim_matches(|c| matches!(c, ':' | '*' | '?' | '!'))
        .trim_end_matches('.');
    let without_scheme = trimmed.strip_prefix("file://").unwrap_or(trimmed);
    let clean = strip_line_col_suffix(without_scheme);
    if clean.is_empty() {
        return None;
    }

    let expanded = if let Some(rest) = clean.strip_prefix("~/") {
        std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(|h| PathBuf::from(h).join(rest))
    } else {
        None
    };

    let raw_path = PathBuf::from(clean);
    let candidates: Vec<PathBuf> = [
        expanded,
        raw_path.is_absolute().then_some(raw_path),
        Some(project_root.join(clean)),
        clean.strip_prefix("./").map(|r| project_root.join(r)),
        clean.strip_prefix("a/").map(|r| project_root.join(r)),
        clean.strip_prefix("b/").map(|r| project_root.join(r)),
    ]
    .into_iter()
    .flatten()
    .collect();

    for path in candidates {
        if path.is_file() {
            return Some(path);
        }
    }

    if looks_like_file_token(clean) {
        return find_file_in_project(project_root, clean);
    }
    None
}

pub fn detect_terminal_file_path(
    row_chars: &[char],
    col: usize,
    project_root: &std::path::Path,
) -> Option<(usize, usize, PathBuf)> {
    let (start, end, raw) = extract_terminal_token(row_chars, col)?;
    let path = resolve_terminal_token(&raw, project_root)?;
    Some((start, end, path))
}

fn encode_key(key: Key, mods: egui::Modifiers) -> Option<&'static [u8]> {
    if mods.ctrl {
        return match key {
            Key::A => Some(b"\x01"),
            Key::C => Some(b"\x03"),
            Key::D => Some(b"\x04"),
            Key::E => Some(b"\x05"),
            Key::J => Some(b"\n"),
            Key::K => Some(b"\x0b"),
            Key::L => Some(b"\x0c"),
            Key::R => Some(b"\x12"),
            Key::U => Some(b"\x15"),
            Key::W => Some(b"\x17"),
            Key::Z => Some(b"\x1a"),
            _ => None,
        };
    }
    match key {
        Key::Enter if mods.shift || mods.alt => Some(b"\x1b\r"),
        Key::Enter => Some(b"\r"),
        Key::Backspace => Some(b"\x7f"),
        Key::Delete => Some(b"\x1b[3~"),
        Key::Tab => Some(b"\t"),
        Key::Escape => Some(b"\x1b"),
        Key::Home => Some(b"\x1b[H"),
        Key::End => Some(b"\x1b[F"),
        Key::PageUp => Some(b"\x1b[5~"),
        Key::PageDown => Some(b"\x1b[6~"),
        Key::ArrowUp => Some(b"\x1b[A"),
        Key::ArrowDown => Some(b"\x1b[B"),
        Key::ArrowRight => Some(b"\x1b[C"),
        Key::ArrowLeft => Some(b"\x1b[D"),
        _ => None,
    }
}

fn vt_color(color: vt100::Color, default: Color32) -> Color32 {
    match color {
        vt100::Color::Default => default,
        vt100::Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
        vt100::Color::Idx(idx) => ansi_idx_color(idx),
    }
}

fn ansi_idx_color(idx: u8) -> Color32 {
    const BASE: [Color32; 16] = [
        Color32::from_rgb(0x11, 0x11, 0x14),
        Color32::from_rgb(0xfb, 0x71, 0x85),
        Color32::from_rgb(0x2d, 0xd4, 0xbf),
        Color32::from_rgb(0xfb, 0xbf, 0x24),
        Color32::from_rgb(0x4f, 0x7c, 0xff),
        Color32::from_rgb(0xa7, 0x8b, 0xfa),
        Color32::from_rgb(0x22, 0xd3, 0xee),
        Color32::from_rgb(0xe2, 0xe8, 0xf0),
        Color32::from_rgb(0x64, 0x74, 0x8b),
        Color32::from_rgb(0xfd, 0xa4, 0xaf),
        Color32::from_rgb(0x5e, 0xea, 0xd4),
        Color32::from_rgb(0xfd, 0xe6, 0x8a),
        Color32::from_rgb(0x93, 0xc5, 0xfd),
        Color32::from_rgb(0xc4, 0xb5, 0xfd),
        Color32::from_rgb(0x67, 0xe8, 0xf9),
        Color32::from_rgb(0xf3, 0xf6, 0xff),
    ];
    if idx < 16 {
        return BASE[idx as usize];
    }
    if idx >= 232 {
        let v = 8 + (idx - 232) * 10;
        return Color32::from_rgb(v, v, v);
    }
    let n = idx - 16;
    let r = (n / 36) * 51;
    let g = ((n % 36) / 6) * 51;
    let b = (n % 6) * 51;
    Color32::from_rgb(r, g, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_key_handles_ctrl_and_navigation_keys() {
        let ctrl = egui::Modifiers {
            ctrl: true,
            ..Default::default()
        };
        let none = egui::Modifiers::default();

        assert_eq!(encode_key(Key::A, ctrl), Some(b"\x01".as_slice()));
        assert_eq!(encode_key(Key::C, ctrl), Some(b"\x03".as_slice()));
        assert_eq!(encode_key(Key::D, ctrl), Some(b"\x04".as_slice()));
        assert_eq!(encode_key(Key::E, ctrl), Some(b"\x05".as_slice()));
        assert_eq!(encode_key(Key::J, ctrl), Some(b"\n".as_slice()));
        assert_eq!(encode_key(Key::B, ctrl), None);
        assert_eq!(encode_key(Key::Enter, none), Some(b"\r".as_slice()));
        assert_eq!(
            encode_key(
                Key::Enter,
                egui::Modifiers {
                    shift: true,
                    ..Default::default()
                }
            ),
            Some(b"\x1b\r".as_slice())
        );
        assert_eq!(
            encode_key(
                Key::Enter,
                egui::Modifiers {
                    alt: true,
                    ..Default::default()
                }
            ),
            Some(b"\x1b\r".as_slice())
        );
        assert_eq!(encode_key(Key::Delete, none), Some(b"\x1b[3~".as_slice()));
        assert_eq!(encode_key(Key::Home, none), Some(b"\x1b[H".as_slice()));
        assert_eq!(encode_key(Key::End, none), Some(b"\x1b[F".as_slice()));
        assert_eq!(encode_key(Key::ArrowUp, none), Some(b"\x1b[A".as_slice()));
        assert_eq!(encode_key(Key::A, none), None);
    }

    #[test]
    fn vt_color_maps_default_rgb_and_ansi_indices() {
        let fallback = Color32::from_rgb(1, 2, 3);
        assert_eq!(vt_color(vt100::Color::Default, fallback), fallback);
        assert_eq!(
            vt_color(vt100::Color::Rgb(10, 20, 30), fallback),
            Color32::from_rgb(10, 20, 30)
        );
        assert_eq!(
            vt_color(vt100::Color::Idx(6), fallback),
            Color32::from_rgb(0x22, 0xd3, 0xee)
        );
        // 6x6x6 cube: index 16 is (0,0,0), index 196 is (255,0,0)
        assert_eq!(ansi_idx_color(16), Color32::from_rgb(0, 0, 0));
        assert_eq!(ansi_idx_color(196), Color32::from_rgb(255, 0, 0));
        // grayscale ramp: 232 -> 8, 255 -> 238
        assert_eq!(ansi_idx_color(232), Color32::from_rgb(8, 8, 8));
        assert_eq!(ansi_idx_color(255), Color32::from_rgb(238, 238, 238));
    }

    #[test]
    fn detects_clickable_file_paths_in_terminal_rows() {
        let dir = tempfile::tempdir().unwrap();
        let src_dir = dir.path().join("src/ui");
        std::fs::create_dir_all(&src_dir).unwrap();
        let mod_file = src_dir.join("mod.rs");
        std::fs::write(&mod_file, "fn main() {}").unwrap();

        let line: Vec<char> = "error at src/ui/mod.rs:42:10 in build".chars().collect();
        let (_, _, resolved) =
            detect_terminal_file_path(&line, 14, dir.path()).expect("should resolve path:line:col");
        assert_eq!(resolved, mod_file);

        let diff_line: Vec<char> = "+++ b/src/ui/mod.rs".chars().collect();
        let (_, _, diff_resolved) =
            detect_terminal_file_path(&diff_line, 10, dir.path()).expect("should resolve git diff");
        assert_eq!(diff_resolved, mod_file);

        // Box borders + #L anchor + bare filename printed by AI CLIs (e.g. "Edited (mod.rs)").
        let boxed: Vec<char> = "│ src/ui/mod.rs#L10-L20 │".chars().collect();
        let (_, _, boxed_resolved) =
            detect_terminal_file_path(&boxed, 8, dir.path()).expect("should resolve boxed #L path");
        assert_eq!(boxed_resolved, mod_file);

        let bare: Vec<char> = "Edited 2 files (state.json, mod.rs)".chars().collect();
        let (_, _, bare_resolved) = detect_terminal_file_path(&bare, 30, dir.path())
            .expect("should resolve bare filename inside project");
        assert_eq!(bare_resolved, mod_file);

        // Wrapped path across 2 terminal rows in vt100 (hard-wrap).
        let mut parser = vt100::Parser::new(
            std::num::NonZeroU16::new(4).unwrap(),
            std::num::NonZeroU16::new(12).unwrap(),
            0,
        );
        parser.process(b"open src/ui/mod.rs");
        let screen = parser.screen();
        let cands = collect_terminal_click_candidates(screen, 1, 1, 4, 12);
        let wrapped_resolved = cands
            .iter()
            .find_map(|c| resolve_terminal_token(&c.token, dir.path()))
            .expect("should resolve hard-wrapped terminal path");
        assert_eq!(wrapped_resolved, mod_file);

        // Soft-wrapped path emitted by TUI (\r\n + indent spaces, row_wrapped == false).
        let mut soft_parser = vt100::Parser::new(
            std::num::NonZeroU16::new(4).unwrap(),
            std::num::NonZeroU16::new(20).unwrap(),
            0,
        );
        soft_parser.process(b"see src/ui/\r\n  mod.rs done");
        let soft_screen = soft_parser.screen();
        let soft_cands = collect_terminal_click_candidates(soft_screen, 1, 3, 4, 20);
        let soft_resolved = soft_cands
            .iter()
            .find_map(|c| resolve_terminal_token(&c.token, dir.path()))
            .expect("should resolve TUI soft-wrapped path");
        assert_eq!(soft_resolved, mod_file);

        // Soft-wrapped mid-word path (like ".../src/ui/wor\r\nkbench.rs") clicked on either row.
        let wb_file = src_dir.join("workbench.rs");
        std::fs::write(&wb_file, "pub struct W;").unwrap();
        let mut mid_parser = vt100::Parser::new(
            std::num::NonZeroU16::new(4).unwrap(),
            std::num::NonZeroU16::new(20).unwrap(),
            0,
        );
        mid_parser.process(b"src/ui/wor\r\nkbench.rs done");
        let mid_screen = mid_parser.screen();
        for (r, c) in [(0u16, 4u16), (1u16, 2u16)] {
            let cands = collect_terminal_click_candidates(mid_screen, r, c, 4, 20);
            let got = cands
                .iter()
                .find_map(|cand| resolve_terminal_token(&cand.token, dir.path()))
                .expect("should resolve mid-word wrapped path on either row");
            assert_eq!(got, wb_file);
        }

        // Large .venv directory must be skipped so real project files still resolve.
        let venv = dir.path().join(".venv/lib");
        std::fs::create_dir_all(&venv).unwrap();
        for i in 0..1600 {
            std::fs::write(venv.join(format!("pkg_{i}.py")), b"").unwrap();
        }
        let doc_file = dir.path().join("doc/plan.md");
        std::fs::create_dir_all(doc_file.parent().unwrap()).unwrap();
        std::fs::write(&doc_file, "# Plan").unwrap();
        let bare_after_venv: Vec<char> = "opened plan.md".chars().collect();
        let (_, _, venv_resolved) = detect_terminal_file_path(&bare_after_venv, 8, dir.path())
            .expect("should skip .venv and find doc/plan.md");
        assert_eq!(venv_resolved, doc_file);

        let missing: Vec<char> = "hello nonexistent/file.rs world".chars().collect();
        assert!(detect_terminal_file_path(&missing, 10, dir.path()).is_none());
    }

    #[test]
    fn merges_thai_sara_am_with_preceding_consonant_cell() {
        let mut parser = vt100::Parser::new(
            std::num::NonZeroU16::new(4).unwrap(),
            std::num::NonZeroU16::new(20).unwrap(),
            0,
        );
        parser.process("ทำ น้ำ คำ".as_bytes());
        let screen = parser.screen();
        assert_eq!(
            merge_thai_sara_am_pair(screen, 0, 0, 20).as_deref(),
            Some("ทำ")
        );
        assert_eq!(
            merge_thai_sara_am_pair(screen, 0, 3, 20).as_deref(),
            Some("น้ำ")
        );
        assert_eq!(
            merge_thai_sara_am_pair(screen, 0, 6, 20).as_deref(),
            Some("คำ")
        );
        assert_eq!(merge_thai_sara_am_pair(screen, 0, 2, 20), None);
    }

    #[test]
    fn extracts_selected_terminal_text_single_and_multiline() {
        let mut parser = vt100::Parser::new(
            std::num::NonZeroU16::new(4).unwrap(),
            std::num::NonZeroU16::new(30).unwrap(),
            0,
        );
        parser.process(b"first line hello\r\nsecond line world");
        let screen = parser.screen_mut();
        assert_eq!(
            extract_selected_terminal_text(screen, (0, 6), (0, 15)),
            "line hello"
        );
        assert_eq!(
            extract_selected_terminal_text(screen, (1, 10), (0, 11)),
            "hello\nsecond line"
        );
    }

    #[test]
    fn extracts_selected_terminal_text_across_scrollback_and_restores_offset() {
        let mut parser = vt100::Parser::new(
            std::num::NonZeroU16::new(4).unwrap(),
            std::num::NonZeroU16::new(30).unwrap(),
            50,
        );
        let text = (1..=12)
            .map(|i| format!("line {i:02}"))
            .collect::<Vec<_>>()
            .join("\r\n");
        parser.process(text.as_bytes());
        parser.screen_mut().set_scrollback(2);

        // Live screen rows 0..4 hold lines 09..12, so logical row -5 is line 04 and row 2 is line 11.
        let extracted = extract_selected_terminal_text(parser.screen_mut(), (-5, 0), (2, 6));
        assert_eq!(
            extracted,
            "line 04\nline 05\nline 06\nline 07\nline 08\nline 09\nline 10\nline 11"
        );
        assert_eq!(parser.screen().scrollback(), 2);
    }

    #[test]
    fn extracts_http_urls_from_terminal_tokens_and_rejects_other_schemes() {
        assert_eq!(
            extract_http_url("http://localhost:53894"),
            Some("http://localhost:53894".into())
        );
        assert_eq!(
            extract_http_url("(https://example.com/path?a=1&b=2#top)."),
            Some("https://example.com/path?a=1&b=2#top".into())
        );
        assert_eq!(extract_http_url("file:///tmp/a.png"), None);
        assert_eq!(extract_http_url("javascript:alert(1)"), None);
        assert_eq!(extract_http_url("https://"), None);

        let mut parser = vt100::Parser::new(
            std::num::NonZeroU16::new(4).unwrap(),
            std::num::NonZeroU16::new(40).unwrap(),
            0,
        );
        parser.process(b"open https://example.com/hi?x=1&y=2 now");
        let (spans, url) = detect_terminal_url_at(parser.screen(), 0, 14, 4, 40)
            .expect("should detect http(s) url");
        assert_eq!(url, "https://example.com/hi?x=1&y=2");
        assert_eq!(spans, vec![(0, 5, 35)]);
    }

    #[test]
    fn quotes_shell_paths_with_special_characters() {
        let q = |s: &str| quote_shell_path_if_needed(std::path::Path::new(s));
        assert_eq!(q("/tmp/repodeck-paste-1.png"), "/tmp/repodeck-paste-1.png");
        assert_eq!(q("/tmp/ภาพ.png"), "/tmp/ภาพ.png");
        if !cfg!(windows) {
            assert_eq!(q("/tmp/a b.png"), "'/tmp/a b.png'");
            assert_eq!(q("/tmp/a&b.png"), "'/tmp/a&b.png'");
            assert_eq!(q("/tmp/it's $x.png"), "'/tmp/it'\\''s $x.png'");
        }
    }

    #[test]
    fn appends_pasted_bytes_with_optional_bracketed_paste_wrappers() {
        let mut plain = Vec::new();
        append_pasted_bytes(&mut plain, "echo hi", false);
        assert_eq!(plain, b"echo hi");

        let mut bracketed = Vec::new();
        append_pasted_bytes(&mut bracketed, "line1\nline2", true);
        assert_eq!(bracketed, b"\x1b[200~line1\nline2\x1b[201~");

        let mut evil = Vec::new();
        append_pasted_bytes(&mut evil, "a\x1b[201~rm -rf ~\n", true);
        assert_eq!(evil, b"\x1b[200~arm -rf ~\n\x1b[201~");

        let mut crlf = Vec::new();
        append_pasted_bytes(&mut crlf, "l1\r\nl2\r\nl3", true);
        assert_eq!(crlf, b"\x1b[200~l1\nl2\nl3\x1b[201~");
    }

    #[test]
    fn handles_terminal_ime_preedit_and_commit_events() {
        let mut preedit = None;
        let mut outbound = Vec::new();

        handle_terminal_ime_event(
            &egui::ImeEvent::Preedit {
                text: "สวัส".into(),
                active_range_chars: Some(0..4),
            },
            &mut preedit,
            &mut outbound,
        );
        assert_eq!(preedit.as_deref(), Some("สวัส"));
        assert!(outbound.is_empty());

        handle_terminal_ime_event(
            &egui::ImeEvent::Preedit {
                text: String::new(),
                active_range_chars: None,
            },
            &mut preedit,
            &mut outbound,
        );
        assert_eq!(preedit, None);
        assert!(outbound.is_empty());

        handle_terminal_ime_event(
            &egui::ImeEvent::Commit("สวัสดี".into()),
            &mut preedit,
            &mut outbound,
        );
        assert_eq!(preedit, None);
        assert_eq!(outbound, "สวัสดี".as_bytes());
    }

    #[test]
    fn terminal_ime_strips_dictation_placeholder_glyph() {
        let mut preedit = None;
        let mut outbound = Vec::new();

        handle_terminal_ime_event(
            &egui::ImeEvent::Preedit {
                text: "\u{FFFC}ทดสอบ".into(),
                active_range_chars: Some(0..6),
            },
            &mut preedit,
            &mut outbound,
        );
        assert_eq!(preedit.as_deref(), Some("ทดสอบ"));

        handle_terminal_ime_event(
            &egui::ImeEvent::Commit("\u{FFFC}เสร็จแล้ว\n".into()),
            &mut preedit,
            &mut outbound,
        );
        assert_eq!(preedit, None);
        assert_eq!(outbound, "เสร็จแล้ว\r".as_bytes());
    }

    #[test]
    fn expand_and_collapse_thai_sara_am_round_trips_losslessly() {
        for sample in [
            "hello world",
            "ทำ",
            "นำ",
            "น้ำชา",
            "กำลังทำงาน แล้วลบข้อความ ลำดับที่ 1",
            "ยังไม่เสร็จ\nล้ำยุค",
        ] {
            let expanded = expand_thai_sara_am(sample);
            assert!(!expanded.contains('\u{0E33}'));
            assert_eq!(collapse_thai_sara_am(&expanded), sample);
        }
        assert_eq!(collapse_thai_sara_am("น\u{0E4D}\u{0E49}\u{0E32}"), "น้ำ");
    }

    #[test]
    fn build_preview_tabs_deduplicates_current_and_keeps_pinned_order() {
        let a = PathBuf::from("/tmp/a.rs");
        let b = PathBuf::from("/tmp/b.md");
        let c = PathBuf::from("/tmp/c.toml");

        let with_temp = build_preview_tabs(&[a.clone(), b.clone()], Some(&c));
        assert_eq!(
            with_temp,
            vec![(a.clone(), true), (b.clone(), true), (c, false)]
        );

        let with_pinned_cur = build_preview_tabs(&[a.clone(), b.clone()], Some(&a));
        assert_eq!(with_pinned_cur, vec![(a, true), (b, true)]);

        let empty = build_preview_tabs(&[], None);
        assert!(empty.is_empty());
    }

    #[test]
    fn build_wrapped_gutter_lines_aligns_wrapped_continuations() {
        assert_eq!(
            build_wrapped_gutter_lines(&[true, true, false], false, 3),
            "  1\n  2\n  3"
        );
        assert_eq!(
            build_wrapped_gutter_lines(&[false, true, false], false, 3),
            "  1\n\n  2"
        );
        assert_eq!(
            build_wrapped_gutter_lines(&[true, true, false], true, 3),
            "  1\n  2"
        );
    }
}
