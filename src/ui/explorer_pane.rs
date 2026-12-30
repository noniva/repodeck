use crate::explorer::{
    create_file, create_folder, delete_entry, list_dir, move_entry, rename_entry, FileEntry,
};
use crate::ui::icons::{draw_icon, icon_button, Icon};
use crate::ui::theme::{
    ACCENT_CYAN, ACCENT_VIOLET_SOFT, INK_MUTED, INK_PRIMARY, INK_SECONDARY, STATUS_AMBER,
    STATUS_ROSE,
};
use egui::{CornerRadius, RichText, Stroke, Ui};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExplorerAction {
    OpenFile(PathBuf),
    Renamed { old: PathBuf, new: PathBuf },
    Deleted(PathBuf),
    Pasted(Vec<PathBuf>),
    Refresh,
    Error(String),
}

#[derive(Default)]
pub struct ExplorerState {
    pub project_root: Option<PathBuf>,
    pub expanded: HashSet<PathBuf>,
    pub cache: HashMap<PathBuf, Vec<FileEntry>>,
    pub errors: HashMap<PathBuf, String>,
    pub selected_file: Option<PathBuf>,
    pub selected_dir: Option<PathBuf>,
    pub search: String,
    /// Lazily built list of (lowercased relative path, absolute path); cleared on root change/refresh.
    file_index: Option<Vec<(String, PathBuf)>>,
    /// `(parent_dir, is_dir)` while inline creation input is open.
    creating_in: Option<(PathBuf, bool)>,
    new_entry_name: String,
    new_entry_needs_focus: bool,
    renaming_path: Option<PathBuf>,
    rename_buf: String,
    rename_needs_focus: bool,
    confirm_delete: Option<PathBuf>,
}

impl ExplorerState {
    pub fn set_root(&mut self, root: Option<PathBuf>) {
        if self.project_root == root {
            return;
        }
        self.project_root = root;
        self.expanded.clear();
        self.cache.clear();
        self.errors.clear();
        self.file_index = None;
        self.search.clear();
        self.selected_dir = None;
        self.creating_in = None;
        self.new_entry_name.clear();
        self.renaming_path = None;
        self.rename_buf.clear();
        self.confirm_delete = None;
        if let Some(r) = self.project_root.clone() {
            self.load_dir(&r);
        }
    }

    pub fn refresh(&mut self) {
        self.cache.clear();
        self.errors.clear();
        self.file_index = None;
        let dirs: Vec<PathBuf> = self
            .project_root
            .iter()
            .chain(self.expanded.iter())
            .cloned()
            .collect();
        for dir in dirs {
            self.load_dir(&dir);
        }
    }

    fn load_dir(&mut self, dir: &Path) {
        match list_dir(dir) {
            Ok(entries) => {
                self.cache.insert(dir.to_path_buf(), entries);
                self.errors.remove(dir);
            }
            Err(err) => {
                self.errors.insert(dir.to_path_buf(), err.to_string());
            }
        }
    }

    fn start_create(&mut self, dir: PathBuf, is_dir: bool) {
        self.search.clear();
        self.renaming_path = None;
        self.confirm_delete = None;
        if self.project_root.as_deref() != Some(dir.as_path()) {
            self.expanded.insert(dir.clone());
            if !self.cache.contains_key(&dir) {
                self.load_dir(&dir);
            }
        }
        self.creating_in = Some((dir, is_dir));
        self.new_entry_name.clear();
        self.new_entry_needs_focus = true;
    }

    fn start_rename(&mut self, path: PathBuf, current_name: String) {
        self.creating_in = None;
        self.confirm_delete = None;
        self.renaming_path = Some(path);
        self.rename_buf = current_name;
        self.rename_needs_focus = true;
    }

    fn apply_rename(&mut self, old: &Path, new: &Path) {
        if let Some(sel) = self.selected_file.clone() {
            let mapped = remap_path(&sel, old, new);
            if mapped != sel {
                self.selected_file = Some(mapped);
            }
        }
        self.expanded = self
            .expanded
            .drain()
            .map(|p| remap_path(&p, old, new))
            .collect();
        self.refresh();
    }

    fn apply_delete(&mut self, deleted: &Path) {
        if self
            .selected_file
            .as_ref()
            .is_some_and(|s| s == deleted || s.starts_with(deleted))
        {
            self.selected_file = None;
        }
        self.expanded
            .retain(|p| p != deleted && !p.starts_with(deleted));
        self.refresh();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut Ui,
        title: &str,
        search_hint: &str,
        new_file_label: &str,
        new_folder_label: &str,
        paste_label: &str,
        reveal_label: &str,
        rename_label: &str,
        delete_label: &str,
        cancel_label: &str,
        modified_paths: Option<&HashSet<PathBuf>>,
    ) -> Option<ExplorerAction> {
        let mut action = None;
        let panel_rect = ui.max_rect();

        ui.horizontal(|ui| {
            draw_icon(ui, Icon::FolderOpen, 13.0, ACCENT_CYAN);
            ui.add(egui::Label::new(RichText::new(title).strong().color(INK_PRIMARY)).truncate());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(ui, Icon::Refresh, 12.0, INK_SECONDARY, "Refresh").clicked() {
                    self.refresh();
                    action = Some(ExplorerAction::Refresh);
                }
                if let Some(root) = self.project_root.clone() {
                    if icon_button(ui, Icon::FolderPlus, 12.0, INK_SECONDARY, new_folder_label)
                        .clicked()
                    {
                        self.start_create(root.clone(), true);
                    }
                    if icon_button(ui, Icon::Plus, 12.0, INK_SECONDARY, new_file_label).clicked() {
                        self.start_create(root, false);
                    }
                }
            });
        });
        ui.separator();

        let root = self.project_root.clone()?;

        let mut pending_paste: Option<PathBuf> = None;
        if !ui.ctx().egui_wants_keyboard_input()
            && self.renaming_path.is_none()
            && self.creating_in.is_none()
            && ui.rect_contains_pointer(panel_rect)
        {
            let mut saw_paste = false;
            ui.input_mut(|i| {
                i.events.retain(|ev| {
                    let is_paste = matches!(ev, egui::Event::Paste(_))
                        || matches!(
                            ev,
                            egui::Event::Key {
                                key: egui::Key::V,
                                pressed: true,
                                modifiers,
                                ..
                            } if modifiers.command || modifiers.ctrl
                        );
                    if is_paste {
                        saw_paste = true;
                        false
                    } else {
                        true
                    }
                });
            });
            if saw_paste {
                let target = self
                    .selected_dir
                    .clone()
                    .filter(|d| d.is_dir())
                    .unwrap_or_else(|| root.clone());
                pending_paste = Some(target);
            }
        }

        if let Some(target) = self.confirm_delete.clone() {
            let name = target
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let suffix = if target.is_dir() { "/" } else { "" };
            let mut confirm = false;
            let mut cancel = false;
            egui::Frame::NONE
                .fill(egui::Color32::from_rgba_unmultiplied(244, 63, 94, 28))
                .stroke(Stroke::new(
                    1.0,
                    egui::Color32::from_rgba_unmultiplied(244, 63, 94, 110),
                ))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_max_width(ui.available_width());
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("{delete_label} \"{name}{suffix}\"?"))
                                .small()
                                .color(INK_PRIMARY),
                        )
                        .truncate(),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(egui::Button::new(
                                RichText::new(delete_label).small().color(STATUS_ROSE),
                            ))
                            .clicked()
                        {
                            confirm = true;
                        }
                        if ui.small_button(cancel_label).clicked() {
                            cancel = true;
                        }
                    });
                });
            ui.add_space(4.0);
            if confirm {
                self.confirm_delete = None;
                match delete_entry(&target, &root) {
                    Ok(()) => {
                        self.apply_delete(&target);
                        action = Some(ExplorerAction::Deleted(target));
                    }
                    Err(err) => action = Some(ExplorerAction::Error(err.to_string())),
                }
            } else if cancel {
                self.confirm_delete = None;
            }
        }

        // Fixed-width row: the clear button is laid out first (right-to-left) and the text field
        // takes only what's left, so typing never pushes the side panel wider.
        let row_w = ui.available_width();
        ui.allocate_ui_with_layout(
            egui::vec2(row_w, 22.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_max_width(row_w);
                draw_icon(ui, Icon::Search, 12.0, INK_MUTED);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !self.search.is_empty()
                        && icon_button(ui, Icon::Close, 10.0, INK_MUTED, "Clear").clicked()
                    {
                        self.search.clear();
                    }
                    // Stable id: the clear button appearing after the first char would otherwise
                    // shift the auto-id and drop keyboard focus.
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .id_salt("explorer_file_search")
                            .hint_text(search_hint)
                            .desired_width(ui.available_width()),
                    );
                });
            },
        );
        ui.add_space(4.0);

        let query = self.search.trim().to_lowercase();
        if !query.is_empty() {
            let index = self
                .file_index
                .get_or_insert_with(|| build_file_index(&root));
            let hits = search_index(index, &query, 300);
            let mut pending_rename: Option<(PathBuf, String)> = None;
            let mut pending_delete: Option<PathBuf> = None;
            let mut finish_rename: Option<bool> = None;
            egui::ScrollArea::vertical()
                .id_salt("explorer_search")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_max_width(ui.available_width());
                    if hits.is_empty() {
                        ui.label(RichText::new("-").small().color(INK_MUTED));
                    }
                    for (rel, path) in hits {
                        let is_selected = self.selected_file.as_ref() == Some(&path);
                        let is_renaming = self.renaming_path.as_ref() == Some(&path);
                        let name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            draw_icon(
                                ui,
                                Icon::FileCode,
                                13.0,
                                if is_selected {
                                    ACCENT_CYAN
                                } else {
                                    INK_SECONDARY
                                },
                            );
                            if is_renaming {
                                finish_rename = inline_name_input(
                                    ui,
                                    "explorer_rename_input",
                                    &mut self.rename_buf,
                                    &mut self.rename_needs_focus,
                                    rename_label,
                                );
                            } else {
                                let resp = ui
                                    .add(
                                        egui::Button::selectable(
                                            is_selected,
                                            RichText::new(&name).color(INK_PRIMARY),
                                        )
                                        .sense(egui::Sense::click_and_drag())
                                        .truncate(),
                                    )
                                    .on_hover_text(&rel);
                                egui::Popup::context_menu(&resp).show(|ui| {
                                    if ui.button(paste_label).clicked() {
                                        pending_paste =
                                            Some(path.parent().unwrap_or(&root).to_path_buf());
                                        ui.close();
                                    }
                                    if ui.button(reveal_label).clicked() {
                                        crate::media::reveal_in_file_manager(&path);
                                        ui.close();
                                    }
                                    if ui.button(rename_label).clicked() {
                                        pending_rename = Some((path.clone(), name.clone()));
                                        ui.close();
                                    }
                                    if ui
                                        .button(RichText::new(delete_label).color(STATUS_ROSE))
                                        .clicked()
                                    {
                                        pending_delete = Some(path.clone());
                                        ui.close();
                                    }
                                });
                                if resp.dragged() {
                                    resp.dnd_set_drag_payload(path.clone());
                                }
                                if resp.clicked() {
                                    action = Some(ExplorerAction::OpenFile(path.clone()));
                                }
                            }
                        });
                        // Relative path on its own truncated line so long paths never widen the panel.
                        ui.horizontal(|ui| {
                            ui.add_space(18.0);
                            ui.add(
                                egui::Label::new(RichText::new(&rel).small().color(INK_MUTED))
                                    .truncate(),
                            );
                        });
                    }
                });
            if let Some(commit) = finish_rename {
                let old = self.renaming_path.take();
                let new_name = std::mem::take(&mut self.rename_buf);
                if commit {
                    if let Some(old) = old {
                        match rename_entry(&old, &new_name) {
                            Ok(new) => {
                                self.apply_rename(&old, &new);
                                action = Some(ExplorerAction::Renamed { old, new });
                            }
                            Err(err) => action = Some(ExplorerAction::Error(err.to_string())),
                        }
                    }
                }
            } else if let Some((path, name)) = pending_rename {
                self.start_rename(path, name);
            } else if let Some(path) = pending_delete {
                self.creating_in = None;
                self.renaming_path = None;
                self.confirm_delete = Some(path);
            }
            if let Some(dest_dir) = pending_paste {
                match crate::explorer::paste_from_clipboard(&dest_dir) {
                    Ok(paths) => {
                        if self.project_root.as_deref() != Some(dest_dir.as_path()) {
                            self.expanded.insert(dest_dir);
                        }
                        self.refresh();
                        if paths.len() == 1 && paths[0].is_file() {
                            self.selected_file = Some(paths[0].clone());
                        }
                        action = Some(ExplorerAction::Pasted(paths));
                    }
                    Err(err) => action = Some(ExplorerAction::Error(err)),
                }
            }
            if let Some(ExplorerAction::OpenFile(f)) = &action {
                self.selected_file = Some(f.clone());
                self.selected_dir = f.parent().map(Path::to_path_buf);
            }
            return action;
        }

        let mut pending_move: Option<(PathBuf, PathBuf)> = None;
        let mut pending_root_create: Option<(PathBuf, bool)> = None;
        egui::ScrollArea::vertical()
            .id_salt("explorer_tree")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width());
                self.render_dir(
                    ui,
                    &root,
                    0,
                    new_file_label,
                    new_folder_label,
                    paste_label,
                    reveal_label,
                    rename_label,
                    delete_label,
                    modified_paths,
                    &mut pending_move,
                    &mut pending_paste,
                    &mut action,
                );
                // Empty space beneath the tree acts as a drop zone and root context menu.
                let tail_h = ui.available_height().max(32.0);
                let tail_resp = ui.allocate_response(
                    egui::vec2(ui.available_width(), tail_h),
                    egui::Sense::click(),
                );
                egui::Popup::context_menu(&tail_resp).show(|ui| {
                    if ui.button(new_file_label).clicked() {
                        pending_root_create = Some((root.clone(), false));
                        ui.close();
                    }
                    if ui.button(new_folder_label).clicked() {
                        pending_root_create = Some((root.clone(), true));
                        ui.close();
                    }
                    if ui.button(paste_label).clicked() {
                        pending_paste = Some(root.clone());
                        ui.close();
                    }
                });
                if tail_resp.dnd_hover_payload::<PathBuf>().is_some() {
                    ui.painter().rect_stroke(
                        tail_resp.rect.shrink(1.0),
                        CornerRadius::same(6),
                        Stroke::new(1.5, ACCENT_CYAN),
                        egui::StrokeKind::Inside,
                    );
                }
                if let Some(src) = tail_resp.dnd_release_payload::<PathBuf>() {
                    pending_move = Some(((*src).clone(), root.clone()));
                }
            });

        if let Some((target, is_dir)) = pending_root_create {
            self.start_create(target, is_dir);
        }
        if let Some(dest_dir) = pending_paste {
            match crate::explorer::paste_from_clipboard(&dest_dir) {
                Ok(paths) => {
                    if self.project_root.as_deref() != Some(dest_dir.as_path()) {
                        self.expanded.insert(dest_dir);
                    }
                    self.refresh();
                    if paths.len() == 1 && paths[0].is_file() {
                        self.selected_file = Some(paths[0].clone());
                    }
                    action = Some(ExplorerAction::Pasted(paths));
                }
                Err(err) => action = Some(ExplorerAction::Error(err)),
            }
        }

        if let Some((src, dest_dir)) = pending_move {
            match move_entry(&src, &dest_dir) {
                Ok(new) if new != src => {
                    self.apply_rename(&src, &new);
                    if self.project_root.as_deref() != Some(dest_dir.as_path()) {
                        self.expanded.insert(dest_dir);
                        self.refresh();
                    }
                    action = Some(ExplorerAction::Renamed { old: src, new });
                }
                Ok(_) => {}
                Err(err) => action = Some(ExplorerAction::Error(err.to_string())),
            }
        }

        if let Some(ExplorerAction::OpenFile(f)) = &action {
            self.selected_file = Some(f.clone());
            self.selected_dir = f.parent().map(Path::to_path_buf);
        }
        action
    }

    #[allow(clippy::too_many_arguments)]
    fn render_dir(
        &mut self,
        ui: &mut Ui,
        dir: &Path,
        depth: usize,
        new_file_label: &str,
        new_folder_label: &str,
        paste_label: &str,
        reveal_label: &str,
        rename_label: &str,
        delete_label: &str,
        modified_paths: Option<&HashSet<PathBuf>>,
        pending_move: &mut Option<(PathBuf, PathBuf)>,
        pending_paste: &mut Option<PathBuf>,
        action: &mut Option<ExplorerAction>,
    ) {
        if let Some((_, is_dir)) = self.creating_in.as_ref().filter(|(d, _)| d == dir) {
            let is_dir = *is_dir;
            let mut finish_create = None;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.add_space((depth * 14 + 12) as f32);
                draw_icon(
                    ui,
                    if is_dir { Icon::Folder } else { Icon::FileCode },
                    13.0,
                    if is_dir {
                        ACCENT_VIOLET_SOFT
                    } else {
                        ACCENT_CYAN
                    },
                );
                finish_create = inline_name_input(
                    ui,
                    "explorer_new_entry_input",
                    &mut self.new_entry_name,
                    &mut self.new_entry_needs_focus,
                    if is_dir {
                        new_folder_label
                    } else {
                        new_file_label
                    },
                );
            });
            if let Some(commit) = finish_create {
                let pending = self.creating_in.take();
                let name = std::mem::take(&mut self.new_entry_name);
                if commit && !name.trim().is_empty() {
                    if let Some((target_dir, is_dir)) = pending {
                        let res = if is_dir {
                            create_folder(&target_dir, &name)
                        } else {
                            create_file(&target_dir, &name)
                        };
                        match res {
                            Ok(path) => {
                                self.refresh();
                                if !is_dir {
                                    self.selected_file = Some(path.clone());
                                    *action = Some(ExplorerAction::OpenFile(path));
                                }
                            }
                            Err(err) => *action = Some(ExplorerAction::Error(err.to_string())),
                        }
                    }
                }
            }
        }
        if let Some(err) = self.errors.get(dir) {
            ui.label(RichText::new(err).small().color(INK_MUTED));
            return;
        }
        let Some(entries) = self.cache.get(dir).cloned() else {
            return;
        };
        let mut toggle_dir = None;
        let mut pending_create: Option<(PathBuf, bool)> = None;
        let mut pending_rename: Option<(PathBuf, String)> = None;
        let mut pending_delete: Option<PathBuf> = None;
        let mut finish_rename: Option<bool> = None;
        for entry in entries {
            let is_open = entry.is_dir && self.expanded.contains(&entry.path);
            let is_selected = !entry.is_dir && self.selected_file.as_ref() == Some(&entry.path);
            let is_renaming = self.renaming_path.as_ref() == Some(&entry.path);
            let is_dirty = modified_paths.is_some_and(|set| set.contains(&entry.path));

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.add_space((depth * 14) as f32);
                if entry.is_dir {
                    draw_icon(
                        ui,
                        if is_open {
                            Icon::ChevronDown
                        } else {
                            Icon::ChevronRight
                        },
                        11.0,
                        INK_MUTED,
                    );
                    draw_icon(
                        ui,
                        if is_open {
                            Icon::FolderOpen
                        } else {
                            Icon::Folder
                        },
                        13.0,
                        ACCENT_VIOLET_SOFT,
                    );
                    if is_renaming {
                        finish_rename = inline_name_input(
                            ui,
                            "explorer_rename_input",
                            &mut self.rename_buf,
                            &mut self.rename_needs_focus,
                            rename_label,
                        );
                    } else {
                        let dir_resp = ui.add(
                            egui::Button::selectable(
                                false,
                                RichText::new(&entry.name).color(INK_SECONDARY),
                            )
                            .sense(egui::Sense::click_and_drag())
                            .truncate(),
                        );
                        if dir_resp.dragged() {
                            dir_resp.dnd_set_drag_payload(entry.path.clone());
                        }
                        if dir_resp.dnd_hover_payload::<PathBuf>().is_some() {
                            ui.painter().rect_stroke(
                                dir_resp.rect.expand(1.0),
                                CornerRadius::same(4),
                                Stroke::new(1.5, ACCENT_CYAN),
                                egui::StrokeKind::Inside,
                            );
                        }
                        if let Some(src) = dir_resp.dnd_release_payload::<PathBuf>() {
                            *pending_move = Some(((*src).clone(), entry.path.clone()));
                        }
                        egui::Popup::context_menu(&dir_resp).show(|ui| {
                            if ui.button(new_file_label).clicked() {
                                pending_create = Some((entry.path.clone(), false));
                                ui.close();
                            }
                            if ui.button(new_folder_label).clicked() {
                                pending_create = Some((entry.path.clone(), true));
                                ui.close();
                            }
                            if ui.button(paste_label).clicked() {
                                *pending_paste = Some(entry.path.clone());
                                ui.close();
                            }
                            if ui.button(reveal_label).clicked() {
                                crate::media::reveal_in_file_manager(&entry.path);
                                ui.close();
                            }
                            if ui.button(rename_label).clicked() {
                                pending_rename = Some((entry.path.clone(), entry.name.clone()));
                                ui.close();
                            }
                            if ui
                                .button(RichText::new(delete_label).color(STATUS_ROSE))
                                .clicked()
                            {
                                pending_delete = Some(entry.path.clone());
                                ui.close();
                            }
                        });
                        if dir_resp.clicked() {
                            toggle_dir = Some(entry.path.clone());
                        }
                    }
                } else {
                    ui.add_space(12.0);
                    let is_md = entry.name.to_ascii_lowercase().ends_with(".md");
                    draw_icon(
                        ui,
                        if is_md {
                            Icon::FileText
                        } else {
                            Icon::FileCode
                        },
                        13.0,
                        if is_selected {
                            ACCENT_CYAN
                        } else {
                            INK_SECONDARY
                        },
                    );
                    if is_renaming {
                        finish_rename = inline_name_input(
                            ui,
                            "explorer_rename_input",
                            &mut self.rename_buf,
                            &mut self.rename_needs_focus,
                            rename_label,
                        );
                    } else {
                        let label_col = if is_selected {
                            INK_PRIMARY
                        } else {
                            INK_SECONDARY
                        };
                        let file_resp = ui.add(
                            egui::Button::selectable(
                                is_selected,
                                RichText::new(&entry.name).color(label_col),
                            )
                            .sense(egui::Sense::click_and_drag())
                            .truncate(),
                        );
                        egui::Popup::context_menu(&file_resp).show(|ui| {
                            if ui.button(paste_label).clicked() {
                                *pending_paste =
                                    Some(entry.path.parent().unwrap_or(dir).to_path_buf());
                                ui.close();
                            }
                            if ui.button(reveal_label).clicked() {
                                crate::media::reveal_in_file_manager(&entry.path);
                                ui.close();
                            }
                            if ui.button(rename_label).clicked() {
                                pending_rename = Some((entry.path.clone(), entry.name.clone()));
                                ui.close();
                            }
                            if ui
                                .button(RichText::new(delete_label).color(STATUS_ROSE))
                                .clicked()
                            {
                                pending_delete = Some(entry.path.clone());
                                ui.close();
                            }
                        });
                        if file_resp.dragged() {
                            file_resp.dnd_set_drag_payload(entry.path.clone());
                        }
                        if file_resp.clicked() {
                            *action = Some(ExplorerAction::OpenFile(entry.path.clone()));
                        }
                        if is_dirty {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let (dot_rect, _) = ui.allocate_exact_size(
                                        egui::vec2(8.0, 8.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().circle_filled(
                                        dot_rect.center(),
                                        3.0,
                                        STATUS_AMBER,
                                    );
                                },
                            );
                        }
                    }
                }
            });

            if is_open {
                self.render_dir(
                    ui,
                    &entry.path,
                    depth + 1,
                    new_file_label,
                    new_folder_label,
                    paste_label,
                    reveal_label,
                    rename_label,
                    delete_label,
                    modified_paths,
                    pending_move,
                    pending_paste,
                    action,
                );
            }
        }

        if let Some(commit) = finish_rename {
            let old = self.renaming_path.take();
            let new_name = std::mem::take(&mut self.rename_buf);
            if commit {
                if let Some(old) = old {
                    match rename_entry(&old, &new_name) {
                        Ok(new) => {
                            self.apply_rename(&old, &new);
                            *action = Some(ExplorerAction::Renamed { old, new });
                        }
                        Err(err) => *action = Some(ExplorerAction::Error(err.to_string())),
                    }
                }
            }
        } else if let Some((target, is_dir)) = pending_create {
            self.start_create(target, is_dir);
        } else if let Some((path, name)) = pending_rename {
            self.start_rename(path, name);
        } else if let Some(path) = pending_delete {
            self.creating_in = None;
            self.renaming_path = None;
            self.confirm_delete = Some(path);
        } else if let Some(target) = toggle_dir {
            self.selected_dir = Some(target.clone());
            if !self.expanded.remove(&target) {
                self.expanded.insert(target.clone());
                if !self.cache.contains_key(&target) {
                    self.load_dir(&target);
                }
            }
        }
    }
}

pub fn remap_path(path: &Path, old: &Path, new: &Path) -> PathBuf {
    if path == old {
        new.to_path_buf()
    } else if let Ok(rel) = path.strip_prefix(old) {
        new.join(rel)
    } else {
        path.to_path_buf()
    }
}

fn inline_name_input(
    ui: &mut Ui,
    id_salt: &str,
    buf: &mut String,
    needs_focus: &mut bool,
    hint: &str,
) -> Option<bool> {
    let resp = ui.add(
        egui::TextEdit::singleline(buf)
            .id_salt(id_salt)
            .hint_text(hint)
            .desired_width(ui.available_width().max(40.0)),
    );
    if *needs_focus {
        resp.request_focus();
        *needs_focus = false;
    }
    let (enter, esc) = ui.input(|i| {
        (
            i.key_pressed(egui::Key::Enter),
            i.key_pressed(egui::Key::Escape),
        )
    });
    if esc {
        Some(false)
    } else if enter {
        Some(true)
    } else if resp.lost_focus() {
        Some(false)
    } else {
        None
    }
}

// shortcut: synchronous walk capped at 20k files / depth 12; move to a background thread if huge repos stall.
fn build_file_index(root: &Path) -> Vec<(String, PathBuf)> {
    const EXTRA_SKIP: &[&str] = &[
        ".venv",
        "venv",
        "__pycache__",
        ".next",
        "build",
        ".cache",
        "Pods",
    ];
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else { continue };
            let path = entry.path();
            if ft.is_dir() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if depth < 12
                    && !crate::explorer::SKIP_DIRS.contains(&name.as_ref())
                    && !EXTRA_SKIP.contains(&name.as_ref())
                {
                    stack.push((path, depth + 1));
                }
            } else if ft.is_file() {
                let rel = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((rel.to_lowercase(), path));
                if out.len() >= 20_000 {
                    return out;
                }
            }
        }
    }
    out
}

/// Every whitespace-separated term must appear in the relative path; filename hits rank first.
fn search_index(index: &[(String, PathBuf)], query: &str, limit: usize) -> Vec<(String, PathBuf)> {
    let terms: Vec<&str> = query.split_whitespace().collect();
    let mut hits: Vec<(bool, &String, &PathBuf)> = index
        .iter()
        .filter(|(rel, _)| terms.iter().all(|t| rel.contains(t)))
        .map(|(rel, path)| {
            let file = rel.rsplit('/').next().unwrap_or(rel);
            (!terms.iter().any(|t| file.contains(t)), rel, path)
        })
        .collect();
    hits.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(a.1.len().cmp(&b.1.len()))
            .then(a.1.cmp(b.1))
    });
    hits.into_iter()
        .take(limit)
        .map(|(_, rel, path)| (rel.clone(), path.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn file_search_matches_terms_and_ranks_filename_hits_first() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src/ui")).unwrap();
        std::fs::create_dir_all(dir.path().join("node_modules/x")).unwrap();
        std::fs::write(dir.path().join("src/ui/workbench.rs"), "").unwrap();
        std::fs::write(dir.path().join("src/ui/mod.rs"), "").unwrap();
        std::fs::write(dir.path().join("node_modules/x/workbench.js"), "").unwrap();
        std::fs::create_dir_all(dir.path().join("workbench_docs")).unwrap();
        std::fs::write(dir.path().join("workbench_docs/a.md"), "").unwrap();

        let index = build_file_index(dir.path());
        assert!(index.iter().all(|(rel, _)| !rel.contains("node_modules")));

        let hits = search_index(&index, "workbench", 10);
        assert_eq!(hits[0].0, "src/ui/workbench.rs");
        assert_eq!(hits.len(), 2);

        let multi = search_index(&index, "ui mod", 10);
        assert_eq!(multi.len(), 1);
        assert_eq!(multi[0].0, "src/ui/mod.rs");
    }

    #[test]
    fn typing_search_does_not_grow_side_panel() {
        let dir = tempdir().unwrap();
        let deep = dir
            .path()
            .join("a_really_long_directory_name/another_long_segment/and_more");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join("workbench_extremely_long_file_name.rs"), "").unwrap();

        let ctx = egui::Context::default();
        crate::ui::theme::apply_theme_and_fonts(&ctx);
        let mut state = ExplorerState::default();
        state.set_root(Some(dir.path().to_path_buf()));
        let mut widths = Vec::new();
        for i in 0..8 {
            state.search = "workbench extremely long query text"
                .chars()
                .take(4 + i * 4)
                .collect();
            let _ = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1200.0, 800.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    let resp = egui::Panel::left("sidebar_zone_test")
                        .default_size(240.0)
                        .min_size(120.0)
                        .resizable(true)
                        .show(ui, |ui| {
                            state.show(
                                ui,
                                "proj",
                                "Search files...",
                                "New File",
                                "New Folder",
                                "Paste",
                                "Reveal in Finder",
                                "Rename",
                                "Delete",
                                "Cancel",
                                None,
                            );
                        });
                    widths.push(resp.response.rect.width());
                },
            );
        }
        let max = widths.iter().cloned().fold(0.0, f32::max);
        assert!(max <= 245.0, "side panel grew while typing: {widths:?}");
    }

    #[test]
    fn search_field_keeps_focus_after_first_character() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("workbench.rs"), "").unwrap();
        let ctx = egui::Context::default();
        crate::ui::theme::apply_theme_and_fonts(&ctx);
        let mut state = ExplorerState::default();
        state.set_root(Some(dir.path().to_path_buf()));
        let frame = |state: &mut ExplorerState, events: Vec<egui::Event>| {
            let _ = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1200.0, 800.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    egui::Panel::left("sidebar_zone_focus_test")
                        .default_size(240.0)
                        .show(ui, |ui| {
                            state.show(
                                ui,
                                "proj",
                                "Search files...",
                                "New File",
                                "New Folder",
                                "Paste",
                                "Reveal in Finder",
                                "Rename",
                                "Delete",
                                "Cancel",
                                None,
                            );
                        });
                },
            );
        };
        frame(&mut state, vec![]);
        // Find the search field by clicking down the panel until a widget takes keyboard focus.
        let mut focused = false;
        for y in (10..90).step_by(3) {
            let pos = egui::pos2(120.0, y as f32);
            let click = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(
                &mut state,
                vec![egui::Event::PointerMoved(pos), click(true)],
            );
            frame(&mut state, vec![click(false)]);
            if ctx.memory(|m| m.focused().is_some()) {
                focused = true;
                break;
            }
        }
        assert!(focused, "search field should be clickable");
        frame(&mut state, vec![egui::Event::Text("w".into())]);
        frame(&mut state, vec![]);
        frame(&mut state, vec![egui::Event::Text("o".into())]);
        assert_eq!(state.search, "wo");
    }

    #[test]
    fn set_root_shows_all_dirs_including_hidden_and_loads_lazily() {
        let dir = tempdir().unwrap();
        let src = dir.path().join("src");
        std::fs::create_dir(&src).unwrap();
        std::fs::write(src.join("main.rs"), "fn main() {}").unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        std::fs::create_dir(dir.path().join("node_modules")).unwrap();
        std::fs::create_dir(dir.path().join("target")).unwrap();
        std::fs::write(dir.path().join(".env"), "KEY=1").unwrap();
        std::fs::write(dir.path().join("README.md"), "# RepoDeck").unwrap();

        let mut state = ExplorerState::default();
        state.set_root(Some(dir.path().to_path_buf()));

        let root_entries = state.cache.get(dir.path()).unwrap();
        let names: Vec<_> = root_entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names,
            vec![".git", "node_modules", "src", "target", ".env", "README.md"]
        );
        assert!(
            !state.cache.contains_key(&src),
            "subdirectories must load lazily"
        );
    }
}
